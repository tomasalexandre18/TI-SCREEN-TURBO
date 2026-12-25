//! Ce que l'app retient d'une fois a l'autre, dans un fichier `cle=valeur`.
use std::path::PathBuf;
use ti_screen_turbo::Priorites;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, w};

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// [`VIRTUEL`], ou \\.\DISPLAYn ; vide = l'ecran principal
    pub source: String,
    pub priorites: Priorites,
    pub au_branchement: bool,
    /// 0 rien, 1 raccourcis, 2 souris, 3 jeu
    pub touches: usize,
    /// code de langue ; vide = celle de Windows
    pub langue: String,
    /// notifications deja montrees : une seule fois par calculatrice et par sujet
    pub signales: Vec<String>,
}

pub const VIRTUEL: &str = "virtuel";

impl Default for Prefs {
    fn default() -> Self {
        Self { source: String::new(), priorites: Priorites::FLUIDE, au_branchement: true, touches: 0, langue: String::new(), signales: vec![] }
    }
}

pub fn dossier() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("TI-SCREEN-TURBO");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Une ligne datee dans `journal.txt`, qui repart de zero au-dela de 200 Ko.
pub fn noter(texte: &str) {
    use std::io::Write;
    let chemin = dossier().join("journal.txt");
    if std::fs::metadata(&chemin).is_ok_and(|m| m.len() > 200_000) {
        let _ = std::fs::remove_file(&chemin);
    }
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(chemin) {
        let _ = writeln!(f, "{:02}/{:02} {:02}:{:02}:{:02}.{:03}  {texte}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    }
}

impl Prefs {
    pub fn lire() -> Self {
        Self::depuis(&std::fs::read_to_string(dossier().join("reglages.txt")).unwrap_or_default())
    }

    pub fn ecrire(&self) {
        let _ = std::fs::write(dossier().join("reglages.txt"), self.texte());
    }

    /// Une ligne illisible garde la valeur par defaut.
    fn depuis(t: &str) -> Self {
        let mut p = Self::default();
        for (c, v) in t.lines().filter_map(|l| l.split_once('=')) {
            let note = || v.parse::<u8>().ok().filter(|n| *n <= 10);
            match c {
                "source" => p.source = v.into(),
                "latence" => p.priorites.latence = note().unwrap_or(p.priorites.latence),
                "fluidite" => p.priorites.fluidite = note().unwrap_or(p.priorites.fluidite),
                "nettete" => p.priorites.nettete = note().unwrap_or(p.priorites.nettete),
                "branchement" => p.au_branchement = v != "non",
                "touches" => p.touches = v.parse().ok().filter(|n| *n < 4).unwrap_or(0),
                "langue" => p.langue = v.into(),
                "signale" => p.signales.push(v.into()),
                _ => {}
            }
        }
        p
    }

    fn texte(&self) -> String {
        let q = self.priorites;
        let mut t = format!("source={}\nlatence={}\nfluidite={}\nnettete={}\nbranchement={}\ntouches={}\nlangue={}\n",
            self.source, q.latence, q.fluidite, q.nettete, if self.au_branchement { "oui" } else { "non" }, self.touches, self.langue);
        for s in &self.signales {
            t += &format!("signale={s}\n");
        }
        t
    }
}

const DEMARRAGE: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NOM: windows::core::PCWSTR = w!("TI-SCREEN-TURBO");

pub fn avec_windows() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, DEMARRAGE, NOM, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn mettre_avec_windows(oui: bool) {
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
fn aller_retour() {
    let p = Prefs { source: r"\\.\DISPLAY2".into(), priorites: Priorites::NET, au_branchement: false, touches: 2, langue: "fr".into(), signales: vec!["ab:installer".into(), "pilote".into()] };
    assert_eq!(Prefs::depuis(&p.texte()), p);
    assert_eq!(Prefs::depuis("latence=99\ntouches=x\nn'importe quoi"), Prefs::default());
}
