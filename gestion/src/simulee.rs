//! Une calculatrice simulee, et les essais du protocole contre elle.
use crate::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Memoire {
    fichiers: Vec<Fichier>,
    libre: u64,
    /// le cable est retire apres tant d'ecritures
    coupure: Option<usize>,
    ecritures: usize,
    vides: usize,
}

struct Simulee {
    m: Arc<Mutex<Memoire>>,
    sortie: VecDeque<Vec<u8>>,
    message: Vec<u8>,
    annonce: Option<Fichier>,
}

fn paquet(t: u8, d: &[u8]) -> Vec<u8> {
    [&(d.len() as u32).to_be_bytes()[..], &[t], d].concat()
}

impl Simulee {
    fn repondre(&mut self, genre: u16, d: &[u8]) {
        let tout = [&(d.len() as u32).to_be_bytes()[..], &genre.to_be_bytes(), d].concat();
        let n = tout.len().div_ceil(250);
        for (i, m) in tout.chunks(250).enumerate() {
            self.sortie.push_back(paquet(if i + 1 == n { 4 } else { 3 }, m));
        }
    }

    fn entete(f: &Fichier) -> Vec<u8> {
        let mut d = vec![0, f.nom.len() as u8];
        d.extend(&f.nom);
        d.extend([0, 0, 4, 0, 1, 0, 0, 4]);
        d.extend((f.contenu.len() as u32).to_be_bytes());
        d.extend([0, 2, 0, 0, 4, 0xF0, 0x0F, 0, f.genre, 0, 3, 0, 0, 1, f.archive as u8, 0, 8, 0, 0, 4, 0, 0, 0, f.version]);
        d
    }

    fn traiter(&mut self) {
        let tout = std::mem::take(&mut self.message);
        let (genre, d) = (u16::from_be_bytes([tout[4], tout[5]]), &tout[6..]);
        let nom = |d: &[u8]| d[2..2 + d[1] as usize].to_vec();
        let m = self.m.clone();
        let mut m = m.lock().unwrap();
        match genre {
            0x01 => {
                self.repondre(0xBB00, &1000u32.to_be_bytes());
                self.repondre(0x12, &[0, 0, 7, 0xD0]);
            }
            0x07 => {
                let mut r = d[..2].to_vec();
                for n in d[2..].chunks(2) {
                    let v = match n[1] {
                        0x01 => vec![0, 0, 0, 0x13],
                        0x02 => b"TI-83 Premium CE".to_vec(),
                        0x03 => vec![1, 2, 3, 4, 5],
                        0x0B => vec![0, 5, 8, 0],
                        0x22 => vec![0x34; 153600],
                        _ => m.libre.to_be_bytes().to_vec(),
                    };
                    r.extend([n[0], n[1], 0]);
                    r.extend((v.len() as u16).to_be_bytes());
                    r.extend(v);
                }
                self.repondre(0x08, &r);
            }
            0x09 => {
                for f in &m.fichiers {
                    self.repondre(0x0A, &Self::entete(f));
                }
                self.repondre(0xDD00, &[]);
            }
            0x0B => {
                let a = &d[3 + d[1] as usize..];
                self.annonce = Some(Fichier { nom: nom(d), genre: a[14], archive: a[19] != 0, version: a[27], contenu: vec![] });
                self.repondre(0xAA00, &[1]);
            }
            0x0C => match m.fichiers.iter().find(|f| f.nom == nom(d)) {
                Some(f) => {
                    self.repondre(0x0A, &Self::entete(f));
                    self.repondre(0x0D, &f.contenu);
                }
                None => self.repondre(0xEE00, &[0, 6]),
            },
            0x0D => {
                let f = Fichier { contenu: d.to_vec(), ..self.annonce.take().unwrap() };
                m.fichiers.retain(|g| g.nom != f.nom);
                m.fichiers.push(f);
                self.repondre(0xAA00, &[1]);
            }
            0x10 => {
                let avant = m.fichiers.len();
                m.fichiers.retain(|f| f.nom != nom(d));
                if m.fichiers.len() < avant { self.repondre(0xAA00, &[1]) } else { self.repondre(0xEE00, &[0, 6]) }
            }
            0xDD00 => {}
            g => panic!("message {g:04X}"),
        }
    }
}

impl Lien for Simulee {
    fn lire(&mut self, _: Duration) -> Result<Vec<u8>, Erreur> {
        let mut p = self.sortie.pop_front().ok_or(Erreur::Muette)?;
        // l'USB coupe les paquets ou il veut
        if p.len() > 64 {
            self.sortie.push_front(p.split_off(64));
        }
        Ok(p)
    }

