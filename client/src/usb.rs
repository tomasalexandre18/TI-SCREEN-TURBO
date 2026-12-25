//! La liaison USB avec TITURBO, l'app de la calculatrice.
use crate::codec::{self, Codeur};
use crate::erreur::Erreur;
use crate::image::{Image, PIXELS};
use crate::touches::{Matrice, Touche};
use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, In, Interrupt, Out};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Petits transferts en file : l'image suivante est codee pendant que la fin de la precedente part.
const MORCEAU: usize = 2048;
/// meme protocole : 0x0607 ajoute seulement le pilote automatique
const VERSIONS: [u16; 2] = [0x0606, 0x0607];
const DELAI: Duration = Duration::from_secs(5);

/// Calculatrice connectee. La fermer (`drop`) laisse finir ce qui est en route et rend la main a l'app.
///
/// Un programme tue de force en plein envoi peut rester bloque dans le pilote USB : toujours laisser `drop` se faire.
pub struct Calculatrice {
    video: nusb::Endpoint<Bulk, Out>,
    sommes: Receiver<(u32, u32)>,
    ecoute: Arc<Ecoute>,
    lecteur: Option<JoinHandle<()>>,
    /// ligne que l'app affiche sur son accueil a la fin (61 octets au plus)
    pub bilan: String,
}

type Reaction = Box<dyn FnMut(Touche, bool) + Send>;

#[derive(Default)]
struct Ecoute {
    arret: AtomicBool,
    /// qui prevenir, et ce qui est enfonce
    touches: Mutex<(Option<Reaction>, Matrice)>,
}

impl Ecoute {
    /// Une demande de lecture attend en permanence : une touche arrive des que l'app l'envoie.
    fn lire(&self, mut retour: nusb::Endpoint<Interrupt, In>, sommes: Sender<(u32, u32)>) {
        while !self.arret.load(Ordering::Relaxed) {
            while retour.pending() < 2 {
                retour.submit(Buffer::new(64));
            }
            let Some(r) = retour.wait_next_complete(Duration::from_millis(50)) else { continue };
            // debranchee : l'envoi s'en rendra compte de son cote
            let Ok(r) = r.into_result() else { break };
            match r[..] {
                [0xA5, a, b, c, d, e, f, ..] => {
                    let _ = sommes.send((u32::from_le_bytes([a, b, c, 0]), u32::from_le_bytes([d, e, f, 0])));
                }
                [0xA6, a, b, c, d, e, f, g, ..] => self.noter([a, b, c, d, e, f, g]),
                _ => {}
            }
        }
        // rien ne doit rester enfonce sur le PC
        self.noter([0; 7]);
    }

    fn noter(&self, lues: [u8; 7]) {
        let mut t = self.touches.lock().unwrap();
        let (reaction, matrice) = &mut *t;
        for (touche, enfoncee) in matrice.changer(lues) {
            if let Some(f) = reaction {
                f(touche, enfoncee);
            }
        }
    }
}

/// Ou la calculatrice est branchee, si TITURBO y tourne.
pub fn port() -> Option<String> {
    trouver().map(|i| format!("controleur {}, port {:?}", i.bus_id(), i.port_chain()))
}

fn trouver() -> Option<nusb::DeviceInfo> {
    nusb::list_devices().wait().ok()?.find(|d| d.vendor_id() == 0x1337 && d.product_id() == 0x0001)
}

impl Calculatrice {
    /// Se connecte tout de suite, ou echoue.
    pub fn ouvrir() -> Result<Self, Erreur> {
        let info = trouver().ok_or(Erreur::Absente)?;
        if !VERSIONS.contains(&info.device_version()) {
            return Err(Erreur::Version(info.device_version()));
        }
        let i = info.open().wait()?.claim_interface(0).wait()?;
        let (video, retour) = (i.endpoint(0x01)?, i.endpoint(0x84)?);
        let ecoute = Arc::new(Ecoute::default());
        let (tx, sommes) = channel();
        let e = ecoute.clone();
        let lecteur = Some(std::thread::spawn(move || e.lire(retour, tx)));
        let mut c = Self { video, sommes, ecoute, lecteur, bilan: String::new() };
        // si un client a ete coupe au milieu d'un bloc, ce silence le fait oublier a la calculatrice (0,3 s)
        std::thread::sleep(Duration::from_millis(600));
        // la dalle tourne a 63,8 Hz : 19 lignes de pause de plus la calent juste au-dessus de 60 (TITURBO la
        // retablit en quittant)
        c.ecrire_registre(0xE30006, [21, 4])?;
        c.envoyer(codec::ouvrir_session(false, false))?;
        Ok(c)
    }

