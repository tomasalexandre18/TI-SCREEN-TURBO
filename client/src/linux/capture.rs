//! Capture d'un ecran. A FAIRE : recevoir les images de PipeWire et les reduire a 320x240.
use super::virtuel::EcranVirtuel;
use crate::erreur::Erreur;
use crate::image::Image;

#[derive(Clone, Debug)]
pub enum Ecran {
    Numero(usize),
    Nom(String),
}

#[derive(Clone, Debug)]
pub struct Reglages {
    pub ecran: Ecran,
    /// un pixel sur n au lieu d'une moyenne
    pub proche: bool,
}

impl Reglages {
    pub fn ecran(ecran: Ecran) -> Self {
        Self { ecran, proche: false }
    }

    pub fn virtuel(v: &EcranVirtuel) -> Self {
        Self::ecran(Ecran::Nom(v.nom.clone()))
    }
}

/// Capture en cours ; elle s'arrete quand cette valeur disparait.
pub struct Capture(());

impl Capture {
    pub fn lancer(_: Reglages, _sur_image: impl FnMut(Image) + Send + 'static) -> Result<Self, Erreur> {
        Err(Erreur::Capture("Screen capture not available on Linux yet".into()))
    }
}
