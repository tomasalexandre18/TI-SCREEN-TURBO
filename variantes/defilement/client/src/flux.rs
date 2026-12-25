//! Codage des images en paquets de 64 octets independants (voir PROTOCOLE.md).
//! Tout le calcul est fait ici : la calculatrice ne fait que des LDIR.

/// Une "ligne" ici est une colonne de l'ecran : la dalle balaie dans ce sens.
pub const LARG: usize = 240;
pub const HAUT: usize = 320;
pub const PIXELS: usize = LARG * HAUT;
const PAQUET: usize = 64;
const VRAM: u32 = 0xD40000;

#[derive(Default)]
pub struct Flux {
    pub octets: Vec<u8>,
}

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

pub const COPIE: u8 = 0;
pub const NUMEROS: u8 = 1;
pub const PLAGE: u8 = 2;
pub const SAUT: u8 = 3;
/// Saut suivi, dans la meme operation, d'une copie ou de numeros.
pub const JOINT: u8 = 4;
/// Durees en cycles a 48 MHz, un peu au-dessus des mesures : essaye sur les clips, c'est plus rapide que les valeurs exactes.
pub const USB: f32 = 48.5 * 64. / 62.; // par octet utile
pub const CPU: f32 = 850. / 62.; // DMA et mise en route d'un paquet, par octet utile
pub const D_COPIE: f32 = 65.;
pub const D_NUMEROS: f32 = 155.;
pub const D_PLAGE: f32 = 130.;
pub const D_SAUT: f32 = 95.;
pub const D_JOINT: f32 = 45.;
pub const D_PIXEL: f32 = 15.3;
pub const D_PIXEL_TABLE: f32 = 45.5;

/// L'USB et le calcul avancent en meme temps : une image dure le plus long des deux.
struct Plan {
    choix: Vec<u8>,
    long: Vec<u32>,
    /// copie ou numeros commencant a chaque pixel, pour suivre un saut joint
    dessin: Vec<(u8, u32)>,
    usb: f32,
    cpu: f32,
}

/// Suite d'operations la moins chere pour `dose * usb + (1 - dose) * cpu`.
fn planifier(avant: &[u16], image: &[u16], debut: usize, table: Option<&Table>, dose: f32) -> Plan {
    let c = |octets: f32, cycles: f32| dose * octets * USB + (1. - dose) * (cycles + octets * CPU);
    let (c_copie, c_num, c_plage, c_long, c_saut, c_loin, c_joint) =
        (c(1.05, D_COPIE), c(1.05, D_NUMEROS), c(3., D_PLAGE), c(6., D_PLAGE + 20.), c(2., D_SAUT), c(6., D_SAUT), c(1., D_JOINT));
    let (p_copie, p_num, p_plage) = (c(2., D_PIXEL), c(1., D_PIXEL_TABLE), c(0., D_PIXEL));
    let mut cout = vec![0f32; PIXELS + 1];
    let mut choix = vec![SAUT; PIXELS];
    let mut long = vec![0u32; PIXELS];
    let mut dessin = vec![(COPIE, 0u32); PIXELS];
    let mut c_dessin = vec![0f32; PIXELS];
    let (mut copie, mut num) = ((f32::INFINITY, 0u32), (f32::INFINITY, 0u32));
    let (mut plage, mut pareil) = (0u32, 0u32);
    for i in (debut..PIXELS).rev() {
        plage = if i + 1 < PIXELS && image[i] == image[i + 1] { plage + 1 } else { 1 };
        pareil = if avant[i] == image[i] { pareil + 1 } else { 0 };
        let suivant = cout[i + 1];
        let ouvrir = |x: (f32, u32), p: f32| if x.0 < suivant { (x.0 + p, x.1 + 1) } else { (suivant + p, 1) };
        copie = ouvrir(copie, p_copie);
        num = if table.is_some_and(|t| t.numero[image[i] as usize] != 0) { ouvrir(num, p_num) } else { (f32::INFINITY, 0) };
        let mut m = (copie.0 + c_copie, COPIE, copie.1);
        if num.0 + c_num < m.0 {
            m = (num.0 + c_num, NUMEROS, num.1);
        }
        dessin[i] = (m.1, m.2);
        c_dessin[i] = m.0;
        let p = cout[i + plage as usize] + if plage <= 127 { c_plage } else { c_long } + p_plage * plage as f32;
        if p < m.0 {
            m = (p, PLAGE, plage);
        }
        if pareil > 0 {
            let fin = i + pareil as usize;
            let p = if fin == PIXELS { 0. } else { cout[fin] + if pareil < 256 { c_saut } else { c_loin } };
            if p <= m.0 {
                m = (p, SAUT, pareil);
            }
            if table.is_some() && pareil < 256 && fin < PIXELS && c_dessin[fin] + c_joint < m.0 {
                m = (c_dessin[fin] + c_joint, JOINT, pareil);
            }
        }
        (cout[i], choix[i], long[i]) = m;
    }
    let (mut octets, mut cycles, mut i) = (12f32, 300f32, debut);
    while i < PIXELS {
        let (mut genre, mut n) = (choix[i], long[i]);
        i += n as usize;
        if genre == JOINT {
            octets += 1.;
            cycles += D_JOINT;
            (genre, n) = dessin[i];
            i += n as usize;
        }
        let x = n as f32;
        let (o, d) = match genre {
            COPIE => (1.05 + 2. * x, D_COPIE + D_PIXEL * x),
            NUMEROS => (1.05 + x, D_NUMEROS + D_PIXEL_TABLE * x),
            PLAGE => (if n <= 127 { 3. } else { 6. }, D_PLAGE + D_PIXEL * x),
            _ if i == PIXELS => (0., 0.),
            _ => (if n < 256 { 2. } else { 6. }, D_SAUT),
        };
        octets += o;
        cycles += d;
    }
    Plan { choix, long, dessin, usb: octets * USB, cpu: cycles + octets * CPU }
}

