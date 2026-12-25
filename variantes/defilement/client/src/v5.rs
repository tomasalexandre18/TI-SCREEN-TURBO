//! Codeur du decodeur v5 : chaque octet d'operation est l'adresse du code a executer sur la calculatrice.
//! Pour chaque ligne on cherche les operations qui minimisent `temps + m * erreur visible`, a partir de ce
//! que la calculatrice affiche vraiment. Rien n'est perdu quand l'exact tient dans le budget.
use crate::flux::{HAUT, LARG, PIXELS, Table};
use crate::mouv::{self, Chercheur};
use rayon::prelude::*;
use crate::perte::{Proches, ecart, poids, preparer_table, rvb};

pub const BLOC: usize = 512;
const L: usize = LARG;
const EXACT: f32 = 1e5;

// octets bas des adresses du decodeur (calculatrice/src/decodeur.fasmg)
include!("adresses.rs");

// cycles mesures sur la calculatrice
const C_BLOC: f32 = 1060.;
const C_OCTET: f32 = C_BLOC / 505.;
const USB: f32 = 48.;
const C_CURSEUR: f32 = 95.;
const C_COPIE: f32 = 42.;
const C_JOINT: f32 = 26.;
const C_SAUT: f32 = 51.;
const C_HAUT: f32 = 170.;
/// entre deux relances de la reception, en cycles : au-dela de 9000, le FIFO (192 octets) est plein et l'USB attend
const RELANCE: f32 = 5000.;
const C_RELANCE: f32 = 230.;
/// temps que la dalle passe sur une colonne, a 60 Hz (348 colonnes avec la pause entre deux images)
const C_COLONNE: f32 = 48e6 / 60. / 348.;
/// debordement permis d'une image, en balayages
const RESERVE: f32 = 0.12;
/// une texture cache les erreurs ; une erreur qui reste affichee coute de plus en plus cher.
/// Regles avec FLIP, VMAF et SSIM sur trois clips.
const TEXTURE: f32 = 0.3;
const VIEILLIR: f32 = 0.4;
/// au bout de tant d'images immobiles, une retouche approchee compte plus cher : autant dessiner exact tout de suite
const IMMOBILE: u8 = 3;
const RETOUCHE: i32 = 8;
const C_TABLE: f32 = 106.;
const C_MOUV: f32 = 74.;
const C_GLISSE: f32 = 150.;
const PIXEL: f32 = 15.2;
const PIXEL_TABLE: f32 = 47.2;

const NV: usize = 5;
/// loin de tout pixel faux, on ne cherche pas quoi dessiner
const MARGE_EXACTE: usize = 16;
const RX: i32 = 24;
/// defilement purement vertical
const LOIN: i32 = 80;
/// attente maximale de la carte graphique avant de chercher au processeur
const PATIENCE: std::time::Duration = std::time::Duration::from_micros(700);
const RY: i32 = 40;
/// colonnes par paquet quand l'image glisse vite dans le sens du dessin, et vitesse minimale pour ca
const PAQUET: usize = 64;
const PAQUET_VITESSE: i32 = 5;
const LONGUEURS: [usize; 14] = [2, 3, 4, 6, 8, 12, 15, 21, 30, 42, 60, 84, 126, 192];
const NL: usize = LONGUEURS.len();

const COPIE: u8 = 0;
const NUMEROS: u8 = 1;
const PLAGE: u8 = 2;
const SAUT: u8 = 3;
const JOINT: u8 = 4;
const VECTEUR: u8 = 8;

/// Meilleure operation pour un aplat de n pixels : cycles, octets.
fn aplat(n: usize) -> (f32, f32) {
    let x = n as f32;
    match n {
        1 => (C_COPIE + PIXEL, 3.),
        2..=4 | 6 => (76.5 + 16.4 * x, 3.),
        _ if n % 3 == 0 && n <= 192 => (167. + 7.4 * x, 5.),
        _ if n <= 128 => (175. + PIXEL * x, 5.),
        _ => (f32::INFINITY, 9.),
    }
}

struct Plans {
    r: Vec<i16>,
    v: Vec<i16>,
    b: Vec<i16>,
}
impl Plans {
    fn vide() -> Self {
        let v = || vec![0i16; PIXELS];
        Self { r: v(), v: v(), b: v() }
    }
    fn parts(&mut self, n: usize) -> Vec<Part<'_>> {
        self.r.chunks_mut(n).zip(self.v.chunks_mut(n)).zip(self.b.chunks_mut(n)).map(|((r, v), b)| Part { r, v, b }).collect()
    }
    fn mettre(&mut self, i: usize, p: u16) {
        let c = rvb(p);
        (self.r[i], self.v[i], self.b[i]) = (c.0 as i16, c.1 as i16, c.2 as i16);
    }
}

struct Part<'a> {
    r: &'a mut [i16],
    v: &'a mut [i16],
    b: &'a mut [i16],
}
impl Part<'_> {
    fn remplir(&mut self, im: &[u16]) {
        for (((r, v), b), &p) in self.r.iter_mut().zip(self.v.iter_mut()).zip(self.b.iter_mut()).zip(im) {
            let c = rvb(p);
            (*r, *v, *b) = (c.0 as i16, c.1 as i16, c.2 as i16);
        }
    }
}

/// Part du temps qu'on remplit : a 30 images/s, un debordement fait perdre tout un balayage.
pub fn marge_max(cible: f32) -> f32 {
    if cible > 32. { 0.98 } else { 0.985 }
}

/// Ce que tous les essais d'une image partagent.
struct Commun<'a> {
    avant: &'a [u16],
    im: &'a [u16],
    ecran: &'a Plans,
    but: &'a Plans,
    poids: &'a [i32],
    e_saut: &'a [f32],
    /// erreur du meilleur aplat pour chaque pixel de depart et chaque longueur
    e_plage: &'a [f32],
    /// pixels identiques a partir d'ici, dans la ligne
    pareils: &'a [u16],
    vecteurs: [(i32, i32); NV],
    /// colonne que la dalle peut avoir atteinte au plus quand le dessin commence
    depart_max: Option<usize>,
    /// decalage dans la colonne que la calculatrice connait deja
    glisse_avant: usize,
    /// colonnes dessinees a l'envers, par paquets de cette taille
    paquet: usize,
}
/// Table de couleurs preparee pour l'exact ou pour la perte.
struct Palette {
    table: Table,
    modifies: Vec<usize>,
    numero: Vec<u8>,
    e_table: Vec<f32>,
}

pub struct Essai {
    /// cycles perdus a attendre la dalle au milieu du dessin
    attentes: f32,
    pub image: Vec<u16>,
    pub octets: Vec<u8>,
    pub usb: f32,
    pub cpu: f32,
    /// pixels dessines par genre : saut, brut, table, aplat, recopie
    pub part: [usize; 5],
}
impl Essai {
    pub fn duree(&self) -> f32 {
        self.usb.max(self.cpu + self.attentes)
    }
}

