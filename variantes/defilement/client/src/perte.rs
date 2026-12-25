//! Perte adaptative : tenir une cadence en degradant le moins possible.
//! Pour chaque image on cherche les operations qui minimisent `temps + m * erreur visible`,
//! et on regle `m` pour que le temps tienne dans le budget. Rien n'est perdu si l'exact tient.
use crate::flux::*;

const BANDES: usize = 8;
const N: usize = PIXELS / BANDES;
/// Longueurs essayees pour les plages approchees.
const LONGUEURS: [usize; 13] = [2, 3, 4, 6, 8, 11, 16, 23, 32, 48, 64, 96, 127];

pub struct Regleur {
    pub cible: f32,
    /// prix minimal d'une erreur : fixe le niveau de perte maximal
    pub plancher: f32,
    /// prix de l'erreur a la derniere image ; infini = exact
    pub m: f32,
    dose: f32,
    /// budget reel / budget theorique, ajuste sur la cadence obtenue
    pub marge: f32,
    age: Vec<u8>,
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

/// Fidelite en dB, 60 au plus.
pub fn psnr(a: &[u16], b: &[u16]) -> f64 {
    let e: i64 = a.iter().zip(b).map(|(&a, &b)| ecart(rvb(a), rvb(b)) as i64).sum();
    let e = e as f64 * 16. / 10. / PIXELS as f64;
    if e == 0. { 60. } else { (10. * (65025. / e).log10()).min(60.) }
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

/// Donnees d'une bande, communes a tous les essais.
struct Bande<'a> {
    avant: &'a [u16],
    im: &'a [u16],
    /// erreur si on ne touche pas au pixel, si on prend la table
    e_saut: Vec<f32>,
    e_table: Vec<f32>,
    /// sommes cumulees ponderees : poids, r, v, b, carres
    cumul: Vec<[i32; 5]>,
}

struct Trace {
    ops: Vec<(u8, u32)>,
    usb: f32,
    cpu: f32,
}

impl<'a> Bande<'a> {
    fn new(avant: &'a [u16], im: &'a [u16], age: &[u8], pr: &Proches) -> Self {
        let mut cumul = Vec::with_capacity(N + 1);
        let mut s = [0i32; 5];
        cumul.push(s);
        let (mut e_saut, mut e_table) = (Vec::with_capacity(N), Vec::with_capacity(N));
        for i in 0..N {
            let x = rvb(im[i]);
            let p = poids(x);
            e_saut.push(if avant[i] == im[i] { 0. } else { (p * ecart(rvb(avant[i]), x)) as f32 * (1. + age[i] as f32 * 0.5) });
            e_table.push(p as f32 * pr.erreur[im[i] as usize] as f32);
            // wrapping : seules les differences comptent, et elles tiennent sur 127 pixels
            for (s, v) in s.iter_mut().zip([p, p * x.0, p * x.1, p * x.2, p * (3 * x.0 * x.0 + 6 * x.1 * x.1 + x.2 * x.2)]) {
                *s = s.wrapping_add(v);
            }
            cumul.push(s);
        }
        Self { avant, im, e_saut, e_table, cumul }
    }

    /// Erreur et couleur de la meilleure plage unie sur n pixels.
    fn unie(&self, i: usize, n: usize) -> (f32, [f32; 3]) {
        let (a, b) = (&self.cumul[i], &self.cumul[i + n]);
        let d = |k: usize| b[k].wrapping_sub(a[k]) as f32;
        let (p, r, v, bl) = (d(0), d(1), d(2), d(3));
        ((d(4) - (3. * r * r + 6. * v * v + bl * bl) / p).max(0.), [r / p, v / p, bl / p])
    }

    fn couleur(&self, i: usize, n: usize) -> u16 {
        if self.im[i..i + n].iter().all(|&p| p == self.im[i]) {
            return self.im[i];
        }
        let c = self.unie(i, n).1;
        let a = |x: f32, m: f32| x.round().clamp(0., m) as u16;
        a(c[0] / 2., 31.) << 11 | a(c[1], 63.) << 5 | a(c[2] / 2., 31.)
    }

