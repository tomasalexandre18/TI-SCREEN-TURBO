//! Le protocole USB du systeme de TI (« DUSB ») : des messages coupes en paquets, chacun avec accuse de reception.
use crate::{Erreur, Fichier, usb::Pilote};
use std::fmt;
use std::time::Duration;

type R<T> = Result<T, Erreur>;

const DELAI: Duration = Duration::from_secs(4);
/// ecrire en archive peut obliger la calculatrice a faire le menage dans sa memoire
const DELAI_ECRITURE: Duration = Duration::from_secs(20);

// paquets
const DEMANDE_TAILLE: u8 = 1;
const TAILLE: u8 = 2;
const MORCEAU: u8 = 3;
const DERNIER: u8 = 4;
const ACCUSE: u8 = 5;

// messages
const MODE: u16 = 0x01;
const LIRE_PARAMETRES: u16 = 0x07;
const LISTER: u16 = 0x09;
const ENTETE: u16 = 0x0A;
const ANNONCER: u16 = 0x0B;
const DEMANDER: u16 = 0x0C;
const CONTENU: u16 = 0x0D;
const SUPPRIMER: u16 = 0x10;
const FAIT: u16 = 0xAA00;
const PATIENTER: u16 = 0xBB00;
const FIN: u16 = 0xDD00;
const REFUS: u16 = 0xEE00;

const INTROUVABLE: u16 = 6;

/// Transport des octets : le pilote de TI, ou autre chose pour les essais.
pub trait Lien: Send {
    /// Ce qui arrive, 1024 octets au plus.
    fn lire(&mut self, delai: Duration) -> R<Vec<u8>>;
    fn ecrire(&mut self, octets: &[u8], delai: Duration) -> R<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub majeur: u8,
    pub mineur: u8,
    pub correctif: u8,
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.majeur, self.mineur, self.correctif)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Infos {
    pub modele: String,
    /// TI-83 Premium CE ou 84 Plus CE
    pub ce: bool,
    pub os: Version,
    /// propre a chaque calculatrice, toujours le meme
    pub identifiant: Vec<u8>,
    pub ram_libre: u64,
    pub archive_libre: u64,
}

/// Une ligne de [`Calculatrice::liste`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub nom: Vec<u8>,
    pub genre: u8,
    pub taille: u32,
    pub archive: bool,
    pub version: u8,
}

/// Un fichier compare a celui de la calculatrice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Absent,
    /// le meme nom, un autre contenu
    Different,
    /// bon contenu, mais en RAM : un reset l'efface
    EnRam,
    AJour,
}

/// Une session avec la calculatrice. Apres une erreur autre que [`Erreur::Refus`], [`Erreur::Pleine`] ou
/// [`Erreur::Fichier`], en ouvrir une autre.
pub struct Calculatrice {
    lien: Box<dyn Lien>,
    recu: Vec<u8>,
    paquet: usize,
}

/// Lecture d'un message, sans jamais sortir de ses bornes.
struct Lecteur<'a>(&'a [u8]);

impl<'a> Lecteur<'a> {
    fn prendre(&mut self, n: usize) -> R<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(|| Erreur::Protocole("message trop court".into()))?;
        self.0 = b;
        Ok(a)
    }
    fn nombre(&mut self, n: usize) -> R<u64> {
        Ok(self.prendre(n)?.iter().fold(0, |t, &o| t << 8 | o as u64))
    }
    /// longueur, octets, zero final ; rien d'autre que la longueur si c'est vide
    fn texte(&mut self) -> R<&'a [u8]> {
        let n = self.nombre(1)? as usize;
        let t = self.prendre(n)?;
        if n > 0 {
            self.prendre(1)?;
        }
        Ok(t)
    }
    /// numero, absent ou pas, longueur, octets
    fn attribut(&mut self) -> R<(u16, Option<&'a [u8]>)> {
        let numero = self.nombre(2)? as u16;
        if self.nombre(1)? != 0 {
            return Ok((numero, None));
        }
        let n = self.nombre(2)? as usize;
        Ok((numero, Some(self.prendre(n)?)))
    }
    fn entree(&mut self) -> R<Entree> {
        self.texte()?;
        let nom = self.texte()?.to_vec();
        let mut e = Entree { nom, genre: 0, taille: 0, archive: false, version: 0 };
        for _ in 0..self.nombre(2)? {
            match self.attribut()? {
                (1, Some(v)) => e.taille = Lecteur(v).nombre(4)? as u32,
                (2 | 0x11, Some(&[.., g])) => e.genre = g,
                (3, Some(&[a, ..])) => e.archive = a != 0,
                (8, Some(&[.., v])) => e.version = v,
                _ => {}
            }
        }
        Ok(e)
    }
}

