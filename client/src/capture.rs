//! Capture d'un ecran Windows en continu, deja reduite par la carte graphique.
use crate::erreur::Erreur;
use crate::gpu;
pub use crate::gpu::Ecran;
use crate::image::Image;
use crate::virtuel::{EcranVirtuel, Souris};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Reglages {
    pub ecran: Ecran,
    /// un pixel sur n au lieu d'une moyenne
    pub proche: bool,
    /// a dessiner sur l'image : seul l'ecran virtuel ne la contient pas
    pub souris: Option<Souris>,
}

impl Reglages {
    pub fn ecran(ecran: Ecran) -> Self {
        Self { ecran, proche: false, souris: None }
    }

    pub fn virtuel(v: &EcranVirtuel) -> Self {
        Self { ecran: Ecran::Nom(v.nom.clone()), proche: false, souris: Some(v.souris()) }
    }
}

/// Capture en cours ; elle s'arrete quand cette valeur disparait.
pub struct Capture {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl Capture {
    /// `sur_image` recoit chaque image neuve, depuis le fil de capture. Un ecran qui devient indisponible
    /// (veille, plein ecran, changement de resolution) est repris tout seul.
    pub fn lancer(reglages: Reglages, sur_image: impl FnMut(Image) + Send + 'static) -> Result<Self, Erreur> {
        let arret = Arc::new(AtomicBool::new(false));
        let a = arret.clone();
        let (pret, resultat) = channel();
        // la carte graphique s'utilise depuis le fil qui l'a ouverte
        let fil = std::thread::spawn(move || suivre(&reglages, &a, pret, sur_image));
        let c = Self { arret, fil: Some(fil) };
        resultat.recv().unwrap_or_else(|_| Err("Screen capture did not start".into())).map_err(Erreur::Capture)?;
        Ok(c)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Relaxed);
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

fn suivre(r: &Reglages, arret: &AtomicBool, pret: Sender<Result<(), String>>, mut sur_image: impl FnMut(Image)) {
    let mut m = match gpu::Capture::ouvrir(&r.ecran) {
        Ok(c) => Some(c),
        Err(e) => return pret.send(Err(e)).unwrap_or(()),
    };
    let _ = pret.send(Ok(()));
    let mut deposer = |im| sur_image(Image::depuis_colonnes(im).unwrap());
    // derniere image sans la souris, et ou elle etait
    let (mut fond, mut ou): (Vec<u16>, _) = (vec![], None);
    while !arret.load(Ordering::Relaxed) {
        let Some(c) = &mut m else {
            std::thread::sleep(Duration::from_millis(100));
            m = gpu::Capture::ouvrir(&r.ecran).ok();
            continue;
        };
        let recue = c.image(if r.souris.is_some() { 10 } else { 100 }, r.proche);
        // lue au dernier moment ; elle bouge aussi quand l'image ne change pas
        let place = r.souris.and_then(|s| s.place());
        match recue {
            Ok(mut im) => {
                if r.souris.is_some() {
                    fond.clone_from(&im);
                    place.inspect(|&p| Souris::dessiner(&mut im, p));
                }
                deposer(im);
            }
            Err(gpu::Erreur::Rien) => {
                if place != ou && !fond.is_empty() {
                    let mut im = fond.clone();
                    place.inspect(|&p| Souris::dessiner(&mut im, p));
                    deposer(im);
                }
            }
            // l'ancienne capture doit etre fermee avant d'en ouvrir une autre
            Err(gpu::Erreur::Perdu) => m = None,
        }
        ou = place;
    }
}
