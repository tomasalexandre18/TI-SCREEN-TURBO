//! Ecran virtuel : le pilote Parsec (deja signe) le cree, et l'enleve des que ce programme ne le demande plus.
use crate::erreur::Erreur;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{DeviceIoControl, GetOverlappedResultEx, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, EDD_GET_DEVICE_INTERFACE_NAME, GetCursorInfo};
use windows::core::{GUID, PCWSTR};

const PARSEC: GUID = GUID::from_u128(0x00b41627_04c4_429e_a26e_0265cf50c8fa);
const AJOUTER: u32 = 0x22E004;
const ENLEVER: u32 = 0x22A008;
const GARDER: u32 = 0x22A00C;
/// identifiant du moniteur que cree ce pilote
const MONITEUR: &str = "PSCCDD0";
const ECHELLES: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const REGLER: &str = "lance d'abord ecran-virtuel.ps1 (une seule fois, voir LISEZMOI-ECRAN.md)";

fn large(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn texte(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

struct Pilote(HANDLE);
// une poignee Windows s'utilise de n'importe quel fil
unsafe impl Send for Pilote {}
unsafe impl Sync for Pilote {}

impl Pilote {
    fn ouvrir() -> Result<Self, String> {
        unsafe {
            let liste = SetupDiGetClassDevsW(Some(&PARSEC), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).map_err(|e| e.to_string())?;
            let mut i = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            let trouve = SetupDiEnumDeviceInterfaces(liste, None, &PARSEC, 0, &mut i).is_ok();
            // en-tete de 4 octets puis le chemin
            let mut tampon = [0u32; 512];
            let d = tampon.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*d).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let lu = trouve && SetupDiGetDeviceInterfaceDetailW(liste, &i, Some(d), size_of_val(&tampon) as u32, None, None).is_ok();
            let _ = SetupDiDestroyDeviceInfoList(liste);
            if !lu {
                return Err(format!("pilote d'ecran virtuel Parsec absent ou desactive : {REGLER}"));
            }
            let chemin = PCWSTR(&raw const (*d).DevicePath as *const u16);
            let h = CreateFileW(chemin, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED, None)
                .map_err(|e| format!("pilote d'ecran virtuel injoignable : {e}"))?;
            Ok(Self(h))
        }
    }

    fn demander(&self, code: u32, donnees: &[u8]) -> Result<u32, String> {
        let mut entree = [0u8; 32];
        entree[..donnees.len()].copy_from_slice(donnees);
        let (mut sortie, mut n) = (0u32, 0u32);
        unsafe {
            let evenement = CreateEventW(None, true, false, None).map_err(|e| e.to_string())?;
            let mut o = OVERLAPPED { hEvent: evenement, ..Default::default() };
            let r = DeviceIoControl(self.0, code, Some(entree.as_ptr().cast()), 32, Some((&raw mut sortie).cast()), 4, None, Some(&mut o));
            let r = match r {
                Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(e),
                _ => GetOverlappedResultEx(self.0, &o, &mut n, u32::MAX, false),
            };
            let _ = CloseHandle(evenement);
            r.map_err(|e| format!("le pilote d'ecran virtuel refuse : {e}"))?;
        }
        Ok(sortie)
    }
}

impl Drop for Pilote {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct EcranVirtuel {
    pilote: Arc<Pilote>,
    numero: u32,
    fini: Arc<AtomicBool>,
    silence: Arc<AtomicU32>,
    /// \\.\DISPLAYn
    pub nom: String,
    /// echelle obtenue, en % : Windows refuse les grandes sur les petits ecrans
    pub echelle: Option<i32>,
}

impl EcranVirtuel {
    /// L'ecran existe tant que cette valeur existe. Demande le pilote Parsec, regle une fois par `ecran-virtuel.ps1`.
    pub fn creer(l: u32, h: u32, echelle: i32) -> Result<Self, Erreur> {
        Self::installer(l, h, echelle).map_err(Erreur::EcranVirtuel)
    }

    fn installer(l: u32, h: u32, echelle: i32) -> Result<Self, String> {
        let pilote = Arc::new(Pilote::ouvrir()?);
        let deja = ecrans_parsec();
        let numero = pilote.demander(AJOUTER, &[])?;
        let fini = Arc::new(AtomicBool::new(false));
        let silence = Arc::new(AtomicU32::new(0));
        let (p, f, s) = (pilote.clone(), fini.clone(), silence.clone());
        // sans nouvelle pendant 100 ms, le pilote enleve l'ecran : rien ne traine si ce programme est tue
        std::thread::spawn(move || {
            // un PC charge (deverrouillage, jeu) ne doit pas nous faire rater le delai
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
            let mut dernier = Instant::now();
            while !f.load(Ordering::Relaxed) {
                if p.demander(GARDER, &[]).is_ok() {
                    s.fetch_max(dernier.elapsed().as_millis() as u32, Ordering::Relaxed);
                    dernier = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let mut e = Self { pilote, numero, fini, silence, nom: String::new(), echelle: None };
        let debut = Instant::now();
        let mut etendu = false;
        while e.nom.is_empty() {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(n) = ecrans_parsec().into_iter().find(|n| !deja.contains(n)) {
                e.nom = n;
            } else if debut.elapsed().as_secs() >= 8 {
                return Err("Windows n'a pas active l'ecran virtuel : Win+P, puis Etendre".into());
            } else if debut.elapsed().as_secs() >= 3 && !etendu {
                etendu = true;
                unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) };
            }
        }
        std::thread::sleep(Duration::from_millis(500));
        e.resolution(l, h)?;
        e.echelle = e.mettre_echelle(echelle);
        Ok(e)
    }

    fn resolution(&self, l: u32, h: u32) -> Result<(), String> {
        let nom = large(&self.nom);
        let nom = PCWSTR(nom.as_ptr());
        let neuf = || DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let mode = (0..).map(|i| { let mut m = neuf(); unsafe { EnumDisplaySettingsW(nom, ENUM_DISPLAY_SETTINGS_MODE(i), &mut m) }.as_bool().then_some(m) })
            .map_while(|m| m)
            .filter(|m| (m.dmPelsWidth, m.dmPelsHeight) == (l, h))
            .min_by_key(|m| m.dmDisplayFrequency.abs_diff(60))
            .ok_or(format!("l'ecran virtuel ne propose pas {l}x{h} : {REGLER}"))?;
        // la position n'est pas dans dmFields : Windows garde l'ecran ou il l'a mis
        let r = unsafe { ChangeDisplaySettingsExW(nom, Some(&DEVMODEW { dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY, ..mode }), None, CDS_TYPE(0), None) };
        if r != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("Windows refuse {l}x{h} (code {})", r.0));
        }
        Ok(())
    }

    /// Echelle obtenue. Windows n'a pas d'appel officiel pour ca : on passe par celui de ses parametres.
    fn mettre_echelle(&self, voulue: i32) -> Option<i32> {
        #[repr(C)]
        #[derive(Default)]
        struct Lire { tete: DISPLAYCONFIG_DEVICE_INFO_HEADER, mini: i32, actuel: i32, maxi: i32 }
        #[repr(C)]
        #[derive(Default)]
        struct Ecrire { tete: DISPLAYCONFIG_DEVICE_INFO_HEADER, relatif: i32 }
        let (adaptateur, id) = self.source()?;
        let tete = |t: i32, n: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(t), size: n as u32, adapterId: adaptateur, id };
        let mut lu = Lire { tete: tete(-3, size_of::<Lire>()), ..Default::default() };
        if unsafe { DisplayConfigGetDeviceInfo(&mut lu.tete) } != 0 {
            return None;
        }
        // les valeurs sont relatives a l'echelle recommandee
        let conseillee = -lu.mini;
        let i = ECHELLES.iter().position(|&e| e == voulue)? as i32;
        let relatif = (i - conseillee).clamp(lu.mini, lu.maxi);
        let ecrit = Ecrire { tete: tete(-4, size_of::<Ecrire>()), relatif };
        if unsafe { DisplayConfigSetDeviceInfo(&ecrit.tete) } != 0 {
            return None;
        }
        ECHELLES.get((conseillee + relatif) as usize).copied()
    }

    fn source(&self) -> Option<(LUID, u32)> {
        unsafe {
            let (mut np, mut nm) = (0, 0);
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().ok()?;
            let (mut p, mut m) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, p.as_mut_ptr(), &mut nm, m.as_mut_ptr(), None).ok().ok()?;
            p[..np as usize].iter().map(|p| (p.sourceInfo.adapterId, p.sourceInfo.id)).find(|&(carte, id)| {
                let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32, adapterId: carte, id },
                    ..Default::default()
                };
                DisplayConfigGetDeviceInfo(&mut n.header) == 0 && texte(&n.viewGdiDeviceName) == self.nom
            })
        }
    }

    /// Faux si le pilote ou Windows l'a enleve sans qu'on le demande.
    pub fn present(&self) -> bool {
        ecrans_parsec().contains(&self.nom)
    }

    /// Plus long moment sans nouvelles donnees au pilote, en ms : il enleve l'ecran vers 100.
    pub fn silence(&self) -> u32 {
        self.silence.load(Ordering::Relaxed)
    }

    pub fn souris(&self) -> Souris {
        let nom = large(&self.nom);
        let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        unsafe {
            let _ = EnumDisplaySettingsW(PCWSTR(nom.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m);
            let p = m.Anonymous1.Anonymous2.dmPosition;
            Souris { x: p.x, y: p.y, l: m.dmPelsWidth as i32, h: m.dmPelsHeight as i32 }
        }
    }
}