    fn planifier(&self, m: f32, dose: f32) -> Trace {
        let c = |octets: f32, cycles: f32| dose * octets * USB + (1. - dose) * (cycles + octets * CPU);
        let (c_copie, c_num, c_plage, c_saut, c_joint) = (c(1.05, D_COPIE), c(1.05, D_NUMEROS), c(3., D_PLAGE), c(2., D_SAUT), c(1., D_JOINT));
        let (p_copie, p_num, p_plage) = (c(2., D_PIXEL), c(1., D_PIXEL_TABLE), c(0., D_PIXEL));
        const INF: (f32, u32) = (f32::INFINITY, 0);
        let mut cout = vec![0f32; N + 1];
        let mut choix = vec![(SAUT, 0u32); N];
        let mut dessin = vec![(COPIE, 0u32); N];
        let (mut copie, mut num, mut saut, mut joint) = (INF, INF, INF, INF);
        let mut c_dessin = f32::INFINITY; // au pixel i + 1
        let mut plage = 0;
        for i in (0..N).rev() {
            plage = if i + 1 < N && self.im[i] == self.im[i + 1] { plage + 1 } else { 1 };
            let suivant = cout[i + 1];
            let ouvrir = |x: (f32, u32), p: f32| if x.0 < suivant { (x.0 + p, x.1 + 1) } else { (suivant + p, 1) };
            copie = ouvrir(copie, p_copie);
            num = ouvrir(num, p_num + m * self.e_table[i]);
            let e = m * self.e_saut[i];
            joint = if joint.0 < c_dessin && joint.1 < 255 { (joint.0 + e, joint.1 + 1) } else { (c_dessin + e, 1) };
            // un saut qui finit la bande est gratuit
            saut = if i + 1 == N { (e - c_saut, 1) } else { ouvrir(saut, e) };

            let mut b = (copie.0 + c_copie, COPIE, copie.1);
            if num.0 + c_num < b.0 {
                b = (num.0 + c_num, NUMEROS, num.1);
            }
            c_dessin = b.0;
            dessin[i] = (b.1, b.2);
            let mut essayer = |n: usize, e: f32| {
                let p = cout[i + n] + c_plage + p_plage * n as f32 + m * e;
                if p < b.0 {
                    b = (p, PLAGE, n as u32);
                }
            };
            essayer(plage.min(127), 0.);
            for n in LONGUEURS {
                if i + n > N {
                    break;
                }
                let e = self.unie(i, n).0;
                // trop d'erreur pour etre rentable, et ca ne fait qu'empirer
                if m * e > 60. * n as f32 + 300. {
                    break;
                }
                essayer(n, e);
            }
            if saut.0 + c_saut <= b.0 {
                b = (saut.0 + c_saut, SAUT, saut.1);
            }
            if joint.0 + c_joint < b.0 {
                b = (joint.0 + c_joint, JOINT, joint.1);
            }
            cout[i] = b.0;
            choix[i] = (b.1, b.2);
        }
        let mut t = Trace { ops: Vec::new(), usb: 0., cpu: 0. };
        let (mut octets, mut cycles, mut i) = (2f32, 0f32, 0);
        while i < N {
            let (genre, n) = choix[i];
            t.ops.push((genre, n));
            i += n as usize;
            let mut op = (genre, n);
            if genre == JOINT {
                octets += 1.;
                cycles += D_JOINT;
                op = dessin[i];
                t.ops.push(op);
                i += op.1 as usize;
            }
            let x = op.1 as f32;
            let (o, d) = match op.0 {
                COPIE => (1.05 + 2. * x, D_COPIE + D_PIXEL * x),
                NUMEROS => (1.05 + x, D_NUMEROS + D_PIXEL_TABLE * x),
                PLAGE => (3., D_PLAGE + D_PIXEL * x),
                _ if i == N => (0., 0.),
                _ => (2., D_SAUT),
            };
            octets += o;
            cycles += d;
        }
        t.usb = octets * USB;
        t.cpu = cycles + octets * CPU;
        t
    }
}

impl Regleur {
    /// `niveau` : perte maximale, de 1 (a peine visible) a 5 (tout pour la cadence).
    pub fn new(cible: f32, niveau: usize) -> Self {
        let plancher = [4., 1., 0.3, 0.1, 0.01][niveau.clamp(1, 5) - 1];
        Self { cible, plancher, m: f32::INFINITY, dose: 0.5, marge: 1., age: vec![0; PIXELS] }
    }