/// Une operation de table ne depasse pas la boucle deroulee de la calculatrice.
const NMAX: usize = 25;
/// Pixels par copie : l'operation doit tenir dans un paquet.
const CMAX: usize = 31;

impl Flux {
    fn reste(&self) -> usize {
        PAQUET - self.octets.len() % PAQUET
    }

    /// Bourre de zeros (= fin de paquet) si `n` octets ne tiennent plus.
    fn place(&mut self, n: usize) {
        if self.reste() < n {
            self.finir_paquet();
        }
    }

    fn finir_paquet(&mut self) {
        let n = self.octets.len().next_multiple_of(PAQUET);
        self.octets.resize(n, 0);
    }

    fn placer(&mut self, pixel: usize) {
        self.place(6);
        self.octets.extend([0, 0, 1]);
        self.octets.extend(&(VRAM + 2 * pixel as u32).to_le_bytes()[..3]);
    }

    fn sauter(&mut self, de: usize, a: usize) {
        match a - de {
            0 => {}
            n @ 1..=255 => {
                self.place(2);
                self.octets.extend([0, n as u8]);
            }
            _ => self.placer(a),
        }
    }

    /// Copie ou numeros, precedes d'un saut joint de `saut` pixels s'il n'est pas nul.
    fn dessiner(&mut self, pixels: &[u16], table: Option<&Table>, mut saut: usize) {
        let (code, taille, maxi) = if table.is_some() { (0x40, 1, NMAX) } else { (0, 2, CMAX) };
        let mut reste = pixels;
        while !reste.is_empty() {
            let entete = 1 + (saut > 0) as usize;
            self.place(entete + taille);
            let n = ((self.reste() - entete) / taille).min(reste.len()).min(maxi);
            self.octets.push(code | n as u8 | if saut > 0 { 0x20 } else { 0 });
            if saut > 0 {
                self.octets.push(saut as u8);
                saut = 0;
            }
            for &p in &reste[..n] {
                match table {
                    Some(t) => self.octets.push((t.numero[p as usize] - 1) as u8),
                    None => self.octets.extend(p.to_le_bytes()),
                }
            }
            reste = &reste[n..];
        }
    }