/// dossier vide, nom, zero final
fn nommer(nom: &[u8]) -> R<Vec<u8>> {
    if nom.is_empty() || nom.len() > 8 {
        return Err(Erreur::Fichier("nom de 1 a 8 octets"));
    }
    Ok([&[0, nom.len() as u8], nom, &[0]].concat())
}

fn attributs(liste: &[(u16, &[u8])]) -> Vec<u8> {
    let mut d = (liste.len() as u16).to_be_bytes().to_vec();
    for (n, v) in liste {
        d.extend(n.to_be_bytes());
        d.extend((v.len() as u16).to_be_bytes());
        d.extend(*v);
    }
    d
}

impl Calculatrice {
    /// `chemin` vient de [`crate::chercher`].
    pub fn ouvrir(chemin: &str) -> R<Self> {
        Self::sur(Pilote::ouvrir(chemin)?)
    }

    /// Sur un autre transport que le pilote de TI.
    pub fn sur(lien: impl Lien + 'static) -> R<Self> {
        let mut c = Self { lien: Box::new(lien), recu: vec![], paquet: 0 };
        c.ecrire_paquet(DEMANDE_TAILLE, &1024u32.to_be_bytes())?;
        let (t, d) = c.lire_paquet(DELAI)?;
        if t != TAILLE {
            return Err(Erreur::Protocole(format!("paquet {t} au lieu de la taille")));
        }
        c.paquet = (Lecteur(&d).nombre(4)? as usize).min(1018);
        if c.paquet == 0 {
            return Err(Erreur::Protocole("taille de paquet nulle".into()));
        }
        c.envoyer_message(MODE, &[0, 3, 0, 1, 0, 0, 0, 0, 0x07, 0xD0])?;
        c.attendre(0x12, DELAI)?;
        Ok(c)
    }

    pub fn infos(&mut self) -> R<Infos> {
        let p = self.parametres(&[0x01, 0x02, 0x03, 0x0B, 0x0E, 0x11])?;
        let lire = |i: usize| p[i].as_deref().ok_or_else(|| Erreur::Protocole("information absente".into()));
        let mut os = Lecteur(lire(3)?);
        os.prendre(1)?;
        Ok(Infos {
            ce: Lecteur(lire(0)?).nombre(4)? == 0x13,
            modele: String::from_utf8_lossy(lire(1)?).trim_end_matches('\0').into(),
            identifiant: lire(2)?.to_vec(),
            os: Version { majeur: os.nombre(1)? as u8, mineur: os.nombre(1)? as u8, correctif: os.nombre(1)? as u8 },
            ram_libre: Lecteur(lire(4)?).nombre(8)?,
            archive_libre: Lecteur(lire(5)?).nombre(8)?,
        })
    }

    /// Un fichier de la calculatrice, ou `None` s'il n'y est pas.
    pub fn recevoir(&mut self, nom: &[u8], genre: u8) -> R<Option<Fichier>> {
        let mut d = nommer(nom)?;
        d.extend([1, 0xFF, 0xFF, 0xFF, 0xFF, 0, 3, 0, 1, 0, 3, 0, 8]);
        d.extend(attributs(&[(0x11, &[0xF0, 0x0F, 0, genre])]));
        d.extend([0, 0]);
        self.envoyer_message(DEMANDER, &d)?;
        let e = match self.attendre(ENTETE, DELAI) {
            Err(Erreur::Refus(INTROUVABLE)) => return Ok(None),
            r => Lecteur(&r?).entree()?,
        };
        let contenu = self.attendre(CONTENU, DELAI)?;
        Ok(Some(Fichier { nom: e.nom, genre, version: e.version, archive: e.archive, contenu }))
    }

