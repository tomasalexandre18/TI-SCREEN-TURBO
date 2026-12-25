//! Le clavier de la calculatrice.
use std::fmt;

macro_rules! touches {
    ($($groupe:literal: $($(#[$doc:meta])* $t:ident $nom:literal $bit:literal),+;)+) => {
        /// Noms de la TI-83 Premium CE. `[on]` n'y est pas : elle quitte TITURBO.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Touche { $($($(#[$doc])* $t),+),+ }

        /// touche, nom, groupe et bit dans la matrice
        const TOUCHES: &[(Touche, &str, usize, u8)] = &[$($((Touche::$t, $nom, $groupe - 1, $bit)),+),+];
    };
}

touches! {
    1: Graphe "graphe" 0, Trace "trace" 1, Zoom "zoom" 2, Fenetre "fenetre" 3,
       /// f(x), ou y= sur la 84
       Fonctions "f(x)" 4, Seconde "2nde" 5, Mode "mode" 6, Suppr "suppr" 7;
    2: Sto "sto" 1, Ln "ln" 2, Log "log" 3, Carre "x2" 4,
       /// bascule exact/approche, ou x⁻¹ sur la 84
       Exact "exact" 5, Math "math" 6, Alpha "alpha" 7;
    3: N0 "0" 0, N1 "1" 1, N4 "4" 2, N7 "7" 3, Virgule "virgule" 4,
       /// sin sur la 84
       Trig "trig" 5,
       /// apps sur la 84
       Matrice "matrice" 6,
       /// x,t,θ,n
       X "x" 7;
    4: Point "point" 0, N2 "2" 1, N5 "5" 2, N8 "8" 3, ParentheseG "(" 4,
       /// cos sur la 84
       Resol "resol" 5, Prgm "prgm" 6, Stats "stats" 7;
    5: /// (-)
       Negatif "negatif" 0, N3 "3" 1, N6 "6" 2, N9 "9" 3, ParentheseD ")" 4,
       /// tan sur la 84
       Frac "frac" 5, Var "var" 6;
    6: Entrer "entrer" 0, Plus "plus" 1, Moins "moins" 2, Fois "fois" 3, Division "division" 4, Puissance "puissance" 5, Annul "annul" 6;
    7: Bas "bas" 0, Gauche "gauche" 1, Droite "droite" 2, Haut "haut" 3;
}

impl Touche {
    /// Toutes, de haut en bas du clavier environ.
    pub fn toutes() -> impl Iterator<Item = Self> {
        TOUCHES.iter().map(|t| t.0)
    }

    /// Nom utilise dans les profils : `2nde`, `entrer`, `haut`...
    pub fn nom(self) -> &'static str {
        TOUCHES.iter().find(|t| t.0 == self).unwrap().1
    }

    pub fn depuis_nom(nom: &str) -> Option<Self> {
        TOUCHES.iter().find(|t| t.1 == nom).map(|t| t.0)
    }
}

impl fmt::Display for Touche {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.nom())
    }
}

/// Dernier etat recu : un octet par groupe.
#[derive(Default)]
pub(crate) struct Matrice([u8; 7]);

impl Matrice {
    /// Touches qui changent ; les relachements d'abord.
    pub fn changer(&mut self, lues: [u8; 7]) -> Vec<(Touche, bool)> {
        let avant = std::mem::replace(&mut self.0, lues);
        let mut c: Vec<_> = TOUCHES.iter().filter(|t| (avant[t.2] ^ lues[t.2]) >> t.3 & 1 != 0).map(|t| (t.0, lues[t.2] >> t.3 & 1 != 0)).collect();
        c.sort_by_key(|c| c.1);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrice() {
        let mut places: Vec<_> = TOUCHES.iter().map(|t| (t.2, t.3)).collect();
        places.sort();
        places.dedup();
        assert_eq!((TOUCHES.len(), places.len()), (49, 49));
        assert!(Touche::toutes().all(|t| Touche::depuis_nom(t.nom()) == Some(t)));
        let mut m = Matrice::default();
        assert_eq!(m.changer([0x20, 0, 0, 0, 0, 0, 8]), [(Touche::Seconde, true), (Touche::Haut, true)]);
        assert_eq!(m.changer([0x20, 0, 0, 0, 0, 1, 0]), [(Touche::Haut, false), (Touche::Entrer, true)]);
        assert_eq!(m.changer([0; 7]).len(), 2);
    }
}
