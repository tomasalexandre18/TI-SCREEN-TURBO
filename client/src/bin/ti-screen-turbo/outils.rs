//! Mesures et essais sur la vraie calculatrice.
use crate::clip::Clip;
use crate::{ARRET, R, arret};
use std::time::{Duration, Instant};
use ti_screen_turbo::codec::{self, Codeur};
use ti_screen_turbo::hasard::{Alea, essai};
use ti_screen_turbo::image::somme;
use ti_screen_turbo::{Calculatrice, Image, port};

pub fn connecter() -> R<Calculatrice> {
    Calculatrice::attendre(&ARRET, || println!("{}", crate::J_ATTENDS))?.ok_or("interrompu avant l'arrivee de la calculatrice".into())
}

fn juger(c: &mut Calculatrice, attendue: &[u16]) -> R<&'static str> {
    Ok(if c.somme()? == somme(attendue) { "juste" } else { "FAUX" })
}

/// Frequence de la dalle : images vides qui attendent chacune un balayage. La difference entre deux longueurs
/// elimine le temps de la verification.
pub fn balayage(c: &mut Calculatrice) -> R<()> {
    c.noircir()?;
    c.somme()?;
    let mut duree = |n: usize| -> R<f64> {
        let t = Instant::now();
        c.envoyer(codec::attendre_balayage(n))?;
        c.somme()?;
        Ok(t.elapsed().as_secs_f64())
    };
    let (a, b) = (duree(20)?, duree(200)?);
    println!("La dalle affiche {:.2} images/s", 180. / (b - a));
    Ok(())
}

/// Bloc incomplet, puis silence : la suite doit quand meme etre juste.
pub fn coupure(c: &mut Calculatrice) -> R<()> {
    for n in [64, 192, 448] {
        c.envoyer(vec![1; n])?;
        std::thread::sleep(Duration::from_millis(600));
        let noir = c.noircir()?;
        println!("bloc coupe a {n} octets : ecran {}", juger(c, noir.colonnes())?);
    }
    Ok(())
}

/// Bandes qui montent et barre qui traverse : 5 s sans synchronisation, 5 s avec, en leger puis en lourd.
pub fn mire(c: &mut Calculatrice) -> R<()> {
    let mut avant = c.noircir()?.colonnes().to_vec();
    let mut k = Codeur::new(Some(60.), 5);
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
        let im = Image::dessiner(|x, y| {
            if x < 30 && y < 30 { if p % 2 == 0 { 0xF800 } else { 0x07E0 } }
            else if (x + n * 6) % 320 < 16 { 0xFFE0 }
            else if p >= 2 { let (u, v) = (x + n * 5, y + n * 3); (((u / 5 * 7 + v / 9 * 3) % 32) << 11 | ((u / 7 * 5 + v / 4 * 11) % 64) << 5 | (u * v / 97) % 32) as u16 }
            else if (y + n * 4) % 80 < 40 { 0xFFFF } else { 0x0010 }
        });
        c.attendre_file(4)?;
        let e = k.image(&avant, im.colonnes());
        c.deposer(&e.octets);
        avant = e.image;
        n += 1;
        std::thread::sleep(Duration::from_micros(16500 * n as u64).saturating_sub(depart.elapsed()));
    }
    c.vider();
    println!("{:.1} images/s, ecran {}", n as f64 / depart.elapsed().as_secs_f64(), juger(c, &avant)?);
    Ok(())
}