/// Decoupe les operations en blocs. Premier octet d'un bloc : un autre bloc suit.
struct Ecrivain {
    o: Vec<u8>,
    debut: usize,
    cycles: f32,
    curseur: usize,
    /// cycles a la derniere relance de la reception
    relance: f32,
}
impl Ecrivain {
    fn new() -> Self {
        Self { o: vec![0], debut: 0, cycles: C_BLOC, curseur: usize::MAX, relance: 0. }
    }
    fn reste(&self) -> usize {
        // le dernier octet reste nul : il termine le bloc
        BLOC - 1 - (self.o.len() - self.debut)
    }
    /// Assure n octets dans le bloc, et relance la reception si la derniere fois est loin.
    fn place(&mut self, n: usize) {
        let relancer = self.cycles - self.relance > RELANCE;
        if self.reste() < n + relancer as usize {
            self.o[self.debut] = 1;
            self.o.resize(self.debut + BLOC, 0);
            self.debut = self.o.len();
            self.o.push(0);
            self.relance = self.cycles;
            self.cycles += C_BLOC;
        } else if relancer {
            self.o.push(A_RELANCE);
            self.relance = self.cycles;
            self.cycles += C_RELANCE;
        }
    }
    fn attendre_balayage(&mut self, limite: usize) {
        self.place(5);
        self.o.extend([A_SPECIAL, 6]);
        self.o.extend(&(0xD40000 + 2 * (limite * L) as u32 + 1).to_le_bytes()[..3]);
        self.cycles += 300.;
    }
    fn adresse(&mut self, a: u32) {
        self.place(5);
        self.o.extend([A_SPECIAL, 1]);
        self.o.extend(&a.to_le_bytes()[..3]);
        self.cycles += C_CURSEUR;
    }
    /// Amene le curseur au pixel `p`. Rend le saut a joindre a l'operation suivante si elle le permet.
    fn aller(&mut self, p: usize, joindre: bool) -> Option<u8> {
        let c = std::mem::replace(&mut self.curseur, p);
        if c == p {
            return None;
        }
        if c != usize::MAX && p > c && p - c < 256 {
            if joindre {
                return Some((p - c) as u8);
            }
            self.place(2);
            if p - c <= 9 {
                self.o.push(A_SAUTS + 18 - 2 * (p - c) as u8);
                self.cycles += 25. + 6. * (p - c) as f32;
            } else {
                self.o.extend([A_SAUT, (p - c) as u8]);
                self.cycles += C_SAUT;
            }
        } else if c != usize::MAX && c >= 2 * L && p >= c - 2 * L && p - (c - 2 * L) < 256 {
            self.place(3);
            self.o.extend([A_SPECIAL, 5, (p + 2 * L - c) as u8]);
            self.cycles += C_HAUT;
        } else {
            self.adresse(0xD40000 + 2 * p as u32);
        }
        None
    }
    fn couleurs(&mut self, t: &Table, modifies: &[usize]) {
        let mut k = 0;
        while k < modifies.len() {
            let n = (1..modifies.len() - k).take_while(|&j| modifies[k + j] == modifies[k] + j).count() + 1;
            let n = n.min(120);
            self.place(4 + 2 * n);
            self.o.extend([A_SPECIAL, 4, modifies[k] as u8, n as u8]);
            for &m in &modifies[k..k + n] {
                self.o.extend(t.couleurs[m].unwrap().to_le_bytes());
            }
            self.cycles += 110. + 85. * n as f32;
            k += n;
        }
    }
    fn copie(&mut self, p: usize, pixels: &[u16]) {
        let mut p = p;
        for m in pixels.chunks(127) {
            let s = self.aller(p, true);
            let n = m.len();
            self.place(3 + 2 * n);
            match (s, n) {
                (None, 1..=4) => self.o.push(A_COPIE[n - 1]),
                (None, _) => self.o.extend([A_COPIE_V, 2 * n as u8]),
                (Some(s), 1..=4) => self.o.extend([A_JOINT[n - 1], s]),
                (Some(s), _) => self.o.extend([A_JOINT_V, 2 * n as u8, s]),
            }
            m.iter().for_each(|c| self.o.extend(c.to_le_bytes()));
            self.cycles += C_COPIE + PIXEL * n as f32 + if s.is_some() { C_JOINT } else { 0. };
            p += n;
            self.curseur = p;
        }
    }
    fn numeros(&mut self, p: usize, n: &[u8]) {
        let mut p = p;
        for m in n.chunks(25) {
            let s = self.aller(p, true);
            self.place(3 + m.len());
            match s {
                None => self.o.push(A_TABLE_V),
                Some(s) => self.o.extend([A_TABLE_J, s]),
            }
            self.o.push(250 - 10 * m.len() as u8);
            self.o.extend(m);
            self.cycles += C_TABLE + PIXEL_TABLE * m.len() as f32 + if s.is_some() { C_JOINT } else { 0. };
            p += m.len();
            self.curseur = p;
        }
    }
    fn aplat(&mut self, p: usize, n: usize, c: u16) {
        if n == 1 {
            return self.copie(p, &[c]);
        }
        self.aller(p, false);
        self.place(5);
        let c = c.to_le_bytes();
        match n {
            2..=4 | 6 => self.o.extend([A_PLAGE[n - 2], c[0], c[1]]),
            _ if n % 3 == 0 => self.o.extend([A_PLAGE_P, n as u8, c[0], c[1], c[0]]),
            _ => self.o.extend([A_SPECIAL, 8, 2 * n as u8 - 2, c[0], c[1]]),
        }
        self.cycles += aplat(n).0;
        self.curseur = p + n;
    }
    /// Decale `n` pixels vers la fin de la colonne. Le curseur reste au debut.
    fn glisse(&mut self, p: usize, n: usize) {
        self.aller(p, false);
        self.place(2);
        self.o.extend([A_GLISSE, n as u8]);
        self.cycles += C_GLISSE + PIXEL * n as f32;
    }
    fn recopie(&mut self, p: usize, n: usize, k: usize) {
        self.aller(p, false);
        self.place(2);
        self.o.extend([A_MOUV[k], 2 * n as u8]);
        self.cycles += C_MOUV + PIXEL * n as f32;
        self.curseur = p + n;
    }
    fn fin(mut self, code: u8) -> (Vec<u8>, f32, f32) {
        self.place(2);
        self.o.extend([A_SPECIAL, code]);
        self.o.resize(self.debut + BLOC, 0);
        let usb = self.o.len() as f32 * 47.6;
        (self.o, usb, self.cycles + 400.)
    }
}

/// Bloc qui demande la somme de l'ecran.
pub fn demander_somme() -> Vec<u8> {
    let e = Ecrivain::new();
    e.fin(3).0
}

/// Ecrit deux octets n'importe ou dans la calculatrice (registres de la dalle).
pub fn ecrire(adresse: u32, v: [u8; 2]) -> Vec<u8> {
    let mut e = Ecrivain::new();
    e.adresse(adresse);
    e.o.extend([A_COPIE[0], v[0], v[1]]);
    e.adresse(0xD40000);
    e.fin(2).0
}

/// n attentes du balayage de la dalle.
pub fn attendre_balayage(n: usize) -> Vec<u8> {
    let mut e = Ecrivain::new();
    for _ in 0..n {
        e.attendre_balayage(HAUT);
    }
    e.fin(2).0
}

/// Minimum et sa place, sans branchement.
#[inline(always)]
fn plus_petit(c: &[f32; 8]) -> (f32, usize) {
    let min = |a: f32, b: f32| if b < a { b } else { a };
    let q: [f32; 4] = std::array::from_fn(|j| min(c[j], c[j + 4]));
    let v = min(min(q[0], q[2]), min(q[1], q[3]));
    let mut masque = 0u32;
    for j in 0..8 {
        masque |= ((c[j] == v) as u32) << j;
    }
    (v, masque.trailing_zeros() as usize & 7)
}