    /// Attend la calculatrice s'il le faut, dans n'importe quel ordre de lancement.
    /// `absente` est appelee une fois si elle n'est pas la. Rend `None` si `arret` passe a vrai avant.
    pub fn attendre(arret: &AtomicBool, absente: impl FnOnce()) -> Result<Option<Self>, Erreur> {
        let (mut absente, mut essais) = (Some(absente), 0);
        while !arret.load(Ordering::Relaxed) {
            match Self::ouvrir() {
                Err(Erreur::Absente) => {
                    if let Some(f) = absente.take() {
                        f();
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                // juste apres le branchement, Windows ou l'app peuvent ne pas etre prets
                Err(Erreur::Usb(_)) if essais < 6 => {
                    essais += 1;
                    std::thread::sleep(Duration::from_millis(400));
                }
                r => return r.map(Some),
            }
        }
        Ok(None)
    }

    /// Appelee depuis un autre fil a chaque touche enfoncee (vrai) ou relachee (faux), y compris a la fermeture.
    /// L'app ne les envoie que si la session le demande : [`codec::ouvrir_session`].
    pub fn sur_touche(&mut self, f: impl FnMut(Touche, bool) + Send + 'static) {
        self.ecoute.touches.lock().unwrap().0 = Some(Box::new(f));
    }

    /// Bloque tant que la calculatrice n'a pas tout pris : pas besoin d'ACK ni de pause.
    pub fn envoyer(&mut self, octets: Vec<u8>) -> Result<(), Erreur> {
        self.video.transfer_blocking(Buffer::from(octets), DELAI).into_result()?;
        Ok(())
    }

    /// Met en file sans attendre ; voir [`Self::attendre_file`].
    pub fn deposer(&mut self, octets: &[u8]) {
        for m in octets.chunks(MORCEAU) {
            self.video.submit(Buffer::from(m.to_vec()));
        }
    }

    /// Attend qu'il reste au plus `maxi` transferts (2 Ko chacun) en route.
    pub fn attendre_file(&mut self, maxi: usize) -> Result<(), Erreur> {
        while self.video.pending() > maxi {
            self.video.wait_next_complete(DELAI).ok_or(Erreur::Muette)?.into_result()?;
        }
        Ok(())
    }

    /// Signale les echecs des transferts deja finis, sans attendre les autres.
    pub fn controler(&mut self) -> Result<(), Erreur> {
        while self.video.pending() > 0 && let Some(f) = self.video.wait_next_complete(Duration::ZERO) {
            f.into_result()?;
        }
        Ok(())
    }

    /// Laisse finir les transferts en file, ou les annule si la calculatrice ne les prend plus.
    pub fn vider(&mut self) {
        while self.video.pending() > 0 {
            if self.video.wait_next_complete(Duration::from_secs(1)).is_none() {
                self.video.cancel_all();
                while self.video.pending() > 0 && self.video.wait_next_complete(Duration::from_secs(1)).is_some() {}
                return;
            }
        }
    }

    /// Somme de ce que la calculatrice affiche vraiment, a comparer avec [`crate::image::somme`].
    pub fn somme(&mut self) -> Result<(u32, u32), Erreur> {
        // une reponse demandee par un client interrompu fausserait la verification
        while self.sommes.try_recv().is_ok() {}
        self.envoyer(codec::demander_somme())?;
        self.sommes.recv_timeout(DELAI).map_err(|_| Erreur::Muette)
    }

    /// Met la calculatrice en noir, quel que soit son contenu. A faire avant le premier [`Codeur::image`].
    pub fn noircir(&mut self) -> Result<Image, Erreur> {
        let noir = Image::noire();
        self.envoyer(Codeur::new(None, 5).image(&[1; PIXELS], noir.colonnes()).octets)?;
        Ok(noir)
    }

    /// Ecrit deux octets n'importe ou dans la calculatrice. Pour les registres de la dalle ; une mauvaise adresse la plante.
    pub fn ecrire_registre(&mut self, adresse: u32, v: [u8; 2]) -> Result<(), Erreur> {
        self.envoyer(codec::ecrire(adresse, v))
    }
}

impl Drop for Calculatrice {
    fn drop(&mut self) {
        self.vider();
        let _ = self.video.transfer_blocking(Buffer::from(codec::fermer_session(&self.bilan)), Duration::from_secs(1));
        self.ecoute.arret.store(true, Ordering::Relaxed);
        if let Some(l) = self.lecteur.take() {
            let _ = l.join();
        }
    }
}