impl Drop for EcranVirtuel {
    fn drop(&mut self) {
        self.fini.store(true, Ordering::Relaxed);
        let _ = self.pilote.demander(ENLEVER, &(self.numero as u16).to_be_bytes());
        let _ = self.pilote.demander(GARDER, &[]);
    }
}

pub(crate) fn pilote_en_marche() -> bool {
    Pilote::ouvrir().is_ok()
}

/// Ecrans actifs crees par le pilote.
fn ecrans_parsec() -> Vec<String> {
    let neuf = || DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    (0..).map_while(|i| { let mut d = neuf(); unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0) }.as_bool().then_some(d) })
        .filter(|d| d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP))
        .filter(|d| {
            let mut m = neuf();
            unsafe { EnumDisplayDevicesW(PCWSTR(d.DeviceName.as_ptr()), 0, &mut m, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() && texte(&m.DeviceID).to_uppercase().contains(MONITEUR)
        })
        .map(|d| texte(&d.DeviceName))
        .collect()
}

/// La capture ne contient pas la souris : on la dessine.
#[derive(Clone, Copy, Debug)]
pub struct Souris {
    x: i32,
    y: i32,
    l: i32,
    h: i32,
}

/// X = noir, . = blanc
const FLECHE: [&str; 12] = ["X", "XX", "X.X", "X..X", "X...X", "X....X", "X.....X", "X...XXXX", "X.X..X", "XX X..X", "X  X..X", "    XX"];

impl Souris {
    /// Place en pixels de la calculatrice, si la souris est visible sur cet ecran.
    pub(crate) fn place(self) -> Option<(i32, i32)> {
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        unsafe { GetCursorInfo(&mut c) }.ok()?;
        self.convertir((c.flags.0 & CURSOR_SHOWING.0 != 0).then_some((c.ptScreenPos.x, c.ptScreenPos.y))?)
    }

    fn convertir(self, (x, y): (i32, i32)) -> Option<(i32, i32)> {
        let (x, y) = (x - self.x, y - self.y);
        ((0..self.l).contains(&x) && (0..self.h).contains(&y)).then(|| (x * 320 / self.l, y * 240 / self.h))
    }

    /// `im` : 320 colonnes de 240 pixels.
    pub(crate) fn dessiner(im: &mut [u16], (x, y): (i32, i32)) {
        for (j, l) in FLECHE.iter().enumerate() {
            for (i, c) in l.bytes().enumerate() {
                let (u, v) = (x as usize + i, y as usize + j);
                if c != b' ' && u < 320 && v < 240 {
                    im[u * 240 + v] = if c == b'X' { 0 } else { 0xFFFF };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn souris() {
        let s = Souris { x: 2560, y: -100, l: 960, h: 720 };
        assert_eq!(s.convertir((2560, -100)), Some((0, 0)));
        assert_eq!(s.convertir((2560 + 959, 619)), Some((319, 239)));
        assert_eq!(s.convertir((2559, 0)), None);
        assert_eq!(s.convertir((2560, 620)), None);
        let mut im = vec![7u16; 320 * 240];
        Souris::dessiner(&mut im, (319, 239));
        assert_eq!(im.iter().filter(|&&p| p != 7).count(), 1);
        Souris::dessiner(&mut im, (100, 100));
        assert_eq!((im[100 * 240 + 100], im[101 * 240 + 102]), (0, 0xFFFF));
    }
}