    fn ecrire(&mut self, d: &[u8], _: Duration) -> Result<(), Erreur> {
        let mut m = self.m.lock().unwrap();
        m.ecritures += 1;
        if m.coupure.is_some_and(|c| m.ecritures > c) {
            return Err(Erreur::Absente);
        }
        if d.is_empty() {
            m.vides += 1;
            return Ok(());
        }
        drop(m);
        assert_eq!(d.len(), 5 + u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as usize);
        match d[4] {
            1 => self.sortie.push_back(paquet(2, &250u32.to_be_bytes())),
            2 | 5 => {}
            t => {
                self.message.extend(&d[5..]);
                // la vraie renegocie parfois avant d'accuser reception
                self.sortie.push_back(paquet(1, &1024u32.to_be_bytes()));
                self.sortie.push_back(paquet(5, &[0xE0, 0]));
                if t == 4 {
                    self.traiter();
                }
            }
        }
        Ok(())
    }
}

fn simulee() -> (Calculatrice, Arc<Mutex<Memoire>>) {
    let m = Arc::new(Mutex::new(Memoire { libre: 100_000, ..Default::default() }));
    (ouvrir(&m).unwrap(), m)
}

fn ouvrir(m: &Arc<Mutex<Memoire>>) -> Result<Calculatrice, Erreur> {
    Calculatrice::sur(Simulee { m: m.clone(), sortie: VecDeque::new(), message: vec![], annonce: None })
}

fn fichier(n: usize) -> Fichier {
    Fichier { nom: b"ESSAI".to_vec(), genre: Fichier::APPVAR, version: 3, archive: true, contenu: (0..n).map(|i| (i * 7) as u8).collect() }
}

#[test]
fn informations() {
    let i = simulee().0.infos().unwrap();
    assert_eq!((i.ce, &i.modele[..], i.os.to_string(), i.identifiant.len(), i.ram_libre), (true, "TI-83 Premium CE", "5.8.0".into(), 5, 100_000));
}

#[test]
fn aller_retour_de_toutes_les_tailles() {
    let (mut c, m) = simulee();
    for n in 1..600 {
        let f = fichier(n);
        c.envoyer(&f, true).unwrap();
        assert_eq!(c.recevoir(&f.nom, f.genre).unwrap(), Some(f));
    }
    assert!(m.lock().unwrap().vides > 0);
}

#[test]
fn presences() {
    let (mut c, _) = simulee();
    let f = fichier(900);
    assert_eq!(c.presence(&f), Ok(Presence::Absent));
    c.envoyer(&f, false).unwrap();
    assert_eq!(c.presence(&f), Ok(Presence::EnRam));
    c.envoyer(&f, true).unwrap();
    assert_eq!(c.presence(&f), Ok(Presence::AJour));
    assert_eq!(c.presence(&fichier(901)), Ok(Presence::Different));
    assert_eq!(c.liste().unwrap(), [Entree { nom: f.nom.clone(), genre: f.genre, taille: 900, archive: true, version: 3 }]);
    assert_eq!((c.supprimer(&f.nom, f.genre), c.supprimer(&f.nom, f.genre)), (Ok(true), Ok(false)));
    assert_eq!(c.capture().unwrap().len(), 320 * 240);
}

#[test]
fn memoire_pleine() {
    let (mut c, m) = simulee();
    m.lock().unwrap().libre = 500;
    assert_eq!(c.envoyer(&fichier(500), true), Err(Erreur::Pleine(500, 500)));
    assert!(m.lock().unwrap().fichiers.is_empty());
}

/// Quel que soit le moment ou le cable est retire : une erreur claire, et tout remarche ensuite.
#[test]
fn cable_retire() {
    let total = {
        let (mut c, m) = simulee();
        c.envoyer(&fichier(900), true).unwrap();
        m.lock().unwrap().ecritures
    };
    for n in 0..total {
        let m = Arc::new(Mutex::new(Memoire { libre: 100_000, coupure: Some(n), ..Default::default() }));
        assert_eq!(ouvrir(&m).and_then(|mut c| c.envoyer(&fichier(900), true)), Err(Erreur::Absente));
        m.lock().unwrap().coupure = None;
        assert_eq!(ouvrir(&m).and_then(|mut c| c.envoyer(&fichier(900), true)), Ok(()));
    }
}
