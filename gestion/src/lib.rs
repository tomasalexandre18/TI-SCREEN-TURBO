//! Gere une TI-83 Premium CE / 84 Plus CE en mode normal (pas dans TITURBO) : informations, fichiers, capture.
//! Par le pilote USB de TI sous Windows, sans pilote sous Linux. Un seul programme a la fois : fermer TI Connect CE.
//!
//! ```no_run
//! use ti_gestion::{Branchement, Calculatrice, Fichier, Presence, chercher};
//!
//! if let Branchement::Prete(chemin) = chercher() {
//!     let mut ti = Calculatrice::ouvrir(&chemin)?;
//!     println!("{:?}", ti.infos()?);
//!     for f in Fichier::lire(&std::fs::read("TITURBO.8xp").unwrap())? {
//!         if ti.presence(&f)? != Presence::AJour {
//!             ti.envoyer(&f, true)?;
//!         }
//!     }
//! }
//! # Ok::<(), ti_gestion::Erreur>(())
//! ```
//!
//! Rien ici n'appuie sur une touche ni ne lance un programme : c'est toujours l'utilisateur qui lance.
//!
//! Tout est sans effet visible sur la calculatrice, sauf [`Calculatrice::liste`], qui ferme le menu ouvert, et ce qui
//! ecrit. Pour une verification en arriere-plan : [`Calculatrice::infos`] et [`Calculatrice::presence`].
mod artifice;
mod erreur;
mod fichier;
mod protocole;
#[cfg(test)]
mod simulee;
mod usb;

pub use artifice::Artifice;
pub use erreur::Erreur;
pub use fichier::Fichier;
pub use protocole::{Calculatrice, Entree, Infos, Lien, Presence, Version};
pub use usb::{Branchement, chercher};