    fn plage(&mut self, n: usize, couleur: u16) {
        if n <= 127 {
            self.place(3);
            self.octets.push(0x80 | n as u8);
        } else {
            self.place(6);
            self.octets.push(0x80);
            self.octets.extend(&(2 * n as u32).to_le_bytes()[..3]);
        }
        self.octets.extend(couleur.to_le_bytes());
    }

    fn special(&mut self, code: u8) {
        self.place(3);
        self.octets.extend([0, 0, code]);
        self.finir_paquet();
    }

    pub fn demander_somme(&mut self) {
        self.special(3);
    }

    fn remplir_table(&mut self, table: &Table, modifies: &[usize]) {
        let mut reste = modifies;
        while let Some(&k) = reste.first() {
            self.place(7);
            let suite = reste.iter().enumerate().take_while(|&(i, &x)| x == k + i).count();
            let n = suite.min((self.reste() - 5) / 2);
            self.octets.extend([0, 0, 4, k as u8, n as u8]);
            for &x in &reste[..n] {
                self.octets.extend(table.couleurs[x].unwrap().to_le_bytes());
            }
            reste = &reste[n..];
        }
    }

    /// Ajoute ce qui change entre `avant` et `image`. Rien si rien ne change.
    /// Sans `table` (ancien programme sur la calculatrice), les pixels restent sur 2 octets.
    /// Rend la duree estimee sur la calculatrice, en cycles.
    pub fn image(&mut self, avant: &[u16], image: &[u16], table: Option<&mut Table>) -> f32 {
        assert!(avant.len() == PIXELS && image.len() == PIXELS);
        let Some(debut) = (0..PIXELS).find(|&i| avant[i] != image[i]) else { return 0. };
        let table: Option<&Table> = table.map(|t| {
            let m = t.adapter(avant, image);
            self.remplir_table(t, &m);
            &*t
        });
        // dosage qui egalise USB et calcul ; inutile de chercher pour une petite image
        let (mut bas, mut haut) = (0f32, 1f32);
        let mut plan = planifier(avant, image, debut, table, 0.5);
        for _ in 0..5 {
            let duree = plan.usb.max(plan.cpu);
            if duree < 300_000. || (plan.usb - plan.cpu).abs() < duree * 0.04 {
                break;
            }
            // le premier essai etait au milieu
            let d = (bas + haut) / 2.;
            if plan.cpu > plan.usb { haut = d } else { bas = d }
            plan = planifier(avant, image, debut, table, (bas + haut) / 2.);
        }
        let duree = plan.usb.max(plan.cpu);
        let Plan { choix, long, dessin, .. } = plan;
        self.placer(debut);
        let (mut i, mut curseur) = (debut, debut);
        while i < PIXELS {
            let n = long[i] as usize;
            match choix[i] {
                SAUT => {}
                JOINT => {
                    let fin = i + n;
                    let (genre, m) = (dessin[fin].0, dessin[fin].1 as usize);
                    // un saut entame par une operation precedente ne peut pas depasser 255
                    self.dessiner(&image[fin..fin + m], table.filter(|_| genre == NUMEROS), fin - curseur);
                    i = fin + m;
                    curseur = i;
                    continue;
                }
                genre => {
                    self.sauter(curseur, i);
                    if genre == PLAGE {
                        self.plage(n, image[i]);
                    } else {
                        self.dessiner(&image[i..i + n], table.filter(|_| genre == NUMEROS), 0);
                    }
                    curseur = i + n;
                }
            }
            i += n;
        }
        self.special(2);
        duree
    }

