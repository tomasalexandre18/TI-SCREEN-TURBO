//! Tout ce que l'app demande a Windows. `linux/mod.rs` a les memes fonctions.
pub mod ecrans;
pub mod parsec;
pub mod pilote_ti;
pub mod tray;

use crate::maj::Sorte;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOWNORMAL, SetForegroundWindow};
use windows::core::{HSTRING, w};

/// Pour le journal : `Windows 26100.4652`.
pub fn version() -> String {
    let cle = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let (mut texte, mut n) = ([0u16; 16], 32u32);
    let (mut ubr, mut quatre) = (0u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, cle, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(texte.as_mut_ptr().cast()), Some(&mut n));
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, cle, w!("UBR"), RRF_RT_REG_DWORD, None, Some((&raw mut ubr).cast()), Some(&mut quatre));
    }
    format!("Windows {}.{ubr}", String::from_utf16_lossy(&texte).trim_end_matches('\0'))
}

pub const RELANCE: &str = "--relance";

/// Un outil de Windows, sans console.
pub fn outil(nom: &str) -> Command {
    let mut c = Command::new(Path::new(&std::env::var_os("SystemRoot").unwrap_or_default()).join("System32").join(nom));
    c.creation_flags(parsec::SANS_CONSOLE).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

pub fn curl() -> Command {
    outil("curl.exe")
}

/// L'installateur laisse de quoi desinstaller a cote de l'app ; la version portable est seule.
pub fn sorte() -> Sorte {
    match std::env::current_exe() {
        Ok(e) if e.with_file_name("unins000.exe").exists() => Sorte::Installateur,
        Ok(e) => Sorte::Fichier(e),
        Err(_) => Sorte::Paquet,
    }
}

pub fn lancer_a_part(programme: &Path, args: &[&str]) -> std::io::Result<Child> {
    Command::new(programme).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// Garde la place de l'app : une seule a la fois.
pub struct Seule(#[allow(dead_code)] HANDLE);

/// Les ordres qui ne sont pas l'app elle-meme. `None` : c'est fait, il faut sortir.
pub fn commencer(args: &[String]) -> Option<Seule> {
    match args {
        [a, fichier] if a == parsec::ORDRE => std::process::exit(parsec::administrateur(fichier.as_ref())),
        [a, dossier] if a == pilote_ti::ORDRE => std::process::exit(pilote_ti::administrateur(dossier.as_ref())),
        // une mise a jour vient de nous lancer : l'ancienne app s'en va d'abord
        [a] if a == RELANCE => {
            tray::renvoyer();
            crate::maj::nettoyer();
        }
        // pour l'installateur, avant de remplacer ou d'enlever les fichiers
        [a] if a == "--quitter" => {
            tray::renvoyer();
            return None;
        }
        _ => {}
    }
    let s = unsafe { CreateMutexW(None, false, w!("TI-SCREEN-TURBO")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        tray::reveiller();
        return None;
    }
    Some(Seule(s.unwrap_or_default()))
}

/// Reglages, journal et telechargements.
pub fn dossier() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("TI-SCREEN-TURBO");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn heure() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}/{:02} {:02}:{:02}:{:02}.{:03}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

/// Comme `fr-FR`.
pub fn langue() -> String {
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut b) }.max(1) as usize - 1;
    String::from_utf16_lossy(&b[..n])
}

pub fn sha256(d: &[u8]) -> String {
    let mut h = [0; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut h) };
    h.iter().map(|o| format!("{o:02x}")).collect()
}

pub fn telecharger(adresse: &str, vers: &Path) -> bool {
    unsafe { URLDownloadToFileW(None, &HSTRING::from(adresse), &HSTRING::from(vers), 0, None) }.is_ok()
}

/// La page de Texas Instruments : TI Connect CE apporte le pilote de la calculatrice.
pub fn page_ti() {
    ouvrir("https://education.ti.com/fr/software/details/en/13312F7CEC074A2DAFD7EE5646129839/swticonnectcesoftwareforwindows.html");
}

/// Une page web ou un fichier, dans le programme habituel.
pub fn ouvrir(cible: &str) {
    let _ = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(cible), None, None, SW_SHOWNORMAL) };
}

pub fn premier_plan() {
    if let Ok(h) = unsafe { FindWindowW(None, w!("TI-SCREEN-TURBO")) } {
        let _ = unsafe { SetForegroundWindow(h) };
    }
}

const DEMARRAGE: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NOM: windows::core::PCWSTR = w!("TI-SCREEN-TURBO");

pub fn au_demarrage() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, DEMARRAGE, NOM, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn mettre_au_demarrage(oui: bool) {
    unsafe {
        if !oui {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, NOM);
        } else if let Ok(exe) = std::env::current_exe() {
            let v = HSTRING::from(format!("\"{}\" --tray", exe.display()));
            // le zero final compte
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, DEMARRAGE, NOM, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2);
        }
    }
}

#[test]
fn version_lisible() {
    let v = version();
    let (a, b) = v.strip_prefix("Windows ").and_then(|v| v.split_once('.')).unwrap();
    assert!(a.parse::<u32>().unwrap() >= 10240 && b.parse::<u32>().is_ok(), "{v}");
    println!("{v}");
}
