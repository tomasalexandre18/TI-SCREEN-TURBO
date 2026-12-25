//! cargo run --release --example image : un disque qui rebondit, pendant 10 secondes.
use std::time::{Duration, Instant};
use ti_screen_turbo::{Direct, Erreur, Image, Reglages, couleur};

fn main() -> Result<(), Erreur> {
    let direct = Direct::lancer(Reglages::default(), |e| println!("{e:?}"));
    let depart = Instant::now();
    while depart.elapsed().as_secs() < 10 && !direct.fini() {
        let t = depart.elapsed().as_secs_f32();
        let (cx, cy) = (160. + 120. * (t * 1.3).sin(), 120. + 80. * (t * 2.1).cos());
        direct.montrer(Image::dessiner(|x, y| {
            let d = (x as f32 - cx).hypot(y as f32 - cy);
            if d < 35. { couleur(255, 180, (d * 7.) as u8) } else { couleur(0, (x / 4) as u8, y as u8) }
        }));
        std::thread::sleep(Duration::from_millis(16));
    }
    let b = direct.arreter()?;
    println!("{:.1} images/s", b.total.images_par_seconde());
    Ok(())
}
