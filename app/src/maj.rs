//! Les mises a jour de l'app, prises dans les releases de GitHub. TITURBO est dans l'app : il arrive avec elle.
//! Rien ne s'installe sans un clic. GitHub calcule l'empreinte de chaque fichier ; on refuse ce qui n'y correspond pas.
use crate::langue::{t, tf};
use crate::service::{Commun, Nouvelle};
use crate::{kit, prefs, systeme};
use prefs::noter;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Seuls les programmes distribues se mettent a jour, pas ceux qu'on compile en travaillant.
pub const DISTRIBUEE: bool = option_env!("TI_DISTRIBUEE").is_some();
/// Un faux serveur, choisi en compilant, pour les essais : `http://127.0.0.1:PORT`.
const ESSAI: Option<&str> = option_env!("TI_MAJ_ESSAI");
const DEPOT: &str = "tomasalexandre18/TI-SCREEN-TURBO";
const JOUR: Duration = Duration::from_secs(24 * 3600);

type Dire = Arc<dyn Fn(Nouvelle) + Send + Sync>;

/// Comment cette app est arrivee ici, donc comment la remplacer.
pub enum Sorte {
    /// par l'installateur Windows
    #[cfg_attr(not(windows), allow(dead_code))]
    Installateur,
    /// un seul fichier, qu'on remplace : portable Windows ou AppImage
    Fichier(PathBuf),
    /// par `pacman` ou `apt`, a qui on laisse la mise a jour
    Paquet,
}

#[derive(Clone, Debug, PartialEq)]
struct Version {
    nom: String,
    adresse: String,
    empreinte: String,
    page: String,
}

static TROUVEE: Mutex<Option<Version>> = Mutex::new(None);
static EN_COURS: AtomicBool = AtomicBool::new(false);
pub static ANNULER: AtomicBool = AtomicBool::new(false);

fn numeros(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v.strip_prefix('v').unwrap_or(v).split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    n.try_into().ok()
}

/// La reponse de GitHub, si elle annonce plus recent que `actuelle`. `fin` : comment finit le nom du fichier voulu.
fn lire(json: &str, actuelle: &str, fin: Option<&str>, base: &str) -> Option<Version> {
    let r: Value = serde_json::from_str(json).ok()?;
    let nom = r["tag_name"].as_str()?;
    if r["draft"] == true || r["prerelease"] == true || numeros(nom)? <= numeros(actuelle)? {
        return None;
    }
    let page = r["html_url"].as_str().filter(|p| p.starts_with(base))?.to_string();
    let nom = nom.trim_start_matches('v').to_string();
    let Some(fin) = fin else { return Some(Version { nom, adresse: String::new(), empreinte: String::new(), page }) };
    let f = r["assets"].as_array()?.iter().find(|f| f["name"].as_str().is_some_and(|n| n.ends_with(fin)))?;
    let adresse = f["browser_download_url"].as_str().filter(|a| a.starts_with(&format!("{base}/releases/download/")))?.to_string();
    let empreinte = f["digest"].as_str()?.strip_prefix("sha256:").filter(|e| e.len() == 64)?.to_lowercase();
    Some(Version { nom, adresse, empreinte, page })
}

fn curl(adresse: &str) -> std::process::Command {
    let mut c = systeme::curl();
    // jamais autre chose que du chiffre, meme apres une redirection
    if ESSAI.is_none() {
        c.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    c.args(["-sfL", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "20", "--max-filesize", "200000000", "-A", "TI-SCREEN-TURBO", adresse]).stdin(Stdio::null()).stderr(Stdio::null());
    c
}

fn chercher() -> Result<Option<Version>, ()> {
    let (api, base) = match ESSAI {
        Some(a) => (format!("{a}/latest"), a.to_string()),
        None => (format!("https://api.github.com/repos/{DEPOT}/releases/latest"), format!("https://github.com/{DEPOT}")),
    };
    let r = curl(&api).stdout(Stdio::piped()).output().map_err(|_| ())?;
    if !r.status.success() {
        return Err(());
    }
    let fin = match systeme::sorte() {
        Sorte::Installateur => Some("-Setup.exe"),
        Sorte::Fichier(_) if cfg!(windows) => Some("-Portable.exe"),
        Sorte::Fichier(_) => Some("-x86_64.AppImage"),
        Sorte::Paquet => None,
    };
    Ok(lire(&String::from_utf8_lossy(&r.stdout), env!("CARGO_PKG_VERSION"), fin, &base))
}

fn dossier() -> PathBuf {
    prefs::dossier().join("mise-a-jour")
}

/// Regarde au demarrage, puis une fois par jour, tant que les reglages le veulent.
pub fn surveiller(commun: Arc<Commun>, dire: Dire) {
    if !DISTRIBUEE {
        return;
    }
    std::thread::spawn(move || {
        // ce que la mise a jour precedente a laisse
        let _ = std::fs::remove_dir_all(dossier());
        let mut prochaine = SystemTime::now();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            if !commun.prefs.lock().unwrap().mises_a_jour {
                prochaine = SystemTime::now();
                continue;
            }
            if SystemTime::now() >= prochaine && !EN_COURS.load(Ordering::Relaxed) {
                let r = chercher();
                prochaine = SystemTime::now() + if r.is_ok() { JOUR } else { Duration::from_secs(3600) };
                if let Ok(v) = r {
                    if let Some(v) = &v {
                        noter(&format!("version {} disponible", v.nom));
                    }
                    dire(Nouvelle::MiseAJour(v.as_ref().map_or(String::new(), |v| v.nom.clone())));
                    *TROUVEE.lock().unwrap() = v;
                }
            }
            signaler(&commun);
        }
    });
}

