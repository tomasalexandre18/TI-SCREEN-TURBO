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
    /// Une petite calculatrice, dont l'ecran porte la couleur de l'etat : `n` x `n` pixels, bleu vert rouge opacite.
    pub fn dessiner(self, n: i32) -> Vec<u8> {
        let ecran = match self {
            Icone::Grise => [0x6F, 0x78, 0x83],
            Icone::Prete | Icone::Point => [0x3A, 0xA0, 0xE0],
            Icone::Direct => [0xFF, 0x7A, 0x1A],
            Icone::Arretee => [0xF4, 0xF7, 0xFA],
        };
        // couleur d'un point de la figure, de 0 a 1 ; rien = transparent
        let point = |x: f32, y: f32| -> Option<[u8; 3]> {
            if self == Icone::Point && (x - 0.80).hypot(y - 0.20) < 0.20 {
                return Some([0xE5, 0x39, 0x35]);
            }
            if !(0.16..0.84).contains(&x) || !(0.02..0.98).contains(&y) {
                return None;
            }
            let touche = |a: f32| ((a * 1.0) % 0.22) < 0.13;
            if (0.24..0.76).contains(&x) && (0.11..0.52).contains(&y) {
                if self == Icone::Arretee && ((0.38..0.46).contains(&x) || (0.54..0.62).contains(&x)) && (0.2..0.43).contains(&y) {
                    return Some([0x24, 0x28, 0x2E]);
                }
                return Some(ecran);
            }
            if (0.25..0.77).contains(&x) && (0.61..0.93).contains(&y) && touche(x - 0.25) && touche(y - 0.61) {
                return Some([0xD5, 0xDB, 0xE1]);
            }
            Some([0x33, 0x39, 0x41])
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
