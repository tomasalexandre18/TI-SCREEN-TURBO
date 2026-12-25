//! Les langues. Le code est en anglais ; chaque autre langue est un fichier `langues/CODE/LC_MESSAGES/*.po`, lu ici pour
//! les textes de Rust et par Slint pour ceux de la fenetre.
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

include!(concat!(env!("OUT_DIR"), "/langues.rs"));

struct Langue {
    code: &'static str,
    nom: String,
    textes: HashMap<String, String>,
}

/// la premiere est l'anglais, sans fichier
static LANGUES: LazyLock<Vec<Langue>> = LazyLock::new(|| {
    let anglais = Langue { code: "en", nom: "English".into(), textes: HashMap::new() };
    [anglais].into_iter().chain(FICHIERS.iter().map(|&(code, po)| lire(code, po))).collect()
});
static ACTUELLE: AtomicUsize = AtomicUsize::new(0);

/// La partie du format `.po` dont on se sert : `msgid`, `msgstr`, et leurs suites sur plusieurs lignes.
fn lire(code: &'static str, po: &str) -> Langue {
    let (mut textes, mut cle, mut valeur, mut dans_valeur) = (HashMap::new(), String::new(), String::new(), false);
    for l in po.lines().map(str::trim).filter(|l| !l.starts_with('#')).chain(["msgid \"\""]) {
        if l.starts_with("msgid ") {
            if dans_valeur {
                textes.insert(std::mem::take(&mut cle), std::mem::take(&mut valeur));
            }
            dans_valeur = false;
        } else if l.starts_with("msgstr ") {
            dans_valeur = true;
        }
        let Some(t) = l.find('"').and_then(|i| l[i + 1..].strip_suffix('"')) else { continue };
        let t = t.replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\");
        if dans_valeur { valeur += &t } else { cle += &t }
    }
    let entete = textes.remove("").unwrap_or_default();
    let nom = entete.lines().find_map(|l| l.strip_prefix("X-Language-Name: ")).unwrap_or(code).to_string();
    textes.retain(|_, v| !v.is_empty());
    Langue { code, nom, textes }
}

/// Un code de langue, ou vide pour celle de Windows. Inconnue : anglais.
pub fn choisir(code: &str) {
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut b) }.max(1) as usize - 1;
    let voulue = if code.is_empty() { String::from_utf16_lossy(&b[..n]) } else { code.into() };
    let courte = voulue.split('-').next().unwrap();
    let i = LANGUES.iter().position(|l| l.code == voulue).or(LANGUES.iter().position(|l| l.code == courte));
    ACTUELLE.store(i.unwrap_or(0), Ordering::Relaxed);
}

pub fn actuelle() -> &'static str {
    LANGUES[ACTUELLE.load(Ordering::Relaxed)].code
}

/// Pour les reglages : « automatique », puis chaque langue sous son propre nom. Et la place de `code`.
pub fn liste(code: &str) -> (Vec<&'static str>, usize) {
    let noms = [t("Automatic")].into_iter().chain(LANGUES.iter().map(|l| &l.nom[..])).collect();
    (noms, LANGUES.iter().position(|l| l.code == code).map_or(0, |i| i + 1))
}

/// Le code de la ligne `i` de [`liste`].
pub fn code(i: usize) -> &'static str {
    i.checked_sub(1).and_then(|i| LANGUES.get(i)).map_or("", |l| l.code)
}

/// Le texte dans la langue choisie ; en anglais s'il n'est pas traduit.
pub fn t(texte: &'static str) -> &'static str {
    LANGUES[ACTUELLE.load(Ordering::Relaxed)].textes.get(texte).map_or(texte, |v| v)
}

/// Pareil, avec une valeur a la place de chaque `{}`.
pub fn tf(texte: &'static str, valeurs: &[&dyn Display]) -> String {
    valeurs.iter().fold(t(texte).to_string(), |s, v| s.replacen("{}", &v.to_string(), 1))
}

/// Un texte qui vient d'une bibliotheque.
pub fn libre(texte: &str) -> String {
    LANGUES[ACTUELLE.load(Ordering::Relaxed)].textes.get(texte).map_or(texte, |v| v).to_string()
}

/// Chaque texte de l'app existe dans chaque langue, avec autant de `{}`, et aucune traduction ne traine.
#[test]
fn langues_completes() {
    let mut sources = vec![include_str!("../ui/app.slint").to_string()];
    sources.extend(std::fs::read_dir("src").unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()));
    let mut cles: Vec<&str> = vec![];
    for s in &sources {
        for debut in ["@tr(\"", " t(\"", "(t(\"", "[t(\"", "tf(\""] {
            cles.extend(s.split(debut).skip(1).map(|r| r.split('"').next().unwrap()).filter(|c| !c.is_empty() && !c.ends_with(", ")));
        }
    }
    assert!(cles.len() > 60);
    // textes des bibliotheques, traduits par `libre`
    let libres = ["Screen capture did not start", "Windows did not enable the virtual screen: press Win+P, then Extend"];
    for l in &LANGUES[1..] {
        let manque: Vec<_> = cles.iter().filter(|c| !l.textes.contains_key(**c)).collect();
        assert!(manque.is_empty(), "{} : pas traduit : {manque:?}", l.code);
        for (c, v) in &l.textes {
            assert!(cles.contains(&&c[..]) || libres.contains(&&c[..]), "{} : ne sert plus : {c}", l.code);
            assert_eq!(c.matches("{}").count(), v.matches("{}").count(), "{} : {c}", l.code);
        }
        assert_ne!(l.nom, l.code, "il manque X-Language-Name");
    }
}
