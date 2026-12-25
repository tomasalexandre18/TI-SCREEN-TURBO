//! Client TI-SCREEN turbo.
//!   ti-screen-turbo [--ecran N] [--proche] [--cible N [--perte 1..5]] [--duree S]   l'ecran du PC en direct (--proche : reduction sans moyenne)
//!       --cible N : tient N images/s en degradant le moins possible ; exact quand ca tient
//!       --perte 1..5 : perte maximale permise (5 par defaut) ; au-dela, c'est la cadence qui baisse
//!   ti-screen-turbo --mesure S               estime le gain de plusieurs compressions sur S secondes d'ecran
//!   ti-screen-turbo --enregistrer CLIP [--duree S]
//!   ti-screen-turbo --rejouer CLIP [--cible N] [--mesure]   le clip remplace la capture
//!   ti-screen-turbo --rejouer CLIP --banc [--cible N]   duree reelle contre duree prevue
//!   ti-screen-turbo --essai                  images d'essai, avec verification de la VRAM
//!   ti-screen-turbo --debit                  mesure chaque port USB ou on branche la calculatrice, jusqu'a Ctrl+C
mod flux;
mod gpu;
mod mesure;
mod mouv;
mod perte;
mod v5;
mod virtuel;

use flux::*;

/// L'allocateur de Windows rend la memoire a chaque image et la redemande : une milliseconde de perdue.
#[global_allocator]
static MEMOIRE: mimalloc::MiMalloc = mimalloc::MiMalloc;
use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, In, Out};
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Ctrl+C ou fin de --duree : on laisse partir les transferts en cours avant de quitter.
/// Couper le programme avec des transferts en route peut le laisser bloque dans le pilote USB.
static ARRET: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(f: Option<extern "system" fn(u32) -> i32>, ajouter: i32) -> i32;
}

extern "system" fn sur_ctrl(evenement: u32) -> i32 {
    ARRET.store(true, Ordering::Relaxed);
    if evenement >= 2 {
        // fenetre fermee : Windows tue le programme au retour de cette fonction
        std::thread::sleep(Duration::from_secs(2));
    }
    1
}

/// Frequence de la dalle : images vides qui attendent chacune un balayage. La difference entre deux longueurs
/// elimine le temps de la verification.
fn balayage(c: &mut Calculatrice) -> R<f64> {
    c.noircir()?;
    c.somme()?;
    let mut duree = |n: usize| -> R<f64> {
        let t = Instant::now();
        c.envoyer(v5::attendre_balayage(n))?;
        c.somme()?;
        Ok(t.elapsed().as_secs_f64())
    };
    let (a, b) = (duree(20)?, duree(200)?);
    Ok(180. / (b - a))
}

/// Bandes qui montent et barre qui traverse : 5 s sans synchronisation, 5 s avec, en leger puis en lourd.
fn mire(c: &mut Calculatrice) -> R<()> {
    let mut avant = c.noircir()?;
    let mut k = v5::Codeur::new(Some(60.), 5);
    let depart = Instant::now();
    let mut passe = usize::MAX;
    let mut n = 0;
    while !arret() && depart.elapsed().as_secs() < 20 {
        let p = depart.elapsed().as_secs() as usize / 5;
        if p != passe {
            println!("{} synchronisation, dessin {}", if p % 2 == 0 { "SANS" } else { "AVEC" }, if p < 2 { "leger" } else { "lourd" });
            passe = p;
            k.synchro = p % 2 == 1;
        }
        // en haut a gauche : carre rouge = sans, vert = avec
        let im: Vec<u16> = (0..PIXELS).map(|i| {
            let (x, y) = (i / LARG, i % LARG);
            if x < 30 && y < 30 { if p % 2 == 0 { 0xF800 } else { 0x07E0 } }
            else if (x + n * 6) % HAUT < 16 { 0xFFE0 }
            else if p >= 2 { let (u, v) = (x + n * 5, y + n * 3); (((u / 5 * 7 + v / 9 * 3) % 32) << 11 | ((u / 7 * 5 + v / 4 * 11) % 64) << 5 | (u * v / 97) % 32) as u16 }
            else if (y + n * 4) % 80 < 40 { 0xFFFF } else { 0x0010 }
        }).collect();
        while c.video.pending() > AVANCE {
            c.video.wait_next_complete(Duration::from_secs(5)).ok_or("la calculatrice ne repond plus")?.into_result()?;
        }
        let e = k.image(&avant, &im);
        for m in e.octets.chunks(MORCEAU) {
            c.video.submit(Buffer::from(m.to_vec()));
        }
        avant = e.image;
        n += 1;
        std::thread::sleep(Duration::from_micros(16500 * n as u64).saturating_sub(depart.elapsed()));
    }
    c.vider();
    println!("{:.1} images/s, ecran {}", n as f64 / depart.elapsed().as_secs_f64(), if c.somme()? == somme(&avant) { "juste" } else { "FAUX" });
    Ok(())
}