    /// Rend l'image qui sera affichee et ses octets.
    pub fn image(&mut self, avant: &[u16], im: &[u16], table: &mut Option<Table>) -> (Vec<u16>, Flux) {
        let budget = 48e6 / self.cible * self.marge;
        // l'exact est loin de tenir quand la derniere image a du beaucoup perdre : inutile de l'essayer
        if table.is_none() || self.m > 20. {
            let mut f = Flux::default();
            let mut exact = table.clone();
            let duree = f.image(avant, im, exact.as_mut());
            if table.is_none() || duree <= budget {
                *table = exact;
                self.m = f32::INFINITY;
                self.age.fill(0);
                return (im.to_vec(), f);
            }
        }
        let t = table.as_mut().unwrap();
        let (modifies, pr) = preparer_table(t, avant, im, 24);
        let fixe = modifies.len() as f32 * 2.5;
        let depart = if self.m.is_finite() { self.m } else { 4. };
        let dose = self.dose;
        let age = &self.age;
        let bandes: Vec<Bande> = std::thread::scope(|s| {
            let pr = &pr;
            let l: Vec<_> = (0..BANDES).map(|k| { let z = k * N..(k + 1) * N; s.spawn(move || Bande::new(&avant[z.clone()], &im[z.clone()], &age[z], pr)) }).collect();
            l.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let essayer = |ms: &[f32]| -> Vec<(f32, f32, Vec<Trace>)> {
            let par_bande: Vec<Vec<Trace>> = std::thread::scope(|s| {
                let l: Vec<_> = bandes.iter().map(|b| s.spawn(move || ms.iter().map(|&m| b.planifier(m, dose)).collect::<Vec<_>>())).collect();
                l.into_iter().map(|t| t.join().unwrap()).collect()
            });
            let mut r: Vec<_> = ms.iter().map(|_| (fixe * USB, fixe * CPU, Vec::new())).collect();
            for b in par_bande {
                for (r, t) in r.iter_mut().zip(b) {
                    r.0 += t.usb;
                    r.1 += t.cpu;
                    r.2.push(t);
                }
            }
            r
        };
        // grille autour du dernier reglage, puis interpolation
        let ms: Vec<f32> = [8f32, 2., 1.2, 0.8, 0.4, 0.1].iter().map(|x| (depart * x).clamp(self.plancher, 64.)).collect();
        let r = essayer(&ms);
        let d: Vec<f32> = r.iter().map(|x| x.0.max(x.1)).collect();
        self.m = match d.iter().position(|&x| x <= budget) {
            Some(0) => ms[0],
            Some(k) => {
                let x = ((d[k - 1] - budget) / (d[k - 1] - d[k]).max(1.)).clamp(0., 1.);
                ms[k - 1] * (ms[k] / ms[k - 1]).powf(x)
            }
            None => *ms.last().unwrap(),
        };
        let (usb, cpu, traces) = essayer(&[self.m]).pop().unwrap();
        self.dose = (self.dose + 0.15 * ((usb - cpu) / usb.max(cpu))).clamp(0.05, 0.95);

        let mut r = avant.to_vec();
        let mut ops = Vec::new();
        for (k, tr) in traces.iter().enumerate() {
            let (b, r) = (&bandes[k], &mut r[k * N..(k + 1) * N]);
            let mut i = 0;
            for &(genre, n) in &tr.ops {
                let z = i..i + n as usize;
                match genre {
                    COPIE => r[z].copy_from_slice(&b.im[i..i + n as usize]),
                    NUMEROS => z.for_each(|j| r[j] = t.couleurs[pr.numero[b.im[j] as usize] as usize].unwrap()),
                    PLAGE => { let c = b.couleur(i, n as usize); r[z].fill(c) }
                    _ => debug_assert!(r[z.clone()] == b.avant[z]),
                }
                i += n as usize;
            }
            ops.extend_from_slice(&tr.ops);
        }
        let mut f = Flux::default();
        f.operations(&r, t, &modifies, &ops);
        for i in 0..PIXELS {
            self.age[i] = if r[i] == im[i] { 0 } else if r[i] == avant[i] { self.age[i].saturating_add(1) } else { 1 };
        }
        (r, f)
    }
}