    /// Compare un fichier a celui de la calculatrice, en le relisant en entier.
    pub fn presence(&mut self, f: &Fichier) -> R<Presence> {
        Ok(match self.recevoir(&f.nom, f.genre)? {
            None => Presence::Absent,
            Some(la) if la.contenu != f.contenu => Presence::Different,
            Some(la) if !la.archive => Presence::EnRam,
            Some(_) => Presence::AJour,
        })
    }

    /// Envoie un fichier et remplace celui du meme nom. En RAM si `archive` est faux : un reset l'effacera.
    pub fn envoyer(&mut self, f: &Fichier, archive: bool) -> R<()> {
        let place = self.parametres(&[if archive { 0x11 } else { 0x0E }])?;
        let (taille, libre) = (f.contenu.len() as u64, Lecteur(place[0].as_deref().unwrap_or(&[])).nombre(8)?);
        // le nom et l'entete prennent quelques octets en plus
        if taille + 32 > libre {
            return Err(Erreur::Pleine(taille, libre));
        }
        let mut d = nommer(&f.nom)?;
        d.extend((taille as u32).to_be_bytes());
        d.push(1);
        d.extend(attributs(&[(2, &[0xF0, 0x0F, 0, f.genre]), (3, &[archive as u8]), (8, &[0, 0, 0, f.version])]));
        self.envoyer_message(ANNONCER, &d)?;
        self.attendre(FAIT, DELAI_ECRITURE)?;
        self.envoyer_message(CONTENU, &f.contenu)?;
        self.attendre(FAIT, DELAI_ECRITURE)?;
        self.envoyer_message(FIN, &[])
    }

    /// Supprime pour de bon. Faux si le fichier n'y etait pas.
    pub fn supprimer(&mut self, nom: &[u8], genre: u8) -> R<bool> {
        let mut d = nommer(nom)?;
        d.extend(attributs(&[(0x11, &[0xF0, 0x0F, 0, genre])]));
        d.extend([1, 0, 0, 0, 0]);
        self.envoyer_message(SUPPRIMER, &d)?;
        match self.attendre(FAIT, DELAI_ECRITURE) {
            Err(Erreur::Refus(INTROUVABLE)) => Ok(false),
            r => r.map(|_| true),
        }
    }

    /// Tout ce que contient la calculatrice, en une seconde environ. **Ferme le menu ouvert** : ne pas s'en servir en
    /// arriere-plan.
    pub fn liste(&mut self) -> R<Vec<Entree>> {
        self.envoyer_message(LISTER, &[0, 0, 0, 4, 0, 1, 0, 2, 0, 3, 0, 8, 0, 1, 0, 1, 0, 1, 1])?;
        let mut tout = vec![];
        loop {
            match self.message(DELAI)? {
                (FIN, _) => return Ok(tout),
                (ENTETE, d) => tout.push(Lecteur(&d).entree()?),
                (t, _) => return Err(Erreur::Protocole(format!("message {t:04X} dans la liste"))),
            }
        }
    }

    /// L'ecran, 320x240 en RVB 5-6-5, ligne par ligne. Environ 1,4 seconde.
    pub fn capture(&mut self) -> R<Vec<u16>> {
        let p = self.parametres(&[0x22])?;
        let d = p[0].as_deref().filter(|d| d.len() >= 153600).ok_or_else(|| Erreur::Protocole("capture trop courte".into()))?;
        Ok(d[..153600].chunks_exact(2).map(|o| u16::from_le_bytes([o[0], o[1]])).collect())
    }

    fn parametres(&mut self, numeros: &[u16]) -> R<Vec<Option<Vec<u8>>>> {
        let mut d = (numeros.len() as u16).to_be_bytes().to_vec();
        d.extend(numeros.iter().flat_map(|n| n.to_be_bytes()));
        self.envoyer_message(LIRE_PARAMETRES, &d)?;
        let r = self.attendre(0x08, DELAI)?;
        let mut l = Lecteur(&r);
        l.prendre(2)?;
        // la longueur annoncee deborde de ses 16 bits pour la capture
        if let [0x22] = numeros {
            l.prendre(5)?;
            return Ok(vec![Some(l.0.to_vec())]);
        }
        numeros.iter().map(|&n| match l.attribut()? {
            (m, v) if m == n => Ok(v.map(<[u8]>::to_vec)),
            (m, _) => Err(Erreur::Protocole(format!("parametre {m:04X} au lieu de {n:04X}"))),
        }).collect()
    }

