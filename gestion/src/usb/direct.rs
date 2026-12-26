//! Sans pilote, par `nusb` : ce que Linux utilise. Marche aussi sous Windows avec le pilote WinUSB de TI, pour les essais.
#[cfg(target_os = "linux")]
use super::Branchement;
use crate::{Erreur, protocole::Lien};
use nusb::transfer::{Buffer, Bulk, Direction, In, Out, TransferError};
use nusb::{DeviceInfo, Endpoint, ErrorKind, MaybeFuture};
use std::time::Duration;

const TI: (u16, u16) = (0x0451, 0xE008);
#[cfg(target_os = "linux")]
const TITURBO: (u16, u16) = (0x1337, 0x0001);

fn trouver(qui: (u16, u16)) -> Option<DeviceInfo> {
    nusb::list_devices().wait().ok()?.find(|d| (d.vendor_id(), d.product_id()) == qui)
}

/// Change a chaque branchement.
fn chemin(d: &DeviceInfo) -> String {
    format!("{}:{}", d.bus_id(), d.device_address())
}

/// Regarde ce qui est branche, sans rien envoyer a la calculatrice.
#[cfg(target_os = "linux")]
pub fn chercher() -> Branchement {
    let ouvrir = |d: &DeviceInfo| std::fs::OpenOptions::new().read(true).write(true).open(format!("/dev/bus/usb/{:03}/{:03}", d.busnum(), d.device_address()));
    let Some(d) = trouver(TI) else {
        // TITURBO ouvert : rien a faire ici, sauf s'il manque le droit de lui parler
        let refuse = trouver(TITURBO).is_some_and(|d| ouvrir(&d).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied));
        return if refuse { Branchement::SansPilote } else { Branchement::Aucune };
    };
    match ouvrir(&d) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Branchement::SansPilote,
        // absente : le systeme finit de la preparer
        Err(_) => Branchement::Aucune,
        Ok(_) => Branchement::Prete(chemin(&d)),
    }
}

pub(crate) struct Pilote {
    entree: Endpoint<Bulk, In>,
    sortie: Endpoint<Bulk, Out>,
}

fn erreur(e: nusb::Error) -> Erreur {
    match e.kind() {
        ErrorKind::Disconnected | ErrorKind::NotFound => Erreur::Absente,
        ErrorKind::Busy => Erreur::Prise,
        _ => Erreur::Protocole(e.to_string()),
    }
}

fn rate(e: TransferError) -> Erreur {
    match e {
        TransferError::Cancelled => Erreur::Muette,
        TransferError::Disconnected => Erreur::Absente,
        e => Erreur::Protocole(e.to_string()),
    }
}

impl Pilote {
    pub fn ouvrir(voulu: &str) -> Result<Self, Erreur> {
        let info = trouver(TI).filter(|d| chemin(d) == voulu).ok_or(Erreur::Absente)?;
        let i = info.open().wait().map_err(erreur)?.detach_and_claim_interface(0).wait().map_err(erreur)?;
        let canal = |sens| {
            let d = i.descriptor()?;
            d.endpoints().find(|e| e.transfer_type() == nusb::descriptors::TransferType::Bulk && e.direction() == sens).map(|e| e.address())
        };
        let (Some(e), Some(s)) = (canal(Direction::In), canal(Direction::Out)) else { return Err(Erreur::Protocole("canaux USB introuvables".into())) };
        Ok(Self { entree: i.endpoint(e).map_err(erreur)?, sortie: i.endpoint(s).map_err(erreur)? })
    }
}

impl Lien for Pilote {
    fn lire(&mut self, delai: Duration) -> Result<Vec<u8>, Erreur> {
        // un paquet a la fois : une fin qui tombe pile sur un paquet entier se ferait attendre
        let t = Buffer::new(self.entree.max_packet_size());
        // apres un delai depasse, la demande est annulee ; ce qui etait deja arrive est rendu
        let r = self.entree.transfer_blocking(t, delai);
        match r.status {
            Err(e) if r.actual_len == 0 => Err(rate(e)),
            _ => Ok(r.buffer[..r.actual_len].to_vec()),
        }
    }

    fn ecrire(&mut self, d: &[u8], delai: Duration) -> Result<(), Erreur> {
        let r = self.sortie.transfer_blocking(Buffer::from(d), delai);
        r.status.map_err(rate)?;
        if r.actual_len == d.len() { Ok(()) } else { Err(Erreur::Protocole(format!("{} octets partis sur {}", r.actual_len, d.len()))) }
    }
}

/// Sur une vraie calculatrice : les memes reponses que par le chemin habituel. N'ecrit rien.
#[test]
#[ignore = "demande une calculatrice"]
fn vraie_calculatrice() {
    use crate::{Branchement, Calculatrice, Entree};
    let lire = |mut ti: Calculatrice| {
        let t = std::time::Instant::now();
        let (infos, liste) = (ti.infos().unwrap(), ti.liste().unwrap());
        // le plus petit, le plus gros de moins de 64 Ko, et un qui n'existe pas
        let mut l: Vec<&Entree> = liste.iter().filter(|e| e.genre != 36 && e.nom.is_ascii()).collect();
        l.sort_by_key(|e| e.taille);
        let fichiers = [l[0], l[l.len() - 1]].map(|e| ti.recevoir(&e.nom, e.genre).unwrap().unwrap());
        assert_eq!(ti.recevoir(b"ZZRIEN", 5).unwrap(), None);
        println!("{} variables, plus gros {} octets, {} ms", liste.len(), fichiers[1].contenu.len(), t.elapsed().as_millis());
        (infos.identifiant, liste.len(), fichiers)
    };
    let direct = lire(Calculatrice::sur(Pilote::ouvrir(&chemin(&trouver(TI).expect("aucune"))).unwrap()).unwrap());
    let Branchement::Prete(c) = crate::chercher() else { panic!("pas prete") };
    assert!(direct == lire(Calculatrice::ouvrir(&c).unwrap()));
}