/// Morceaux d'une colonne a decaler de `g` pixels vers la fin : (debut, longueur, erreurs apres). Deux morceaux sont
/// separes d'au moins `g` pixels : le second lit des pixels que le premier n'a pas touches.
fn glissements(a: &[u16], b: &[u16], poids: &[i32], saut: &[f32; L], g: usize, m: f32, ouvrir: f32, pixel: f32) -> Vec<(usize, usize, [f32; L])> {
    let mut apres = [f32::INFINITY; L];
    for x in g..L {
        apres[x] = if a[x - g] == b[x] { 0. } else { (poids[x] * ecart(rvb(a[x - g]), rvb(b[x]))) as f32 };
    }
    // cout minimal en finissant hors d'un morceau ou dedans, et d'ou on vient
    let (mut dehors, mut dedans) = (0f32, f32::INFINITY);
    let mut venu = [(false, false); L];
    for x in 0..L {
        let (d, i) = (dehors, dedans);
        venu[x] = (i < d, i <= d + ouvrir);
        dehors = d.min(i) + m * saut[x];
        dedans = i.min(d + ouvrir) + m * apres[x] + pixel;
    }
    let mut morceaux: Vec<(usize, usize)> = vec![];
    let mut dans = dedans < dehors;
    for x in (0..L).rev() {
        if dans {
            match morceaux.last_mut() {
                // trop pres du suivant : un seul morceau
                Some(p) if p.0 <= x + g + 1 => { p.1 += p.0 - x; p.0 = x; }
                _ => morceaux.push((x, 1)),
            }
            dans = venu[x].1;
        } else {
            dans = venu[x].0;
        }
    }
    morceaux.into_iter().rev().map(|(d, n)| (d, n, apres)).collect()
}

