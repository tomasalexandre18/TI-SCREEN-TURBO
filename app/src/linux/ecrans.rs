//! Les ecrans du bureau.
pub struct Ecran {
    pub nom: String,
    pub taille: (u32, u32),
    pub principal: bool,
}

/// A FAIRE : les demander a Wayland. Sans celui qui s'appelle `sauf`.
pub fn lister(_sauf: &str) -> Vec<Ecran> {
    vec![]
}