    /// Ecrit des operations deja choisies ; `image` est le resultat voulu a l'ecran.
    pub fn operations(&mut self, image: &[u16], table: &Table, modifies: &[usize], ops: &[(u8, u32)]) {
        self.remplir_table(table, modifies);
        self.placer(0);
        let (mut i, mut curseur) = (0, 0);
        for &(genre, n) in ops {
            let n = n as usize;
            if genre != SAUT && genre != JOINT {
                let mut saut = i - curseur;
                if genre == PLAGE || saut > 255 {
                    self.sauter(curseur, i);
                    saut = 0;
                }
                match genre {
                    PLAGE => self.plage(n, image[i]),
                    _ => self.dessiner(&image[i..i + n], (genre == NUMEROS).then_some(table), saut),
                }
                curseur = i + n;
            }
            i += n;
        }
        self.special(2);
    }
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

/// Petit generateur pseudo-aleatoire pour les essais.
pub struct Alea(pub u32);
impl Alea {
    pub fn suivant(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    pub fn sous(&mut self, n: usize) -> usize {
        self.suivant() as usize % n
    }
}

/// Images d'essai : bruit complet, bureau (rectangles unis + faux texte), petits changements.
pub fn essai(genre: usize, avant: &[u16], g: &mut Alea) -> Vec<u16> {
    let mut im = avant.to_vec();
    match genre {
        0 => im.iter_mut().for_each(|p| *p = g.suivant() as u16),
        1 => {
            im.fill(g.suivant() as u16);
            for _ in 0..12 {
                let (x, y) = (g.sous(LARG - 20), g.sous(HAUT - 20));
                let (l, h, c) = (1 + g.sous(LARG - x), 1 + g.sous(HAUT - y), g.suivant() as u16);
                for j in y..y + h {
                    im[j * LARG + x..j * LARG + x + l].fill(c);
                }
            }
            for _ in 0..4000 {
                let i = g.sous(PIXELS);
                im[i] = g.suivant() as u16;
            }
        }
        _ => {
            for _ in 0..g.sous(40) {
                let i = g.sous(PIXELS);
                let n = (1 + g.sous(300)).min(PIXELS - i);
                let c = g.suivant() as u16;
                let bruit = g.sous(2) == 0;
                im[i..i + n].iter_mut().for_each(|p| *p = if bruit { g.suivant() as u16 } else { c });
            }
        }
    }
    im
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copie de flux.asm : meme ordre, memes registres.
    fn decoder(octets: &[u8], vram: &mut [u8], curseur: &mut usize, table: &mut [Option<u16>; 256]) -> usize {
        assert_eq!(octets.len() % 64, 0);
        let mut images = 0;
        'paquet: for p in octets.chunks(64) {
            let mut t = p.to_vec();
            t.extend([0, 0, 0]);
            let (mut h, mut d) = (0, *curseur);
            loop {
                let a = t[h];
                h += 1;
                if a == 0 {
                    let n = t[h] as usize;
                    h += 1;
                    if n != 0 {
                        d += 2 * n;
                        continue;
                    }
                    let c = t[h];
                    h += 1;
                    *curseur = d;
                    match c {
                        0 => continue 'paquet,
                        1 => {
                            d = u32::from_le_bytes([t[h], t[h + 1], t[h + 2], 0]) as usize - VRAM as usize;
                            h += 3;
                        }
                        2 => {
                            images += 1;
                            continue 'paquet;
                        }
                        3 => continue 'paquet,
                        4 => {
                            let (k, n) = (t[h] as usize, t[h + 1] as usize);
                            h += 2;
                            assert!(n > 0 && k + n <= 256 && h + 2 * n <= 64);
                            for x in 0..n {
                                table[k + x] = Some(u16::from_le_bytes([t[h + 2 * x], t[h + 2 * x + 1]]));
                            }
                            h += 2 * n;
                        }
                        _ => panic!("code {c}"),
                    }
                } else if a < 0x80 {
                    if a & 0x20 != 0 {
                        d += 2 * t[h] as usize;
                        h += 1;
                    }
                    let n = a as usize & 0x1F;
                    assert!(n > 0);
                    if a & 0x40 != 0 {
                        assert!(n <= NMAX && h + n <= 64);
                        for k in 0..n {
                            let c = table[t[h + k] as usize].expect("couleur jamais envoyee");
                            vram[d..d + 2].copy_from_slice(&c.to_le_bytes());
                            d += 2;
                        }
                        h += n;
                    } else {
                        assert!(h + 2 * n <= 64, "copie coupee");
                        vram[d..d + 2 * n].copy_from_slice(&t[h..h + 2 * n]);
                        h += 2 * n;
                        d += 2 * n;
                    }
                } else {
                    let mut n = 2 * (a & 0x7F) as usize;
                    if n == 0 {
                        n = u32::from_le_bytes([t[h], t[h + 1], t[h + 2], 0]) as usize;
                        h += 3;
                    }
                    assert!(h + 2 <= 64 && n >= 2);
                    for k in 0..n {
                        vram[d + k] = t[h + k % 2];
                    }
                    h += 2;
                    d += n;
                }
            }
        }
        images
    }

