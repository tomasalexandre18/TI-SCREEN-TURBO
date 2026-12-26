//! Reduction par le processeur. Memes calculs entiers, memes arrondis que sur la carte graphique.
use crate::image::PIXELS;
use rayon::prelude::*;

/// Ou est chaque couleur dans un pixel de 4 octets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ordre {
    pub r: usize,
    pub v: usize,
    pub b: usize,
}

/// `pas` : octets d'une ligne a l'autre. Rend 320 colonnes de 240 pixels, ou rien si `src` est trop court.
pub fn reduire(src: &[u8], (l, h): (usize, usize), pas: usize, o: Ordre, proche: bool) -> Option<Vec<u16>> {
    if l == 0 || h == 0 || pas < l * 4 || src.len() < pas * (h - 1) + l * 4 {
        return None;
    }
    let bornes = |p: usize, n: usize, sur: usize| { let a = p * n / sur; (a, ((p + 1) * n / sur).max(a + 1)) };
    let colonnes: Vec<_> = (0..320).map(|x| bornes(x, l, 320)).collect();
    // ligne par ligne, comme l'image est rangee en memoire
    let lignes: Vec<[u16; 320]> = (0..240).into_par_iter().with_min_len(30).map(|y| {
        let (haut, bas) = bornes(y, h, 240);
        let mut s = [[0u32; 3]; 320];
        for j in haut..if proche { haut + 1 } else { bas } {
            let ligne = &src[j * pas..][..l * 4];
            for (s, &(a, b)) in s.iter_mut().zip(&colonnes) {
                for p in ligne[a * 4..if proche { a + 1 } else { b } * 4].chunks_exact(4) {
                    *s = [s[0] + p[o.r] as u32, s[1] + p[o.v] as u32, s[2] + p[o.b] as u32];
                }
            }
        }
        let mut sortie = [0; 320];
        for ((d, s), &(a, b)) in sortie.iter_mut().zip(&s).zip(&colonnes) {
            let n = if proche { 1 } else { ((b - a) * (bas - haut)) as u32 };
            let [r, v, b] = [(s[0], 31), (s[1], 63), (s[2], 31)].map(|(c, m)| ((c + n / 2) / n * m + 127) / 255);
            *d = (r << 11 | v << 5 | b) as u16;
        }
        sortie
    }).collect();
    let mut im = vec![0; PIXELS];
    for (x, colonne) in im.chunks_exact_mut(240).enumerate() {
        for (p, l) in colonne.iter_mut().zip(&lignes) {
            *p = l[x];
        }
    }
    Some(im)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BGRX: Ordre = Ordre { r: 2, v: 1, b: 0 };

    #[test]
    fn exact() {
        let mut g = 1u32;
        for (l, h, pas, proche) in [(960, 720, 3840, false), (1920, 1080, 7744, false), (2560, 1440, 10240, true), (200, 100, 800, false)] {
            let src: Vec<u8> = (0..pas * h).map(|_| { g = g.wrapping_mul(1664525).wrapping_add(1013904223); (g >> 24) as u8 }).collect();
            let im = reduire(&src, (l, h), pas, BGRX, proche).unwrap();
            for (x, y) in [(0, 0), (319, 239), (7, 200), (160, 3)] {
                let (a, b) = ((x * l / 320, y * h / 240), ((x + 1) * l / 320, (y + 1) * h / 240));
                let b = if proche { (a.0 + 1, a.1 + 1) } else { (b.0.max(a.0 + 1), b.1.max(a.1 + 1)) };
                let n = ((b.0 - a.0) * (b.1 - a.1)) as u32;
                let c = [2, 1, 0].map(|k| ((a.1..b.1).flat_map(|j| (a.0..b.0).map(move |i| (i, j))).map(|(i, j)| src[j * pas + i * 4 + k] as u32).sum::<u32>() + n / 2) / n);
                let attendu = (c[0] * 31 + 127) / 255 << 11 | (c[1] * 63 + 127) / 255 << 5 | (c[2] * 31 + 127) / 255;
                assert_eq!(im[x * 240 + y] as u32, attendu, "{l}x{h} {x},{y}");
            }
        }
        assert_eq!(reduire(&[0; 100], (960, 720), 3840, BGRX, false), None);
    }
}
