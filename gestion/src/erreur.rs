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
            Self::Absente => write!(f, "calculator missing"),
            Self::Prise => write!(f, "calculator in use by another program"),
            Self::Muette => write!(f, "The calculator is not responding"),
            Self::Refus(c) => write!(f, "The calculator refused (code {c:04X})"),
            Self::Pleine(d, l) => write!(f, "memory full: {d} bytes to send, {l} free"),
            Self::Protocole(m) => write!(f, "Unexpected answer: {m}"),
            Self::Windows(c) => write!(f, "Windows error {c}"),
            Self::Fichier(m) => write!(f, "Unreadable file: {m}"),
        }
    }
}

impl std::error::Error for Erreur {}