fn essai(k: &Commun, t: &Palette, anciens: &[i32; NV], glisse: usize, m: f32, dose: f32) -> Essai {
    let m = m / 8.;
    let c = |o: f32, cy: f32| dose * o * USB + (1. - dose) * (cy + o * C_OCTET);
    let o_courts: [f32; 10] = std::array::from_fn(|s| c(1., 25. + 6. * s as f32));
    let (o_copie, o_table, o_saut, o_joint, o_mouv) = (c(1.4, C_COPIE), c(2., C_TABLE), c(2., C_SAUT), c(1., C_JOINT), c(2., C_MOUV));
    let (p_copie, p_table, p_mouv) = (c(2., PIXEL), c(1., PIXEL_TABLE), c(0., PIXEL));
    let mut o_plage = [f32::INFINITY; 193];
    (1..=192).for_each(|n| { let a = aplat(n); o_plage[n] = c(a.1, a.0) });
    let o_longueurs = LONGUEURS.map(|n| o_plage[n]);
    let ouverture = [o_mouv, o_mouv, o_mouv, o_mouv, o_mouv, o_copie, o_table, 0.];
    const MAXI: [u32; 8] = [127, 127, 127, 127, 127, 127, 25, 1000];

    let mut e = Ecrivain::new();
    let depl = k.vecteurs.map(|(dx, dy)| dy * L as i32 + dx);
    for (j, (&a, &b)) in anciens.iter().zip(&depl).enumerate() {
        if a != b && b != 0 {
            e.adresse(A_VECTEUR[j] + 1);
            e.place(5);
            e.o.push(A_COPIE[1]);
            e.o.extend(&(2 * b).to_le_bytes()[..3]);
            e.o.push(0x19); // octet qui suit l'adresse dans le code : add hl, de
            e.cycles += C_COPIE + 2. * PIXEL;
        }
    }
    if glisse > 0 && glisse != k.glisse_avant {
        e.adresse(A_VECTEUR_G + 1);
        e.place(5);
        e.o.push(A_COPIE[1]);
        e.o.extend(&(-2 * glisse as i32).to_le_bytes()[..3]);
        e.o.push(0x19);
        e.cycles += C_COPIE + 2. * PIXEL;
    }
    e.couleurs(&t.table, &t.modifies);
    // toujours dans le sens de la dalle, et derriere elle : elle ne montre jamais une image a moitie dessinee
    if let Some(limite) = k.depart_max {
        e.attendre_balayage(limite);
    }
    // temps ecoule depuis que la dalle a commence, attentes comprises ; colonnes deja protegees
    let (depart, mut attentes, mut protege) = (e.cycles, 0f32, 0);

    let mut r = k.avant.to_vec();
    let mut pl = Plans { r: k.ecran.r.clone(), v: k.ecran.v.clone(), b: k.ecran.b.clone() };
    let mut part = [0; 5];
    let mut ev = vec![f32::INFINITY; NV * L];
    // agrandi a une puissance de 2 : les indices masques n'ont pas besoin de test de borne
    let mut cout = [f32::INFINITY; 512];
    let mut choix = [(0u8, 0u16); L];
    let mut dessin = [(0u8, 0u16); L];
    for rang in 0..HAUT {
        // paquets de 8, 8, 16, 32, 64, 64... : un grand des le depart ferait attendre la dalle 3 ms
        let taille = match rang { 0..8 => 8, 64.. => 64, _ => 1 << rang.ilog2() }.min(k.paquet);
        let debut = rang / taille * taille;
        let fin = (debut + taille).min(HAUT);
        let y = fin - 1 - (rang - debut);
        let d = y * L;
        if k.avant[d..d + L] == k.im[d..d + L] {
            part[0] += L;
            continue;
        }
        // un dessin rapide doublerait la dalle : on l'attend, par groupes de 4 colonnes
        let but = if k.paquet > 1 { fin + 1 } else { y + 5 }.min(HAUT - 1);
        let (ici, dalle) = (e.cycles - depart + attentes, but as f32 * C_COLONNE);
        if k.depart_max.is_some() && rang >= protege && ici < dalle * 1.1 + 8000. {
            e.place(5);
            e.o.extend([A_SPECIAL, 7]);
            e.o.extend(&(0xD40000 + 2 * (but * L) as u32).to_le_bytes()[..3]);
            e.cycles += 300.;
            attentes += (dalle - ici).max(0.);
            protege = if k.paquet > 1 { fin } else { y + 4 };
        }
        let po = &k.poids[d..d + L];
        let mut l_saut: [f32; L] = k.e_saut[d..d + L].try_into().unwrap();
        if glisse > 0 {
            for (a, n, erreurs) in glissements(&r[d..d + L], &k.im[d..d + L], po, &l_saut, glisse, m, c(3., C_GLISSE + 60.), c(0., PIXEL)) {
                e.glisse(d + a, n);
                r.copy_within(d + a - glisse..d + a - glisse + n, d + a);
                l_saut[a..a + n].copy_from_slice(&erreurs[a..a + n]);
                for q in d + a..d + a + n {
                    pl.mettre(q, r[q]);
                }
                part[4] += n;
            }
        }
        for (j, &(dx, dy)) in k.vecteurs.iter().enumerate() {
            let v = y as i32 + dy;
            if (dx, dy) == (0, 0) || v < 0 || v >= HAUT as i32 {
                ev[j * L..(j + 1) * L].fill(f32::INFINITY);
                continue;
            }
            let ev = &mut ev[j * L..(j + 1) * L];
            ev.fill(f32::INFINITY);
            let (a, b) = ((-dx).max(0) as usize, (L as i32 - dx.max(0)) as usize);
            let s = ((v * L as i32) + a as i32 + dx) as usize;
            let n = b - a;
            let (sr, sv, sb) = (&pl.r[s..s + n], &pl.v[s..s + n], &pl.b[s..s + n]);
            let (br, bv, bb) = (&k.but.r[d + a..d + b], &k.but.v[d + a..d + b], &k.but.b[d + a..d + b]);
            for (i, o) in ev[a..b].iter_mut().enumerate() {
                let (x, y, z) = ((sr[i] - br[i]) as i32, (sv[i] - bv[i]) as i32, (sb[i] - bb[i]) as i32);
                *o = (po[a + i] * (3 * x * x + 6 * y * y + z * z)) as f32 * m;
            }
        }
        // etats en cours : recopies 0 a 4, brut, table, saut ; cout et longueur
        let mut etat = [f32::INFINITY; 8];
        let mut long = [0u32; 8];
        (etat[7], long[7]) = (-0.9 * o_saut, 0);
        let (mut joint, mut c_dessin) = ((f32::INFINITY, 0u16), f32::INFINITY);
        cout[L] = 0.;
        let l_table: &[f32; L] = t.e_table[d..d + L].try_into().unwrap();
        let l_pareils: &[u16; L] = k.pareils[d..d + L].try_into().unwrap();
        let (l_plages, _) = k.e_plage[d * NL..(d + L) * NL].as_chunks::<NL>();
        let l_plages: &[[f32; NL]; L] = l_plages.try_into().unwrap();
        let (l_ev, _) = ev.as_chunks::<L>();
        let l_ev: &[[f32; L]; NV] = l_ev.try_into().unwrap();
        let mut suivant = 0f32;
        // pixels exacts qui suivent
        let mut exacts = 0;
        for x in (0..L).rev() {
            exacts = if l_saut[x] == 0. { exacts + 1 } else { 0 };
            // au milieu d'une zone deja exacte il n'y a rien a dessiner : seul le saut compte
            if exacts > MARGE_EXACTE && x >= MARGE_EXACTE && l_saut[x - MARGE_EXACTE..x].iter().all(|&e| e == 0.) {
                let n = if etat[7] < suivant && long[7] < 1000 { long[7] + 1 } else { etat[7] = suivant; 1 };
                etat = [f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY, etat[7]];
                long[7] = n;
                (joint, c_dessin) = ((f32::INFINITY, 0), f32::INFINITY);
                suivant = etat[7] + o_courts.get(n as usize).copied().unwrap_or(o_saut);
                cout[x] = suivant;
                choix[x] = (SAUT, n as u16);
                continue;
            }
            let es = m * l_saut[x];
            joint = if joint.0 < c_dessin && joint.1 < 255 { (joint.0 + es, joint.1 + 1) } else { (c_dessin + es, 1) };
            let prix = [p_mouv + l_ev[0][x], p_mouv + l_ev[1][x], p_mouv + l_ev[2][x], p_mouv + l_ev[3][x], p_mouv + l_ev[4][x], p_copie, p_table + m * l_table[x], es];
            let mut total = [0f32; 8];
            for j in 0..8 {
                let suite = (etat[j] < suivant) & (long[j] < MAXI[j]);
                etat[j] = if suite { etat[j] } else { suivant } + prix[j];
                long[j] = if suite { long[j] } else { 0 } + 1;
                total[j] = etat[j] + ouverture[j];
            }
            let mut b = if total[6] < total[5] { (total[6], NUMEROS, long[6] as u16) } else { (total[5], COPIE, long[5] as u16) };
            c_dessin = b.0;
            dessin[x] = (b.1, b.2);
            let (c, j) = plus_petit(&[total[0], total[1], total[2], total[3], total[4], f32::INFINITY, f32::INFINITY, f32::INFINITY]);
            if c < b.0 {
                b = (c, VECTEUR + j as u8, long[j] as u16);
            }
            let p = (l_pareils[x] as usize).min(192);
            for n in [p, p / 3 * 3, p.min(6)] {
                let c = cout[(x + n) & 511] + o_plage[n];
                if n > 1 && c < b.0 {
                    b = (c, PLAGE, n as u16);
                }
            }
            let e = &l_plages[x];
            let mut c = [f32::INFINITY; 16];
            for j in 0..NL {
                c[j] = cout[(x + LONGUEURS[j]) & 511] + o_longueurs[j] + m * e[j];
            }
            let moitie = std::array::from_fn(|j| if c[j + 8] < c[j] { c[j + 8] } else { c[j] });
            let (v, j) = plus_petit(&moitie);
            if v < b.0 {
                let j = if c[j + 8] < c[j] { j + 8 } else { j };
                b = (v, PLAGE, LONGUEURS[j] as u16);
            }
            let saut = (etat[7], long[7] as u16);
            let o_saut = o_courts.get(saut.1 as usize).copied().unwrap_or(o_saut);
            if saut.0 + o_saut <= b.0 {
                b = (saut.0 + o_saut, SAUT, saut.1);
            }
            if joint.0 + o_joint < b.0 {
                b = (joint.0 + o_joint, JOINT, joint.1);
            }
            cout[x] = b.0;
            suivant = b.0;
            choix[x] = (b.1, b.2);
        }
        let mut x = 0;
        while x < L {
            let (mut g, mut n) = (choix[x].0, choix[x].1 as usize);
            if g == SAUT || g == JOINT {
                part[0] += n;
                x += n;
                if g == SAUT {
                    continue;
                }
                (g, n) = (dessin[x].0, dessin[x].1 as usize);
            }
            let i = d + x;
            let z = i..i + n;
            match g {
                COPIE => {
                    e.copie(i, &k.im[z.clone()]);
                    r[z.clone()].copy_from_slice(&k.im[z]);
                    part[1] += n;
                }
                NUMEROS => {
                    let nu: Vec<u8> = k.im[z.clone()].iter().map(|&c| t.numero[c as usize]).collect();
                    e.numeros(i, &nu);
                    nu.iter().zip(z).for_each(|(&q, i)| r[i] = t.table.couleurs[q as usize].unwrap());
                    part[2] += n;
                }
                PLAGE => {
                    let c = couleur(&k.im[z.clone()]);
                    e.aplat(i, n, c);
                    r[z].fill(c);
                    part[3] += n;
                }
                _ => {
                    let j = (g - VECTEUR) as usize;
                    e.recopie(i, n, j);
                    let s = (i as i32 + depl[j]) as usize;
                    r.copy_within(s..s + n, i);
                    part[4] += n;
                }
            }
            for q in i..i + n {
                pl.mettre(q, r[q]);
            }
            x += n;
        }
    }
    let (octets, usb, cpu) = e.fin(2);
    // un dessin d'un seul balayage suit la dalle sans rien perdre ; plus long, l'attente s'ajoute
    let attentes = if cpu + attentes > 1.2 * 348. * C_COLONNE { attentes } else { 0. };
    Essai { attentes, image: r, octets, usb, cpu, part }
}

