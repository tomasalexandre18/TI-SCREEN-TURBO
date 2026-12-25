//! Images d'essai reproductibles.
use crate::image::{HAUT, LARG, PIXELS};

/// Petit generateur pseudo-aleatoire pour les essais.
pub struct Alea(pub u32);
impl Alea {
    pub fn suivant(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    pub fn sous(&mut self, n: usize) -> usize {
        self.suivant() as usize % n
    }
}

/// Images d'essai : bruit complet, bureau (rectangles unis + faux texte), petits changements.
pub fn essai(genre: usize, avant: &[u16], g: &mut Alea) -> Vec<u16> {
    let mut im = avant.to_vec();
    match genre {
        0 => im.iter_mut().for_each(|p| *p = g.suivant() as u16),
        1 => {
            im.fill(g.suivant() as u16);
            for _ in 0..12 {
                let (x, y) = (g.sous(LARG - 20), g.sous(HAUT - 20));
                let (l, h, c) = (1 + g.sous(LARG - x), 1 + g.sous(HAUT - y), g.suivant() as u16);
                for j in y..y + h {
                    im[j * LARG + x..j * LARG + x + l].fill(c);
                }
            }
            for _ in 0..4000 {
                let i = g.sous(PIXELS);
                im[i] = g.suivant() as u16;
            }
        }
        _ => {
            for _ in 0..g.sous(40) {
                let i = g.sous(PIXELS);
                let n = (1 + g.sous(300)).min(PIXELS - i);
                let c = g.suivant() as u16;
                let bruit = g.sous(2) == 0;
                im[i..i + n].iter_mut().for_each(|p| *p = if bruit { g.suivant() as u16 } else { c });
            }
        }
    }
    im
}
