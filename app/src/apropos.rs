//! La page « A propos » : de quoi le projet se sert, et sous quelle licence. Le detail est dans `fichiers/licences.txt`.
use crate::Attribution;
use crate::langue::t;

pub const SOURCES: &str = "https://github.com/tomasalexandre18/TI-SCREEN-TURBO";
/// fait par `paquet/licences.py`
const LICENCES: &str = include_str!("../fichiers/licences.txt");

pub fn attributions() -> Vec<Attribution> {
    let telecharge = t("Downloaded, not included");
    [
        ("TI Connect CE", "Texas Instruments", t("Proprietary"), telecharge, "https://education.ti.com"),
        ("Parsec Virtual Display Driver", "Parsec, Unity", t("Proprietary"), telecharge, "https://parsec.app"),
        ("arTIfiCE", "YvanTT", "GPL-3.0", telecharge, "https://github.com/YvanTT/arTIfiCE"),
        ("CE C/C++ Toolchain", "CE Programming", "LGPL-3.0", "", "https://github.com/CE-Programming/toolchain"),
        ("Slint", "SixtyFPS GmbH", "GPL-3.0", "", "https://slint.dev"),
        ("Fake input protocol", "KDE, Martin Gräßlin", "LGPL-2.1", "", "https://invent.kde.org/libraries/plasma-wayland-protocols"),
        ("Roboto Condensed", "Google", "Apache-2.0", "", "https://fonts.google.com/specimen/Roboto+Condensed"),
        ("Rust", "Rust Project", "MIT, Apache-2.0", "", "https://www.rust-lang.org"),
    ].map(|(nom, auteur, licence, note, adresse)| Attribution { nom: nom.into(), auteur: auteur.into(), licence: licence.into(), note: note.into(), adresse: adresse.into() }).into()
}

/// Ouvre toutes les licences dans l'editeur de texte du PC.
pub fn ouvrir_licences() {
    let f = crate::prefs::dossier().join("licences.txt");
    if std::fs::write(&f, LICENCES).is_ok() {
        crate::systeme::ouvrir(&f.to_string_lossy());
    }
}

/// Les licences accompagnent tout ce qui est dans l'app.
#[test]
fn licences_completes() {
    for x in ["GNU GENERAL PUBLIC LICENSE", "GNU LESSER GENERAL PUBLIC LICENSE", "Apache License", "Not affiliated"] {
        assert!(LICENCES.contains(x), "{x}");
    }
    let noms = LICENCES.to_lowercase();
    for a in attributions() {
        let mot = a.nom.split(' ').next().unwrap().to_lowercase();
        assert!(noms.contains(&mot), "{mot}");
    }
}