/// Couleur moyenne, ponderee comme l'erreur.
fn couleur(p: &[u16]) -> u16 {
    if p.iter().all(|&c| c == p[0]) {
        return p[0];
    }
    let mut s = [0f32; 4];
    for &c in p {
        let c = rvb(c);
        let q = poids(c) as f32;
        s = [s[0] + q, s[1] + q * c.0 as f32, s[2] + q * c.1 as f32, s[3] + q * c.2 as f32];
    }
    let a = |x: f32, m: f32| (x / s[0]).round().clamp(0., m) as u16;
    a(s[1] / 2., 31.) << 11 | a(s[2], 63.) << 5 | a(s[3] / 2., 31.)
}

/// Somme des ecarts de chaque carre de l'image `b` avec l'image `a`, pour chaque deplacement propose.
/// `l`, `h` : taille des images ; `pas` : cote d'un carre, dont on regarde 64 points ; `v` : deplacements par ligne.
fn ecarts(a: &[i16], b: &[i16], l: usize, h: usize, pas: usize, v: &[(i32, std::ops::RangeInclusive<i32>)]) -> (Vec<u16>, usize) {
    let nv: usize = v.iter().map(|x| x.1.clone().count()).sum();
    let mut sad = vec![0u16; (l / pas) * (h / pas) * nv];
    let (e, large) = (pas / 8, l / pas);
    sad.par_chunks_mut(nv * large).enumerate().for_each(|(by, r)| {
        for (bx, r) in r.chunks_mut(nv).enumerate() {
            for q in 0..64 {
                // en quinconce quand on saute des pixels
                let (x, y) = (bx * pas + q % 8 * e + (q / 8 & 1) * (e - 1), by * pas + q / 8 * e);
                let c = b[y * l + x];
                let mut r = &mut r[..];
                for (dy, dx) in v {
                    let (o, suite) = r.split_at_mut((dx.end() - dx.start() + 1) as usize);
                    r = suite;
                    let (v, g) = (y as i32 + dy, x as i32 + dx.start());
                    if v < 0 || v >= h as i32 {
                        o.iter_mut().for_each(|o| *o += 300);
                    } else if g >= 0 && g as usize + o.len() <= l {
                        let z = &a[v as usize * l + g as usize..][..o.len()];
                        o.iter_mut().zip(z).for_each(|(o, &p)| *o += (p - c).unsigned_abs());
                    } else {
                        for (u, o) in o.iter_mut().enumerate() {
                            let u = g + u as i32;
                            *o += if u < 0 || u >= l as i32 { 300 } else { (a[v as usize * l + u as usize] - c).unsigned_abs() };
                        }
                    }
                }
            }
        }
    });
    (sad, nv)
}

/// Deplacements les plus utiles : chacun est juge sur ce que les precedents n'expliquent pas.
fn choisir(sad: &[u16], nv: usize, zero: usize, maxi: usize) -> Vec<usize> {
    let mut reste: Vec<i32> = sad.chunks(nv).map(|s| s[zero] as i32).collect();
    let mut r = vec![];
    for _ in 0..maxi {
        let mut gain = vec![0i32; nv];
        for (s, &m) in sad.chunks(nv).zip(&reste) {
            gain.iter_mut().zip(s).for_each(|(g, &s)| *g += (m - s as i32).max(0));
        }
        let (k, &g) = gain.iter().enumerate().max_by_key(|x| x.1).unwrap();
        if g < 4000 {
            break;
        }
        r.push(k);
        reste.iter_mut().zip(sad.chunks(nv)).for_each(|(m, s)| *m = (*m).min(s[k] as i32));
    }
    r
}

/// Luminosite de l'image affichee puis de l'image voulue, et les memes a demi-resolution.
struct Lumas {
    pleines: [Vec<i16>; 2],
    demies: [Vec<i16>; 2],
}

impl Lumas {
    fn new(avant: &[u16], im: &[u16]) -> Self {
        let luma = |p: &[u16]| {
            let p: Vec<i16> = p.iter().map(|&p| { let c = rvb(p); (3 * c.0 + 6 * c.1 + c.2) as i16 }).collect();
            let d = (0..PIXELS / 4).map(|i| { let k = i / (L / 2) * 2 * L + i % (L / 2) * 2; (p[k] + p[k + 1] + p[k + L] + p[k + L + 1]) / 4 }).collect();
            (p, d)
        };
        let ((a, a2), (b, b2)) = rayon::join(|| luma(avant), || luma(im));
        Self { pleines: [a, b], demies: [a2, b2] }
    }
}

/// Deplacements essayes a demi-resolution : (entre colonnes, dans la colonne).
/// Un rectangle, et bien plus loin dans la colonne : un coup de molette fait defiler de 60 pixels par image.
fn portee() -> Vec<(i32, std::ops::RangeInclusive<i32>)> {
    let (rx, ry) = (RX / 2, RY / 2);
    (-ry..=ry).map(|dy| (dy, if dy == 0 { -LOIN / 2..=LOIN / 2 } else { -rx..=rx })).collect()
}

/// Les memes, un par un : (dans la colonne, entre colonnes).
fn portee_plate() -> Vec<(i32, i32)> {
    portee().into_iter().flat_map(|(dy, dx)| dx.map(move |dx| (dx, dy))).collect()
}

/// Deplacements qui expliquent le mieux l'image, les plus utiles d'abord. Recherche a demi-resolution, puis au pixel.
/// `grossiers` : ecarts a demi-resolution deja calcules par la carte graphique.
fn mouvements(l: &Lumas, grossiers: Option<(Vec<u16>, usize)>, maxi: usize) -> Vec<(i32, i32)> {
    let [a, b] = &l.pleines;
    let tous = portee_plate();
    let (sad, nv) = grossiers.unwrap_or_else(|| ecarts(&l.demies[0], &l.demies[1], L / 2, HAUT / 2, 8, &portee()));
    // un peu plus de candidats que necessaire : l'ordre peut changer a pleine resolution
    let gros = choisir(&sad, nv, tous.iter().position(|v| *v == (0, 0)).unwrap(), maxi + 2);
    if gros.is_empty() {
        return vec![];
    }
    let mut fins = vec![(0, 0)];
    for k in gros {
        let (x, y) = (2 * tous[k].0, 2 * tous[k].1);
        for d in 0..9 {
            let v = (x + d % 3 - 1, y + d / 3 - 1);
            if !fins.contains(&v) {
                fins.push(v);
            }
        }
    }
    let v: Vec<_> = fins.iter().map(|&(x, y)| (y, x..=x)).collect();
    let (sad, nv) = ecarts(a, b, L, HAUT, 16, &v);
    choisir(&sad, nv, 0, maxi).into_iter().map(|k| fins[k]).collect()
}

