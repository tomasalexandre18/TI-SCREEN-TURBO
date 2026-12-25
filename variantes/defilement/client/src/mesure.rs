//! --mesure S : capture S secondes en memoire, puis estime ce que chaque compression ferait gagner.
use crate::flux::{Flux, HAUT, LARG, PIXELS, Table};
use crate::perte::Regleur;
use std::collections::HashMap;
use std::time::Duration;

const USB: f64 = 990_000.; // octets/s mesures en direct
const MHZ: f64 = 48e6;

#[derive(Clone, Copy, Default)]
struct Choix {
    tolerance: i32,
    table: bool,
    recopie: bool,
}

/// Garde le pixel deja affiche si l'ecart est au plus de `t` niveaux sur 32 (vert : 2t sur 64).
fn tolerer(avant: &[u16], im: &[u16], t: i32) -> Vec<u16> {
    let proche = |a: u16, b: u16| {
        let e = |d: u32, m: i32| ((a >> d) as i32 & m) - ((b >> d) as i32 & m);
        e(11, 31).abs() <= t && e(5, 63).abs() <= 2 * t && e(0, 31).abs() <= t
    };
    avant.iter().zip(im).map(|(&a, &b)| if proche(a, b) { a } else { b }).collect()
}

fn cle(p: &[u16]) -> usize {
    let v = p[0] as u64 | (p[1] as u64) << 16 | (p[2] as u64) << 32 | (p[3] as u64) << 48;
    (v.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 48) as usize
}

/// Listes des positions ou commence chaque suite de 4 pixels.
struct Index {
    tete: Vec<u32>,
    suivant: Vec<u32>,
}
impl Index {
    fn new() -> Self {
        Self { tete: vec![u32::MAX; 65536], suivant: vec![u32::MAX; PIXELS] }
    }
    fn ajouter(&mut self, im: &[u16], i: usize) {
        if i + 4 <= PIXELS {
            let k = cle(&im[i..]);
            self.suivant[i] = self.tete[k];
            self.tete[k] = i as u32;
        }
    }
}

