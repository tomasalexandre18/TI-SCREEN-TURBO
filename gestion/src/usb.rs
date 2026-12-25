//! Trouver la calculatrice et lui parler par le pilote de TI.
//!
//! Il y en a deux, avec le meme identifiant : `tiehdusb.sys` (2014), qu'on lit comme un fichier, et depuis TI Connect
//! CE 6.1 un simple reglage de WinUSB.
use crate::{Erreur, protocole::Lien};
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Usb::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{GUID, HSTRING, PCWSTR, w};

const PILOTE_TI: GUID = GUID::from_u128(0x55f99880_aaea_48a6_84a1_0f881ec35799);
const TI: &str = "VID_0451&PID_E008";

/// Ce qu'on voit cote PC. Une calculatrice ou TITURBO tourne compte comme `Aucune` : elle change d'identite USB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Branchement {
    Aucune,
    /// branchee, mais Windows n'a pas le pilote de TI
    SansPilote,
    /// chemin a donner a [`crate::Calculatrice::ouvrir`] ; la premiere s'il y en a plusieurs
    Prete(String),
}

/// Regarde ce qui est branche, sans rien envoyer a la calculatrice.
pub fn chercher() -> Branchement {
    let est_ti = |s: &String| s.to_uppercase().contains(TI);
    if let Some(c) = interfaces().into_iter().find(est_ti) {
        Branchement::Prete(c)
    } else if appareils().iter().any(est_ti) {
        Branchement::SansPilote
    } else {
        Branchement::Aucune
    }
}

/// Windows rend des textes separes par des zeros.
fn textes(b: &[u16]) -> Vec<String> {
    b.split(|&c| c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

fn interfaces() -> Vec<String> {
    let (mut n, tous) = (0, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut n, &PILOTE_TI, PCWSTR::null(), tous) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0; n as usize];
        if CM_Get_Device_Interface_ListW(&PILOTE_TI, PCWSTR::null(), &mut b, tous) != CR_SUCCESS {
            return vec![];
        }
        textes(&b)
    }
}

fn appareils() -> Vec<String> {
    let (mut n, usb) = (0, CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT);
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut n, w!("USB"), usb) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0; n as usize];
        if CM_Get_Device_ID_ListW(w!("USB"), &mut b, usb) != CR_SUCCESS {
            return vec![];
        }
        textes(&b)
    }
}

pub(crate) struct Pilote {
    appareil: HANDLE,
    signal: HANDLE,
    winusb: Option<Canaux>,
}

struct Canaux {
    interface: WINUSB_INTERFACE_HANDLE,
    entree: u8,
    sortie: u8,
    /// taille d'un paquet USB
    paquet: usize,
}

impl Canaux {
    /// `None` : c'est l'ancien pilote.
    unsafe fn ouvrir(appareil: HANDLE) -> Result<Option<Self>, Erreur> {
        unsafe {
            let mut interface = WINUSB_INTERFACE_HANDLE::default();
            if WinUsb_Initialize(appareil, &mut interface).is_err() {
                return Ok(None);
            }
            let mut c = Self { interface, entree: 0, sortie: 0, paquet: 64 };
            for i in 0..8 {
                let mut p = WINUSB_PIPE_INFORMATION::default();
                if WinUsb_QueryPipe(interface, 0, i, &mut p).is_err() {
                    break;
                }
                if p.PipeType == USBD_PIPE_TYPE(2) {
                    if p.PipeId & 0x80 == 0 { c.sortie = p.PipeId } else { (c.entree, c.paquet) = (p.PipeId, p.MaximumPacketSize as usize) }
                }
            }
            if c.entree == 0 || c.sortie == 0 { Err(Erreur::Protocole("canaux USB introuvables".into())) } else { Ok(Some(c)) }
        }
    }
}

impl Drop for Canaux {
    fn drop(&mut self) {
        let _ = unsafe { WinUsb_Free(self.interface) };
    }
}

// les deux poignees ne servent qu'a travers &mut self
unsafe impl Send for Pilote {}