    fn attendre(&mut self, voulu: u16, delai: Duration) -> R<Vec<u8>> {
        match self.message(delai)? {
            (t, d) if t == voulu => Ok(d),
            (t, _) => Err(Erreur::Protocole(format!("message {t:04X} au lieu de {voulu:04X}"))),
        }
    }

    /// Le prochain message. Les refus deviennent des erreurs.
    fn message(&mut self, delai: Duration) -> R<(u16, Vec<u8>)> {
        loop {
            let mut tout = vec![];
            loop {
                let (t, d) = self.lire_paquet(delai)?;
                match t {
                    DEMANDE_TAILLE => self.accorder(&d)?,
                    MORCEAU | DERNIER => {
                        tout.extend(d);
                        self.ecrire_paquet(ACCUSE, &[0xE0, 0])?;
                        if t == DERNIER {
                            break;
                        }
                    }
                    _ => return Err(Erreur::Protocole(format!("paquet {t} au lieu de donnees"))),
                }
            }
            let mut l = Lecteur(&tout);
            let (n, genre) = (l.nombre(4)? as usize, l.nombre(2)? as u16);
            match genre {
                // elle demande un delai, en microsecondes
                PATIENTER => std::thread::sleep(Duration::from_micros(l.nombre(4).unwrap_or(100_000).min(3_000_000))),
                REFUS => return Err(Erreur::Refus(l.nombre(2)? as u16)),
                _ if l.0.len() != n => return Err(Erreur::Protocole(format!("{} octets sur {n}", l.0.len()))),
                _ => return Ok((genre, l.0.to_vec())),
            }
        }
    }

    fn envoyer_message(&mut self, genre: u16, d: &[u8]) -> R<()> {
        let tout = [&(d.len() as u32).to_be_bytes()[..], &genre.to_be_bytes(), d].concat();
        let mut reste = &tout[..];
        while !reste.is_empty() {
            let (m, r) = reste.split_at(self.paquet.min(reste.len()));
            reste = r;
            self.ecrire_paquet(if r.is_empty() { DERNIER } else { MORCEAU }, m)?;
            loop {
                match self.lire_paquet(DELAI)? {
                    (ACCUSE, _) => break,
                    (DEMANDE_TAILLE, d) => self.accorder(&d)?,
                    (t, _) => return Err(Erreur::Protocole(format!("paquet {t} au lieu d'un accuse"))),
                }
            }
        }
        Ok(())
    }

    /// La calculatrice peut renegocier la taille des paquets a tout moment.
    fn accorder(&mut self, d: &[u8]) -> R<()> {
        let n = Lecteur(d).nombre(4)?.min(1018) as u32;
        self.ecrire_paquet(TAILLE, &n.to_be_bytes())
    }

    fn ecrire_paquet(&mut self, genre: u8, d: &[u8]) -> R<()> {
        let p = [&(d.len() as u32).to_be_bytes()[..], &[genre], d].concat();
        self.lien.ecrire(&p, DELAI)?;
        // un envoi multiple de 64 octets n'a pas de fin visible en USB : un paquet vide la marque
        if genre == DERNIER && p.len() % 64 == 0 {
            self.lien.ecrire(&[], DELAI)?;
        }
        Ok(())
    }

    fn lire_paquet(&mut self, delai: Duration) -> R<(u8, Vec<u8>)> {
        self.remplir(5, delai)?;
        let n = u32::from_be_bytes([self.recu[0], self.recu[1], self.recu[2], self.recu[3]]) as usize;
        if n > 1023 {
            return Err(Erreur::Protocole(format!("paquet de {n} octets")));
        }
        self.remplir(5 + n, delai)?;
        let p: Vec<u8> = self.recu.drain(..5 + n).collect();
        Ok((p[4], p[5..].to_vec()))
    }

    fn remplir(&mut self, n: usize, delai: Duration) -> R<()> {
        while self.recu.len() < n {
            let d = self.lien.lire(delai)?;
            self.recu.extend(d);
        }
        Ok(())
    }
}
