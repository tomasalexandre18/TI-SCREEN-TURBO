//! Calculatrice simulee, pour les tests : meme decodage, meme memoire.
use crate::codec::{BLOC, NV};
use crate::image::{LARG as L, PIXELS, somme};

include!("adresses.rs");

/// Copie du decodeur de la calculatrice.
pub struct Ecran {
    /// de 0xD00000 a la fin de la memoire d'ecran
    vram: Vec<u8>,
    table: [[u8; 2]; 256],
    vecteurs: [i32; NV],
    curseur: usize,
    /// sommes demandees, pas encore rendues
    pub sommes: Vec<(u32, u32)>,
}
const ECRAN: usize = 0x40000;

impl Ecran {
    pub fn new() -> Self {
        Self { vram: vec![0; ECRAN + 2 * PIXELS], table: [[0; 2]; 256], vecteurs: [0; NV], curseur: ECRAN, sommes: vec![] }
    }

    /// Ce que l'app lit a la fin de chaque image : session ouverte, options, bilan.
    pub fn session(&self) -> (u8, u8, String) {
        let z = &self.vram[0xA800..0xA840];
        let t = &z[2..];
        (z[0], z[1], String::from_utf8(t[..t.iter().position(|&x| x == 0).unwrap()].to_vec()).unwrap())
    }

    pub fn lire(&mut self, octets: &[u8]) {
        assert_eq!(octets.len() % BLOC, 0);
        let nb = octets.len() / BLOC;
        for (k, b) in octets.chunks(BLOC).enumerate() {
            assert_eq!(b[0], (k + 1 < nb) as u8, "drapeau du bloc {k}");
            assert_eq!(b[BLOC - 1], 0);
            let mut i = 1;
            let mut lu = |n: usize| { i += n; &b[i - n..i] };
            loop {
                let a = lu(1)[0];
                let rang = |l: &[u8]| l.iter().position(|&x| x == a);
                let mut brut = 0;
                if a == 0 {
                    break;
                } else if a == A_SPECIAL {
                    match lu(1)[0] {
                        1 => {
                            let a = lu(3);
                            let a = u32::from_le_bytes([a[0], a[1], a[2], 0]);
                            if let Some(j) = A_VECTEUR.iter().position(|&v| v + 1 == a) {
                                let o = lu(5);
                                assert_eq!((o[0], o[4]), (A_COPIE[1], 0x18));
                                self.vecteurs[j] = i32::from_le_bytes([0, o[1], o[2], o[3]]) >> 8;
                                self.curseur = usize::MAX / 2;
                            } else {
                                self.curseur = a as usize - 0xD00000;
                            }
                        }
                        2 => break,
                        3 => {
                            self.sommes.push(somme(&self.image()));
                            break;
                        }
                        6 | 7 => { lu(3); }
                        5 => self.curseur = self.curseur - 4 * L + 2 * lu(1)[0] as usize,
                        4 => {
                            let (d, n) = (lu(1)[0] as usize, lu(1)[0] as usize);
                            for j in d..d + n {
                                self.table[j] = lu(2).try_into().unwrap();
                            }
                        }
                        x => panic!("special {x}"),
                    }
                } else if let Some(j) = rang(&A_COPIE) {
                    brut = 2 * j + 2;
                } else if a == A_COPIE_V {
                    brut = lu(1)[0] as usize;
                } else if let Some(j) = rang(&A_JOINT) {
                    self.curseur += 2 * lu(1)[0] as usize;
                    brut = 2 * j + 2;
                } else if a == A_JOINT_V {
                    brut = lu(1)[0] as usize;
                    self.curseur += 2 * lu(1)[0] as usize;
                } else if a == A_SAUT {
                    self.curseur += 2 * lu(1)[0] as usize;
                } else if a == A_RELANCE {
                } else if a >= A_SAUTS {
                    self.curseur += (A_SAUTS + 22 - a) as usize;
                } else if a == A_TABLE_V || a == A_TABLE_J {
                    if a == A_TABLE_J {
                        self.curseur += 2 * lu(1)[0] as usize;
                    }
                    let n = (250 - lu(1)[0] as usize) / 10;
                    for &q in lu(n) {
                        self.vram[self.curseur..self.curseur + 2].copy_from_slice(&self.table[q as usize]);
                        self.curseur += 2;
                    }
                } else if let Some(j) = rang(&A_MOUV) {
                    for _ in 0..lu(1)[0] {
                        self.vram[self.curseur] = self.vram[(self.curseur as i32 + self.vecteurs[j]) as usize];
                        self.curseur += 1;
                    }
                } else {
                    let n = match rang(&A_PLAGE) {
                        Some(j) => j + 2,
                        None if a == A_PLAGE_L => lu(1)[0] as usize / 2 + 1,
                        None => { assert_eq!(a, A_PLAGE_P); lu(1)[0] as usize }
                    };
                    let c: [u8; 2] = lu(2).try_into().unwrap();
                    if a == A_PLAGE_P {
                        assert_eq!(lu(1)[0], c[0]);
                    }
                    for _ in 0..n {
                        self.vram[self.curseur..self.curseur + 2].copy_from_slice(&c);
                        self.curseur += 2;
                    }
                }
                if brut > 0 {
                    self.vram[self.curseur..self.curseur + brut].copy_from_slice(lu(brut));
                    self.curseur += brut;
                }
            }
        }
    }
    pub fn image(&self) -> Vec<u16> {
        self.vram[ECRAN..].chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
    }
}