fn erreur(e: windows::core::Error) -> Erreur {
    match WIN32_ERROR::from_error(&e) {
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_DEVICE_NOT_CONNECTED | ERROR_NO_SUCH_DEVICE | ERROR_BAD_COMMAND
            | ERROR_GEN_FAILURE | ERROR_OPERATION_ABORTED | ERROR_DEVICE_REMOVED) => Erreur::Absente,
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION) => Erreur::Prise,
        Some(c) => Erreur::Windows(c.0),
        None => Erreur::Windows(e.code().0 as u32),
    }
}

impl Pilote {
    pub fn ouvrir(chemin: &str) -> Result<Self, Erreur> {
        unsafe {
            let signal = CreateEventW(None, true, false, None).map_err(erreur)?;
            let acces = GENERIC_READ.0 | GENERIC_WRITE.0;
            match CreateFileW(&HSTRING::from(chemin), acces, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None) {
                Ok(appareil) => {
                    let mut p = Self { appareil, signal, winusb: None };
                    p.winusb = Canaux::ouvrir(appareil)?;
                    Ok(p)
                }
                Err(e) => {
                    let _ = CloseHandle(signal);
                    Err(erreur(e))
                }
            }
        }
    }

    /// Attend la fin d'une operation. Au retour, Windows ne touche plus ni `o` ni le tampon, meme apres un delai depasse.
    fn finir(&self, lancee: windows::core::Result<()>, o: &OVERLAPPED, delai: Duration) -> Result<usize, Erreur> {
        if let Err(e) = lancee
            && WIN32_ERROR::from_error(&e) != Some(ERROR_IO_PENDING)
        {
            return Err(erreur(e));
        }
        let mut n = 0;
        unsafe {
            let Err(e) = GetOverlappedResultEx(self.appareil, o, &mut n, delai.as_millis() as u32, false) else { return Ok(n as usize) };
            if !WIN32_ERROR::from_error(&e).is_some_and(|c| c.0 == WAIT_TIMEOUT.0 || c == ERROR_IO_INCOMPLETE) {
                return Err(erreur(e));
            }
            let _ = CancelIoEx(self.appareil, Some(o));
            match GetOverlappedResult(self.appareil, o, &mut n, true) {
                // arrive pile au moment d'abandonner
                Ok(()) if n > 0 => Ok(n as usize),
                _ => Err(Erreur::Muette),
            }
        }
    }
}

impl Lien for Pilote {
    fn lire(&mut self, delai: Duration) -> Result<Vec<u8>, Erreur> {
        // WinUSB ne rend la main qu'a un paquet incomplet : un paquet a la fois, sinon une fin pile se ferait attendre
        let taille = self.winusb.as_ref().map_or(1024, |c| c.paquet);
        let (mut b, mut o) = (vec![0; taille], OVERLAPPED { hEvent: self.signal, ..Default::default() });
        let r = match &self.winusb {
            Some(c) => unsafe { WinUsb_ReadPipe(c.interface, c.entree, Some(&mut b), None, Some(&o)) },
            None => unsafe { ReadFile(self.appareil, Some(&mut b), None, Some(&mut o)) },
        };
        let n = self.finir(r, &o, delai)?;
        b.truncate(n);
        Ok(b)
    }

    fn ecrire(&mut self, d: &[u8], delai: Duration) -> Result<(), Erreur> {
        let mut o = OVERLAPPED { hEvent: self.signal, ..Default::default() };
        let r = match &self.winusb {
            Some(c) => unsafe { WinUsb_WritePipe(c.interface, c.sortie, d, None, Some(&o)) },
            None => unsafe { WriteFile(self.appareil, Some(d), None, Some(&mut o)) },
        };
        let n = self.finir(r, &o, delai)?;
        if n == d.len() { Ok(()) } else { Err(Erreur::Protocole(format!("{n} octets partis sur {}", d.len()))) }
    }
}

impl Drop for Pilote {
    fn drop(&mut self) {
        self.winusb = None;
        unsafe {
            let _ = CloseHandle(self.appareil);
            let _ = CloseHandle(self.signal);
        }
    }
}
