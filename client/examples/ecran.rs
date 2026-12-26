//! L'ecran virtuel et sa capture, sans calculatrice : `ecran SECONDES [IMAGE.ppm] [NOM D'ECRAN]`.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ti_screen_turbo::capture::{Capture, Ecran, Reglages};
use ti_screen_turbo::{Image, virtuel::EcranVirtuel};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let secondes = a.first().map_or(Ok(3.), |s| s.parse())?;
    let t = Instant::now();
    let v = if a.len() > 2 { None } else { Some(EcranVirtuel::creer(960, 720, 150)?) };
    let source = v.as_ref().map_or_else(|| Reglages::ecran(Ecran::Nom(a[2].clone())), Reglages::virtuel);
    println!("{:?} pret en {} ms", source.ecran, t.elapsed().as_millis());
    let vues = Arc::new(Mutex::new((0, None::<Image>)));
    let r = vues.clone();
    let c = Capture::lancer(source, move |im| { let mut r = r.lock().unwrap(); *r = (r.0 + 1, Some(im)); })?;
    println!("capture en {} ms", t.elapsed().as_millis());
    std::thread::sleep(Duration::from_secs_f32(secondes));
    println!("present : {:?}", v.as_ref().map(|v| v.present()));
    // rendu tout de suite : la capture en a besoin pour finir
    let (n, im) = { let r = vues.lock().unwrap(); (r.0, r.1.clone()) };
    println!("{n} images, {:.1} par seconde", n as f32 / secondes);
    if let (Some(f), Some(im)) = (a.get(1), &im) {
        let mut o = b"P6 320 240 255\n".to_vec();
        for i in 0..320 * 240 {
            let p = im.colonnes()[i % 320 * 240 + i / 320] as u32;
            o.extend([(p >> 11) * 255 / 31, (p >> 5 & 63) * 255 / 63, (p & 31) * 255 / 31].map(|c| c as u8));
        }
        std::fs::write(f, o)?;
    }
    drop(c);
    let t = Instant::now();
    drop(v);
    println!("rendu en {} ms", t.elapsed().as_millis());
    Ok(())
}