/// Une seule fois par version, jamais pendant que l'image est sur la calculatrice.
fn signaler(commun: &Commun) {
    let Some(v) = TROUVEE.lock().unwrap().clone() else { return };
    if commun.visible.load(Ordering::Relaxed) || commun.direct.load(Ordering::Relaxed) {
        return;
    }
    let (mut p, sujet) = (commun.prefs.lock().unwrap(), format!("app:{}", v.nom));
    if !p.signales.contains(&sujet) {
        p.signales.push(sujet);
        p.ecrire();
        systeme::tray::notifier(&tf("Version {} available", &[&v.nom]));
    }
}

pub fn ouvrir_page() {
    if let Some(v) = &*TROUVEE.lock().unwrap() {
        systeme::ouvrir(&v.page);
    }
}

/// Apres un clic. Si tout va bien, la nouvelle app fait quitter celle-ci.
pub fn installer(dire: Dire) {
    let Some(v) = TROUVEE.lock().unwrap().clone() else { return };
    if matches!(systeme::sorte(), Sorte::Paquet) {
        return systeme::ouvrir(&v.page);
    }
    if EN_COURS.swap(true, Ordering::Relaxed) {
        return;
    }
    ANNULER.store(false, Ordering::Relaxed);
    dire(Nouvelle::MajProgression(0.));
    std::thread::spawn(move || {
        // la reponse d'hier a pu changer
        let v = match chercher() {
            Ok(Some(n)) => {
                dire(Nouvelle::MiseAJour(n.nom.clone()));
                *TROUVEE.lock().unwrap() = Some(n.clone());
                n
            }
            _ => v,
        };
        let r = tout_faire(&v, |p| dire(Nouvelle::MajProgression(p)));
        // ici, l'app n'a pas ete remplacee
        EN_COURS.store(false, Ordering::Relaxed);
        if let Err(e) = r {
            noter(&format!("mise a jour : {e}"));
            dire(Nouvelle::MajErreur(e));
        }
    });
}

fn tout_faire(v: &Version, avance: impl Fn(f32)) -> Result<(), String> {
    let d = dossier();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let neuf = d.join(v.adresse.rsplit('/').next().unwrap());
    if !telecharger(v, &neuf, &avance)? {
        return Ok(());
    }
    avance(1.);
    let mut fils = match systeme::sorte() {
        Sorte::Installateur => systeme::lancer_a_part(&neuf, &["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELANCE=1"]).map_err(|e| e.to_string())?,
        Sorte::Fichier(moi) => remplacer(&neuf, &moi, &v.empreinte)?,
        Sorte::Paquet => return Ok(()),
    };
    noter(&format!("version {} lancee", v.nom));
    // elle nous fait quitter pendant cette attente ; sinon, c'est qu'elle a echoue
    let _ = fils.wait();
    std::thread::sleep(Duration::from_secs(20));
    Err(t("Installation failed").into())
}

