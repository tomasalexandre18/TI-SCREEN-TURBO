//! Ecran virtuel : KDE le cree, et l'enleve des que ce programme ne le demande plus, meme tue.
use super::kwin::Flux;
use crate::erreur::Erreur;
use std::process::{Command, Stdio};

const NOM: &str = "TI-SCREEN-TURBO";

/// Disparait avec cette valeur.
pub struct EcranVirtuel {
    pub nom: String,
    /// obtenue, en %
    pub echelle: Option<i32>,
    flux: Flux,
}

impl EcranVirtuel {
    pub fn creer(l: u32, h: u32, echelle: i32) -> Result<Self, Erreur> {
        let flux = Flux::virtuel(NOM, l, h, echelle as f64 / 100.).map_err(Erreur::EcranVirtuel)?;
        let nom = format!("Virtual-{NOM}");
        // KDE garde le zoom de la fois d'avant, ou aucun
        let zoom = Command::new("kscreen-doctor").arg(format!("output.{nom}.scale.{}", echelle as f64 / 100.)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        Ok(Self { nom, echelle: zoom.is_ok_and(|s| s.success()).then_some(echelle), flux })
    }

    pub(crate) fn noeud(&self) -> u32 {
        self.flux.noeud
    }

    /// Faux si le bureau l'a enleve sans qu'on le demande.
    pub fn present(&self) -> bool {
        self.flux.ouvert()
    }

    pub fn silence(&self) -> u32 {
        0
    }
}
