//! Ce qu'il faut sur la calculatrice, et comment l'y mettre.
use crate::langue::{libre, t, tf};
use crate::prefs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use ti_gestion::{Artifice, Calculatrice, Erreur, Fichier, Infos, Presence, Version};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::core::HSTRING;

const TITURBO: &[u8] = include_bytes!("../../calculatrice/bin/TITURBO.8xp");
const CLIBS: &[u8] = include_bytes!("../fichiers/clibs.8xg");
/// celles dont TITURBO se sert
const UTILES: [&[u8]; 3] = [b"LibLoad", b"USBDRVCE", b"LCDDRVCE"];

const ARTIFICE: &str = "https://github.com/YvanTT/arTIfiCE/releases/download/v2.1/arTIfiCE_v2.1.8xp";
const ARTIFICE_FICHIER: &str = "46e2cd27a93bad402de8811d01d77f52b0419fb09a9162957703ffe0ef756caa";
const ARTIFICE_CONTENU: &str = "a3d6b61efdc4352b945e78d67278a1975854d4f81070c8235e0abfcf21fcfd12";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etat {
    Complet,
    Incomplet,
    /// tout y est, mais TITURBO est d'une autre version
    Ancien,
    /// un programme A qui n'est pas arTIfiCE 2.1 : on demande avant de l'ecraser
    AutreA,
    /// pas une CE, ou un systeme trop recent
    NonGere(String),
}

#[derive(Debug, Clone)]
pub struct Verdict {
    pub etat: Etat,
    pub infos: Infos,
    pub artifice: Artifice,
    manque: Vec<Fichier>,
    manque_artifice: bool,
}

impl Verdict {
    /// Les touches a presser, dans l'ordre, telles qu'ecrites sur ce modele.
    pub fn etapes(&self) -> Vec<&'static str> {
        let (seconde, entrer) = if self.infos.modele.contains("84") { ("2nd", "enter") } else { ("2nde", "entrer") };
        match self.artifice {
            // Asm( n'est plus demande depuis la 5.3
            Artifice::Inutile if self.infos.os >= (Version { majeur: 5, mineur: 3, correctif: 0 }) => vec!["prgm", "TITURBO", entrer],
            Artifice::Inutile => vec![seconde, "0", "→", "Asm(", "→", "prgm", "TITURBO", entrer],
            _ => vec!["prgm", "A", entrer, "→", "TITURBO", entrer],
        }
    }

    pub fn numero(&self) -> String {
        self.infos.identifiant.iter().map(|o| format!("{o:02x}")).collect()
    }
}

pub fn sha256(d: &[u8]) -> String {
    let mut h = [0; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut h) };
    h.iter().map(|o| format!("{o:02x}")).collect()
}

/// Sans effet visible sur la calculatrice : fichier par fichier, jamais la liste.
pub fn verifier(ti: &mut Calculatrice) -> Result<Verdict, Erreur> {
    let infos = ti.infos()?;
    let artifice = Artifice::pour(infos.os);
    let mut v = Verdict { etat: Etat::Complet, artifice, infos, manque: vec![], manque_artifice: false };
    if !v.infos.ce || matches!(artifice, Artifice::V3 | Artifice::Inconnu) {
        v.etat = Etat::NonGere(tf("{}, OS {}", &[&v.infos.modele, &v.infos.os]));
        return Ok(v);
    }
    // une bibliotheque deja la, meme differente, est peut-etre plus recente : on n'y touche pas
    for f in Fichier::lire(CLIBS)?.into_iter().filter(|f| UTILES.contains(&&f.nom[..])) {
        if ti.presence(&f)? == Presence::Absent {
            v.manque.push(f);
        }
    }
    let mut autre = false;
    if artifice == Artifice::V2_1 {
        match ti.recevoir(b"A", Fichier::PROGRAMME_PROTEGE)? {
            Some(a) if sha256(&a.contenu) == ARTIFICE_CONTENU => {}
            Some(_) => (v.manque_artifice, autre) = (true, true),
            // un programme ordinaire du meme nom
            None => (v.manque_artifice, autre) = (true, ti.recevoir(b"A", Fichier::PROGRAMME)?.is_some()),
        }
    }
    let avant = v.manque.len() + v.manque_artifice as usize;
    for f in Fichier::lire(TITURBO)? {
        // en RAM, il marche aussi bien : le shell d'arTIfiCE peut l'y remettre
        let p = ti.presence(&f)?;
        if matches!(p, Presence::Absent | Presence::Different) {
            v.etat = if p == Presence::Different && avant == 0 { Etat::Ancien } else { Etat::Incomplet };
            v.manque.push(f);
        }
    }
    if autre {
        v.etat = Etat::AutreA;
    } else if avant > 0 {
        v.etat = Etat::Incomplet;
    }
    Ok(v)
}

