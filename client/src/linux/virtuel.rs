//! Ecran virtuel. A FAIRE : KDE sait en creer un (`zkde_screencast_unstable_v1`) et en donner l'image par PipeWire.
use crate::erreur::Erreur;

/// Disparait avec cette valeur.
pub struct EcranVirtuel {
    pub nom: String,
    /// obtenue, en %
    pub echelle: Option<i32>,
}

impl EcranVirtuel {
    pub fn creer(_l: u32, _h: u32, _echelle: i32) -> Result<Self, Erreur> {
        Err(Erreur::EcranVirtuel("Virtual screen not available on Linux yet".into()))
    }

    /// Faux si le bureau l'a enleve sans qu'on le demande.
    pub fn present(&self) -> bool {
        false
    }

    pub fn silence(&self) -> u32 {
        0
    }
}
