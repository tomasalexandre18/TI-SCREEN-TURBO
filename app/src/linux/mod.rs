//! Tout ce que l'app demande a Linux. `windows/mod.rs` a les memes fonctions.
pub mod ecrans;
/// Sous Windows, le pilote d'ecran virtuel. Ici, le bureau s'en charge.
pub mod parsec;
/// Sous Windows, le pilote de TI. Ici, le droit de se servir de la calculatrice.
pub mod pilote_ti;
pub mod tray;

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use crate::maj::Sorte;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn prise() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from).join("ti-screen-turbo.sock")
}

/// Le fichier a lancer. Une AppImage tourne depuis un dossier qui change a chaque fois.
fn programme() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::current_exe().ok())
}

/// Le nom de la fiche `.desktop` de l'app : le bureau y trouve l'icone, et KWin le droit de creer un ecran.
pub fn fiche() -> &'static str {
    if std::env::var_os("APPIMAGE").is_some() { "ti-screen-turbo-appimage" } else { "ti-screen-turbo" }
}

/// KWin avant la 6.8 cherche une fiche qui a le chemin exact du programme. Un paquet l'installe ; une AppImage la refait
/// a chaque lancement.
fn se_presenter() {
    let (Some(d), Ok(exe)) = (std::env::var_os("APPDIR").filter(|_| std::env::var_os("APPIMAGE").is_some()), std::env::current_exe()) else { return };
    let dossier = maison("XDG_DATA_HOME", ".local/share").join("applications");
    let _ = std::fs::create_dir_all(&dossier);
    let _ = std::fs::write(dossier.join(format!("{}.desktop", fiche())), format!(
        "[Desktop Entry]\nType=Application\nName=TI-SCREEN-TURBO\nNoDisplay=true\nIcon={}\nExec={}\nX-KDE-Wayland-Interfaces=zkde_screencast_unstable_v1,org_kde_kwin_fake_input\n",
        Path::new(&d).join("ti-screen-turbo.png").display(), exe.display()));
}

/// Pour le journal : le systeme, le bureau, et Wayland ou X11.
pub fn version() -> String {
    let f = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let nom = f.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"');
    let var = |n| std::env::var(n).unwrap_or_default();
    format!("{nom}, {} {}, {}", var("XDG_CURRENT_DESKTOP"), var("KDE_SESSION_VERSION"), var("XDG_SESSION_TYPE"))
}

pub const RELANCE: &str = "--relance";

pub fn curl() -> Command {
    Command::new("curl")
}

pub fn sorte() -> Sorte {
    match programme() {
        Some(p) if std::env::var_os("APPIMAGE").is_some() => Sorte::Fichier(p),
        _ => Sorte::Paquet,
    }
}

/// Un programme qui nous survit. Il ne doit heriter ni de nos signaux bloques, ni de nos fichiers ouverts : ils
/// garderaient en vie le processus qui porte l'AppImage.
pub fn lancer_a_part(programme: &Path, args: &[&str]) -> std::io::Result<Child> {
    let mut c = Command::new(programme);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    unsafe {
        c.pre_exec(|| {
            let mut s: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut s);
            libc::sigprocmask(libc::SIG_SETMASK, &s, std::ptr::null_mut());
            // fermes au moment de lancer ; un noyau trop ancien refuse, sans gravite
            libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
            Ok(())
        });
    }
    c.spawn()
}

/// Garde la place de l'app : une seule a la fois.
pub struct Seule;

impl Drop for Seule {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(prise());
    }
}

/// Les ordres qui ne sont pas l'app elle-meme. `None` : c'est fait, il faut sortir.
pub fn commencer(args: &[String]) -> Option<Seule> {
    // une mise a jour vient de nous lancer : l'ancienne app s'en va d'abord
    let relance = args == [RELANCE];
    let quitter = relance || args == ["--quitter"];
    // une app deja lancee ecoute ; sinon, la prise d'une app tuee ne repond pas
    if let Ok(mut p) = UnixStream::connect(prise()) {
        let _ = p.write_all(if quitter { b"q" } else { b"o" });
        if quitter {
            // la prise se ferme quand l'app a fini
            let _ = p.set_read_timeout(Some(Duration::from_secs(15)));
            let _ = p.read(&mut [0]);
        }
        if !relance {
            return None;
        }
    }
    if relance {
        crate::maj::nettoyer();
    } else if quitter {
        return None;
    }
    fin_de_session();
    se_presenter();
    let _ = std::fs::remove_file(prise());
    if let Ok(ecoute) = UnixListener::bind(prise()) {
        std::thread::spawn(move || {
            // gardees ouvertes jusqu'a la fin de l'app, pour `--quitter`
            let mut gardees = vec![];
            for mut p in ecoute.incoming().flatten() {
                let mut b = [0];
                let _ = p.set_read_timeout(Some(Duration::from_secs(1)));
                match p.read(&mut b) {
                    Ok(1) if b == *b"o" => tray::reagir(crate::tray::Signal::Ouvrir),
                    Ok(1) if b == *b"q" => {
                        gardees.push(p);
                        tray::reagir(crate::tray::Signal::Quitter);
                    }
                    _ => {}
                }
            }
        });
    }
    Some(Seule)
}