/// Garde une copie : un seul telechargement par PC. Rend un fichier dont l'empreinte est la bonne.
pub fn telecharger(adresse: &str, empreinte: &str) -> Result<PathBuf, String> {
    let chemin = prefs::dossier().join(adresse.rsplit('/').next().unwrap());
    let bon = || std::fs::read(&chemin).is_ok_and(|d| sha256(&d) == empreinte);
    if !bon() {
        let r = unsafe { URLDownloadToFileW(None, &HSTRING::from(adresse), &HSTRING::from(chemin.as_path()), 0, None) };
        r.map_err(|_| t("Download failed"))?;
        if !bon() {
            let _ = std::fs::remove_file(&chemin);
            return Err(t("The downloaded file is not the expected one").into());
        }
    }
    Ok(chemin)
}

fn artifice() -> Result<Vec<Fichier>, String> {
    let d = std::fs::read(telecharger(ARTIFICE, ARTIFICE_FICHIER)?).map_err(|e| e.to_string())?;
    Fichier::lire(&d).map_err(|e| e.to_string())
}

/// Envoie ce qui manque, puis relit chaque fichier. Faux si `arret` a coupe entre deux fichiers.
pub fn installer(chemin: &str, v: &Verdict, arret: &AtomicBool, mut avance: impl FnMut(f32)) -> Result<bool, String> {
    avance(0.);
    let mut tout = v.manque.clone();
    if v.manque_artifice {
        // avant TITURBO, pour qu'une coupure ne laisse pas un TITURBO impossible a ouvrir
        tout.splice(0..0, artifice()?);
    }
    let total = tout.iter().map(|f| f.contenu.len()).sum::<usize>().max(1);
    let mut fait = 0;
    let mut ti = Calculatrice::ouvrir(chemin).map_err(phrase)?;
    for f in &tout {
        if arret.load(Ordering::Relaxed) {
            return Ok(false);
        }
        ti.envoyer(f, true).map_err(phrase)?;
        if !matches!(ti.presence(f).map_err(phrase)?, Presence::AJour | Presence::EnRam) {
            return Err(t("A file did not arrive intact").into());
        }
        fait += f.contenu.len();
        avance(fait as f32 / total as f32);
    }
    Ok(true)
}

fn phrase(e: Erreur) -> String {
    match e {
        Erreur::Absente => t("The calculator was unplugged").into(),
        Erreur::Prise => t("Close TI Connect CE").into(),
        Erreur::Muette => t("The calculator is not responding").into(),
        Erreur::Pleine(d, l) => tf("Memory full: {} KB short", &[&(d.saturating_sub(l) + 32).div_ceil(1024)]),
        Erreur::Refus(_) => t("The calculator refused").into(),
        e => libre(&e.to_string()),
    }
}

#[test]
fn fichiers_embarques() {
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(Fichier::lire(TITURBO).unwrap()[0].nom, b"TITURBO");
    let noms: Vec<_> = Fichier::lire(CLIBS).unwrap().into_iter().map(|f| f.nom).collect();
    assert!(UTILES.iter().all(|u| noms.iter().any(|n| n == u)));
}
