//! Trouver la calculatrice et lui parler.
#[cfg(any(target_os = "linux", test))]
mod direct;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use direct::chercher;
#[cfg(target_os = "linux")]
pub(crate) use direct::Pilote;
#[cfg(windows)]
pub use windows::chercher;
#[cfg(windows)]
pub(crate) use windows::Pilote;

/// Ce qu'on voit cote PC. Une calculatrice ou TITURBO tourne compte comme `Aucune` : elle change d'identite USB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Branchement {
    Aucune,
    /// branchee, mais sans le pilote de TI (Windows) ou sans le droit de s'en servir (Linux)
    SansPilote,
    /// chemin a donner a [`crate::Calculatrice::ouvrir`] ; la premiere s'il y en a plusieurs
    Prete(String),
}