pub struct Codeur {
    /// images par seconde voulues ; None = toujours exact
    pub cible: Option<f32>,
    pub plancher: f32,
    pub m: f32,
    dose: f32,
    /// budget reel / budget theorique, ajuste sur la cadence obtenue
    pub marge: f32,
    age: Vec<u8>,
    /// image voulue precedente, et images depuis lesquelles chaque carre de 8 pixels est immobile
    dernier: Vec<u16>,
    fixes: Vec<u8>,
    table: Table,
    vecteurs: [i32; NV],
    /// dessiner derriere le balayage de la dalle
    pub synchro: bool,
    /// duree estimee de la derniere image, en cycles
    duree: f32,
    /// avance de la dalle sur le dessin, d'apres les durees prevues, en cycles
    pub retard: f32,
    /// part du temps de chaque image qu'on s'autorise a remplir : des images plus legeres arrivent plus tot
    pub charge: f32,
    glisse: usize,
    /// PC charge : moitie moins d'essais par image a chaque palier (0 a 2)
    pub econome: u8,
    /// memoire reutilisee d'une image a l'autre
    aplats: Vec<f32>,
    /// pour les mesures : nombre maximal de deplacements cherches, copie de la ligne voisine
    pub cherches: usize,
    /// carte graphique qui aide a la recherche ; trop occupee, on la laisse tranquille `repos` images, puis deux fois plus
    carte: Option<Chercheur>,
    repos: u32,
    pause: u32,
    /// recherches faites par la carte, pour l'affichage
    pub aidees: u32,
    pub voisine: bool,
}

impl Codeur {
    pub fn new(cible: Option<f32>, niveau: usize) -> Self {
        let plancher = [4., 1., 0.3, 0.1, 0.01][niveau.clamp(1, 5) - 1];
        Self { cible, plancher, m: f32::INFINITY, dose: 0.5, marge: cible.map_or(1., marge_max), age: vec![0; PIXELS], dernier: vec![0; PIXELS], fixes: vec![0; PIXELS], table: Table::new(), vecteurs: [0; NV], synchro: true, duree: 0., retard: 0., charge: 1., glisse: 0, econome: 0, aplats: vec![f32::INFINITY; PIXELS * NL], cherches: 3, voisine: true, carte: None, repos: 0, pause: 1, aidees: 0 }
    }

    /// Fait chercher les mouvements par la carte graphique, s'il y en a une assez rapide.
    pub fn avec_carte(mut self) -> Self {
        // les ecarts vont par deux : un deplacement de plus, jamais choisi, complete un nombre impair
        self.carte = mouv::meilleure(&portee_plate());
        self
    }

    fn palette(&self, avant: &[u16], im: &[u16], poids: &[i32], exacte: bool) -> Palette {
        let mut table = self.table.clone();
        let (modifies, pr) = if exacte {
            let m = table.adapter(avant, im);
            let numero = table.numero.iter().map(|&n| n.wrapping_sub(1) as u8).collect();
            let erreur = table.numero.iter().map(|&n| if n == 0 { 1 << 24 } else { 0 }).collect();
            (m, Proches { numero, erreur })
        } else {
            preparer_table(&mut table, avant, im, 24)
        };
        let e_table = im.iter().zip(poids).map(|(&c, &p)| p as f32 * pr.erreur[c as usize] as f32).collect();
        Palette { table, modifies, numero: pr.numero, e_table }
    }

