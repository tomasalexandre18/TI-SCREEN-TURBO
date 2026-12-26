//! Les ecrans du bureau.
pub struct Ecran {
    pub nom: String,
    pub taille: (u32, u32),
    pub principal: bool,
}

/// Sans celui qui s'appelle `sauf` : l'ecran virtuel a deja sa place.
pub fn lister(sauf: &str) -> Vec<Ecran> {
    let tous = ti_screen_turbo::capture::sorties();
    tous.into_iter().enumerate().map(|(i, s)| Ecran { nom: s.nom, taille: s.taille, principal: i == 0 }).filter(|e| e.nom != sauf).collect()
}
