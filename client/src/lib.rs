//! L'ecran d'une TI-83 Premium CE / 84 Plus CE pilote par USB : 320x240, 16 bits par pixel, jusqu'a 60 images/s.
//!
//! La calculatrice doit faire tourner TITURBO (`calculatrice/bin/TITURBO.8xp`). Sous Linux, [`capture`] et [`virtuel`] restent a faire.
//!
//! ```no_run
//! use ti_screen_turbo::{Direct, Image, Reglages, couleur};
//!
//! let direct = Direct::lancer(Reglages::default(), |evenement| println!("{evenement:?}"));
//! for t in 0..600 {
//!     direct.montrer(Image::dessiner(|x, y| couleur(x as u8, y as u8, t as u8)));
//!     std::thread::sleep(std::time::Duration::from_millis(16));
//! }
//! direct.arreter()?;
//! # Ok::<(), ti_screen_turbo::Erreur>(())
//! ```
//!
//! Du plus simple au plus bas :
//! - [`Direct`] : on montre des images, il s'occupe de la cadence, de la perte, des debranchements. [`capture`] et
//!   [`virtuel`] lui fournissent un ecran du PC.
//! - [`Evenement::Touche`] dit quelles touches de la calculatrice sont enfoncees ; [`clavier`] les transforme en clavier
//!   et souris du PC.
//! - [`Calculatrice`] : la liaison USB seule, sans cadence ni reprise.
//! - [`codec`] : transforme deux images en octets pour la calculatrice (voir `PROTOCOLE.md`).
//!
//! Le codeur alloue beaucoup : avec l'allocateur `mimalloc` dans le programme, il gagne environ 1 ms par image.
mod couleurs;
#[cfg(test)]
mod emulateur;
mod direct;
mod erreur;
mod reglages;
mod touches;
mod usb;

/// Ce qui depend du systeme : memes noms et memes fonctions des deux cotes.
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
mod systeme;

pub mod clavier;
pub mod codec;
#[doc(hidden)]
pub mod hasard;
pub mod image;

#[cfg(windows)]
pub use systeme::pilote;
pub use systeme::{capture, virtuel};

pub use capture::Capture;
pub use direct::{Bilan, Direct, Entree, Evenement, Mesures, Verification};
pub use erreur::Erreur;
pub use image::{Image, couleur};
pub use reglages::{Priorites, Qualite, Reglages};
pub use touches::Touche;
pub use usb::{Calculatrice, port};
