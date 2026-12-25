//! La calculatrice comme clavier et souris du PC.
//!
//! ```no_run
//! use ti_screen_turbo::clavier::{Clavier, Profil};
//! use ti_screen_turbo::{Direct, Evenement, Reglages};
//!
//! let clavier = Clavier::new(Profil::JEU.parse()?);
//! let direct = Direct::lancer(Reglages { touches: true, ..Default::default() }, move |e| {
//!     if let Evenement::Touche(t, enfoncee) = e { clavier.touche(t, enfoncee) }
//! });
//! # Ok::<(), String>(())
//! ```
use crate::touches::Touche;
use std::str::FromStr;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Ce que fait chaque touche. Se lit dans un texte, une ligne `touche = action` a la fois (voir `LISEZMOI-TOUCHES.md`).
#[derive(Clone, Debug)]
pub struct Profil {
    actions: Vec<(Touche, Action)>,
    /// pixels par seconde
    vitesse: f32,
}

impl Profil {
    /// Deplacement au pave numerique, regard aux fleches.
    pub const JEU: &str = include_str!("profils/jeu.txt");
    /// Pave numerique et raccourcis.
    pub const BUREAU: &str = include_str!("profils/bureau.txt");
    /// Comme le bureau, mais les fleches bougent la souris.
    pub const SOURIS: &str = include_str!("profils/souris.txt");

    /// Texte d'un profil fourni.
    pub fn fourni(nom: &str) -> Option<&'static str> {
        match nom {
            "jeu" => Some(Self::JEU),
            "bureau" => Some(Self::BUREAU),
            "souris" => Some(Self::SOURIS),
            _ => None,
        }
    }

    fn action(&self, t: Touche) -> Option<&Action> {
        self.actions.iter().find(|a| a.0 == t).map(|a| &a.1)
    }
}

impl FromStr for Profil {
    type Err = String;

    fn from_str(texte: &str) -> Result<Self, String> {
        let mut p = Self { actions: vec![], vitesse: 900. };
        for (n, ligne) in texte.lines().enumerate() {
            let ligne = ligne.split('#').next().unwrap().trim();
            if ligne.is_empty() {
                continue;
            }
            let erreur = |quoi: String| format!("profil, ligne {} : {quoi}", n + 1);
            let (gauche, droite) = ligne.split_once('=').ok_or_else(|| erreur("il faut touche = action".into()))?;
            let (gauche, droite) = (gauche.trim().to_lowercase(), droite.trim());
            match &gauche[..] {
                // un profil ne peut partir que d'un profil fourni : pas de boucle possible
                "base" => p = Self::fourni(droite).ok_or_else(|| erreur(format!("base inconnue : {droite}")))?.parse()?,
                "vitesse" => p.vitesse = droite.parse().ok().filter(|v| (1. ..=20000.).contains(v)).ok_or_else(|| erreur("vitesse de 1 a 20000 pixels par seconde".into()))?,
                _ => {
                    let t = Touche::depuis_nom(&gauche).ok_or_else(|| erreur(format!("touche inconnue : {gauche}")))?;
                    p.actions.retain(|a| a.0 != t);
                    if droite != "rien" {
                        p.actions.push((t, Action::lire(droite).ok_or_else(|| erreur(format!("action inconnue : {droite}")))?));
                    }
                }
            }
        }
        Ok(p)
    }
}