/// Images codees d'avance puis envoyees d'un trait : duree reelle contre duree prevue, sans l'influence du PC.
pub fn banc(c: &mut Calculatrice, clip: &Clip, cible: Option<f32>) -> R<()> {
    let mut k = Codeur::new(cible, 5);
    let mut avant = c.noircir()?.colonnes().to_vec();
    let (mut octets, mut fins, mut prevu, mut usb, mut cpu, mut n) = (Vec::new(), Vec::new(), 0f64, 0f64, 0f64, 0);
    // les images que l'envoi en direct aurait prises, a la cadence visee
    let mut t = clip[0].0.as_secs_f64();
    for (d, im) in clip {
        if d.as_secs_f64() < t || *im.colonnes() == avant || n >= 150 {
            continue;
        }
        let e = k.image(&avant, im.colonnes());
        t += e.duree() as f64 / 48e6;
        (prevu, usb, cpu, n) = (prevu + e.duree() as f64 / 48e6, usb + e.usb as f64 / 48e6, cpu + e.cpu as f64 / 48e6, n + 1);
        octets.extend(e.octets);
        fins.push(octets.len() - codec::BLOC);
        avant = e.image;
    }
    let ms = |s: f64| s * 1000. / n as f64;
    println!("{n} images : prevu {:.2} ms par image (USB {:.2}, calcul {:.2})", ms(prevu), ms(usb), ms(cpu));
    fins.pop();
    for (nom, enchainer) in [("comme en direct", false), ("reception enchainee entre les images", true)] {
        c.noircir()?;
        if enchainer {
            fins.iter().for_each(|&f| octets[f] = 1);
        }
        let t = Instant::now();
        for m in octets.chunks(65536) {
            c.attendre_file(96)?;
            c.deposer(m);
        }
        c.vider();
        let d = t.elapsed().as_secs_f64();
        println!("  {nom} : {:.2} ms par image, ecran {}", ms(d), juger(c, &avant)?);
    }
    Ok(())
}

/// Images synthetiques exactes, avec verification de la memoire d'ecran.
pub fn essais(c: &mut Calculatrice) -> R<()> {
    let mut avant = c.noircir()?.colonnes().to_vec();
    let mut g = Alea(2024);
    let t = Instant::now();
    let r = juger(c, &avant)?;
    println!("ecran noir : {r} (une verification : {:.0} ms)", t.elapsed().as_secs_f64() * 1000.);
    let mut k = Codeur::new(None, 5);
    for (genre, nom, n) in [(0, "bruit complet", 10), (1, "bureau redessine", 10), (2, "petits changements", 200)] {
        let (mut octets, mut duree, mut faux) = (0, Duration::ZERO, 0);
        for i in 0..n {
            if arret() {
                return Ok(());
            }
            let im = essai(genre, &avant, &mut g);
            if im == avant {
                continue;
            }
            let e = k.image(&avant, &im);
            octets += e.octets.len();
            let t = Instant::now();
            c.envoyer(e.octets)?;
            duree += t.elapsed();
            if (genre < 2 || i % 10 == 9) && c.somme()? != somme(&im) {
                faux += 1;
            }
            avant = im;
        }
        let s = duree.as_secs_f64();
        println!("{nom} : {:.1} images/s, {:.0} Ko/s, {} octets par image, {faux} fausses", n as f64 / s, octets as f64 / s / 1000., octets / n);
    }
    Ok(())
}

/// Compare les ports USB du PC : une mesure a chaque branchement.
pub fn debit() {
    println!("Lance TITURBO : la mesure part toute seule. Puis change de port et relance TITURBO. Ctrl+C pour finir.");
    let mut g = Alea(1);
    // drapeau, fin de bloc, puis du remplissage que la calculatrice ignore
    let mut blocs: Vec<u8> = (0..1usize << 20).map(|i| match i % codec::BLOC { 0 => 1, 1 => 0, _ => g.suivant() as u8 }).collect();
    let n = blocs.len();
    blocs[n - codec::BLOC] = 0;
    let mut mieux = 0f64;
    let mesurer = || -> R<f64> {
        let mut c = Calculatrice::ouvrir()?;
        let mut v = 0f64;
        for _ in 0..3 {
            let t = Instant::now();
            c.envoyer(blocs.clone())?;
            v = v.max(n as f64 / t.elapsed().as_secs_f64() / 1000.);
        }
        Ok(v)
    };
    while !arret() {
        let Some(port_actuel) = port() else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        std::thread::sleep(Duration::from_millis(700));
        // TITURBO met un moment a etre pret apres le branchement
        let mut r = mesurer();
        for _ in 0..8 {
            if r.is_ok() || arret() || port().is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(700));
            r = mesurer();
        }
        match r {
            Ok(v) => {
                println!("{v:5.0} Ko/s  ({:.1} paquets/ms)  {port_actuel}{}", v / 64., if v > mieux { "  <- le meilleur" } else { "" });
                mieux = mieux.max(v);
            }
            Err(e) => println!("mesure impossible ({e})  {port_actuel}"),
        }
        while port().is_some() && !arret() {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}