/// SIGTERM ou Ctrl+C : rendre l'USB et l'ecran virtuel avant de partir. Avant tout autre fil : ils en heritent.
fn fin_de_session() {
    unsafe {
        let mut s: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut s);
        libc::sigaddset(&mut s, libc::SIGTERM);
        libc::sigaddset(&mut s, libc::SIGINT);
        libc::pthread_sigmask(libc::SIG_BLOCK, &s, std::ptr::null_mut());
        std::thread::spawn(move || {
            let mut n = 0;
            if libc::sigwait(&s, &mut n) == 0 {
                tray::reagir(crate::tray::Signal::Fin);
            }
        });
    }
}

fn maison(variable: &str, sinon: &str) -> PathBuf {
    let absolu = |v: std::ffi::OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    std::env::var_os(variable).and_then(absolu).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(sinon))
}

/// Reglages, journal et telechargements.
pub fn dossier() -> PathBuf {
    let d = maison("XDG_DATA_HOME", ".local/share").join("ti-screen-turbo");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn heure() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let s = d.as_secs() as libc::time_t;
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&s, &mut t);
        t
    };
    format!("{:02}/{:02} {:02}:{:02}:{:02}.{:03}", t.tm_mday, t.tm_mon + 1, t.tm_hour, t.tm_min, t.tm_sec, d.subsec_millis())
}

/// Comme `fr-FR`.
pub fn langue() -> String {
    let v = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    v.split(['.', '@']).next().unwrap().replace('_', "-")
}

pub fn sha256(d: &[u8]) -> String {
    Sha256::digest(d).iter().map(|o| format!("{o:02x}")).collect()
}

pub fn telecharger(adresse: &str, vers: &Path) -> bool {
    let r = Command::new("curl").args(["-sfL", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "20", "-o"]).arg(vers).arg(adresse).stdin(Stdio::null()).status();
    r.is_ok_and(|s| s.success())
}

/// Rien a telecharger chez TI sous Linux.
pub fn page_ti() {}

/// Une page web ou un fichier, dans le programme habituel.
pub fn ouvrir(cible: &str) {
    if let Ok(mut c) = lancer_a_part("xdg-open".as_ref(), &[cible]) {
        std::thread::spawn(move || c.wait());
    }
}

/// Wayland ne laisse pas une app se mettre devant, ni choisir son ecran : KWin le fait pour elle.
/// Jamais sur l'ecran virtuel, trop petit pour la fenetre.
pub fn premier_plan() {
    const SCRIPT: &str = r#"
const virtuel = "Virtual-TI-SCREEN-TURBO";
function placer(w) {
    if (!w.resourceClass.startsWith("ti-screen-turbo") || !w.normalWindow) return;
    const autre = workspace.screens.find(s => s.name != virtuel);
    if (autre && w.output && w.output.name == virtuel) workspace.sendClientToScreen(w, autre);
    workspace.activeWindow = w;
}
workspace.windowList().forEach(placer);
workspace.windowAdded.connect(placer);
"#;
    const NOM: &str = "ti-screen-turbo";
    std::thread::spawn(|| -> zbus::Result<()> {
        let c = zbus::blocking::Connection::session()?;
        let k = zbus::blocking::Proxy::new(&c, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")?;
        let f = prise().with_file_name("ti-screen-turbo.js");
        std::fs::write(&f, SCRIPT).map_err(|e| zbus::Error::Failure(e.to_string()))?;
        let _: bool = k.call("unloadScript", &(NOM,))?;
        let n: i32 = k.call("loadScript", &(f.to_string_lossy().as_ref(), NOM))?;
        if n >= 0 {
            c.call_method(Some("org.kde.KWin"), format!("/Scripting/Script{n}"), Some("org.kde.kwin.Script"), "run", &())?;
            // le temps que la fenetre arrive
            std::thread::sleep(Duration::from_millis(1500));
            let _: bool = k.call("unloadScript", &(NOM,))?;
        }
        let _ = std::fs::remove_file(f);
        Ok(())
    });
}

fn lanceur() -> PathBuf {
    maison("XDG_CONFIG_HOME", ".config").join("autostart/ti-screen-turbo.desktop")
}

pub fn au_demarrage() -> bool {
    lanceur().exists()
}

pub fn mettre_au_demarrage(oui: bool) {
    let f = lanceur();
    if !oui {
        let _ = std::fs::remove_file(f);
    } else if let (Some(exe), Some(d)) = (programme(), f.parent()) {
        let _ = std::fs::create_dir_all(d);
        // suffixe pose par Linux quand le paquet a ete mis a jour depuis le lancement
        let exe = exe.to_string_lossy();
        let exe = exe.trim_end_matches(" (deleted)");
        // `TryExec` : ne fait plus rien une fois l'app desinstallee
        let _ = std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=TI-SCREEN-TURBO\nIcon=ti-screen-turbo\nTryExec={exe}\nExec=\"{exe}\" --tray\n"));
    }
}
