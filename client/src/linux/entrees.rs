//! Clavier et souris envoyes a KDE.
use crate::clavier::{Bouton, Entree, Position};
use protocole::org_kde_kwin_fake_input::OrgKdeKwinFakeInput as Faux;
use std::cell::RefCell;
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

/// La version 6 sait taper une lettre ; la bibliotheque n'a que la 5.
#[allow(non_upper_case_globals, non_camel_case_types, unused, clippy::all)]
mod protocole {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("src/linux/fake-input.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("src/linux/fake-input.xml");
}

/// Un code de position qui designe en fait une lettre : KDE trouvera sa touche, quelle que soit la disposition.
const LETTRE: u16 = 0x4000;

pub fn porte(lettre: u16) -> Option<u16> {
    (0x21..0x7F).contains(&lettre).then_some(LETTRE + lettre)
}

#[derive(Default)]
struct Etat(Option<Faux>);

impl Dispatch<wl_registry::WlRegistry, ()> for Etat {
    fn event(e: &mut Self, r: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = ev && interface == Faux::interface().name {
            e.0 = Some(r.bind(name, version.min(6), q, ()));
        }
    }
}

impl Dispatch<Faux, ()> for Etat {
    fn event(_: &mut Self, _: &Faux, _: <Faux as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

struct Liaison {
    file: EventQueue<Etat>,
    etat: Etat,
    faux: Faux,
}

impl Liaison {
    fn ouvrir() -> Option<Self> {
        let c = Connection::connect_to_env().ok()?;
        let mut file = c.new_event_queue();
        c.display().get_registry(&file.handle(), ());
        let mut etat = Etat::default();
        file.roundtrip(&mut etat).ok()?;
        let faux = etat.0.clone().filter(|f| f.version() >= 4)?;
        faux.authenticate("TI-SCREEN-TURBO".into(), "Calculator keys".into());
        Some(Self { file, etat, faux })
    }

    fn envoyer(&mut self, entrees: &[Entree]) -> bool {
        // avant la version 6, KWin ne sait pas taper une lettre
        let lettres = self.faux.version() >= 6;
        for &e in entrees {
            match e {
                Entree::Touche(Position { code: LETTRE.., .. }, _) | Entree::Lettre(..) if !lettres => {}
                Entree::Touche(Position { code, .. }, x) if code >= LETTRE => self.faux.keyboard_keysym((code - LETTRE) as u32, x as u32),
                Entree::Touche(p, x) => self.faux.keyboard_key(touche(p), x as u32),
                Entree::Lettre(c, x) => self.faux.keyboard_keysym(symbole(c), x as u32),
                Entree::Clic(b, x) => self.faux.button(match b { Bouton::Gauche => 0x110, Bouton::Droit => 0x111, Bouton::Milieu => 0x112 }, x as u32),
                // un cran : 120 pour Windows, 15 vers le bas ici
                Entree::Molette(n) => self.faux.axis(0, -n as f64 / 8.),
                Entree::Bouger(x, y) => self.faux.pointer_motion(x as f64, y as f64),
            }
        }
        // rien ne nous interesse en retour, mais il faut le lire
        if let Some(r) = self.file.prepare_read() {
            let _ = r.read();
        }
        self.file.dispatch_pending(&mut self.etat).is_ok() && self.file.flush().is_ok()
    }
}

/// Position du clavier vers le code de Linux : les memes, sauf les touches ajoutees apres coup.
fn touche(p: Position) -> u32 {
    match (p.code, p.etendue) {
        (0x5B, true) => 125,
        (0x53, true) => 111,
        (0x48, true) => 103,
        (0x50, true) => 108,
        (0x4B, true) => 105,
        (0x4D, true) => 106,
        (0x47, true) => 102,
        (0x4F, true) => 107,
        (0x49, true) => 104,
        (0x51, true) => 109,
        (c, _) => c as u32,
    }
}

/// Le nom X11 d'un caractere.
fn symbole(c: u16) -> u32 {
    if (0x20..0x7F).contains(&c) || (0xA0..0x100).contains(&c) { c as u32 } else { 0x0100_0000 | c as u32 }
}

/// Toujours appele du meme fil. Sans KDE, ne fait rien.
pub fn injecter(entrees: &[Entree]) {
    thread_local!(static LIAISON: RefCell<Option<Liaison>> = const { RefCell::new(None) });
    LIAISON.with_borrow_mut(|l| {
        if l.is_none() {
            *l = Liaison::ouvrir();
        }
        if l.as_mut().is_some_and(|x| !x.envoyer(entrees)) {
            *l = None;
        }
    });
}
