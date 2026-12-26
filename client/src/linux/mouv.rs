//! Pas de recherche de mouvement par la carte graphique : le processeur la fait seul, comme sur un PC sans carte.
use std::time::Duration;

pub enum Chercheur {}

impl Chercheur {
    pub fn lancer(&self, _: &[Vec<i16>; 2]) {
        match *self {}
    }

    pub fn lire(&self, _: Duration) -> Option<(Vec<u16>, usize)> {
        match *self {}
    }
}

pub fn meilleure(_: &[(i32, i32)]) -> Option<Chercheur> {
    None
}
