//! Clavier et souris envoyes au PC. A FAIRE : `injecter` ne fait rien.
use crate::clavier::Entree;

/// A FAIRE : suivre la disposition de l'utilisateur ; ici, le clavier americain.
pub fn porte(lettre: u16) -> Option<u16> {
    let c = char::from_u32(lettre as u32)?;
    [("1234567890", 0x02), ("qwertyuiop", 0x10), ("asdfghjkl", 0x1E), ("zxcvbnm", 0x2C)].iter().find_map(|(r, d)| r.find(c).map(|i| d + i as u16))
}

pub fn injecter(_: &[Entree]) {}
