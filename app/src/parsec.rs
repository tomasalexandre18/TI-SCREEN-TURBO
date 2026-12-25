//! Installe le pilote d'ecran virtuel de Parsec. L'app se relance en administrateur, le temps de le faire.
use crate::kit;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ti_screen_turbo::pilote;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{HSTRING, PCWSTR, w};

/// trois pixels Windows pour un pixel de la calculatrice
pub const TAILLE: (u32, u32) = (960, 720);
pub const ORDRE: &str = "--installer-ecran";
const ADRESSE: &str = "https://builds.parsec.app/vdd/parsec-vdd-0.45.0.0.exe";
const EMPREINTE: &str = "e23332448fdaf5aa017cb308db5ef6855fac526a7ded05d80c039404126d5362";

/// Pour les essais, version de developpement seulement : `TI_SIMULER=sans-parsec` ou `sans-ti`.
pub fn simuler(quoi: &str) -> bool {
    cfg!(debug_assertions) && std::env::var("TI_SIMULER").is_ok_and(|v| v == quoi)
}

static INSTALLE: AtomicBool = AtomicBool::new(false);

pub fn pret() -> bool {
    (!simuler("sans-parsec") || INSTALLE.load(Ordering::Relaxed)) && pilote::pret(TAILLE.0, TAILLE.1)
}

/// Faux si l'autorisation est refusee, ou si l'app se ferme.
pub fn installer(arret: &AtomicBool) -> Result<bool, String> {
    let fichier = kit::telecharger(ADRESSE, EMPREINTE)?;
    let (moi, ordre) = (std::env::current_exe().map_err(|e| e.to_string())?, HSTRING::from(format!("{ORDRE} \"{}\"", fichier.display())));
    let moi = HSTRING::from(moi.as_path());
    let mut s = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(moi.as_ptr()),
        lpParameters: PCWSTR(ordre.as_ptr()),
        ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut s) } {
        return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(false) } else { Err(e.message()) };
    }
    let (debut, mut code) = (Instant::now(), 0);
    unsafe {
        while WaitForSingleObject(s.hProcess, 200) != WAIT_OBJECT_0 {
            if arret.load(Ordering::Relaxed) || debut.elapsed().as_secs() > 180 {
                let _ = CloseHandle(s.hProcess);
                return Ok(false);
            }
        }
        let _ = GetExitCodeProcess(s.hProcess, &mut code);
        let _ = CloseHandle(s.hProcess);
    }
    match code {
        0 => {}
        2 => return Err("L'installateur de Parsec a échoué".into()),
        3 => return Err("Le pilote de Parsec n'accepte plus de taille d'écran".into()),
        _ => return Err(format!("Le pilote ne démarre pas (code {code})")),
    }
    INSTALLE.store(true, Ordering::Relaxed);
    // Windows met un moment a demarrer le pilote
    let debut = Instant::now();
    while !pret() {
        if debut.elapsed().as_secs() > 15 {
            return Err("Redémarre le PC pour finir".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(true)
}

/// La partie lancee en administrateur. Ne refait pas ce qui est deja en place.
pub fn administrateur(fichier: &Path) -> i32 {
    if pilote::pret(TAILLE.0, TAILLE.1) {
        return 0;
    }
    // avant l'installation : le pilote lit ses tailles en demarrant
    if pilote::ajouter_taille(TAILLE.0, TAILLE.1).is_err() {
        return 3;
    }
    if !pilote::installe() {
        return if installateur(fichier).is_some() { 0 } else { 2 };
    }
    if pilote::relancer().is_ok() { 0 } else { 4 }
}

/// Copie verifiee dans un dossier neuf reserve aux administrateurs : personne ne peut l'echanger entre-temps.
fn installateur(fichier: &Path) -> Option<()> {
    let d = std::fs::read(fichier).ok().filter(|d| kit::sha256(d) == EMPREINTE)?;
    let dossier = Path::new(&std::env::var_os("SystemRoot")?).join("Temp").join(format!("ti-screen-ecran-{}", std::process::id()));
    std::fs::create_dir(&dossier).ok()?;
    let copie = dossier.join("parsec-vdd.exe");
    const SANS_CONSOLE: u32 = 0x0800_0000;
    let r = std::fs::write(&copie, d).and_then(|_| std::process::Command::new(&copie).arg("/S").creation_flags(SANS_CONSOLE).status());
    let _ = std::fs::remove_file(&copie);
    let _ = std::fs::remove_dir(&dossier);
    r.is_ok_and(|s| s.success()).then_some(())
}

/// Lecture seule : ce PC a deja le pilote.
#[test]
#[ignore = "demande le pilote de Parsec"]
fn pilote_de_ce_pc() {
    assert!(pilote::installe());
    assert!(pilote::taille_connue(TAILLE.0, TAILLE.1));
    assert!(!pilote::taille_connue(961, 720));
    assert!(pilote::pret(TAILLE.0, TAILLE.1));
}