/// Position d'une touche sur le clavier du PC.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Position {
    code: u16,
    /// fleches, suppr, windows...
    etendue: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    /// ensemble, comme ctrl+c
    Positions(Vec<Position>),
    Texte(char),
    Clic(Bouton),
    Molette(i32),
    Souris(i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bouton {
    Gauche,
    Droit,
    Milieu,
}

/// Clavier americain, qui donne les positions quelle que soit la langue du clavier.
const RANGEES: [(&str, u16); 4] = [("1234567890", 0x02), ("qwertyuiop", 0x10), ("asdfghjkl", 0x1E), ("zxcvbnm", 0x2C)];

impl Action {
    fn lire(s: &str) -> Option<Self> {
        if let Some(c) = s.strip_prefix("texte ") {
            let mut c = c.trim().chars();
            return c.next().filter(|_| c.next().is_none()).map(Self::Texte);
        }
        let s = s.to_lowercase();
        Some(match &s[..] {
            "clic_gauche" => Self::Clic(Bouton::Gauche),
            "clic_droit" => Self::Clic(Bouton::Droit),
            "clic_milieu" => Self::Clic(Bouton::Milieu),
            "molette_haut" => Self::Molette(120),
            "molette_bas" => Self::Molette(-120),
            "souris_haut" => Self::Souris(0, -1),
            "souris_bas" => Self::Souris(0, 1),
            "souris_gauche" => Self::Souris(-1, 0),
            "souris_droite" => Self::Souris(1, 0),
            _ => Self::Positions(s.split('+').map(|t| Position::lire(t.trim())).collect::<Option<_>>()?),
        })
    }
}

impl Position {
    fn lire(s: &str) -> Option<Self> {
        let normale = |code| Some(Self { code, etendue: false });
        let etendue = |code| Some(Self { code, etendue: true });
        if let Some(l) = s.strip_prefix("position ") {
            return RANGEES.iter().find_map(|(r, d)| r.split("").position(|x| x == l.trim() && !x.is_empty()).map(|i| d + i as u16 - 1)).and_then(normale);
        }
        if let Some(n) = s.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
            return match n {
                1..=10 => normale(0x3A + n),
                11 | 12 => normale(0x4C + n),
                _ => None,
            };
        }
        match s {
            "espace" => normale(0x39),
            "entree" => normale(0x1C),
            "echap" => normale(0x01),
            "tab" => normale(0x0F),
            "retour" => normale(0x0E),
            "maj" => normale(0x2A),
            "ctrl" => normale(0x1D),
            "alt" => normale(0x38),
            "win" => etendue(0x5B),
            "suppr" => etendue(0x53),
            "haut" => etendue(0x48),
            "bas" => etendue(0x50),
            "gauche" => etendue(0x4B),
            "droite" => etendue(0x4D),
            "debut" => etendue(0x47),
            "fin" => etendue(0x4F),
            "page_haut" => etendue(0x49),
            "page_bas" => etendue(0x51),
            _ => {
                // la touche qui porte cette lettre sur le clavier de l'utilisateur
                let mut c = s.encode_utf16();
                let (c, None) = (c.next()?, c.next()) else { return None };
                let v = unsafe { VkKeyScanW(c) };
                // avec maj ou alt gr, ce n'est plus une seule touche : il faut `texte`
                if v == -1 || v >> 8 != 0 {
                    return None;
                }
                match unsafe { MapVirtualKeyW(v as u32 & 255, MAPVK_VK_TO_VSC) } {
                    0 => None,
                    code => normale(code as u16),
                }
            }
        }
    }
}

/// Un evenement pour Windows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entree {
    Touche(Position, bool),
    Lettre(u16, bool),
    Clic(Bouton, bool),
    Molette(i32),
    Bouger(i32, i32),
}

fn injecter(entrees: &[Entree]) {
    let clavier = |scan, drapeaux, enfoncee: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: scan, dwFlags: if enfoncee { drapeaux } else { drapeaux | KEYEVENTF_KEYUP }, ..Default::default() } },
    };
    let souris = |mi| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
    let i: Vec<INPUT> = entrees.iter().map(|&e| match e {
        Entree::Touche(p, x) => clavier(p.code, if p.etendue { KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_SCANCODE }, x),
        Entree::Lettre(c, x) => clavier(c, KEYEVENTF_UNICODE, x),
        Entree::Clic(b, x) => souris(MOUSEINPUT {
            dwFlags: match (b, x) {
                (Bouton::Gauche, true) => MOUSEEVENTF_LEFTDOWN,
                (Bouton::Gauche, false) => MOUSEEVENTF_LEFTUP,
                (Bouton::Droit, true) => MOUSEEVENTF_RIGHTDOWN,
                (Bouton::Droit, false) => MOUSEEVENTF_RIGHTUP,
                (Bouton::Milieu, true) => MOUSEEVENTF_MIDDLEDOWN,
                (Bouton::Milieu, false) => MOUSEEVENTF_MIDDLEUP,
            },
            ..Default::default()
        }),
        Entree::Molette(n) => souris(MOUSEINPUT { mouseData: n as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() }),
        Entree::Bouger(dx, dy) => souris(MOUSEINPUT { dx, dy, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() }),
    }).collect();
    unsafe { SendInput(&i, size_of::<INPUT>() as i32) };
}

/// Applique un profil. A sa disparition, tout ce qui etait enfonce est relache.
pub struct Clavier {
    envoi: Option<Sender<(Touche, bool)>>,
    fil: Option<JoinHandle<()>>,
}

impl Clavier {
    pub fn new(profil: Profil) -> Self {
        Self::avec(profil, injecter)
    }

    fn avec(profil: Profil, emettre: impl FnMut(&[Entree]) + Send + 'static) -> Self {
        let (envoi, reception) = channel();
        let fil = std::thread::spawn(move || Etat { profil, emettre, enfoncees: vec![], reste: (0., 0.), repetition: None }.tourner(reception));
        Self { envoi: Some(envoi), fil: Some(fil) }
    }