/// Octets et cycles estimes pour passer de `avant` a `im`.
fn estimer(avant: &[u16], im: &[u16], c: Choix, table: &mut HashMap<u16, u32>) -> (usize, f64) {
    let mut plage = vec![1usize; PIXELS + 1];
    let mut pareil = vec![0usize; PIXELS + 1];
    for i in (0..PIXELS).rev() {
        if i + 1 < PIXELS && im[i] == im[i + 1] {
            plage[i] = plage[i + 1] + 1;
        }
        if avant[i] == im[i] {
            pareil[i] = pareil[i + 1] + 1;
        }
    }
    let (mut octets, mut ops, mut sortis, mut par_table) = (9usize, 2usize, 0usize, 0usize);
    if c.table {
        let mut n: HashMap<u16, u32> = HashMap::new();
        for i in 0..PIXELS {
            if avant[i] != im[i] && plage[i] < 3 {
                *n.entry(im[i]).or_default() += 1;
            }
        }
        for (k, v) in table.iter_mut() {
            *v = n.get(k).copied().unwrap_or(0);
        }
        let mut neufs: Vec<_> = n.into_iter().filter(|(k, v)| *v > 4 && !table.contains_key(k)).collect();
        neufs.sort_by_key(|x| (std::cmp::Reverse(x.1), x.0));
        let mut vieux: Vec<_> = table.iter().map(|(k, v)| (*v, *k)).collect();
        vieux.sort();
        let mut vieux = vieux.into_iter();
        for (k, v) in neufs {
            if table.len() >= 256 {
                match vieux.next() {
                    Some((u, a)) if v > u + 4 => drop(table.remove(&a)),
                    _ => break,
                }
            }
            table.insert(k, v);
            octets += 3;
            ops += 1;
        }
    }
    let mut ia = Index::new();
    let mut ii = Index::new();
    if c.recopie {
        (0..PIXELS).rev().for_each(|i| ia.ajouter(avant, i));
    }
    let mut indexe = 0;
    let mut decalage = 0isize;
    // plus longue recopie possible au pixel i : devant le curseur l'ancienne image, derriere la nouvelle
    let mut chercher = |i: usize, decalage: isize| -> (usize, isize) {
        if !c.recopie || i + 4 > PIXELS {
            return (0, 0);
        }
        while indexe < i {
            ii.ajouter(im, indexe);
            indexe += 1;
        }
        let long = |p: usize| {
            let s = if p < i { im } else { avant };
            (0..255.min(PIXELS - i.max(p))).take_while(|&k| s[p + k] == im[i + k]).count()
        };
        let mut mieux = (0, 0);
        let p = i as isize + decalage;
        if decalage != 0 && p >= 0 && (p as usize) < PIXELS {
            mieux = (long(p as usize), decalage);
        }
        let k = cle(&im[i..]);
        for ix in [&ii, &ia] {
            let (mut p, mut essais) = (ix.tete[k], 0);
            while p != u32::MAX && essais < 24 {
                let q = p as usize;
                if q != i && (q < i) == std::ptr::eq(ix, &ii) {
                    let n = long(q);
                    if n > mieux.0 {
                        mieux = (n, q as isize - i as isize);
                    }
                    essais += 1;
                }
                p = ix.suivant[q];
            }
        }
        mieux
    };
    let minimum = if c.table { 7 } else { 4 };
    let (mut i, mut curseur) = (0, 0);
    while i < PIXELS {
        if avant[i] == im[i] {
            i += pareil[i];
            continue;
        }
        if i != curseur {
            octets += if i - curseur < 256 { 2 } else { 6 };
            ops += 1;
        }
        let d = i;
        let m = chercher(i, decalage);
        if m.0 >= minimum && (plage[i] < 3 || m.0 >= plage[i] + 4) {
            octets += 5;
            i += m.0;
            decalage = m.1;
            ops += 1;
        } else if plage[i] >= 3 {
            octets += if plage[i] <= 127 { 3 } else { 6 };
            i += plage[i];
            ops += 1;
        } else {
            // a = fin en brut, b = fin en table ; 1 octet pour changer de mode
            let (mut a, mut b) = (1usize, if c.table { 1 } else { 1 << 30 });
            let mut dans = 0;
            while i < PIXELS && plage[i] < 3 && pareil[i] < 2 {
                if i > d {
                    let m = chercher(i, decalage);
                    if m.0 >= minimum {
                        break;
                    }
                }
                let ok = c.table && table.contains_key(&im[i]);
                let (x, y) = (a.min(b + 1) + 2, if ok { b.min(a + 1) + 1 } else { 1 << 30 });
                dans += ok as usize;
                (a, b) = (x, y);
                i += 1;
            }
            octets += a.min(b) + (i - d) / 30;
            par_table += dans;
            ops += 1;
        }
        sortis += i - d;
        curseur = i;
    }
    let cycles = octets as f64 / 64. * 700. + ops as f64 * 150. + sortis as f64 * 16. + par_table as f64 * 45.;
    (octets, cycles)
}

