//! La fenetre de TI-SCREEN-TURBO. Tout le travail est dans [`service`], qui tourne fenetre fermee.
#![windows_subsystem = "windows"]
mod apropos;
mod kit;
mod langue;
mod maj;
mod prefs;
mod service;
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
mod systeme;
mod tray;

use langue::{libre, t, tf};
use prefs::{Prefs, VIRTUEL};
use service::{Commande, Commun, Nouvelle, Service};
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ti_screen_turbo::{Image, Priorites};
use systeme::{ecrans, tray as icone};
use tray::Signal;

slint::include_modules!();

#[global_allocator]
static MEMOIRE: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn pixels(im: &Image) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(Image::LARGEUR as u32, Image::HAUTEUR as u32);
    let c = im.colonnes();
    for (i, p) in b.make_mut_slice().iter_mut().enumerate() {
        let v = c[i % Image::LARGEUR * Image::HAUTEUR + i / Image::LARGEUR] as u32;
        *p = Rgb8Pixel::new(((v >> 11) * 255 / 31) as u8, ((v >> 5 & 63) * 255 / 63) as u8, ((v & 31) * 255 / 31) as u8);
    }
    b
}

fn recevoir(app: &App, n: Nouvelle) {
    match n {
        Nouvelle::Vue(v, m, etapes) => {
            if v == Vue::Installation {
                app.set_progression(0.);
            }
            app.set_vue(v);
            app.set_message(m.into());
            app.set_etapes(ModelRc::new(VecModel::from_iter(etapes.iter().map(|e| SharedString::from(*e)))));
        }
        Nouvelle::Progression(p) => app.set_progression(p),
        Nouvelle::Cadence(c) => app.set_cadence(c),
        Nouvelle::MiseAJour(v) => app.set_maj(v.into()),
        Nouvelle::MajProgression(p) => {
            app.set_maj_erreur("".into());
            app.set_progression_maj(p);
        }
        Nouvelle::MajErreur(e) => app.set_maj_erreur(e.into()),
        Nouvelle::Apercu(derniere) => {
            // 60 par seconde au plus ; d'ici la, une image plus recente prend la place
            thread_local!(static MONTREE: Cell<Option<Instant>> = const { Cell::new(None) });
            let attente = MONTREE.get().map_or(Duration::ZERO, |t| Duration::from_micros(16_600).saturating_sub(t.elapsed()));
            let faible = app.as_weak();
            let montrer = move || {
                let (Some(app), Some(im)) = (faible.upgrade(), derniere.lock().unwrap().take()) else { return };
                MONTREE.set(Some(Instant::now()));
                app.set_apercu(slint::Image::from_rgb8(pixels(&im)));
            };
            if attente.is_zero() { montrer() } else { slint::Timer::single_shot(attente, montrer) }
        }
    }
}

/// Les sources proposees, avec leur nom Windows, et celle qui est choisie.
fn sources(commun: &Commun) -> (Vec<String>, Vec<Source>, i32) {
    let mut noms = vec![VIRTUEL.to_string()];
    let mut vues = vec![Source { nom: t("Virtual screen").into(), taille: "960 × 720".into() }];
    let voulue = commun.prefs.lock().unwrap().source.clone();
    let (mut choisie, mut principal) = (None, 0);
    for (i, e) in ecrans::lister(&commun.virtuel.lock().unwrap()).into_iter().enumerate() {
        if e.principal {
            principal = noms.len();
        }
        if e.nom == voulue {
            choisie = Some(noms.len());
        }
        vues.push(Source { nom: tf("Screen {}", &[&(i + 1)]).into(), taille: format!("{} × {}", e.taille.0, e.taille.1).into() });
        noms.push(e.nom);
    }
    let choisie = if voulue == VIRTUEL { 0 } else { choisie.unwrap_or(principal) };
    (noms, vues, choisie as i32)
}

fn montrer_sources(app: &App, commun: &Commun) -> Vec<String> {
    let (noms, vues, choisie) = sources(commun);
    app.set_sources(ModelRc::new(VecModel::from(vues)));
    app.set_source(choisie);
    noms
}

