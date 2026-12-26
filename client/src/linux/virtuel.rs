//! Ecran virtuel : KDE le cree, et l'enleve des que ce programme ne le demande plus, meme tue.
use super::kwin::{Flux, sorties};
use crate::erreur::Erreur;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

const NOM: &str = "TI-SCREEN-TURBO";
/// Ce KWin prend la taille en pixels reels, sans la multiplier par le zoom.
static PIXELS: AtomicBool = AtomicBool::new(false);

/// Disparait avec cette valeur.
pub struct EcranVirtuel {
    pub nom: String,
    /// obtenue, en %
    pub echelle: Option<i32>,
    flux: Flux,
}

impl EcranVirtuel {
    pub fn creer(l: u32, h: u32, echelle: i32) -> Result<Self, Erreur> {
        let nom = format!("Virtual-{NOM}");
        let zoom = echelle as f64 / 100.;
        let ouvrir = || {
            let k = if PIXELS.load(Ordering::Relaxed) { 1. } else { zoom };
            Flux::virtuel(NOM, (l as f64 / k).round() as u32, (h as f64 / k).round() as u32, zoom).map_err(Erreur::EcranVirtuel)
        };
        let mut flux = ouvrir()?;
        if !PIXELS.load(Ordering::Relaxed) && sorties().iter().any(|s| s.nom == nom && s.taille.0 < l) {
            PIXELS.store(true, Ordering::Relaxed);
            // l'ancien d'abord : ils ont le meme nom
            drop(flux);
            flux = ouvrir()?;
        }
        // KDE garde le zoom de la fois d'avant, ou aucun
        let regle = Command::new("kscreen-doctor").arg(format!("output.{nom}.scale.{zoom}")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        Ok(Self { nom, echelle: regle.is_ok_and(|s| s.success()).then_some(echelle), flux })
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
