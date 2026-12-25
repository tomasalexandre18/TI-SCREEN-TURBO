use std::fmt;

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Erreur {
    /// debranchee, ou plus la ou elle etait
    Absente,
    /// un autre programme s'en sert, en general TI Connect CE
    Prise,
    /// pas de reponse a temps
    Muette,
    /// la calculatrice a dit non, avec ce code
    Refus(u16),
    /// il manque de la place : octets demandes, octets libres
    Pleine(u64, u64),
    /// reponse inattendue
    Protocole(String),
    /// code d'erreur de Windows
    Windows(u32),
    /// fichier .8x* illisible
    Fichier(&'static str),
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Absente => write!(f, "calculatrice absente"),
            Self::Prise => write!(f, "calculatrice prise par un autre programme"),
            Self::Muette => write!(f, "la calculatrice ne repond pas"),
            Self::Refus(c) => write!(f, "refus de la calculatrice (code {c:04X})"),
            Self::Pleine(d, l) => write!(f, "memoire pleine : {d} octets a envoyer, {l} libres"),
            Self::Protocole(m) => write!(f, "reponse inattendue : {m}"),
            Self::Windows(c) => write!(f, "erreur Windows {c}"),
            Self::Fichier(m) => write!(f, "fichier illisible : {m}"),
        }
    }
}

impl std::error::Error for Erreur {}
