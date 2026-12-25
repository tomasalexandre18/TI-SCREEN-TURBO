//! Ce qu'on prefere quand tout ne tient pas dans le debit USB.
use crate::codec::{Codeur, marge_max};

/// Priorites de 0 a 10 : elles se partagent le meme debit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Priorites {
    pub latence: u8,
    pub fluidite: u8,
    pub nettete: u8,
}

impl Priorites {
    /// Le moins de retard possible : jeux.
    pub const REACTIF: Self = Self { latence: 10, fluidite: 10, nettete: 4 };
    /// 60 images/s : video, usage general.
    pub const FLUIDE: Self = Self { latence: 0, fluidite: 10, nettete: 5 };
    /// 30 images/s, plus fideles : texte, bureau.
    pub const NET: Self = Self { latence: 0, fluidite: 3, nettete: 10 };

    /// La dalle est a 60 : les cadences intermediaires saccadent, on n'en garde que trois.
    pub fn cadence(self) -> f32 {
        match self.fluidite {
            0..=3 => 30.,
            4..=7 => 45.,
            _ => 60.,
        }
    }

    /// Part du temps de chaque image qu'on s'autorise a remplir.
    pub fn charge(self) -> f32 {
        1. - 0.5 * self.latence as f32 / (self.latence as f32 + self.nettete as f32).max(1.)
    }

    /// Moins d'essais par image : 1 a 2 ms de codage en moins.
    fn econome(self) -> u8 {
        (self.latence > self.nettete && self.latence >= 7) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Qualite {
    /// chaque image au bit pres ; c'est la cadence qui baisse
    Exacte,
    /// images/s a tenir (5 a 60) en degradant le moins possible ; exact des que ca tient
    Cadence(f32),
    Priorites(Priorites),
}

impl Qualite {
    pub(crate) fn cible(self) -> Option<f32> {
        match self {
            Self::Exacte => None,
            Self::Cadence(c) => Some(c.clamp(5., 60.)),
            Self::Priorites(p) => Some(p.cadence()),
        }
    }

    pub(crate) fn econome(self) -> u8 {
        if let Self::Priorites(p) = self { p.econome() } else { 0 }
    }

    pub(crate) fn latence(self) -> u8 {
        if let Self::Priorites(p) = self { p.latence.min(10) } else { 0 }
    }

    pub(crate) fn appliquer(self, k: &mut Codeur) {
        k.cible = self.cible();
        k.charge = if let Self::Priorites(p) = self { p.charge() } else { 1. };
        k.marge = k.marge.min(k.cible.map_or(1., marge_max));
    }
}

#[derive(Clone, Debug)]
pub struct Reglages {
    pub qualite: Qualite,
    /// perte maximale permise, de 1 a 5 ; au-dela, c'est la cadence qui baisse
    pub perte: usize,
    /// laisser la carte graphique chercher les mouvements
    pub carte_graphique: bool,
    /// recevoir les touches de la calculatrice ([`crate::Evenement::Touche`]) ; seul [on] y quitte alors TITURBO
    pub touches: bool,
    /// attendre le retour de la calculatrice apres un debranchement, au lieu de s'arreter
    pub reconnecter: bool,
    /// mesurer la fidelite, et comparer l'ecran de la calculatrice a la fin (un peu plus lent)
    pub verifier: bool,
}

impl Default for Reglages {
    fn default() -> Self {
        Self { qualite: Qualite::Priorites(Priorites::FLUIDE), perte: 5, carte_graphique: true, touches: false, reconnecter: true, verifier: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorites() {
        let f = Priorites::FLUIDE;
        assert_eq!((f.cadence(), f.charge(), f.econome()), (60., 1., 0));
        assert_eq!((Priorites::REACTIF.econome(), Priorites::NET.cadence()), (1, 30.));
        for latence in 0..=255 {
            for nettete in [0, 3, 10, 255] {
                let c = Priorites { latence, fluidite: 5, nettete }.charge();
                assert!((0.5..=1.).contains(&c));
            }
        }
        assert_eq!(Qualite::Cadence(500.).cible(), Some(60.));
    }

    #[test]
    fn exact_apres_cadence() {
        let mut k = Codeur::new(Some(60.), 5);
        Qualite::Exacte.appliquer(&mut k);
        assert_eq!((k.cible, k.charge), (None, 1.));
        Qualite::Cadence(30.).appliquer(&mut k);
        assert!(k.marge <= marge_max(30.));
    }
}