    pub fn image(&mut self, avant: &[u16], im: &[u16]) -> Essai {
        // une image peut deborder un peu : la suivante rattrape. En moyenne on remplit tout le temps disponible
        let periode = self.cible.map_or(f32::INFINITY, |c| 48e6 / c * self.marge * self.charge);
        // a 30 images/s, un dessin de deux balayages n'a droit a aucun retard
        let reserve = if self.cible.is_some_and(|c| c > 32.) { RESERVE * 48e6 / 60. } else { 0. };
        let budget = periode + reserve - self.retard;
        let depart = if self.m.is_finite() { self.m } else { 4. };
        let tenter = self.cible.is_none() || self.m > 5.;
        let perte = self.cible.is_some();
        const PART: usize = 40 * L;
        let mut ecran = Plans::vide();
        let mut but = Plans::vide();
        self.repos = self.repos.saturating_sub(1);
        let carte = self.carte.as_ref().filter(|_| self.repos == 0);
        let cherchee = carte.is_some();
        // la carte cherche pendant que le processeur prepare le reste
        let (tex, lumas) = rayon::join(|| texture(im), || {
            let l = Lumas::new(avant, im);
            carte.inspect(|c| c.lancer(&l.demies));
            l
        });
        for z in (0..HAUT / 8).flat_map(|y| (0..L / 8).map(move |x| (y * L + x) * 8)) {
            let pareil = (0..8).all(|j| im[z + j * L..][..8] == self.dernier[z + j * L..][..8]);
            let n = if pareil { self.fixes[z].saturating_add(1) } else { 0 };
            (0..8).for_each(|j| self.fixes[z + j * L..][..8].fill(n));
        }
        self.dernier.copy_from_slice(im);
        let (mut poids_im, mut e_saut, mut pareils) = (vec![0i32; PIXELS], vec![0f32; PIXELS], vec![1u16; PIXELS]);
        rayon::scope(|s| {
            let age = &self.age;
            let (tex, fixes) = (&tex, &self.fixes);
            let l = ecran.parts(PART).into_iter().zip(but.parts(PART)).zip(poids_im.chunks_mut(PART)).zip(e_saut.chunks_mut(PART)).zip(pareils.chunks_mut(PART));
            for (k, ((((mut a, mut b), p), e), n)) in l.enumerate() {
                s.spawn(move |_| {
                    let z = k * PART..(k + 1) * PART;
                    let z0 = k * PART;
                    let (av, im, age) = (&avant[z.clone()], &im[z.clone()], &age[z]);
                    a.remplir(av);
                    b.remplir(im);
                    for i in 0..PART {
                        let c = rvb(im[i]);
                        p[i] = (poids(c) * tex[z0 + i] as i32).max(1);
                        e[i] = if av[i] == im[i] { 0. } else { (p[i] * ecart(rvb(av[i]), c)) as f32 * (1. + age[i] as f32 * VIEILLIR) };
                        if fixes[z0 + i] >= IMMOBILE {
                            p[i] *= RETOUCHE;
                        }
                    }
                    for i in (0..PART).rev() {
                        if i % L != L - 1 && im[i] == im[i + 1] {
                            n[i] = n[i + 1] + 1;
                        }
                    }
                });
            }
        });
        let mut e_plage = std::mem::take(&mut self.aplats);
        let mut occupee = false;
        let (mut trouves, mut exacte, mut proche) = (vec![], None, None);
        rayon::scope(|s| {
            let moi = &*self;
            let (p, o, lumas) = (&poids_im, &mut occupee, &lumas);
            let (t, x, y) = (&mut trouves, &mut exacte, &mut proche);
            s.spawn(move |_| {
                let g = carte.and_then(|c| c.lire(PATIENCE));
                *o = carte.is_some() && g.is_none();
                *t = mouvements(lumas, g, moi.cherches);
            });
            if tenter {
                s.spawn(move |_| *x = Some(moi.palette(avant, im, p, true)));
            }
            if perte {
                s.spawn(move |_| *y = Some(moi.palette(avant, im, p, false)));
                for (k, z) in e_plage.chunks_mut(20 * L * NL).enumerate() {
                    s.spawn(move |_| for (q, z) in z.chunks_mut(L * NL).enumerate() { erreurs_aplats(&im[(k * 20 + q) * L..][..L], &p[(k * 20 + q) * L..][..L], z) });
                }
            }
        });
        if occupee {
            self.pause = (2 * self.pause).min(60);
            self.repos = self.pause;
        } else if cherchee {
            self.pause = 1;
            self.aidees += 1;
        }
        // le contenu avance dans le sens du dessin : par paquets parcourus a l'envers, sa source n'est pas encore ecrasee
        let paquet = if trouves.first().is_some_and(|v| v.1 <= -PAQUET_VITESSE) { PAQUET } else { 0 }.max(1);
        let voisine = if paquet > 1 { 1 } else { -1 };
        let glisse = trouves.first().filter(|v| v.1 == 0 && v.0 < 0).map_or(0, |v| -v.0 as usize);
        let mut v: Vec<(i32, i32)> = trouves.into_iter().filter(|v| v.1 != 0 || v.0 > 0).collect();
        if self.voisine {
            for x in [(0, voisine), (1, voisine), (-1, voisine)] {
                if v.len() < NV && !v.contains(&x) {
                    v.push(x);
                }
            }
        }
        v.truncate(NV);
        // garde a sa place ce que la calculatrice connait deja
        let mut vecteurs = [(0, 0); NV];
        let lin = |v: &(i32, i32)| v.1 * L as i32 + v.0;
        v.retain(|x| match self.vecteurs.iter().position(|&a| a == lin(x)) {
            Some(j) if vecteurs[j] == (0, 0) => { vecteurs[j] = *x; false }
            _ => true,
        });
        for x in v {
            let j = vecteurs.iter().position(|a| *a == (0, 0)).unwrap();
            vecteurs[j] = x;
        }
        // un dessin parti trop tard est rattrape par le balayage suivant ; plus long que deux balayages, il l'est toujours
        let tours = self.duree / (348. * C_COLONNE);
        let depart_max = self.synchro.then(|| if tours > 1.97 { HAUT } else { (((1.95 - tours) * 348. - paquet as f32) as usize).clamp(12, HAUT) });
        let k = Commun { avant, im, ecran: &ecran, but: &but, poids: &poids_im, e_saut: &e_saut, e_plage: &e_plage, pareils: &pareils, vecteurs, depart_max, paquet, glisse_avant: self.glisse };
        let (dose, anciens) = (self.dose, self.vecteurs);
        // un decalage peut aussi detruire des sources utiles : chaque essai est alors fait avec et sans
        let variantes = if glisse > 0 { 2 } else { 1 };
        let tour = |ms: &[f32]| -> Vec<Essai> {
            (0..ms.len() * variantes).into_par_iter().with_max_len(1).map(|j| {
                let m = ms[j / variantes];
                let t = if m == EXACT { exacte.as_ref() } else { proche.as_ref() }.unwrap();
                let avec = |dose| essai(&k, t, &anciens, if j % variantes == 0 { glisse } else { 0 }, m, dose);
                if m != EXACT {
                    return avec(dose);
                }
                // une grosse image isolee peut n'etre freinee que par l'USB, ou que par le processeur
                let e: Vec<Essai> = [dose, 0.95, 0.75, 0.15].into_par_iter().with_max_len(1).map(avec).collect();
                e.into_iter().min_by(|a, b| a.duree().total_cmp(&b.duree())).unwrap()
            }).collect()
        };
        let mut ms = vec![];
        if tenter {
            ms.push(EXACT);
        }
        if perte {
            let essais: &[f32] = match self.econome + (variantes - 1) as u8 {
                0 => &[8., 4., 2.5, 1.8, 1.5, 1.35, 1.25, 1.18, 1.12, 1.07, 1.03, 1., 0.97, 0.94, 0.9, 0.86, 0.81, 0.75, 0.67, 0.55, 0.4, 0.25, 0.1, 0.05],
                1 => &[8., 3., 1.8, 1.4, 1.2, 1.08, 0.97, 0.87, 0.75, 0.6, 0.35, 0.1],
                _ => &[4., 1.5, 1.15, 0.97, 0.75, 0.3],
            };
            ms.extend(essais.iter().map(|x| (depart * x).clamp(self.plancher, 64.)));
        }
        let mut r = tour(&ms);
        let i = r.iter().position(|e| e.duree() <= budget).unwrap_or(r.len() - 1) / variantes;
        let m = ms[i];
        let i = (i * variantes..(i + 1) * variantes).min_by(|&a, &b| r[a].duree().total_cmp(&r[b].duree())).unwrap();
        let glisse = if i % variantes == 0 { glisse } else { 0 };
        let b = r.swap_remove(i);
        self.aplats = e_plage;
        self.table = if m == EXACT { exacte } else { proche }.unwrap().table;
        if glisse > 0 {
            self.glisse = glisse;
        }
        for (a, x) in self.vecteurs.iter_mut().zip(&vecteurs) {
            if *x != (0, 0) {
                *a = lin(x);
            }
        }
        if m == EXACT {
            self.m = f32::INFINITY;
        } else {
            self.m = m;
        }
        self.duree = b.duree();
        self.retard = if periode.is_finite() { (self.retard + self.duree - periode).max(0.) } else { 0. };
        self.dose = (self.dose + 0.15 * ((b.usb - b.cpu) / b.duree())).clamp(0.05, 0.95);
        for (((g, &b), &i), &a) in self.age.iter_mut().zip(&b.image).zip(im).zip(avant) {
            *g = if b == i { 0 } else if b == a { g.saturating_add(1) } else { 1 };
        }
        b
    }
}

/// Poids de 1 a 8 : 8 dans une zone lisse, moins dans une texture, ou l'oeil ne voit pas l'erreur.
/// On prend le cote le plus calme de chaque pixel, pour garder propre le bord d'une zone lisse.
fn texture(im: &[u16]) -> Vec<u8> {
    const C: usize = 4;
    let mut lum = vec![0i16; PIXELS];
    lum.par_chunks_mut(20 * L).zip(im.par_chunks(20 * L)).for_each(|(l, im)| {
        l.iter_mut().zip(im).for_each(|(l, &p)| { let c = rvb(p); *l = ((3 * c.0 + 6 * c.1 + c.2) / 10) as i16 });
    });
    // activite par case de 4x4 : ecart moyen aux voisins
    let (cl, ch) = (L / C, HAUT / C);
    let mut act = vec![0f32; cl * ch];
    act.par_chunks_mut(cl).enumerate().with_min_len(5).for_each(|(cy, act)| {
        for y in cy * C..(cy * C + C).min(HAUT - 1) {
            let (a, b) = (&lum[y * L..][..L], &lum[(y + 1) * L..][..L]);
            for x in 0..L - 1 {
                act[x / C] += ((a[x] - a[x + 1]).abs() + (a[x] - b[x]).abs()) as f32 / (2 * C * C) as f32;
            }
        }
    });
    let mut r = vec![8u8; PIXELS];
    r.par_chunks_mut(L).enumerate().with_min_len(20).for_each(|(y, r)| {
        let cy = y / C;
        let vy = if y % C < C / 2 { cy.saturating_sub(1) } else { (cy + 1).min(ch - 1) };
        // les deux moities d'une case ont le meme voisin
        for (m, r) in r.chunks_mut(C / 2).enumerate() {
            let cx = m / 2;
            let vx = if m % 2 == 0 { cx.saturating_sub(1) } else { (cx + 1).min(cl - 1) };
            let a = act[cy * cl + cx].min(act[cy * cl + vx]).min(act[vy * cl + cx]).min(act[vy * cl + vx]);
            r.fill((8. / (1. + TEXTURE * a)).round().max(1.) as u8);
        }
    });
    r
}

