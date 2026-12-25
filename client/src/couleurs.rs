//! Couleurs RGB565 : ecart vu par l'oeil, et table de 256 couleurs partagee avec la calculatrice.
use crate::image::PIXELS;

/// Copie de la table de couleurs de la calculatrice.
#[derive(Clone)]
pub struct Table {
    pub couleurs: [Option<u16>; 256],
    /// couleur -> numero + 1, ou 0
    pub numero: Vec<u16>,
}

impl Table {
    pub fn new() -> Self {
        Self { couleurs: [None; 256], numero: vec![0; 65536] }
    }

    /// Fait entrer les couleurs utiles a cette image ; rend les numeros modifies.
    pub fn adapter(&mut self, avant: &[u16], image: &[u16]) -> Vec<usize> {
        let mut nombre = vec![0u32; 65536];
        for i in 0..PIXELS {
            // une plage unie n'a pas besoin de la table
            if avant[i] != image[i] && (i == 0 || i + 1 >= PIXELS || image[i - 1] != image[i] || image[i + 1] != image[i]) {
                nombre[image[i] as usize] += 1;
            }
        }
        let mut neuves: Vec<u16> = (0..=65535).filter(|&c| nombre[c as usize] > 4 && self.numero[c as usize] == 0).collect();
        neuves.sort_by_key(|&c| std::cmp::Reverse(nombre[c as usize]));
        let usage = |c: &Option<u16>| c.map_or(0, |c| nombre[c as usize]);
        let mut places: Vec<usize> = (0..256).collect();
        places.sort_by_key(|&k| usage(&self.couleurs[k]));
        let mut modifies: Vec<usize> = Vec::new();
        for (&c, &k) in neuves.iter().zip(&places) {
            if nombre[c as usize] <= usage(&self.couleurs[k]) + 4 {
                break;
            }
            if let Some(vieille) = self.couleurs[k].replace(c) {
                self.numero[vieille as usize] = 0;
            }
            self.numero[c as usize] = k as u16 + 1;
            modifies.push(k);
        }
        modifies.sort();
        modifies
    }
}

#[derive(Clone, Copy)]
pub struct Rvb(pub i32, pub i32, pub i32);
pub fn rvb(p: u16) -> Rvb {
    Rvb((p >> 11) as i32 * 2, (p >> 5 & 63) as i32, (p & 31) as i32 * 2)
}
pub fn ecart(a: Rvb, b: Rvb) -> i32 {
    let (r, v, b) = (a.0 - b.0, a.1 - b.1, a.2 - b.2);
    3 * r * r + 6 * v * v + b * b
}
/// L'oeil voit un peu mieux les ecarts dans le sombre : poids 12 (noir) a 7 (blanc).
pub fn poids(p: Rvb) -> i32 {
    let y = (3 * p.0 + 6 * p.1 + p.2) / 10;
    (1200 / (y + 100)).max(2)
}

/// Couleur de la table la plus proche de chaque couleur presente.
pub struct Proches {
    pub numero: Vec<u8>,
    pub erreur: Vec<i32>,
}

pub fn preparer_table(t: &mut Table, avant: &[u16], im: &[u16], maxi: usize) -> (Vec<usize>, Proches) {
    let mut nombre = vec![0u32; 65536];
    let mut liste = Vec::new();
    for (&a, &b) in avant.iter().zip(im) {
        if a != b {
            if nombre[b as usize] == 0 {
                liste.push(b);
            }
            nombre[b as usize] += 1;
        }
    }
    let table: Vec<(u8, Rvb)> = t.couleurs.iter().enumerate().filter_map(|(i, c)| c.map(|c| (i as u8, rvb(c)))).collect();
    let mut pr = Proches { numero: vec![0; 65536], erreur: vec![i32::MAX / 64; 65536] };
    let mut usage = [0u32; 256];
    for &c in &liste {
        let x = rvb(c);
        if let Some((e, i)) = table.iter().map(|&(i, y)| (ecart(x, y), i)).min() {
            pr.numero[c as usize] = i;
            pr.erreur[c as usize] = e;
            usage[i as usize] += nombre[c as usize];
        }
    }
    // places libres d'abord, puis les moins utiles
    let mut places: Vec<usize> = (0..256).collect();
    places.sort_by_key(|&i| (t.couleurs[i].is_some(), usage[i]));
    let vides = t.couleurs.iter().filter(|c| c.is_none()).count();
    let mut modifies = Vec::new();
    for &place in places.iter().take(maxi.max(vides.min(4 * maxi))) {
        // la couleur qui fait perdre le plus au total
        let score = |c: u16| nombre[c as usize] as i64 * poids(rvb(c)) as i64 * pr.erreur[c as usize].min(4000) as i64;
        let Some(&c) = liste.iter().max_by_key(|&&c| score(c)) else { break };
        if score(c) < 2000 || t.couleurs[place].is_some() && usage[place] as i64 * 40 > score(c) / 8 {
            break;
        }
        if let Some(v) = t.couleurs[place].replace(c) {
            t.numero[v as usize] = 0;
            // les couleurs qui s'en servaient sont a recalculer
            for &o in &liste {
                if pr.numero[o as usize] as usize == place && pr.erreur[o as usize] < i32::MAX / 64 {
                    let x = rvb(o);
                    let (e, i) = t.couleurs.iter().enumerate().filter_map(|(i, y)| y.map(|y| (ecart(x, rvb(y)), i as u8))).min().unwrap();
                    pr.erreur[o as usize] = e;
                    pr.numero[o as usize] = i;
                }
            }
        }
        t.numero[c as usize] = place as u16 + 1;
        modifies.push(place);
        let x = rvb(c);
        for &o in &liste {
            let e = ecart(rvb(o), x);
            if e < pr.erreur[o as usize] {
                pr.erreur[o as usize] = e;
                pr.numero[o as usize] = place as u8;
            }
        }
    }
    modifies.sort();
    (modifies, pr)
}
