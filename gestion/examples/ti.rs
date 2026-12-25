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
        // une copie de tout sur le PC ; ne change rien sur la calculatrice
        Some("sauver") => {
            let dossier = std::path::Path::new(a.get(1).ok_or("sauver DOSSIER")?);
            std::fs::create_dir_all(dossier)?;
            let (mut n, mut rates) = (0, 0);
            for (i, e) in ti.liste()?.into_iter().enumerate() {
                let nom: String = e.nom.iter().map(|&o| if o.is_ascii_alphanumeric() { (o as char).to_string() } else { format!("_{o:02x}") }).collect();
                let lu = ti.recevoir(&e.nom, e.genre);
                let etat = match &lu {
                    Ok(Some(f)) => {
                        let d = f.ecrire();
                        std::fs::write(dossier.join(format!("{i:03}-{nom}-{:02}.8xg", e.genre)), &d)?;
                        std::fs::write(dossier.join(format!("{i:03}-{nom}-{:02}.brut", e.genre)), &f.contenu)?;
                        if Fichier::lire(&d).is_ok_and(|l| l == [f.clone()]) { n += 1; "sauve".into() } else { rates += 1; format!("brut seulement ({} octets lus)", f.contenu.len()) }
                    }
                    r => { rates += 1; format!("RATE {r:?}") }
                };
                println!("{nom:16} genre {:2} {:6} octets {:7} {etat}", e.genre, e.taille, if e.archive { "archive" } else { "RAM" });
            }
            println!("{n} sauves, {rates} rates");
        }
        // supprime les variables nommees, si leur copie faite par `sauver` est identique
        Some("supprimer") => {
            let dossier = std::path::Path::new(a.get(1).ok_or("supprimer DOSSIER NOM:GENRE...")?);
            let copies: Vec<_> = std::fs::read_dir(dossier)?.filter_map(|f| std::fs::read(f.ok()?.path()).ok()).filter_map(|d| Fichier::lire(&d).ok()).flatten().collect();
            for x in &a[2..] {
                let (nom, genre) = x.split_once(':').ok_or("NOM:GENRE")?;
                let genre: u8 = genre.parse()?;
                match ti.recevoir(nom.as_bytes(), genre)? {
                    None => println!("{nom:9} absent"),
                    Some(f) if copies.contains(&f) => println!("{nom:9} supprime : {:?}", ti.supprimer(&f.nom, genre)),
                    Some(_) => println!("{nom:9} GARDE : pas de copie identique"),
                }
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