/// Erreur du meilleur aplat pour chaque depart et chaque longueur d'une ligne.
fn erreurs_aplats(im: &[u16], poids: &[i32], sortie: &mut [f32]) {
    let mut c = [[0i64; 5]; L + 1];
    for x in 0..L {
        let q = rvb(im[x]);
        let p = poids[x];
        let (p, q) = (p as i64, (q.0 as i64, q.1 as i64, q.2 as i64));
        let v = [p, p * q.0, p * q.1, p * q.2, p * (3 * q.0 * q.0 + 6 * q.1 * q.1 + q.2 * q.2)];
        for z in 0..5 {
            c[x + 1][z] = c[x][z] + v[z];
        }
    }
    for x in 0..L {
        for (o, n) in sortie[x * NL..].iter_mut().zip(LONGUEURS) {
            if x + n > L {
                *o = f32::INFINITY;
                continue;
            }
            let d = |z: usize| (c[x + n][z] - c[x][z]) as f32;
            *o = (d(4) - (3. * d(1) * d(1) + 6. * d(2) * d(2) + d(3) * d(3)) / d(0)).max(0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flux::{Alea, essai};

    /// Copie du decodeur de la calculatrice.
    struct Ecran {
        vram: Vec<u8>,
        table: [[u8; 2]; 256],
        vecteurs: [i32; NV],
        glisse: i32,
        curseur: usize,
    }
    impl Ecran {
        fn lire(&mut self, octets: &[u8]) {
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
                                    assert_eq!((o[0], o[4]), (A_COPIE[1], 0x19));
                                    self.vecteurs[j] = i32::from_le_bytes([0, o[1], o[2], o[3]]) >> 8;
                                    self.curseur = usize::MAX / 2;
                                } else if a == A_VECTEUR_G + 1 {
                                    let o = lu(5);
                                    assert_eq!((o[0], o[4]), (A_COPIE[1], 0x19));
                                    self.glisse = i32::from_le_bytes([0, o[1], o[2], o[3]]) >> 8;
                                    self.curseur = usize::MAX / 2;
                                } else {
                                    self.curseur = a as usize - 0xD40000;
                                }
                            }
                            2 => break,
                            6 | 7 => { lu(3); }
                            8 => {
                                let n = lu(1)[0] as usize / 2 + 1;
                                let c: [u8; 2] = lu(2).try_into().unwrap();
                                for _ in 0..n {
                                    self.vram[self.curseur..self.curseur + 2].copy_from_slice(&c);
                                    self.curseur += 2;
                                }
                            }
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
                        self.curseur += (A_SAUTS + 18 - a) as usize;
                    } else if a == A_TABLE_V || a == A_TABLE_J {
                        if a == A_TABLE_J {
                            self.curseur += 2 * lu(1)[0] as usize;
                        }
                        let n = (250 - lu(1)[0] as usize) / 10;
                        for &q in lu(n) {
                            self.vram[self.curseur..self.curseur + 2].copy_from_slice(&self.table[q as usize]);
                            self.curseur += 2;
                        }
                    } else if a == A_GLISSE {
                        for i in (0..2 * lu(1)[0] as usize).rev() {
                            self.vram[self.curseur + i] = self.vram[((self.curseur + i) as i32 + self.glisse) as usize];
                        }
                    } else if let Some(j) = rang(&A_MOUV) {
                        for _ in 0..lu(1)[0] {
                            self.vram[self.curseur] = self.vram[(self.curseur as i32 + self.vecteurs[j]) as usize];
                            self.curseur += 1;
                        }
                    } else {
                        let n = match rang(&A_PLAGE) {
                            Some(j) => j + 2,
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
        fn image(&self) -> Vec<u16> {
            self.vram.chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
        }
    }

    /// La carte et le processeur choisissent les memes mouvements.
    #[test]
    fn carte() {
        let Some(c) = mouv::meilleure(&portee_plate()) else { return };
        let mut g = Alea(5);
        let photo: Vec<u16> = (0..PIXELS).map(|_| g.suivant() as u16).collect();
        for (dx, dy) in [(0, 0), (12, 0), (-60, 0), (7, -20), (-23, 39)] {
            let im: Vec<u16> = (0..PIXELS as i32).map(|i| photo[(i + dy * L as i32 + dx).rem_euclid(PIXELS as i32) as usize]).collect();
            let l = Lumas::new(&photo, &im);
            c.lancer(&l.demies);
            let r = c.lire(std::time::Duration::from_secs(2)).unwrap();
            let (sad, nv) = ecarts(&l.demies[0], &l.demies[1], L / 2, HAUT / 2, 8, &portee());
            assert!(r.1 >= nv && r.0.chunks(r.1).zip(sad.chunks(nv)).all(|(r, s)| r[..nv] == *s));
            assert_eq!(mouvements(&l, Some(r), 3), mouvements(&l, None, 3));
        }
    }

    /// Une photo qui defile : sollicite les recopies dans tous les sens.
    fn defilement(t: i32, dx: i32, dy: i32) -> Vec<u16> {
        (0..PIXELS as i32).map(|i| {
            let (x, y) = ((i % L as i32 + t * dx) as f32, (i / L as i32 + t * dy) as f32);
            let f = |a: f32, b: f32| ((x * a + y * b).sin() * 0.5 + 0.5) * ((x * b * 3.1).cos() * 0.25 + 0.75);
            ((f(0.05, 0.09) * 31.) as u16) << 11 | ((f(0.11, 0.03) * 63.) as u16) << 5 | (f(0.02, 0.2) * 31.) as u16
        }).collect()
    }

    fn verifier(cible: Option<f32>, images: impl Iterator<Item = Vec<u16>>) -> [usize; 5] {
        let mut c = Codeur::new(cible, 5);
        let mut e = Ecran { vram: vec![0; 2 * PIXELS], table: [[0; 2]; 256], vecteurs: [0; NV], glisse: 0, curseur: 0 };
        let (mut avant, mut part) = (vec![0u16; PIXELS], [0; 5]);
        for (k, im) in images.enumerate() {
            let x = c.image(&avant, &im);
            e.lire(&x.octets);
            assert!(e.image() == x.image, "image {k} : l'ecran differe de la prevision");
            if cible.is_none() {
                assert!(x.image == im, "image {k} : pas exacte");
            }
            part.iter_mut().zip(x.part).for_each(|(a, b)| *a += b);
            avant = x.image;
        }
        part
    }

    #[test]
    fn exact() {
        let mut g = Alea(7);
        let mut im = vec![0u16; PIXELS];
        verifier(None, (0..24).map(|k| { im = essai(k % 3, &im, &mut g); im.clone() }).collect::<Vec<_>>().into_iter());
        verifier(None, (0..8).map(|t| defilement(t, 3, -2)));
    }

    #[test]
    fn perte() {
        let mut g = Alea(8);
        let mut im = vec![0u16; PIXELS];
        for cible in [15., 60.] {
            verifier(Some(cible), (0..24).map(|k| { im = essai(k % 3, &im, &mut g); im.clone() }).collect::<Vec<_>>().into_iter());
        }
        for (dx, dy) in [(2, 0), (-2, 0), (0, 3), (0, -3), (5, -4), (-5, 4)] {
            let part = verifier(Some(30.), (0..8).map(|t| defilement(t, dx, dy)));
            assert!(part[4] > PIXELS, "recopies inutilisees pour {dx},{dy} : {part:?}");
        }
    }
}