fn montrer_langues(app: &App, code: &str) {
    let _ = slint::select_bundled_translation(langue::actuelle());
    let (noms, choisie) = langue::liste(code);
    app.set_langues(ModelRc::new(VecModel::from_iter(noms.into_iter().map(SharedString::from))));
    app.set_langue(choisie as i32);
    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_attributions(ModelRc::new(VecModel::from(apropos::attributions())));
}

fn ouvrir(app: &App, commun: &Commun) {
    montrer_sources(app, commun);
    commun.visible.store(true, Ordering::Relaxed);
    let _ = app.show();
    app.window().set_minimized(false);
    systeme::premier_plan();
}

/// Ferme l'USB et l'ecran virtuel, puis l'app. Bloque jusque-la.
fn quitter(commun: &Commun, ordres: &Sender<Commande>, fil: &Mutex<Option<std::thread::JoinHandle<()>>>) {
    commun.annuler.store(true, Ordering::Relaxed);
    maj::ANNULER.store(true, Ordering::Relaxed);
    let _ = ordres.send(Commande::Quitter);
    if let Some(f) = fil.lock().unwrap().take() {
        let _ = f.join();
    }
    icone::retirer();
    let _ = slint::quit_event_loop();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [a, dossier, langue] = &args[..] && a == "--apercu" {
        return apercus(dossier.into(), langue);
    }
    let Some(_seule) = systeme::commencer(&args) else { return Ok(()) };
    let prefs = Prefs::lire();
    langue::choisir(&prefs.langue);
    let commun = Arc::new(Commun { prefs: Mutex::new(prefs), visible: AtomicBool::new(false), annuler: AtomicBool::new(false), direct: AtomicBool::new(false), virtuel: Mutex::default() });
    let (ordres, commandes) = channel();
    let app = App::new()?;
    app.set_linux(cfg!(target_os = "linux"));
    // relie la fenetre a son icone, sous Linux ; sans effet avant la premiere fenetre
    #[cfg(target_os = "linux")]
    let _ = slint::set_xdg_app_id(systeme::fiche());
    {
        let p = commun.prefs.lock().unwrap();
        app.set_latence(p.priorites.latence.into());
        app.set_fluidite(p.priorites.fluidite.into());
        app.set_nettete(p.priorites.nettete.into());
        app.set_au_branchement(p.au_branchement);
        app.set_touches(p.touches as i32);
        montrer_langues(&app, &p.langue);
        app.set_avec_windows(systeme::au_demarrage());
        app.set_maj_possible(maj::DISTRIBUEE);
        app.set_maj_par_paquet(matches!(systeme::sorte(), maj::Sorte::Paquet));
        app.set_mises_a_jour(p.mises_a_jour);
    }

    let faible = app.as_weak();
    let dire = Arc::new(move |n| { let _ = faible.upgrade_in_event_loop(move |a| recevoir(&a, n)); });
    let sorte = match systeme::sorte() {
        maj::Sorte::Installateur => "Setup",
        maj::Sorte::Fichier(_) if cfg!(windows) => "Portable",
        maj::Sorte::Fichier(_) => "AppImage",
        maj::Sorte::Paquet => "paquet",
    };
    prefs::noter(&format!("TI-SCREEN-TURBO {} ({sorte}), {}", env!("CARGO_PKG_VERSION"), systeme::version()));
    maj::surveiller(commun.clone(), dire.clone());
    let d = dire.clone();
    app.on_mettre_a_jour(move || maj::installer(d.clone()));
    app.on_annuler_maj(|| maj::ANNULER.store(true, Ordering::Relaxed));
    app.on_ouvrir_version(maj::ouvrir_page);
    let service = Service::new(commun.clone(), dire);
    let fil = Arc::new(Mutex::new(Some(std::thread::spawn(move || service.tourner(commandes)))));

    // chaque bouton : changer les reglages, les garder, prevenir le service
    let changer = {
        let (c, o) = (commun.clone(), ordres.clone());
        move |f: &dyn Fn(&mut Prefs), ordre: Option<Commande>| {
            let mut p = c.prefs.lock().unwrap();
            f(&mut p);
            p.ecrire();
            drop(p);
            if let Some(x) = ordre {
                let _ = o.send(x);
            }
        }
    };
    let noms = Arc::new(Mutex::new(vec![]));
    {
        let (a, c, n) = (app.as_weak(), commun.clone(), noms.clone());
        app.on_ouvrir_sources(move || *n.lock().unwrap() = montrer_sources(&a.unwrap(), &c));
        let (a, ch) = (app.as_weak(), changer.clone());
        app.on_montrer(move |i| {
            let Some(nom) = noms.lock().unwrap().get(i as usize).cloned() else { return };
            a.unwrap().set_source(i);
            ch(&|p| p.source = nom.clone(), Some(Commande::Source));
        });
        let (a, ch) = (app.as_weak(), changer.clone());
        app.on_priorites(move |l, f, n| {
            let a = a.unwrap();
            a.set_latence(l);
            a.set_fluidite(f);
            a.set_nettete(n);
            ch(&|p| p.priorites = Priorites { latence: l as u8, fluidite: f as u8, nettete: n as u8 }, Some(Commande::Priorites));
        });
        let (a, ch) = (app.as_weak(), changer.clone());
        app.on_changer_touches(move |i| {
            a.unwrap().set_touches(i);
            ch(&|p| p.touches = i.clamp(0, 3) as usize, Some(Commande::Touches));
        });
        let (a, ch) = (app.as_weak(), changer.clone());
        let c = commun.clone();
        app.on_changer_langue(move |i| {
            let code = langue::code(i as usize);
            langue::choisir(code);
            ch(&|p| p.langue = code.into(), Some(Commande::Langue));
            let a = a.unwrap();
            montrer_langues(&a, code);
            montrer_sources(&a, &c);
        });
        let (a, ch) = (app.as_weak(), changer.clone());
        app.on_changer_branchement(move |oui| {
            a.unwrap().set_au_branchement(oui);
            ch(&|p| p.au_branchement = oui, None);
        });
        let (a, ch) = (app.as_weak(), changer.clone());
        app.on_changer_mises_a_jour(move |oui| {
            let a = a.unwrap();
            a.set_mises_a_jour(oui);
            if !oui {
                a.set_maj("".into());
            }
            ch(&|p| p.mises_a_jour = oui, None);
        });
        let a = app.as_weak();
        app.on_changer_windows(move |oui| {
            systeme::mettre_au_demarrage(oui);
            a.unwrap().set_avec_windows(systeme::au_demarrage());
        });
        let envoyer = |o: &Sender<Commande>, c: fn() -> Commande| { let o = o.clone(); move || { let _ = o.send(c()); } };
        app.on_installer(envoyer(&ordres, || Commande::Installer));
        app.on_telecharger(systeme::page_ti);
        app.on_ouvrir_lien(|a| systeme::ouvrir(&a));
        app.on_ouvrir_code(|| systeme::ouvrir(apropos::SOURCES));
        app.on_ouvrir_licences(apropos::ouvrir_licences);
        app.on_arreter(envoyer(&ordres, || Commande::Arreter));
        app.on_demarrer(envoyer(&ordres, || Commande::Demarrer));
        let c = commun.clone();
        app.on_annuler(move || c.annuler.store(true, Ordering::Relaxed));
    }

    let (a, c) = (app.as_weak(), commun.clone());
    app.window().on_close_requested(move || {
        c.visible.store(false, Ordering::Relaxed);
        a.unwrap().set_page(Page::Accueil);
        CloseRequestResponse::HideWindow
    });

    let partir = {
        let (c, o, f, a) = (commun.clone(), ordres.clone(), fil.clone(), app.as_weak());
        move || {
            let _ = a.upgrade_in_event_loop(|a| { let _ = a.hide(); });
            let (c, o, f) = (c.clone(), o.clone(), f.clone());
            std::thread::spawn(move || quitter(&c, &o, &f))
        }
    };
    let p = partir.clone();
    app.on_quitter(move || drop(p()));
    let (a, c, o) = (app.as_weak(), commun.clone(), ordres.clone());
    icone::lancer(move |s| match s {
        Signal::Ouvrir => { let c = c.clone(); let _ = a.upgrade_in_event_loop(move |a| ouvrir(&a, &c)); }
        Signal::Basculer => { let _ = o.send(Commande::Basculer); }
        Signal::Verrou(v) => { let _ = o.send(Commande::Verrou(v)); }
        Signal::Quitter => drop(partir()),
        Signal::Fin => { let _ = partir().join(); }
    });

    if !args.iter().any(|a| a == "--tray") {
        ouvrir(&app, &commun);
    }
    slint::run_event_loop_until_quit()?;
    Ok(())
}