    #[test]
    fn aller_retour() {
      for avec in [false, true] {
        let mut g = Alea(12345);
        let (mut avant, mut vram, mut cur) = (vec![0u16; PIXELS], vec![0u8; 2 * PIXELS], 0);
        let (mut table, mut tc) = (avec.then(Table::new), [None; 256]);
        for k in 0..400 {
            let mut im = essai([0, 1, 2, 2, 2, 2, 2, 2][k % 8], &avant, &mut g);
            if k % 5 == 1 {
                // peu de couleurs, melangees : la table sert
                let (n, base) = (2 + g.sous(400), g.suivant());
                for i in g.sous(PIXELS)..PIXELS {
                    im[i] = (base as u16).wrapping_add((g.sous(n) * 7) as u16);
                }
            }
            let mut f = Flux::default();
            f.image(&avant, &im, table.as_mut());
            assert_eq!(decoder(&f.octets, &mut vram, &mut cur, &mut tc), (avant != im) as usize);
            assert!(vram.iter().copied().eq(im.iter().flat_map(|p| p.to_le_bytes())), "image {k}");
            avant = im;
        }
      }
    }

    #[test]
    fn perte() {
        let mut g = Alea(99);
        let mut reg = crate::perte::Regleur::new(30., 5);
        let (mut table, mut tc) = (Some(Table::new()), [None; 256]);
        let (mut avant, mut vram, mut cur) = (vec![0u16; PIXELS], vec![0u8; 2 * PIXELS], 0);
        let mut im = avant.clone();
        for k in 0..90 {
            if k < 60 {
                // degrade colore qui defile, avec du bruit
                for i in 0..PIXELS {
                    let (x, y) = ((i % LARG + 3 * k) as u32, (i / LARG) as u32);
                    let b = g.suivant() & 3;
                    im[i] = ((x / 8 + b) % 32 << 11 | (y / 4 + b) % 64 << 5 | (x + y) / 16 % 32) as u16;
                }
            }
            let (r, f) = reg.image(&avant, &im, &mut table);
            decoder(&f.octets, &mut vram, &mut cur, &mut tc);
            assert!(vram.iter().copied().eq(r.iter().flat_map(|p| p.to_le_bytes())), "image {k}");
            avant = r;
        }
        assert!(avant == im, "une image immobile doit redevenir exacte");
    }

    #[test]
    fn bords() {
        let noir = vec![0u16; PIXELS];
        for i in [0, 1, PIXELS - 1, PIXELS - 2] {
            let mut im = noir.clone();
            im[i] = 0x1234;
            let (mut f, mut vram, mut cur) = (Flux::default(), vec![0u8; 2 * PIXELS], 0);
            f.image(&noir, &im, None);
            decoder(&f.octets, &mut vram, &mut cur, &mut [None; 256]);
            assert!(vram.iter().copied().eq(im.iter().flat_map(|p| p.to_le_bytes())));
        }
        let mut f = Flux::default();
        f.image(&noir, &noir, None);
        assert!(f.octets.is_empty());
        let mut g = Alea(7);
        f.image(&noir, &essai(0, &noir, &mut g), Some(&mut Table::new()));
        println!("bruit complet : {} octets pour {}", f.octets.len(), 2 * PIXELS);
        assert!(f.octets.len() < 2 * PIXELS * 105 / 100);
    }
}