/// Faux si c'est annule.
fn telecharger(v: &Version, vers: &Path, avance: &impl Fn(f32)) -> Result<bool, String> {
    let rate = |_| t("Download failed").to_string();
    let _ = std::fs::remove_file(vers);
    let total = taille(&v.adresse);
    let mut c = curl(&v.adresse).arg("-o").arg(vers).stdout(Stdio::null()).spawn().map_err(rate)?;
    let fini = loop {
        if let Some(s) = c.try_wait().map_err(rate)? {
            break s.success();
        }
        if ANNULER.load(Ordering::Relaxed) {
            let _ = c.kill();
            let _ = c.wait();
            let _ = std::fs::remove_file(vers);
            return Ok(false);
        }
        if let Some(n) = total {
            avance(std::fs::metadata(vers).map_or(0., |m| m.len() as f32 / n * 0.95));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !fini {
        return Err(t("Download failed").into());
    }
    if !bon(vers, &v.empreinte) {
        let _ = std::fs::remove_file(vers);
        return Err(t("The downloaded file is not the expected one").into());
    }
    Ok(true)
}

/// La derniere taille annoncee : les redirections en donnent d'autres avant.
fn taille(adresse: &str) -> Option<f32> {
    let r = curl(adresse).arg("-I").stdout(Stdio::piped()).output().ok()?;
    let r = String::from_utf8_lossy(&r.stdout).to_lowercase();
    r.lines().rev().find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok()).filter(|n| *n > 0.)
}

fn bon(f: &Path, empreinte: &str) -> bool {
    std::fs::read(f).is_ok_and(|d| kit::sha256(&d) == empreinte)
}

fn a_cote(moi: &Path, fin: &str) -> PathBuf {
    let mut n = moi.as_os_str().to_owned();
    n.push(fin);
    n.into()
}

/// Un programme qui tourne ne peut pas etre ecrase sous Windows, mais il peut changer de nom.
fn remplacer(neuf: &Path, moi: &Path, empreinte: &str) -> Result<Child, String> {
    let (copie, ancien) = (a_cote(moi, ".nouveau"), a_cote(moi, ".ancien"));
    let r = (|| {
        std::fs::copy(neuf, &copie)?;
        std::fs::set_permissions(&copie, std::fs::metadata(moi)?.permissions())?;
        if !bon(&copie, empreinte) {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let _ = std::fs::remove_file(&ancien);
        std::fs::rename(moi, &ancien)?;
        std::fs::rename(&copie, moi).and_then(|()| systeme::lancer_a_part(moi, &[systeme::RELANCE])).inspect_err(|_| {
            // remettre celui qui marchait
            let _ = std::fs::rename(&ancien, moi);
        })
    })();
    let _ = std::fs::remove_file(&copie);
    r.map_err(|e: std::io::Error| tf("The app could not be replaced ({})", &[&e]))
}

/// Dans la nouvelle app, une fois l'ancienne partie.
pub fn nettoyer() {
    if let Sorte::Fichier(moi) = systeme::sorte() {
        let ancien = a_cote(&moi, ".ancien");
        for _ in 0..20 {
            if !ancien.exists() || std::fs::remove_file(&ancien).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn reponse_de_github() {
    let base = "https://github.com/a/b";
    let e = "ab".repeat(32);
    let j = |tag: &str, adresse: &str, digest: &str| format!(r#"{{"tag_name":"{tag}","html_url":"{base}/releases/tag/{tag}","draft":false,"prerelease":false,"assets":[{{"name":"SHA256SUMS"}},{{"name":"X-Setup.exe","digest":"{digest}","browser_download_url":"{adresse}"}}]}}"#);
    let (a, d) = (format!("{base}/releases/download/v0.10.0/X-Setup.exe"), format!("sha256:{e}"));
    let v = lire(&j("v0.10.0", &a, &d), "0.9.9", Some("-Setup.exe"), base).unwrap();
    assert_eq!((&v.nom[..], &v.adresse, &v.empreinte), ("0.10.0", &a, &e));
    // pas plus recente, illisible, sans empreinte, d'ailleurs, ou sans le bon fichier
    for (tag, a, d, actuelle, fin) in [("v0.1.1", &a[..], &d[..], "0.1.1", "-Setup.exe"), ("v0.1.0", &a, &d, "0.1.1", "-Setup.exe"), ("nightly", &a, &d, "0.1.1", "-Setup.exe"), ("v1.0.0", &a, "", "0.1.1", "-Setup.exe"),
        ("v1.0.0", "https://github.com/a/bb/releases/download/v1.0.0/X-Setup.exe", &d, "0.1.1", "-Setup.exe"), ("v1.0.0", &a, &d, "0.1.1", ".AppImage")] {
        assert_eq!(lire(&j(tag, a, d), actuelle, Some(fin), base), None, "{tag} {a} {d}");
    }
    assert!(lire("<html>", "0.1.1", None, base).is_none());
    assert_eq!(lire(&j("v1.0.0", "", ""), "0.1.1", None, base).unwrap().page, format!("{base}/releases/tag/v1.0.0"));
}
