//! Ce que montre et dit l'icone pres de l'horloge ; chaque systeme a la sienne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icone {
    Grise,
    Prete,
    Direct,
    Arretee,
    /// quelque chose a faire
    Point,
}

impl Icone {
    /// Le logo, dont le petit ecran montre l'etat : `n` x `n` pixels, bleu vert rouge opacite.
    pub fn dessiner(self, n: i32) -> Vec<u8> {
        const NUIT: [u8; 3] = [0x1B, 0x20, 0x30];
        const GRIS: [u8; 3] = [0x6F, 0x78, 0x83];
        const BLANC: [u8; 3] = [0xFF; 3];
        let (grand, petit, dedans) = match self {
            Icone::Grise => (GRIS, GRIS, NUIT),
            Icone::Prete | Icone::Point => ([0x2F, 0x6B, 0xFF], [0xFF, 0x7A, 0x1A], NUIT),
            Icone::Direct => ([0x2F, 0x6B, 0xFF], [0xFF, 0x7A, 0x1A], BLANC),
            Icone::Arretee => (GRIS, GRIS, BLANC),
        };
        // couleur d'un point de la figure, de 0 a 1 ; rien = transparent
        let point = |x: f32, y: f32| -> Option<[u8; 3]> {
            if self == Icone::Point && (x - 0.80).hypot(y - 0.20) < 0.20 {
                return Some([0xE5, 0x39, 0x35]);
            }
            let (x, y) = (x * 16., y * 16.);
            let dans = |a: f32, b: f32, c: f32, d: f32| (a..c).contains(&x) && (b..d).contains(&y);
            if dans(6., 6., 16., 15.) {
                let pause = self == Icone::Arretee && (dans(9., 9., 10., 12.) || dans(12., 9., 13., 12.));
                return Some(if pause { NUIT } else if dans(8., 8., 14., 13.) { dedans } else { petit });
            }
            if dans(5., 5., 16., 16.) || !dans(0., 1., 13., 10.) {
                return None;
            }
            Some(if dans(2., 3., 11., 8.) { NUIT } else { grand })
        };
        let mut bgra = vec![0u8; (n * n * 4) as usize];
        for (k, p) in bgra.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((k as i32 % n) as f32, (k as i32 / n) as f32);
            let essais = (0..16).filter_map(|e| point((x + (e % 4) as f32 / 4. + 0.125) / n as f32, (y + (e / 4) as f32 / 4. + 0.125) / n as f32));
            let (mut s, mut c) = ([0u32; 3], 0);
            for v in essais {
                c += 1;
                (0..3).for_each(|j| s[j] += v[j] as u32);
            }
            if c > 0 {
                p.copy_from_slice(&[(s[2] / c) as u8, (s[1] / c) as u8, (s[0] / c) as u8, (c * 255 / 16) as u8]);
            }
        }
        bgra
    }
}

pub enum Signal {
    Ouvrir,
    Basculer,
    Quitter,
    Verrou(bool),
    /// La session se ferme : il faut avoir fini au retour
    Fin,
}
