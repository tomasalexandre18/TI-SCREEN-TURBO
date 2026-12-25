//! L'image de la calculatrice : 320x240, 16 bits par pixel (RGB565).
use crate::couleurs::{ecart, rvb};

/// Hauteur visible. La dalle balaie par colonnes : une "ligne" de memoire est une colonne de l'ecran.
pub const LARG: usize = 240;
/// Largeur visible : nombre de colonnes.
pub const HAUT: usize = 320;
pub const PIXELS: usize = LARG * HAUT;

/// Image complete, rangee comme la dalle la lit : 320 colonnes de 240 pixels, de haut en bas.
#[derive(Clone, PartialEq, Eq)]
pub struct Image(Vec<u16>);

impl Image {
    pub const LARGEUR: usize = HAUT;
    pub const HAUTEUR: usize = LARG;

    pub fn unie(couleur: u16) -> Self {
        Self(vec![couleur; PIXELS])
    }

    pub fn noire() -> Self {
        Self::unie(0)
    }

    /// Couleur de chaque pixel, `x` de 0 a 319 et `y` de 0 a 239.
    pub fn dessiner(mut f: impl FnMut(usize, usize) -> u16) -> Self {
        Self((0..PIXELS).map(|i| f(i / LARG, i % LARG)).collect())
    }

    /// Image RGBA de n'importe quelle taille, etiree en 320x240 avec une moyenne. L'opacite est ignoree.
    ///
    /// Panique si `rgba` ne fait pas `4 * largeur * hauteur` octets, ou si l'image est vide.
    pub fn depuis_rgba(rgba: &[u8], largeur: usize, hauteur: usize) -> Self {
        Self(reduire(rgba, largeur, hauteur, false))
    }

    /// Pixels deja ranges en colonnes ; `None` s'il n'y en a pas 320 x 240.
    pub fn depuis_colonnes(pixels: Vec<u16>) -> Option<Self> {
        (pixels.len() == PIXELS).then_some(Self(pixels))
    }

    pub fn colonnes(&self) -> &[u16] {
        &self.0
    }

    pub fn colonnes_mut(&mut self) -> &mut [u16] {
        &mut self.0
    }

    pub fn pixel(&self, x: usize, y: usize) -> u16 {
        assert!(x < HAUT && y < LARG);
        self.0[x * LARG + y]
    }

    pub fn poser(&mut self, x: usize, y: usize, couleur: u16) {
        assert!(x < HAUT && y < LARG);
        self.0[x * LARG + y] = couleur;
    }
}

/// Rouge, vert et bleu de 0 a 255 vers RGB565.
pub const fn couleur(r: u8, v: u8, b: u8) -> u16 {
    const fn c(x: u8, maxi: u32) -> u16 {
        ((x as u32 * maxi + 127) / 255) as u16
    }
    c(r, 31) << 11 | c(v, 63) << 5 | c(b, 31)
}

/// Memes calculs entiers que la carte graphique (`gpu.rs`), qui sert de version rapide.
pub(crate) fn reduire(rgba: &[u8], l: usize, h: usize, proche: bool) -> Vec<u16> {
    assert!(l > 0 && h > 0 && rgba.len() == 4 * l * h, "image de {} octets annoncee en {l}x{h}", rgba.len());
    let mut im = Vec::with_capacity(PIXELS);
    for x in 0..HAUT {
        let (x0, x1) = (x * l / HAUT, ((x + 1) * l / HAUT).max(x * l / HAUT + 1));
        for y in 0..LARG {
            let (y0, y1) = (y * h / LARG, ((y + 1) * h / LARG).max(y * h / LARG + 1));
            let (x1, y1) = if proche { (x0 + 1, y0 + 1) } else { (x1, y1) };
            let mut s = [0u32; 3];
            for v in y0..y1 {
                for p in rgba[4 * (v * l + x0)..4 * (v * l + x1)].chunks_exact(4) {
                    s.iter_mut().zip(p).for_each(|(s, &c)| *s += c as u32);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let [r, v, b] = s.map(|s| ((s + n / 2) / n) as u8);
            im.push(couleur(r, v, b));
        }
    }
    im
}

/// Meme somme que la calculatrice.
pub fn somme(image: &[u16]) -> (u32, u32) {
    let (mut a, mut b) = (0u32, 0u32);
    for o in image.iter().flat_map(|p| p.to_le_bytes()) {
        a = (a + o as u32) & 0xFFFFFF;
        b = (b + a) & 0xFFFFFF;
    }
    (a, b)
}

/// Fidelite en dB, 60 au plus (identiques).
pub fn psnr(a: &[u16], b: &[u16]) -> f64 {
    let e: i64 = a.iter().zip(b).map(|(&a, &b)| ecart(rvb(a), rvb(b)) as i64).sum();
    let e = e as f64 * 16. / 10. / PIXELS as f64;
    if e == 0. { 60. } else { (10. * (65025. / e).log10()).min(60.) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation() {
        // 2x1 : rouge a gauche, bleu a droite
        let im = Image::depuis_rgba(&[255, 0, 0, 255, 0, 0, 255, 255], 2, 1);
        assert_eq!((im.pixel(0, 0), im.pixel(159, 239), im.pixel(160, 0), im.pixel(319, 239)), (0xF800, 0xF800, 0x001F, 0x001F));
        let mut d = Image::dessiner(|x, y| (x * 240 + y) as u16);
        assert_eq!((d.pixel(3, 5), d.colonnes()[725]), (725, 725));
        d.poser(3, 5, 9);
        assert_eq!(d.pixel(3, 5), 9);
        assert!(Image::depuis_colonnes(vec![0; 10]).is_none());
        assert_eq!((couleur(255, 255, 255), couleur(0, 255, 0)), (0xFFFF, 0x07E0));
    }
}
