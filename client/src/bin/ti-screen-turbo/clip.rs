//! Clips : captures enregistrees, rejouees a l'identique pour les mesures.
use crate::{R, arret};
use std::io::{BufWriter, Write};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use ti_screen_turbo::capture::{Capture, Reglages};
use ti_screen_turbo::image::PIXELS;
use ti_screen_turbo::Image;

pub type Clip = Vec<(Duration, Image)>;

/// Pour chaque image, l'instant en microsecondes (u64) puis 320x240 pixels RGB565 ligne par ligne, sans perte.
pub fn ecrire(chemin: &str, clip: &Clip) -> R<()> {
    let mut f = BufWriter::new(std::fs::File::create_new(chemin)?);
    for (t, im) in clip {
        f.write_all(&(t.as_micros() as u64).to_le_bytes())?;
        for i in 0..PIXELS {
            f.write_all(&im.pixel(i % Image::LARGEUR, i / Image::LARGEUR).to_le_bytes())?;
        }
    }
    Ok(f.flush()?)
}

pub fn lire(chemin: &str) -> R<Clip> {
    let o = std::fs::read(chemin)?;
    if o.is_empty() || o.len() % (8 + 2 * PIXELS) != 0 {
        return Err("ce fichier n'est pas un clip".into());
    }
    Ok(o.chunks(8 + 2 * PIXELS).map(|c| {
        let (t, p) = c.split_at(8);
        let pixel = |x, y| { let i = 2 * (y * Image::LARGEUR + x); u16::from_le_bytes([p[i], p[i + 1]]) };
        (Duration::from_micros(u64::from_le_bytes(t.try_into().unwrap())), Image::dessiner(pixel))
    }).collect())
}

/// Donne chaque image a la cadence de l'enregistrement.
pub fn rejouer(clip: Clip, montrer: impl Fn(Image)) {
    let (depart, debut) = (Instant::now(), clip[0].0);
    for (t, im) in clip {
        std::thread::sleep((t - debut).saturating_sub(depart.elapsed()));
        if arret() {
            return;
        }
        montrer(im);
    }
}

pub fn enregistrer(source: Reglages, duree: f64) -> R<Clip> {
    let (tx, rx) = channel();
    let t = Instant::now();
    let _capture = Capture::lancer(source, move |im| { let _ = tx.send((t.elapsed(), im)); })?;
    let mut clip = Vec::new();
    while t.elapsed().as_secs_f64() < duree && !arret() {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(x) => clip.push(x),
            Err(RecvTimeoutError::Timeout) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour() {
        let chemin = std::env::temp_dir().join(format!("titurbo-{}.clip", std::process::id()));
        let clip: Clip = (0..3).map(|t| (Duration::from_millis(t), Image::dessiner(|x, y| (x * 300 + y) as u16 ^ t as u16))).collect();
        ecrire(chemin.to_str().unwrap(), &clip).unwrap();
        let relu = lire(chemin.to_str().unwrap()).unwrap();
        std::fs::remove_file(chemin).unwrap();
        assert!(relu == clip);
    }
}
