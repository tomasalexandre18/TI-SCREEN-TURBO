//! Le pilote d'ecran virtuel de Parsec : est-il pret, et le regler (administrateur).
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

const MATERIEL: &str = r"Root\Parsec\VDA";
/// le pilote lit les cases 0 a 4, a son demarrage
const CASES: std::ops::Range<u32> = 0..5;

fn case(i: u32) -> HSTRING {
    HSTRING::from(format!(r"SOFTWARE\Parsec\vdd\{i}"))
}

fn lire(i: u32, nom: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &case(i), nom, RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) };
    (r == ERROR_SUCCESS).then_some(v)
}

/// Le pilote propose-t-il cette taille, a 60 Hz ?
pub fn taille_connue(l: u32, h: u32) -> bool {
    CASES.into_iter().any(|i| [w!("width"), w!("height"), w!("hz")].map(|n| lire(i, n)) == [Some(l), Some(h), Some(60)])
}

/// Pret a creer un ecran de cette taille : installe, en marche et regle.
pub fn pret(l: u32, h: u32) -> bool {
    taille_connue(l, h) && crate::virtuel::pilote_en_marche()
}

/// Ajoute une taille, sans toucher a celles qui y sont. Demande d'etre administrateur.
/// Le pilote ne la voit qu'apres [`relancer`].
pub fn ajouter_taille(l: u32, h: u32) -> Result<(), String> {
    if taille_connue(l, h) {
        return Ok(());
    }
    let noms = [w!("width"), w!("height"), w!("hz")];
    let libre = CASES.into_iter().find(|&i| noms.iter().all(|n| lire(i, *n).is_none())).ok_or("plus de place pour une taille d'ecran")?;
    for (nom, v) in noms.into_iter().zip([l, h, 60u32]) {
        let r = unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, &case(libre), nom, REG_DWORD.0, Some((&raw const v).cast()), 4) };
        r.ok().map_err(|e| e.message())?;
    }
    Ok(())
}

/// L'appareil du pilote, meme desactive.
fn appareil() -> Option<u32> {
    unsafe {
        let mut n = 0;
        let filtre = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        if CM_Get_Device_ID_List_SizeW(&mut n, w!(r"ROOT\DISPLAY"), filtre) != CR_SUCCESS {
            return None;
        }
        let mut liste = vec![0u16; n as usize];
        if CM_Get_Device_ID_ListW(w!(r"ROOT\DISPLAY"), &mut liste, filtre) != CR_SUCCESS {
            return None;
        }
        liste.split(|&c| c == 0).filter(|id| !id.is_empty()).find_map(|id| {
            let id: Vec<u16> = id.iter().copied().chain([0]).collect();
            let (mut a, mut nom, mut n) = (0, [0u16; 256], 512);
            let bon = CM_Locate_DevNodeW(&mut a, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS
                && CM_Get_DevNode_Registry_PropertyW(a, CM_DRP_HARDWAREID, None, Some(nom.as_mut_ptr().cast()), &mut n, 0) == CR_SUCCESS
                && nom.split(|&c| c == 0).any(|h| String::from_utf16_lossy(h).eq_ignore_ascii_case(MATERIEL));
            bon.then_some(a)
        })
    }
}

pub fn installe() -> bool {
    appareil().is_some()
}

/// Active le pilote, ou le redemarre s'il marchait : il relit ses tailles. Demande d'etre administrateur.
pub fn relancer() -> Result<(), String> {
    let a = appareil().ok_or("pilote absent")?;
    unsafe {
        if crate::virtuel::pilote_en_marche() {
            let _ = CM_Disable_DevNode(a, CM_DISABLE_UI_NOT_OK);
        }
        let r = CM_Enable_DevNode(a, 0);
        if r == CR_SUCCESS { Ok(()) } else { Err(format!("activation refusee (code {})", r.0)) }
    }
}