/// `--apercu DOSSIER LANGUE` : une image de chaque ecran, sans calculatrice, pour verifier la mise en page.
fn apercus(dossier: std::path::PathBuf, langue: &str) -> Result<(), Box<dyn std::error::Error>> {
    let app = App::new()?;
    app.set_linux(cfg!(target_os = "linux"));
    app.set_maj_possible(true);
    app.set_maj("0.2.0".into());
    app.set_progression_maj(0.4);
    langue::choisir(langue);
    montrer_langues(&app, langue);
    let s = |n: &str, t: &str| Source { nom: n.into(), taille: t.into() };
    app.set_sources(ModelRc::new(VecModel::from(vec![s(t("Virtual screen"), "960 × 720"), s(&tf("Screen {}", &[&1]), "2560 × 1440"), s(&tf("Screen {}", &[&2]), "1920 × 1080")])));
    app.set_cadence(60);
    recevoir(&app, Nouvelle::Apercu(Arc::new(Mutex::new(Some(Image::dessiner(|x, y| ti_screen_turbo::couleur((x * 255 / 319) as u8, (y * 255 / 239) as u8, 140)))))));
    // le cas le plus long
    let etapes = vec!["2nde", "0", "→", "Asm(", "→", "prgm", "TITURBO", "entrer"];
    let mut vues: Vec<(&str, Page, Vue, &str)> = vec![("source", Page::Source, Vue::Direct, ""), ("reglages", Page::Reglages, Vue::Direct, ""), ("apropos", Page::Apropos, Vue::Direct, ""), ("maj", Page::Maj, Vue::Attente, "")];
    for (n, v, m) in [("attente", Vue::Attente, ""), ("pilote", Vue::Pilote, ""), ("pilote-manuel", Vue::Pilote, "Download failed"), ("pilote-ecran", Vue::PiloteEcran, ""), ("installation-ecran", Vue::InstallationEcran, ""), ("occupee", Vue::Verification, "Close TI Connect CE"), ("installer", Vue::Installer, ""), ("remplacer", Vue::Remplacer, "arTIfiCE is installed under this name"),
        ("installation", Vue::Installation, ""), ("echec", Vue::Echec, "The calculator was unplugged"), ("prete", Vue::Prete, ""), ("direct", Vue::Direct, ""), ("arretee", Vue::Arretee, "")] {
        vues.push((n, Page::Accueil, v, m));
    }
    app.show()?;
    let (a, mut i) = (app.as_weak(), 0);
    let montre = slint::Timer::default();
    montre.start(slint::TimerMode::Repeated, Duration::from_millis(350), move || {
        let a = a.unwrap();
        if i > 0 && let Ok(b) = a.window().take_snapshot() {
            let mut d = format!("P6 {} {} 255\n", b.width(), b.height()).into_bytes();
            b.as_slice().iter().for_each(|p| d.extend([p.r, p.g, p.b]));
            let _ = std::fs::write(dossier.join(format!("{}.ppm", vues[i - 1].0)), d);
        }
        let Some(&(_, page, vue, m)) = vues.get(i) else { let _ = slint::quit_event_loop(); return };
        a.set_page(page);
        recevoir(&a, Nouvelle::Vue(vue, libre(m), etapes.clone()));
        a.set_progression(0.6);
        i += 1;
    });
    slint::run_event_loop_until_quit()?;
    debug_assert!(app.get_sources().row_count() == 3);
    Ok(())
}