    /// Ne bloque pas.
    pub fn touche(&self, t: Touche, enfoncee: bool) {
        let _ = self.envoi.as_ref().unwrap().send((t, enfoncee));
    }
}

impl Drop for Clavier {
    fn drop(&mut self) {
        self.envoi = None;
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

/// Une touche tenue se repete, comme sur un vrai clavier.
const AVANT_REPETITION: Duration = Duration::from_millis(400);
const REPETITION: Duration = Duration::from_millis(33);
/// La souris demarre au quart de sa vitesse, pour viser juste.
const ELAN: f32 = 0.3;

struct Etat<F> {
    profil: Profil,
    emettre: F,
    enfoncees: Vec<Touche>,
    /// fraction de pixel pas encore bougee
    reste: (f32, f32),
    repetition: Option<(Touche, Instant)>,
}

impl<F: FnMut(&[Entree])> Etat<F> {
    fn tourner(mut self, reception: Receiver<(Touche, bool)>) {
        let mut mouvement: Option<(Instant, Instant)> = None;
        loop {
            // la souris avance toutes les 4 ms ; `sleep` est plus precis que l'attente d'un message
            let recue = if mouvement.is_some() {
                std::thread::sleep(Duration::from_millis(4));
                match reception.try_recv() {
                    Ok(x) => Some(x),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break,
                }
            } else if let Some((_, quand)) = self.repetition {
                match reception.recv_timeout(quand.saturating_duration_since(Instant::now())) {
                    Ok(x) => Some(x),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match reception.recv() {
                    Ok(x) => Some(x),
                    Err(_) => break,
                }
            };
            for (t, enfoncee) in recue.into_iter().chain(reception.try_iter()) {
                self.changer(t, enfoncee);
            }
            let maintenant = Instant::now();
            if let Some((t, quand)) = self.repetition && maintenant >= quand {
                self.repetition = Some((t, maintenant + REPETITION));
                if let Some(e) = self.profil.action(t).map(|a| appuyer(a, true)) {
                    (self.emettre)(&e);
                }
            }
            let direction = self.direction();
            mouvement = match mouvement {
                _ if direction == (0, 0) => {
                    self.reste = (0., 0.);
                    None
                }
                None => Some((maintenant, maintenant)),
                Some((debut, dernier)) => {
                    self.bouger(direction, (dernier - debut).as_secs_f32(), (maintenant - dernier).as_secs_f32());
                    Some((debut, maintenant))
                }
            };
        }
        for t in std::mem::take(&mut self.enfoncees) {
            if let Some(e) = self.profil.action(t).map(|a| appuyer(a, false)) {
                (self.emettre)(&e);
            }
        }
    }

    fn changer(&mut self, t: Touche, enfoncee: bool) {
        if self.enfoncees.contains(&t) == enfoncee {
            return;
        }
        self.enfoncees.retain(|&x| x != t);
        let Some(action) = self.profil.action(t).cloned() else { return };
        // deux touches pour la meme action : elle dure tant que l'une des deux est tenue
        let ailleurs = self.enfoncees.iter().any(|&x| self.profil.action(x) == Some(&action));
        if enfoncee {
            self.enfoncees.push(t);
            self.repetition = matches!(action, Action::Positions(_) | Action::Texte(_) | Action::Molette(_)).then(|| (t, Instant::now() + AVANT_REPETITION));
        } else if self.repetition.is_some_and(|r| r.0 == t) {
            self.repetition = None;
        }
        if !ailleurs {
            let e = appuyer(&action, enfoncee);
            if !e.is_empty() {
                (self.emettre)(&e);
            }
        }
    }

    fn direction(&self) -> (i32, i32) {
        self.enfoncees.iter().filter_map(|&t| match self.profil.action(t) {
            Some(&Action::Souris(x, y)) => Some((x, y)),
            _ => None,
        }).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    }

    fn bouger(&mut self, (x, y): (i32, i32), depuis: f32, dt: f32) {
        let v = self.profil.vitesse * (0.25 + 0.75 * (depuis / ELAN).min(1.)) * dt.min(0.05);
        // meme vitesse en diagonale
        let v = if x != 0 && y != 0 { v * std::f32::consts::FRAC_1_SQRT_2 } else { v };
        self.reste = (self.reste.0 + x.signum() as f32 * v, self.reste.1 + y.signum() as f32 * v);
        let (dx, dy) = (self.reste.0.trunc(), self.reste.1.trunc());
        if (dx, dy) != (0., 0.) {
            self.reste = (self.reste.0 - dx, self.reste.1 - dy);
            (self.emettre)(&[Entree::Bouger(dx as i32, dy as i32)]);
        }
    }
}

fn appuyer(a: &Action, enfoncee: bool) -> Vec<Entree> {
    match a {
        Action::Positions(p) if enfoncee => p.iter().map(|&p| Entree::Touche(p, true)).collect(),
        Action::Positions(p) => p.iter().rev().map(|&p| Entree::Touche(p, false)).collect(),
        Action::Texte(c) => c.encode_utf16(&mut [0; 2]).iter().map(|&c| Entree::Lettre(c, enfoncee)).collect(),
        Action::Clic(b) => vec![Entree::Clic(*b, enfoncee)],
        Action::Molette(n) if enfoncee => vec![Entree::Molette(*n)],
        Action::Molette(_) | Action::Souris(..) => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Journal = Arc<Mutex<Vec<Entree>>>;

    /// Rien n'est injecte dans le PC : on note seulement.
    fn essayer(profil: &str) -> (Clavier, Journal) {
        let j = Journal::default();
        let k = j.clone();
        (Clavier::avec(profil.parse().unwrap(), move |e| k.lock().unwrap().extend(e)), j)
    }

    #[test]
    fn profils_fournis() {
        for nom in ["jeu", "bureau", "souris"] {
            let p: Profil = Profil::fourni(nom).unwrap().parse().unwrap_or_else(|e| panic!("{nom} : {e}"));
            assert!(p.actions.len() > 20, "{nom}");
        }
        assert_eq!(Action::lire("position w"), Some(Action::Positions(vec![Position { code: 0x11, etendue: false }])));
        assert_eq!(Action::lire("position m"), Some(Action::Positions(vec![Position { code: 0x32, etendue: false }])));
        assert_eq!(Action::lire("f12"), Some(Action::Positions(vec![Position { code: 0x58, etendue: false }])));
        assert_eq!(Action::lire("ctrl+suppr").map(|a| appuyer(&a, false).len()), Some(2));
    }

    #[test]
    fn profils_faux() {
        for (texte, attendu) in [("haut", "ligne 1"), ("\nnord = espace", "ligne 2 : touche inconnue"), ("haut = voler", "action inconnue"), ("base = x", "base inconnue"), ("vitesse = 0", "vitesse"), ("haut = position", "action"), ("haut = ", "action")] {
            let e = texte.parse::<Profil>().unwrap_err();
            assert!(e.contains(attendu), "{texte} : {e}");
        }
        let p: Profil = "base = jeu\nhaut = rien  # commentaire\nbas = texte é".parse().unwrap();
        assert!(p.action(Touche::Haut).is_none() && p.action(Touche::Bas) == Some(&Action::Texte('é')));
    }

    #[test]
    fn appuis() {
        let (k, j) = essayer("plus = ctrl+espace\nmoins = clic_gauche\nfois = clic_gauche");
        for (t, e) in [(Touche::Plus, true), (Touche::Plus, true), (Touche::Plus, false), (Touche::Moins, true), (Touche::Fois, true), (Touche::Moins, false), (Touche::Var, true)] {
            k.touche(t, e);
        }
        drop(k); // fois est encore tenue
        let (ctrl, espace) = (Position { code: 0x1D, etendue: false }, Position { code: 0x39, etendue: false });
        assert_eq!(*j.lock().unwrap(), [Entree::Touche(ctrl, true), Entree::Touche(espace, true), Entree::Touche(espace, false), Entree::Touche(ctrl, false), Entree::Clic(Bouton::Gauche, true), Entree::Clic(Bouton::Gauche, false)]);
    }

    #[test]
    fn souris_et_repetition() {
        let (k, j) = essayer("vitesse = 1000\nhaut = souris_haut\nplus = texte a");
        k.touche(Touche::Haut, true);
        std::thread::sleep(Duration::from_millis(400));
        k.touche(Touche::Haut, false);
        std::thread::sleep(Duration::from_millis(30));
        let y: i32 = j.lock().unwrap().drain(..).map(|e| if let Entree::Bouger(0, y) = e { y } else { panic!("{e:?}") }).sum();
        assert!((-400..-200).contains(&y), "{y}");
        k.touche(Touche::Plus, true);
        std::thread::sleep(Duration::from_millis(700));
        k.touche(Touche::Plus, false);
        drop(k);
        let j = j.lock().unwrap();
        let appuis = j.iter().filter(|e| matches!(e, Entree::Lettre(97, true))).count();
        assert!((4..=12).contains(&appuis) && j.last() == Some(&Entree::Lettre(97, false)), "{appuis}");
    }
}
