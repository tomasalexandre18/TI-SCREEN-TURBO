use crate::Version;

/// Ce qu'il faut pour ouvrir un programme en assembleur selon le systeme de la calculatrice.
/// D'apres le site d'arTIfiCE au 25/12/2026.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Artifice {
    /// 5.4 et avant : `Asm(` suffit
    Inutile,
    /// 5.5 a 5.8.4
    V2_1,
    /// 5.8.5 : demande aussi l'app Inequalz
    V3,
    /// systeme plus recent que ce qui est connu
    Inconnu,
}

impl Artifice {
    pub fn pour(os: Version) -> Self {
        match (os.majeur, os.mineur, os.correctif) {
            (..=4, ..) | (5, ..=4, _) => Self::Inutile,
            (5, ..=7, _) | (5, 8, ..=4) => Self::V2_1,
            (5, 8, 5) => Self::V3,
            _ => Self::Inconnu,
        }
    }
}

#[test]
fn selon_le_systeme() {
    let v = |majeur, mineur, correctif| Artifice::pour(Version { majeur, mineur, correctif });
    assert_eq!([v(5, 3, 0), v(5, 4, 9), v(5, 5, 0), v(5, 8, 0), v(5, 8, 4), v(5, 8, 5), v(5, 8, 6), v(6, 0, 0)],
        [Artifice::Inutile, Artifice::Inutile, Artifice::V2_1, Artifice::V2_1, Artifice::V2_1, Artifice::V3, Artifice::Inconnu, Artifice::Inconnu]);
}