fn arret() -> bool {
    ARRET.load(Ordering::Relaxed)
}

type R<T> = Result<T, Box<dyn std::error::Error>>;

struct Calculatrice {
    video: nusb::Endpoint<Bulk, Out>,
    retour: nusb::Endpoint<Bulk, In>,
    table: Option<Table>,
    /// decodeur v5 : blocs de 512 octets, codes par v5.rs
    v5: bool,
}

impl Calculatrice {
    fn ouvrir() -> R<Self> {
        let info = nusb::list_devices()
            .wait()?
            .find(|d| d.vendor_id() == 0x1337 && d.product_id() == 0x0001)
            .ok_or("calculatrice introuvable : lance TITURBO dessus et ferme TI Connect CE")?;
        // --chaud : decodeur remplace par USB dans un TITURBO plus ancien
        if info.device_version() != 0x0604 && !std::env::args().any(|a| a == "--chaud") {
            return Err("TITURBO a change : renvoie calculatrice/bin/TITURBO.8xp".into());
        }
        let (table, v5) = (Some(Table::new()), true);
        let i = info.open().wait()?.claim_interface(0).wait()?;
        let video = i.endpoint(0x01).map_err(|_| "ancien programme sur la calculatrice : lance TITURBO")?;
        let mut c = Self { video, retour: i.endpoint(0x84)?, table, v5 };
        // si un client a ete coupe au milieu d'un bloc, ce silence le fait oublier a la calculatrice (0,3 s)
        std::thread::sleep(Duration::from_millis(600));
        // une reponse demandee par un client interrompu fausserait la prochaine verification
        while c.retour.transfer_blocking(Buffer::new(64), Duration::from_millis(100)).into_result().is_ok() {}
        // la dalle tourne a 63,8 Hz : 19 lignes de pause de plus la calent juste au-dessus de 60 (TITURBO la
        // retablit en quittant)
        c.envoyer(v5::ecrire(0xE30006, [21, 4]))?;
        Ok(c)
    }

    /// Bloque tant que la calculatrice n'a pas tout pris : pas besoin d'ACK ni de pause.
    fn envoyer(&mut self, octets: Vec<u8>) -> R<()> {
        self.video.transfer_blocking(Buffer::from(octets), Duration::from_secs(5)).into_result()?;
        Ok(())
    }

    fn somme(&mut self) -> R<(u32, u32)> {
        if self.v5 {
            self.envoyer(v5::demander_somme())?;
        } else {
            let mut f = Flux::default();
            f.demander_somme();
            self.envoyer(f.octets)?;
        }
        let r = self.retour.transfer_blocking(Buffer::new(64), Duration::from_secs(5)).into_result()?;
        if r.len() < 7 || r[0] != 0xA5 {
            return Err("reponse inattendue".into());
        }
        let l = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], 0]);
        Ok((l(1), l(4)))
    }

    /// Laisse finir les transferts en file, ou les annule si la calculatrice ne les prend plus.
    fn vider(&mut self) {
        while self.video.pending() > 0 {
            if self.video.wait_next_complete(Duration::from_secs(1)).is_none() {
                self.video.cancel_all();
                while self.video.pending() > 0 && self.video.wait_next_complete(Duration::from_secs(1)).is_some() {}
                return;
            }
        }
    }

    /// Met la calculatrice en noir, quel que soit son contenu.
    fn noircir(&mut self) -> R<Vec<u16>> {
        let noir = vec![0u16; PIXELS];
        if self.v5 {
            self.envoyer(v5::Codeur::new(None, 5).image(&vec![1u16; PIXELS], &noir).octets)?;
            return Ok(noir);
        }
        let mut f = Flux::default();
        f.image(&vec![1u16; PIXELS], &noir, None);
        self.envoyer(f.octets)?;
        Ok(noir)
    }
}

