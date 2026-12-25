//! cargo run --release --example miroir : le premier ecran du PC, jusqu'a Entree.
use ti_screen_turbo::capture::{Capture, Ecran, Reglages as Source};
use ti_screen_turbo::{Direct, Erreur, Reglages};

fn main() -> Result<(), Erreur> {
    let direct = Direct::lancer(Reglages::default(), |e| println!("{e:?}"));
    let entree = direct.entree();
    let _capture = Capture::lancer(Source::ecran(Ecran::Numero(0)), move |im| entree.montrer(im))?;
    let _ = std::io::stdin().read_line(&mut String::new());
    direct.arreter()?;
    Ok(())
}
