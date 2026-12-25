//! cargo run --example ti -- infos | verifier FICHIER... | envoyer FICHIER... | liste | essai
use std::time::Instant;
use ti_gestion::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let chemin = match chercher() {
        Branchement::Prete(c) => c,
        b => return Err(format!("{b:?}").into()),
    };
    let mut ti = Calculatrice::ouvrir(&chemin)?;
    let lire = || -> Result<Vec<Fichier>, Box<dyn std::error::Error>> {
        let mut tout = vec![];
        for c in &a[1..] {
            tout.extend(Fichier::lire(&std::fs::read(c)?)?);
        }
        Ok(tout)
    };
    match a.first().map(String::as_str) {
        Some("infos") => {
            let i = ti.infos()?;
            println!("{} (CE : {}), systeme {}, arTIfiCE {:?}, libre : RAM {} archive {}", i.modele, i.ce, i.os, Artifice::pour(i.os), i.ram_libre, i.archive_libre);
        }
        Some("verifier") => {
            for f in lire()? {
                let t = Instant::now();
                println!("{:8} {:6} octets  {:?}  {} ms", String::from_utf8_lossy(&f.nom), f.contenu.len(), ti.presence(&f)?, t.elapsed().as_millis());
            }
        }
        Some("envoyer") => {
            for f in lire()? {
                ti.envoyer(&f, true)?;
                println!("{:8} {:?}", String::from_utf8_lossy(&f.nom), ti.presence(&f)?);
            }
        }
        Some("liste") => {
            for e in ti.liste()? {
                println!("{:8} genre {:2} {:6} octets {}", String::from_utf8_lossy(&e.nom), e.genre, e.taille, if e.archive { "archive" } else { "RAM" });
            }
        }
        // un AppVar a nous, envoye, relu, remplace puis supprime
        Some("essai") => {
            let mut f = Fichier { nom: b"ZZESSAI".to_vec(), genre: Fichier::APPVAR, version: 0, archive: true, contenu: vec![] };
            if ti.recevoir(&f.nom, f.genre)?.is_some() {
                return Err("ZZESSAI existe deja, je n'y touche pas".into());
            }
            for (n, archive) in [(53, true), (3000, false), (3000, true), (15000, true)] {
                f.contenu = (n as u16).to_le_bytes().into_iter().chain((0..n).map(|i| ((i * 31) >> 3) as u8)).collect();
                let t = Instant::now();
                let r = ti.envoyer(&f, archive);
                println!("envoi {n} archive {archive} : {r:?} {} ms, puis {:?}", t.elapsed().as_millis(), ti.presence(&f));
            }
            println!("supprime : {:?}, encore : {:?}", ti.supprimer(&f.nom, f.genre), ti.supprimer(&f.nom, f.genre));
            println!("relu : {:?}", ti.presence(&f));
        }
        _ => println!("infos | verifier FICHIER... | envoyer FICHIER... | liste | essai"),
    }
    Ok(())
}