pub fn analyser(images: &[(Duration, Vec<u16>)]) {
    let n = images.len();
    if n < 10 {
        println!("Seulement {n} images : rien ne bougeait ?");
        return;
    }
    let t0 = images[0].0.as_secs_f64();
    let fin = images[n - 1].0.as_secs_f64() - t0;
    let bouge: usize = images.windows(2).map(|w| w[0].1.iter().zip(&w[1].1).filter(|(a, b)| a != b).count()).sum();
    println!("{n} images captees en {fin:.1} s, {:.0} % des {LARG}x{HAUT} pixels changent d'une image a l'autre", bouge as f64 / (n - 1) as f64 / PIXELS as f64 * 100.);
    println!("| Compression | octets/image | images/s estimees | dont CPU limitant | ecart sur les memes images |\n|---|---|---|---|---|");
    let ch = |tolerance, table, recopie| Choix { tolerance, table, recopie };
    let liste = [
        ("actuelle", ch(0, false, false)),
        ("table de couleurs", ch(0, true, false)),
        ("recopie", ch(0, false, true)),
        ("table + recopie", ch(0, true, true)),
        ("ecart de 1 ignore", ch(1, false, false)),
        ("ecart de 2 ignore", ch(2, false, false)),
        ("ecart 1 + table + recopie", ch(1, true, true)),
        ("ecart 2 + table + recopie", ch(2, true, true)),
    ];
    // memes couples d'images pour tous : comparaison sans l'effet de la cadence
    let pas = (n / 60).max(2);
    let fixes: Vec<_> = (pas..n).step_by(pas).map(|i| (&images[i - 2].1, &images[i].1)).collect();
    let lignes: Vec<_> = std::thread::scope(|s| {
        let taches: Vec<_> = liste.iter().map(|&(nom, c)| {
            let fixes = &fixes;
            s.spawn(move || {
                let (mut t, mut avant, mut table) = (0., images[0].1.clone(), HashMap::new());
                let (mut k, mut total, mut nb, mut cpu, mut reel, mut brut) = (0, 0., 0, 0, 0., 0.);
                loop {
                    let mut j = k + 1;
                    while j + 1 < n && images[j + 1].0.as_secs_f64() - t0 <= t {
                        j += 1;
                    }
                    if j >= n {
                        break;
                    }
                    t = f64::max(t, images[j].0.as_secs_f64() - t0);
                    k = j;
                    let im = if c.tolerance > 0 { tolerer(&avant, &images[j].1, c.tolerance) } else { images[j].1.clone() };
                    if im == avant {
                        continue;
                    }
                    let (o, cy) = estimer(&avant, &im, c, &mut table);
                    if nom == "actuelle" {
                        let mut f = Flux::default();
                        f.image(&avant, &im, None);
                        reel += f.octets.len() as f64;
                        brut += o as f64;
                    }
                    let (u, p) = (o as f64 * 1.03 / USB, cy / MHZ);
                    cpu += (p > u) as usize;
                    t += u.max(p);
                    total += o as f64 * 1.03;
                    nb += 1;
                    avant = im;
                }
                let mut table = HashMap::new();
                let memes: f64 = fixes.iter().map(|(a, b)| {
                    let im = tolerer(a, b, c.tolerance);
                    estimer(a, &im, c, &mut table).0 as f64
                }).sum();
                (nom, total / nb as f64, nb as f64 / t, cpu as f64 / nb as f64, memes, reel / brut)
            })
        }).collect();
        taches.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let base = lignes[0].4;
    for (nom, o, f, cpu, memes, _) in &lignes {
        println!("| {nom} | {o:.0} | {f:.1} | {:.0} % | {:+.0} % |", cpu * 100., (memes / base - 1.) * 100.);
    }
    println!("Controle : vrai codeur / estimation = {:.3}", lignes[0].5);
}

/// Simule la perte adaptative : cadence, qualite, temps de codage. Ecrit des images si `planche` est donne.
pub fn pertes(images: &[(Duration, Vec<u16>)], planche: Option<&str>) {
    println!("| Cible | niveau | images/s | Ko/image | PSNR moyen | PSNR pire | images exactes | codage |\n|---|---|---|---|---|---|---|---|");
    let n = images.len();
    let t0 = images[0].0.as_secs_f64();
    let mut sortie: Vec<u8> = Vec::new();
    for (cible, niveau) in [(20., 5), (30., 1), (30., 2), (30., 3), (30., 4), (30., 5), (45., 5)] {
        let mut r = Regleur::new(cible, niveau);
        let mut avant = vec![0u16; PIXELS];
        let mut table = Some(Table::new());
        let (mut t, mut k, mut nb, mut total, mut psnr, mut pire, mut exactes) = (0f64, 0, 0usize, 0, 0f64, 99f64, 0);
        let mut codage = Duration::ZERO;
        let mut garde = false;
        loop {
            let mut j = k + 1;
            while j + 1 < n && images[j + 1].0.as_secs_f64() - t0 <= t {
                j += 1;
            }
            if j >= n {
                break;
            }
            k = j;
            t = t.max(images[j].0.as_secs_f64() - t0);
            let im = &images[j].1;
            let h = std::time::Instant::now();
            let (x, f) = r.image(&avant, im, &mut table);
            codage += h.elapsed();
            // cadence reelle : l'USB et le calcul sont dans le modele de duree, ici budget ou octets
            t += (f.octets.len() as f64 / USB).max(if r.m.is_finite() { 1. / cible as f64 } else { 0. });
            let p = crate::perte::psnr(&x, im);
            exactes += (x == *im) as usize;
            if nb > 3 {
                pire = pire.min(p);
            }
            psnr += p;
            nb += 1;
            total += f.octets.len();
            if !garde && j > n * 2 / 3 && cible == 30. && niveau != 3 && niveau != 1 {
                garde = true;
                for im in [im, &x] {
                    sortie.extend(im.iter().flat_map(|p| p.to_le_bytes()));
                }
            }
            avant = x;
        }
        println!("| {cible} | {niveau} | {:.1} | {:.1} | {:.1} | {pire:.1} | {} % | {:.1} ms |", nb as f64 / t, total as f64 / nb as f64 / 1000., psnr / nb as f64, exactes * 100 / nb, codage.as_secs_f64() * 1000. / nb as f64);
    }
    if let Some(p) = planche {
        std::fs::write(p, sortie).unwrap();
    }
}

/// Ancien et nouveau codeur dans la meme simulation. cible 0 = exact.
pub fn comparer(images: &[(Duration, Vec<u16>)], cible: f32) {
    let t0 = images[0].0.as_secs_f64();
    for (nom, nouveau, cherches, voisine) in [("ancien", false, 0, false), ("v5 sans recopie", true, 0, false), ("v5", true, 4, true)] {
        let mut avant = vec![0u16; PIXELS];
        let mut table = Some(Table::new());
        let mut a = Regleur::new(cible.max(5.), 5);
        let mut b = crate::v5::Codeur::new((cible > 0.).then_some(cible), 5);
        (b.cherches, b.voisine) = (cherches, voisine);
        let (mut t, mut j, mut nb, mut q, mut octets, mut exactes, mut part, mut u, mut c) = (0f64, 0, 0usize, 0f64, 0usize, 0, [0usize; 5], 0f64, 0f64);
        let mut codage = Duration::ZERO;
        loop {
            while j + 1 < images.len() && images[j + 1].0.as_secs_f64() - t0 <= t {
                j += 1;
            }
            let im = &images[j].1;
            let h = std::time::Instant::now();
            let (x, o, d) = if nouveau {
                let e = b.image(&avant, im);
                part.iter_mut().zip(e.part).for_each(|(a, b)| *a += b);
                (u, c) = (u + e.usb as f64, c + e.cpu as f64);
                let d = e.duree() as f64;
                (e.image, e.octets.len(), d)
            } else if cible > 0. {
                let (x, f) = a.image(&avant, im, &mut table);
                let d = if a.m.is_finite() { MHZ / cible as f64 } else { f.octets.len() as f64 * 48.5 };
                (x, f.octets.len(), d)
            } else {
                let mut f = Flux::default();
                let d = f.image(&avant, im, table.as_mut()) as f64;
                (im.clone(), f.octets.len(), d)
            };
            codage += h.elapsed();
            t += d / MHZ;
            q += crate::perte::psnr(&x, im);
            exactes += (x == *im) as usize;
            nb += 1;
            octets += o;
            avant = x;
            j += 1;
            if j >= images.len() {
                break;
            }
            t = t.max(images[j].0.as_secs_f64() - t0);
        }
        let n = nb as f64;
        let s = part.iter().sum::<usize>().max(1);
        println!("  {nom:16} {:5.1} img/s {:5.1} dB {:3} % exactes {:5.1} Ko codage {:4.1} ms | usb/cpu {:.2} | saut {} brut {} table {} aplat {} copie {} %", n / t, q / n, exactes * 100 / nb, octets as f64 / n / 1000.,
                 codage.as_secs_f64() * 1000. / n, u / c.max(1.), part[0] * 100 / s, part[1] * 100 / s, part[2] * 100 / s, part[3] * 100 / s, part[4] * 100 / s);
    }
}