/// Images codees d'avance puis envoyees d'un trait : duree reelle contre duree prevue, sans l'influence du PC.
fn banc(c: &mut Calculatrice, clip: &Clip, cible: Option<f32>) -> R<()> {
    let mut k = v5::Codeur::new(cible, 5);
    let mut avant = c.noircir()?;
    let (mut octets, mut fins, mut prevu, mut usb, mut cpu, mut n) = (Vec::new(), Vec::new(), 0f64, 0f64, 0f64, 0);
    // les images que l'envoi en direct aurait prises, a la cadence visee
    let mut t = clip[0].0.as_secs_f64();
    for (d, im) in clip {
        if d.as_secs_f64() < t || *im == avant || n >= 150 {
            continue;
        }
        let e = k.image(&avant, im);
        t += e.duree() as f64 / 48e6;
        (prevu, usb, cpu, n) = (prevu + e.duree() as f64 / 48e6, usb + e.usb as f64 / 48e6, cpu + e.cpu as f64 / 48e6, n + 1);
        octets.extend(e.octets);
        fins.push(octets.len() - v5::BLOC);
        avant = e.image;
    }
    let ms = |s: f64| s * 1000. / n as f64;
    println!("{n} images : prevu {:.2} ms par image (USB {:.2}, calcul {:.2})", ms(prevu), ms(usb), ms(cpu));
    let premiere = octets.clone();
    fins.pop();
    for (nom, enchainer) in [("comme en direct", false), ("reception enchainee entre les images", true)] {
        c.noircir()?;
        let mut o = premiere.clone();
        if enchainer {
            fins.iter().for_each(|&f| o[f] = 1);
        }
        let t = Instant::now();
        for m in o.chunks(65536) {
            while c.video.pending() >= 4 {
                c.video.wait_next_complete(Duration::from_secs(5)).ok_or("la calculatrice ne repond plus")?.into_result()?;
            }
            c.video.submit(Buffer::from(m.to_vec()));
        }
        c.vider();
        let d = t.elapsed().as_secs_f64();
        println!("  {nom} : {:.2} ms par image, ecran {}", ms(d), if c.somme()? == somme(&avant) { "juste" } else { "FAUX" });
    }
    Ok(())
}

