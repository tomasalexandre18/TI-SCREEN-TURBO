use std::fmt;

/// Tout ce qui peut empecher d'afficher.
#[derive(Debug)]
#[non_exhaustive]
pub enum Erreur {
    /// calculatrice debranchee, ou TITURBO pas lance dessus
    Absente,
    /// l'app de la calculatrice n'est pas du meme assemblage que ce codeur (`bcdDevice` recu)
    Version(u16),
    /// plus de reponse : cable debranche, app quittee ou bloquee
    Muette,
    Usb(Box<dyn std::error::Error + Send + Sync>),
    Capture(String),
    EcranVirtuel(String),
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Absente => write!(f, "calculatrice introuvable : lance TITURBO dessus et ferme TI Connect CE"),
            Self::Version(v) => write!(f, "TITURBO n'est pas a jour (version {v:04X}) : envoie calculatrice/bin/TITURBO.8xp sur la calculatrice"),
            Self::Muette => write!(f, "la calculatrice ne repond plus"),
            Self::Usb(e) => write!(f, "USB : {e}"),
            Self::Capture(e) | Self::EcranVirtuel(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Erreur {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Usb(e) => Some(&**e),
            _ => None,
        }
    }
}

impl From<nusb::Error> for Erreur {
    fn from(e: nusb::Error) -> Self {
        Self::Usb(e.into())
    }
}

impl From<nusb::transfer::TransferError> for Erreur {
    fn from(e: nusb::transfer::TransferError) -> Self {
        Self::Usb(e.into())
    }
}
