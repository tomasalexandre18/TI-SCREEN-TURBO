//! L'icone pres de l'horloge (StatusNotifierItem), les notifications, et ce que le bureau annonce.
use crate::langue::t;
use crate::tray::{Icone, Signal};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use zbus::blocking::Connection;
use zbus::zvariant::Value;

static ETAT: Mutex<(Icone, &str)> = Mutex::new((Icone::Grise, ""));
static REACTION: OnceLock<Box<dyn Fn(Signal) + Send + Sync>> = OnceLock::new();
static POIGNEE: Mutex<Option<Handle<Tray>>> = Mutex::new(None);

pub fn reagir(s: Signal) {
    if let Some(f) = REACTION.get() {
        f(s);
    }
}

struct Tray;

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "ti-screen-turbo".into()
    }

    fn title(&self) -> String {
        "TI-SCREEN-TURBO".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let i = ETAT.lock().unwrap().0;
        [22, 44].into_iter().map(|n| {
            // bleu vert rouge opacite -> opacite rouge vert bleu
            let data = i.dessiner(n).chunks_exact(4).flat_map(|p| [p[3], p[2], p[1], p[0]]).collect();
            ksni::Icon { width: n, height: n, data }
        }).collect()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let texte = ETAT.lock().unwrap().1;
        ksni::ToolTip { title: if texte.is_empty() { "TI-SCREEN-TURBO" } else { texte }.into(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        reagir(Signal::Ouvrir);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let ligne = |texte: &str, s: fn() -> Signal| StandardItem { label: texte.into(), activate: Box::new(move |_: &mut Self| reagir(s())), ..Default::default() }.into();
        let mut m = vec![ligne(t("Open"), || Signal::Ouvrir)];
        match ETAT.lock().unwrap().0 {
            Icone::Direct => m.push(ligne(t("Stop"), || Signal::Basculer)),
            Icone::Arretee => m.push(ligne(t("Start"), || Signal::Basculer)),
            _ => {}
        }
        m.extend([MenuItem::Separator, ligne(t("Quit"), || Signal::Quitter)]);
        m
    }
}

/// A appeler une fois.
pub fn lancer(f: impl Fn(Signal) + Send + Sync + 'static) {
    let _ = REACTION.set(Box::new(f));
    // lancee avec la session, l'app peut arriver avant la barre des taches
    std::thread::spawn(|| for _ in 0..60 {
        if let Ok(h) = Tray.spawn() {
            *POIGNEE.lock().unwrap() = Some(h);
            return rafraichir();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    });
    std::thread::spawn(|| { let _ = verrou(); });
}

/// Le verrouillage de l'ecran, tel que l'annonce le bureau.
fn verrou() -> zbus::Result<()> {
    let c = Connection::session()?;
    let p = zbus::blocking::Proxy::new(&c, "org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver")?;
    for m in p.receive_signal("ActiveChanged")? {
        reagir(Signal::Verrou(m.body().deserialize::<bool>()?));
    }
    Ok(())
}

fn rafraichir() {
    // hors du verrou : la mise a jour relit l'etat
    let h = POIGNEE.lock().unwrap().clone();
    if let Some(h) = h {
        h.update(|_| ());
    }
}

pub fn montrer(i: Icone, texte: &'static str) {
    let mut e = ETAT.lock().unwrap();
    if *e != (i, texte) {
        *e = (i, texte);
        drop(e);
        rafraichir();
    }
}

pub fn notifier(texte: &str) {
    let texte = texte.to_string();
    std::thread::spawn(move || -> zbus::Result<()> {
        let c = Connection::session()?;
        let details = HashMap::from([("desktop-entry", Value::from(crate::systeme::fiche()))]);
        let p = zbus::blocking::Proxy::new(&c, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications")?;
        let suites = p.receive_all_signals()?;
        let r = c.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify",
            &("TI-SCREEN-TURBO", 0u32, "ti-screen-turbo", "TI-SCREEN-TURBO", &texte[..], vec!["default", t("Open")], details, -1i32))?;
        let numero: u32 = r.body().deserialize()?;
        // un clic ouvre la fenetre ; fermee, il n'y a plus rien a attendre
        for m in suites {
            let h = m.header();
            match h.member().map(|n| n.as_str()) {
                Some("ActionInvoked") if m.body().deserialize::<(u32, String)>().is_ok_and(|(n, _)| n == numero) => reagir(Signal::Ouvrir),
                Some("NotificationClosed") if m.body().deserialize::<(u32, u32)>().is_ok_and(|(n, _)| n == numero) => break,
                _ => {}
            }
        }
        Ok(())
    });
}

pub fn retirer() {
    let h = POIGNEE.lock().unwrap().take();
    if let Some(h) = h {
        h.shutdown().wait();
    }
}