/// Compare les ports USB du PC : une mesure a chaque branchement.
fn debit() {
    println!("Lance TITURBO : la mesure part toute seule. Puis change de port et relance TITURBO. Ctrl+C pour finir.");
    let trouver = || nusb::list_devices().wait().ok().and_then(|mut l| l.find(|d| d.vendor_id() == 0x1337 && d.product_id() == 0x0001));
    let mut g = Alea(1);
    // drapeau, fin de bloc, puis du remplissage que la calculatrice ignore
    let mut blocs: Vec<u8> = (0..1usize << 20).map(|i| match i % v5::BLOC { 0 => 1, 1 => 0, _ => g.suivant() as u8 }).collect();
    let n = blocs.len();
    blocs[n - v5::BLOC] = 0;
    let mut mieux = 0f64;
    while !arret() {
        let Some(info) = trouver() else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        std::thread::sleep(Duration::from_millis(700));
        let port = format!("controleur {}, port {:?}", info.bus_id(), info.port_chain());
        let mesurer = || Calculatrice::ouvrir().and_then(|mut c| {
            if !c.v5 {
                return Err("il faut le TITURBO recent".into());
            }
            let mut v = 0f64;
            for _ in 0..3 {
                let t = Instant::now();
                c.envoyer(blocs.clone())?;
                v = v.max(n as f64 / t.elapsed().as_secs_f64() / 1000.);
            }
            Ok(v)
        });
        // TITURBO met un moment a etre pret apres le branchement
        let mut r = mesurer();
        for _ in 0..8 {
            if r.is_ok() || arret() || trouver().is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(700));
            r = mesurer();
        }
        match r {
            Ok(v) => {
                println!("{v:5.0} Ko/s  ({:.1} paquets/ms)  {port}{}", v / 64., if v > mieux { "  <- le meilleur" } else { "" });
                mieux = mieux.max(v);
            }
            Err(e) => println!("mesure impossible ({e})  {port}"),
        }
        while trouver().is_some() && !arret() {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

fn essais(c: &mut Calculatrice) -> R<()> {
    let mut avant = c.noircir()?;
    let mut g = Alea(2024);
    let t = Instant::now();
    let juste = c.somme()? == somme(&avant);
    println!("ecran noir : {} (une verification : {:.0} ms)", if juste { "juste" } else { "FAUX" }, t.elapsed().as_secs_f64() * 1000.);
    for (genre, nom, n) in [(0, "bruit complet", 10), (1, "bureau redessine", 10), (2, "petits changements", 200)] {
        let (mut octets, mut duree, mut faux) = (0, Duration::ZERO, 0);
        for k in 0..n {
            if arret() {
                return Ok(());
            }
            let im = essai(genre, &avant, &mut g);
            let mut f = Flux::default();
            f.image(&avant, &im, c.table.as_mut());
            octets += f.octets.len();
            let t = Instant::now();
            if !f.octets.is_empty() {
                c.envoyer(f.octets)?;
            }
            duree += t.elapsed();
            if (genre < 2 || k % 10 == 9) && c.somme()? != somme(&im) {
                faux += 1;
            }
            avant = im;
        }
        let s = duree.as_secs_f64();
        println!("{nom} : {:.1} images/s, {:.0} Ko/s, {} octets par image, {faux} fausses", n as f64 / s, octets as f64 / s / 1000., octets / n);
    }
    Ok(())
}

/// Lignes <-> colonnes : `l` = longueur d'une ligne a l'arrivee.
fn tourner(im: &[u16], l: usize) -> Vec<u16> {
    let h = im.len() / l;
    (0..im.len()).map(|i| im[i % l * h + i / l]).collect()
}

/// Derniere image capturee, pas encore prise par l'envoi.
#[derive(Default)]
struct Case {
    image: Mutex<(Option<Vec<u16>>, Option<String>)>,
    nouveau: Condvar,
}

fn capturer(case: &Case, ecran: gpu::Ecran, proche: bool, souris: Option<virtuel::Souris>) -> Result<(), String> {
    let mut m = Some(gpu::Capture::ouvrir(&ecran)?);
    let deposer = |im| {
        case.image.lock().unwrap().0 = Some(im);
        case.nouveau.notify_one();
    };
    // derniere image sans la souris, et ou elle etait
    let (mut fond, mut ou): (Vec<u16>, _) = (vec![], None);
    loop {
        let Some(c) = &mut m else {
            // plein ecran, UAC, veille : l'ecran peut rester indisponible un moment
            std::thread::sleep(Duration::from_millis(100));
            m = gpu::Capture::ouvrir(&ecran).ok();
            continue;
        };
        let r = c.image(if souris.is_some() { 10 } else { 100 }, proche);
        // lue au dernier moment ; elle bouge aussi quand l'image ne change pas
        let place = souris.and_then(|s| s.place());
        match r {
            Ok(mut im) => {
                if souris.is_some() {
                    fond.clone_from(&im);
                    place.inspect(|&p| virtuel::Souris::dessiner(&mut im, p));
                }
                deposer(im);
            }
            Err(gpu::Erreur::Rien) => {
                if place != ou && !fond.is_empty() {
                    let mut im = fond.clone();
                    place.inspect(|&p| virtuel::Souris::dessiner(&mut im, p));
                    deposer(im);
                }
            }
            // l'ancienne capture doit etre fermee avant d'en ouvrir une autre
            Err(gpu::Erreur::Perdu) => m = None,
        }
        ou = place;
    }
}

type Clip = Vec<(Duration, Vec<u16>)>;

/// Clip : pour chaque image, l'instant en microsecondes (u64) puis 320x240 pixels RGB565, sans perte.
fn ecrire_clip(chemin: &str, clip: &Clip) -> R<()> {
    let mut f = BufWriter::new(std::fs::File::create_new(chemin)?);
    for (t, im) in clip {
        f.write_all(&(t.as_micros() as u64).to_le_bytes())?;
        for p in tourner(im, HAUT) {
            f.write_all(&p.to_le_bytes())?;
        }
    }
    Ok(f.flush()?)
}

fn lire_clip(chemin: &str) -> R<Clip> {
    let o = std::fs::read(chemin)?;
    if o.is_empty() || o.len() % (8 + 2 * PIXELS) != 0 {
        return Err("ce fichier n'est pas un clip".into());
    }
    Ok(o.chunks(8 + 2 * PIXELS)
        .map(|c| {
            let t = Duration::from_micros(u64::from_le_bytes(c[..8].try_into().unwrap()));
            (t, tourner(&c[8..].chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>(), LARG))
        })
        .collect())
}

/// Remplace la capture : memes images, a la meme cadence, une seule fois.
fn rejouer(case: &Case, clip: &Clip) {
    let depart = Instant::now();
    for (t, im) in clip {
        std::thread::sleep((*t - clip[0].0).saturating_sub(depart.elapsed()));
        case.image.lock().unwrap().0 = Some(im.clone());
        case.nouveau.notify_one();
    }
    ARRET.store(true, Ordering::Relaxed);
}

fn enregistrer(ecran: gpu::Ecran, proche: bool, souris: Option<virtuel::Souris>, duree: f64) -> R<Clip> {
    let case = Arc::new(Case::default());
    let autre = case.clone();
    std::thread::spawn(move || {
        if let Err(e) = capturer(&autre, ecran, proche, souris) {
            autre.image.lock().unwrap().1 = Some(e);
        }
    });
    let (t, mut clip) = (Instant::now(), Vec::new());
    while t.elapsed().as_secs_f64() < duree && !arret() {
        let g = case.image.lock().unwrap();
        let (mut g, _) = case.nouveau.wait_timeout_while(g, Duration::from_millis(100), |g| g.0.is_none()).unwrap();
        if let Some(e) = g.1.take() {
            return Err(e.into());
        }
        if let Some(im) = g.0.take() {
            clip.push((t.elapsed(), im));
        }
    }
    Ok(clip)
}

/// Petits transferts en file : l'image suivante est codee pendant que la fin de la precedente part.
const MORCEAU: usize = 2048;
/// Morceaux encore en route quand on code l'image suivante, au minimum. Un morceau part en 2 ms, le codage en prend 7 :
/// 4 ne creent pas de trou ; 3 font perdre 3 images/s, et plus n'ajoute que de la latence.
const AVANCE: usize = 4;

/// Priorites de 0 a 10 : elles se partagent le meme debit USB.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Priorites {
    latence: u8,
    fluidite: u8,
    nettete: u8,
}

impl Priorites {
    fn mode(nom: &str) -> Option<Self> {
        let (latence, fluidite, nettete) = match nom {
            "reactif" => (10, 10, 4),
            "fluide" => (0, 10, 5),
            "net" => (0, 3, 10),
            _ => return None,
        };
        Some(Self { latence, fluidite, nettete })
    }

    /// Commande tapee pendant le direct : un mode, ou l, f, n suivi d'une note.
    fn changer(&mut self, ligne: &str) -> bool {
        let ligne = ligne.trim().to_lowercase();
        if let Some(p) = Self::mode(&ligne) {
            *self = p;
            return true;
        }
        let Some(lettre) = ligne.chars().next() else { return false };
        let Ok(note) = ligne[lettre.len_utf8()..].trim().parse::<u8>() else { return false };
        *match lettre {
            'l' => &mut self.latence,
            'f' => &mut self.fluidite,
            'n' => &mut self.nettete,
            _ => return false,
        } = note.min(10);
        true
    }

    /// La dalle est a 60 : les cadences intermediaires saccadent, on n'en garde que trois.
    fn cible(self) -> f32 {
        match self.fluidite { 0..=3 => 30., 4..=7 => 45., _ => 60. }
    }

    fn charge(self) -> f32 {
        1. - 0.5 * self.latence as f32 / (self.latence + self.nettete).max(1) as f32
    }

    fn appliquer(self, k: &mut v5::Codeur) {
        k.cible = Some(self.cible());
        k.charge = self.charge();
        k.marge = k.marge.min(v5::marge_max(self.cible()));
        println!("latence {}  fluidite {}  nettete {}  ->  {} images/s, images remplies a {:.0} %", self.latence, self.fluidite, self.nettete, self.cible(), self.charge() * 100.);
    }

    /// Moins d'essais par image : 1 a 2 ms de codage en moins.
    fn econome(self) -> u8 {
        (self.latence > self.nettete && self.latence >= 7) as u8
    }
}

fn direct(c: &mut Calculatrice, ecran: gpu::Ecran, proche: bool, souris: Option<virtuel::Souris>, regleur: Option<perte::Regleur>, mut codeur: Option<v5::Codeur>, mut priorites: Option<Priorites>, duree: f64, clip: Option<Clip>) -> R<()> {
    let depart = Instant::now();
    let regleur_actif = regleur.is_some() || codeur.as_ref().is_some_and(|k| k.cible.is_some());
    let verifier = clip.is_some();
    let mut avant = c.noircir()?;
    let mut total = (0usize, 0usize);
    let mut dernier_envoi = Instant::now();
    let mut depart_image = Instant::now();
    let mut qualite = 0f64;
    let debut = Instant::now();
    let (mut derniere, mut correcteur): (Option<Vec<u16>>, _) = (None, regleur);
    let case = Arc::new(Case::default());
    let autre = case.clone();
    std::thread::spawn(move || {
        if let Some(clip) = clip {
            rejouer(&autre, &clip);
        } else if let Err(e) = capturer(&autre, ecran, proche, souris) {
            autre.image.lock().unwrap().1 = Some(e);
            autre.nouveau.notify_one();
        }
    });
    let (mut t0, mut images, mut octets, mut codage, mut attente) = (Instant::now(), 0, 0, Duration::ZERO, Duration::ZERO);
    let mut codage_lisse = 0f32;
    let mut pc_lent = false;
    println!("En direct, Ctrl+C pour arreter");
    let commandes = Arc::new(Mutex::new(Vec::<String>::new()));
    if let (Some(p), Some(k)) = (priorites, &mut codeur) {
        p.appliquer(k);
        println!("Pour changer : reactif, fluide, net, ou l 8 / f 10 / n 3 (note de 0 a 10), puis Entree");
        let c = commandes.clone();
        std::thread::spawn(move || std::io::stdin().lines().map_while(Result::ok).for_each(|l| c.lock().unwrap().push(l)));
    }
    while !arret() && depart.elapsed().as_secs_f64() < duree {
        if let (Some(p), Some(k)) = (&mut priorites, &mut codeur) {
            for l in commandes.lock().unwrap().drain(..).filter(|l| !l.trim().is_empty()) {
                if p.changer(&l) { p.appliquer(k) } else { println!("inconnu : {l}") }
            }
        }
        let file = Instant::now();
        // PC charge : le codage s'allonge, il faut plus d'avance pour que l'USB ne se vide pas
        let avance = if codeur.is_some() { ((codage_lisse * 0.5).ceil() as usize).clamp(AVANCE, 12) } else { AVANCE };
        while c.video.pending() > avance {
            let fini = c.video.wait_next_complete(Duration::from_secs(5)).ok_or("la calculatrice ne repond plus")?;
            fini.into_result()?;
        }
        // sans attente ici, c'est le PC qui limite : inutile de degrader
        let freine = file.elapsed().as_millis() >= 1;
        // la dalle ne montre que 60 images par seconde : en envoyer plus les empilerait, donc de la latence
        let pause = Instant::now();
        if codeur.is_some() {
            // un retard ponctuel se rattrape, dans la limite d'une demi-image
            // un peu plus lent que la dalle (60,2) : plus rapide, les images legeres s'empileraient dans la calculatrice
            let periode = 16667 + priorites.map_or(0, |p| 25 * p.latence as u64); // et un retard pris se resorbe plus vite
            depart_image = (depart_image + Duration::from_micros(periode)).max(Instant::now() - Duration::from_millis(8));
            std::thread::sleep(depart_image.saturating_duration_since(Instant::now()));
        }
        let im = {
            let g = case.image.lock().unwrap();
            let (mut g, _) = case.nouveau.wait_timeout_while(g, Duration::from_millis(if regleur_actif { 16 } else { 200 }), |g| g.0.is_none() && g.1.is_none()).unwrap();
            if let Some(e) = g.1.take() {
                return Err(e.into());
            }
            g.0.take()
        };
        let attendu = pause.elapsed();
        if let (Some(k), true) = (&mut codeur, attendu.as_millis() >= 4) {
            k.retard = 0.; // la calculatrice a eu le temps de finir
        }
        attente += attendu;
        // rien de neuf : on continue a corriger l'image affichee
        if im.is_some() {
            derniere = im;
        } else if !regleur_actif {
            derniere = None;
        }
        if let Some(im) = &derniere {
            let t = Instant::now();
            let (im, f) = match (&mut codeur, &mut correcteur) {
                // rien a dire : l'ecran est deja exact
                (Some(_), _) if *im == avant => (avant.clone(), Flux::default()),
                (Some(k), _) => {
                    let e = k.image(&avant, im);
                    (e.image, Flux { octets: e.octets, ..Default::default() })
                }
                (_, Some(k)) => k.image(&avant, im, &mut c.table),
                _ => {
                    let mut f = Flux::default();
                    f.image(&avant, im, c.table.as_mut());
                    (im.clone(), f)
                }
            };
            codage += t.elapsed();
            let ms = t.elapsed().as_secs_f32() * 1000.;
            // codage plus long que ce qui restait a envoyer : l'USB s'est vide, le retard vient du PC
            let pc_en_retard = std::mem::replace(&mut pc_lent, ms > 2. * avance as f32 + 1.) || pc_lent;
            // monte vite, redescend lentement
            codage_lisse += (ms - codage_lisse) * if ms > codage_lisse { 0.2 } else { 0.03 };
            if let Some(k) = &mut codeur {
                // au-dela d'une image, aucune avance ne suffit ; ecart large entre les deux seuils pour ne pas osciller
                let avant = k.econome;
                k.econome = match avant {
                    0 if codage_lisse > 11.5 => 1,
                    1 if codage_lisse > 15.5 => 2,
                    1 | 2 if codage_lisse < 8.2 => avant - 1,
                    _ => avant,
                }.max(priorites.map_or(0, Priorites::econome));
                if k.econome != avant {
                    codage_lisse = 10.; // on juge le nouveau palier sur ses propres mesures
                }
            }
            if !f.octets.is_empty() {
                octets += f.octets.len();
                images += 1;
                let v5 = codeur.is_some();
                let reglage = match (&mut codeur, &mut correcteur) {
                    (Some(k), _) => k.cible.map(|c| (c, k.m, k.plancher, &mut k.marge)),
                    (_, Some(k)) => Some((k.cible, k.m, k.plancher, &mut k.marge)),
                    _ => None,
                };
                if let Some((cible, m, plancher, marge)) = reglage {
                    // asservissement : le budget suit la cadence vraiment obtenue
                    let dt = dernier_envoi.elapsed().as_secs_f32();
                    if v5 {
                        // un balayage rate fait nettement baisser le budget ; il remonte tres lentement (1 % de rates toleres)
                        let rate = attendu.as_millis() < 4 && m.is_finite() && dt < 0.5 && dt * cible > 1.4;
                        let maxi = v5::marge_max(cible);
                        *marge = match rate {
                            true if pc_en_retard => *marge,
                            true => *marge * 0.985,
                            // loin du maximum, c'est un incident passe : on revient vite
                            false => *marge * if *marge < maxi - 0.06 { 1.002 } else { 1.0002 },
                        }.clamp(0.5, maxi);
                    } else if attendu.as_millis() >= 2 {
                        *marge = (*marge * 1.01).min(1.2);
                    } else if m.is_finite() && m > plancher * 1.01 && dt < 0.5 && (freine || dt * cible < 1.) {
                        *marge = (*marge * (dt * cible).powf(-0.08)).clamp(0.4, 1.2);
                    }
                    dernier_envoi = Instant::now();
                }
                if verifier {
                    qualite += perte::psnr(&im, derniere.as_ref().unwrap());
                }
                total = (total.0 + 1, total.1 + f.octets.len());
                for m in f.octets.chunks(MORCEAU) {
                    c.video.submit(Buffer::from(m.to_vec()));
                }
                avant = im;
            }
        }
        let s = t0.elapsed().as_secs_f64();
        if s >= 2. {
            if images > 0 {
                let n = images as f64;
                println!("{:.1} images/s, {:.0} Ko/s, {:.0} octets/image, codage {:.1} ms, attente d'une image {:.1} ms, mouvements par la carte graphique {:.0} %", n / s, octets as f64 / s / 1000.,
                         octets as f64 / n, codage.as_secs_f64() * 1000. / n, attente.as_secs_f64() * 1000. / n,
                         codeur.as_mut().map_or(0., |k| std::mem::take(&mut k.aidees) as f64 * 100. / n));
            }
            (t0, images, octets, codage, attente) = (Instant::now(), 0, 0, Duration::ZERO, Duration::ZERO);
        }
    }
    let d = debut.elapsed().as_secs_f64();
    if total.0 > 0 {
        println!("Bilan : {:.1} images/s, {:.0} Ko/s, {} octets/image, {} images en {d:.1} s", total.0 as f64 / d, total.1 as f64 / d / 1000., total.1 / total.0, total.0);
        if verifier {
            let marge = codeur.as_ref().map(|k| k.marge).or(correcteur.as_ref().map(|k| k.marge)).unwrap_or(1.);
            println!("Qualite moyenne : {:.1} dB (60 = exact), marge {:.2}", qualite / total.0 as f64, marge);
        }
    }
    if verifier {
        c.vider();
        println!("Image finale sur la calculatrice : {}", if c.somme()? == somme(&avant) { "juste" } else { "FAUSSE" });
    }
    Ok(())
}

fn main() {
    unsafe { SetConsoleCtrlHandler(Some(sur_ctrl), 1) };
    let args: Vec<String> = std::env::args().collect();
    let a = |x: &str| args.iter().position(|y| y == x);
    let mut ecran = a("--ecran").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).map_or(gpu::Ecran::Numero(0), gpu::Ecran::Numero);
    let texte = |x: &str| a(x).and_then(|i| args.get(i + 1)).cloned();
    let nombre = |x: &str, defaut: f64| texte(x).and_then(|n| n.parse().ok()).unwrap_or(defaut);
    let proche = a("--proche").is_some();
    let mut clip = match texte("--rejouer").map(|c| lire_clip(&c)).transpose() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Clip illisible : {e}");
            std::process::exit(1);
        }
    };
    if a("--debit").is_some() {
        return debit();
    }
    // garde jusqu'a la fin : l'ecran disparait avec cette variable
    let ecran_virtuel = a("--virtuel").map(|_| {
        // trois pixels Windows pour un pixel de la calculatrice : net, et 720 lignes pour que les fenetres tiennent
        let taille = texte("--virtuel").filter(|t| !t.starts_with('-')).unwrap_or("960x720".into());
        let (l, h) = taille.split_once('x').and_then(|(l, h)| Some((l.parse().ok()?, h.parse().ok()?))).ok_or("--virtuel LARGEURxHAUTEUR, par exemple 960x720")?;
        virtuel::EcranVirtuel::creer(l, h, nombre("--echelle", 150.) as i32)
    });
    let ecran_virtuel = match ecran_virtuel.transpose() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Arret : {e}");
            std::process::exit(1);
        }
    };
    let souris = ecran_virtuel.as_ref().map(|v| {
        ecran = gpu::Ecran::Nom(v.nom.clone());
        v.souris()
    });
    if a("--mesure").is_some() || a("--enregistrer").is_some() {
        let r = (|| -> R<()> {
            let images = match clip.take() {
                Some(c) => c,
                None => enregistrer(ecran, proche, souris, nombre(if a("--mesure").is_some() { "--mesure" } else { "--duree" }, 10.))?,
            };
            if let Some(c) = texte("--enregistrer") {
                ecrire_clip(&c, &images)?;
                println!("{} images enregistrees dans {c}", images.len());
            }
            if a("--mesure").is_some() {
                if a("--comparer").is_some() {
                    let (d, n) = (nombre("--debut", 0.) as usize, nombre("--nombre", 1e9) as usize);
                    let z = &images[d.min(images.len() - 1)..];
                    mesure::comparer(&z[..n.min(z.len())], nombre("--comparer", 0.) as f32);
                    return Ok(());
                }
                match a("--pertes") {
                    Some(_) => mesure::pertes(&images, texte("--planche").as_deref()),
                    None => mesure::analyser(&images),
                }
            }
            Ok(())
        })();
        drop(ecran_virtuel);
        if let Err(e) = r {
            eprintln!("Arret : {e}");
            std::process::exit(1);
        }
        return;
    }
    let r = Calculatrice::ouvrir().and_then(|mut c| {
        if a("--sans-table").is_some() {
            c.table = None;
        }
        if let Some(f) = texte("--installer") {
            c.envoyer(std::fs::read(f)?)?;
        }
        if let Some(v) = texte("--registre") {
            // registre de la dalle : adresse,octet,octet (en hexa)
            let v: Vec<u32> = v.split(',').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
            c.envoyer(v5::ecrire(v[0], [v[1] as u8, v[2] as u8]))?;
        }
        if a("--balayage").is_some() {
            println!("La dalle affiche {:.2} images/s", balayage(&mut c)?);
            return Ok(());
        }
        if a("--coupure").is_some() {
            // bloc incomplet, puis silence : la suite doit quand meme etre juste
            for n in [64, 192, 448] {
                c.envoyer(vec![1; n])?;
                std::thread::sleep(Duration::from_millis(600));
                let noir = c.noircir()?;
                println!("bloc coupe a {n} octets : ecran {}", if c.somme()? == somme(&noir) { "juste" } else { "FAUX" });
            }
            return Ok(());
        }
        if a("--mire").is_some() {
            return mire(&mut c);
        }
        if a("--essai").is_some() {
            return essais(&mut c);
        }
        if let (true, Some(clip)) = (a("--banc").is_some(), &clip) {
            return banc(&mut c, clip, a("--cible").map(|_| nombre("--cible", 30.) as f32));
        }
        let mut priorites = match texte("--mode") {
            Some(m) => Some(Priorites::mode(&m).ok_or("modes : reactif, fluide, net")?),
            None => ["--latence", "--fluidite", "--nettete"].iter().any(|x| a(x).is_some()).then(|| Priorites::mode("fluide").unwrap()),
        };
        if let Some(p) = &mut priorites {
            for (nom, note) in [("--latence", &mut p.latence), ("--fluidite", &mut p.fluidite), ("--nettete", &mut p.nettete)] {
                *note = nombre(nom, *note as f64).clamp(0., 10.) as u8;
            }
        }
        let cible = priorites.map(Priorites::cible).or(a("--cible").map(|_| nombre("--cible", 30.).clamp(5., 60.) as f32));
        let niveau = nombre("--perte", 5.) as usize;
        let codeur = c.v5.then(|| v5::Codeur::new(cible, niveau).avec_carte());
        let regleur = cible.filter(|_| !c.v5).map(|x| perte::Regleur::new(x, niveau));
        let duree = a("--duree").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(f64::INFINITY);
        let r = direct(&mut c, ecran, proche, souris, regleur, codeur, priorites, duree, clip);
        c.vider();
        r
    });
    drop(ecran_virtuel);
    if let Err(e) = r {
        eprintln!("Arret : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorites() {
        let mut p = Priorites::mode("fluide").unwrap();
        assert_eq!((p.cible(), p.charge(), p.econome()), (60., 1., 0));
        assert!(p.changer("l 8") && p.changer(" N3 ") && p.changer("f 99"));
        assert_eq!(p, Priorites { latence: 8, fluidite: 10, nettete: 3 });
        for mauvais in ["", "x 3", "l", "l abc", "é 2", "n -1"] {
            assert!(!p.changer(mauvais), "{mauvais}");
        }
        assert!(p.changer("REACTIF") && p == Priorites::mode("reactif").unwrap());
        for l in 0..=10 {
            for n in 0..=10 {
                let c = Priorites { latence: l, fluidite: 5, nettete: n }.charge();
                assert!((0.5..=1.).contains(&c));
            }
        }
    }
}
