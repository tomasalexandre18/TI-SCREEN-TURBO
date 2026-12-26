//! Appuie sur des touches de la calculatrice comme si elle etait la : `clavier PROFIL TOUCHE...`. Agit vraiment sur le PC.
use std::time::Duration;
use ti_screen_turbo::Touche;
use ti_screen_turbo::clavier::{Clavier, Profil};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let profil: Profil = match Profil::fourni(&a[0]) { Some(p) => p.parse()?, None => std::fs::read_to_string(&a[0])?.parse()? };
    let c = Clavier::new(profil);
    for t in &a[1..] {
        let t = Touche::depuis_nom(t).ok_or_else(|| format!("touche inconnue : {t}"))?;
        for x in [true, false] {
            c.touche(t, x);
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    Ok(())
}
