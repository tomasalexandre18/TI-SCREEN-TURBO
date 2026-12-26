//! Tout ce qui se passe sans la fenetre : surveiller le branchement, verifier, installer, afficher.
use crate::langue::{libre, t};
use crate::kit::{self, Etat, Verdict};
use crate::prefs::{Prefs, VIRTUEL, noter};
use crate::systeme::{ecrans, parsec, pilote_ti, tray};
use crate::tray::Icone;
use crate::Vue;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ti_gestion::Branchement;
use ti_screen_turbo::capture::{Capture, Ecran, Reglages as Source};
use ti_screen_turbo::clavier::{Clavier, Profil};
use ti_screen_turbo::virtuel::EcranVirtuel;
use ti_screen_turbo::{Direct, Erreur, Evenement, Image, Qualite, Reglages};

/// trois pixels du PC pour un pixel de la calculatrice
pub const TAILLE: (u32, u32) = (960, 720);

/// Pour les essais, version de developpement seulement : `TI_SIMULER=sans-parsec` ou `sans-ti`.
pub fn simuler(quoi: &str) -> bool {
    cfg!(debug_assertions) && std::env::var("TI_SIMULER").is_ok_and(|v| v == quoi)
}

/// Un autre programme tient la calculatrice.
fn occupee() -> &'static str {
    if cfg!(windows) { t("Close TI Connect CE") } else { t("Close the other calculator program") }
}

fn sans_droit() -> &'static str {
    if cfg!(windows) { t("Open TITURBO, or install the TI driver") } else { t("USB permission needed") }
}

#[derive(Debug)]
pub enum Commande {
    Installer,
    Arreter,
    /// ou reessayer
    Demarrer,
    /// l'un ou l'autre
    Basculer,
    Source,
    Priorites,
    Touches,
    Langue,
    Verrou(bool),
    Quitter,
}

/// Ce que la fenetre doit montrer.
pub enum Nouvelle {
    Vue(Vue, String, Vec<&'static str>),
    Progression(f32),
    Cadence(i32),
    /// une version plus recente de l'app, ou vide
    MiseAJour(String),
    MajProgression(f32),
    MajErreur(String),
    /// la derniere image a montrer : la fenetre la prend quand elle est prete, sans file d'attente
    Apercu(Arc<Mutex<Option<Image>>>),
}

/// Partage entre la fenetre et le service.
pub struct Commun {
    pub prefs: Mutex<Prefs>,
    pub visible: AtomicBool,
    pub annuler: AtomicBool,
    /// l'image est sur la calculatrice
    pub direct: AtomicBool,
    /// nom de l'ecran virtuel en service
    pub virtuel: Mutex<String>,
}

type Dire = Arc<dyn Fn(Nouvelle) + Send + Sync>;

struct EnCours {
    direct: Direct,
    evenements: Receiver<Evenement>,
    // s'arrete avant l'ecran virtuel, qui est dans `Service`
    capture: Option<Capture>,
}

pub struct Service {
    commun: Arc<Commun>,
    dire: Dire,
    montre: Option<(Vue, String)>,
    en_cours: Option<EnCours>,
    ecran: Option<EcranVirtuel>,
    /// disparitions recentes de l'ecran virtuel
    pertes: Vec<Instant>,
    /// depuis quand une calculatrice est branchee sans pilote
    sans_pilote: Option<Instant>,
    /// pourquoi l'installation directe du pilote TI a echoue : on propose alors TI Connect CE
    sans_ti: String,
    /// prochaine verification du port pendant l'affichage
    controle: Instant,
    /// calculatrice en mode normal, deja verifiee
    connue: Option<(String, Verdict)>,
    refus: u32,
    /// un autre programme tient la calculatrice
    prise: bool,
    prochain: Instant,
    titurbo_la: bool,
    ancienne: bool,
    arretee: bool,
    verrou: bool,
    erreur: Option<String>,
}

impl Service {
    pub fn new(commun: Arc<Commun>, dire: Dire) -> Self {
        let t = Instant::now();
        Self { commun, dire, montre: None, en_cours: None, ecran: None, pertes: vec![], sans_pilote: None, sans_ti: String::new(), controle: t, connue: None, refus: 0, prise: false, prochain: t, titurbo_la: false, ancienne: false, arretee: false, verrou: false, erreur: None }
    }

    /// Jusqu'a [`Commande::Quitter`]. Au retour, l'USB et l'ecran virtuel sont rendus.
    pub fn tourner(mut self, commandes: Receiver<Commande>) {
        loop {
            self.tour();
            let attente = if self.en_cours.is_some() { 100 } else { 400 };
            match commandes.recv_timeout(Duration::from_millis(attente)) {
                Ok(Commande::Quitter) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(c) => self.obeir(c),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.couper();
        self.rendre_ecran();
    }

    fn obeir(&mut self, c: Commande) {
        match c {
            Commande::Installer if matches!(self.montre, Some((Vue::PiloteEcran, _))) => self.installer_ecran(),
            Commande::Installer if matches!(self.montre, Some((Vue::Pilote, _))) => self.installer_ti(),
            Commande::Installer => self.installer(),
            Commande::Arreter => self.arretee = true,
            Commande::Demarrer => self.demarrer(),
            Commande::Basculer => if self.arretee { self.demarrer() } else { self.arretee = true },
            Commande::Verrou(v) => {
                noter(if v { "PC verrouille" } else { "PC deverrouille" });
                self.verrou = v;
                // Windows remet d'abord ses propres ecrans en place
                self.prochain = Instant::now() + Duration::from_millis(1500);
            }
            Commande::Source => {
                self.erreur = None;
                if let Some(e) = &mut self.en_cours {
                    e.capture = None;
                }
                if self.commun.prefs.lock().unwrap().source != VIRTUEL {
                    self.rendre_ecran();
                }
                if self.sans_parsec() {
                    self.couper();
                } else if self.en_cours.is_some() {
                    self.capturer();
                }
            }
            Commande::Priorites => {
                if let Some(e) = &self.en_cours {
                    e.direct.regler(Qualite::Priorites(self.commun.prefs.lock().unwrap().priorites));
                }
            }
            // la session USB dit si on veut les touches : il faut la rouvrir
            Commande::Touches => self.couper(),
            // tout redire dans la nouvelle langue
            Commande::Langue => if let Some((Vue::Direct, m)) = self.montre.take() { self.montrer(Vue::Direct, m) },
            Commande::Quitter => {}
        }
        if self.arretee || self.verrou {
            self.couper();
        }
    }

    fn demarrer(&mut self) {
        (self.arretee, self.erreur, self.connue) = (false, None, None);
        self.prochain = Instant::now();
    }

    fn tour(&mut self) {
        self.suivre();
        if self.en_cours.is_some() && Instant::now() < self.controle {
            return;
        }
        self.controle = Instant::now() + Duration::from_millis(500);
        // sans le droit de lui parler, elle ne montrerait rien : ni image, ni ecran virtuel
        let refusee = cfg!(target_os = "linux") && ti_gestion::chercher() == Branchement::SansPilote;
        let la = ti_screen_turbo::port().is_some() && !refusee && !simuler("sans-ti");
        if !la {
            // debranchee ou TITURBO quitte, meme si rien n'etait en train de partir : l'ecran virtuel ne doit pas rester
            self.couper();
            self.rendre_ecran();
            // rebrancher relance
            self.arretee = false;
        } else if self.en_cours.is_some() {
            self.surveiller_ecran();
            return;
        } else if self.arretee || self.verrou || self.ancienne || self.erreur.is_some() {
            // un ecran qu'on ne voit pas ne doit pas garder de fenetres
            self.rendre_ecran();
        }
        if la && !self.titurbo_la && !self.commun.prefs.lock().unwrap().au_branchement {
            self.arretee = true;
        }
        self.titurbo_la = la;
        if la { self.titurbo() } else { self.mode_normal() }
    }

    /// L'ecran virtuel peut etre enleve sans nous : on le refait, sauf s'il ne tient pas.
    fn surveiller_ecran(&mut self) {
        let Some(silence) = self.ecran.as_ref().filter(|e| !e.present()).map(|e| e.silence()) else { return };
        noter(&format!("ecran virtuel disparu (plus long silence : {silence} ms)"));
        self.pertes.retain(|t| t.elapsed() < Duration::from_secs(30));
        self.pertes.push(Instant::now());
        self.en_cours.as_mut().unwrap().capture = None;
        self.rendre_ecran();
        if self.pertes.len() > 3 {
            self.couper();
            self.erreur = Some(t("The virtual screen keeps disappearing").into());
        } else {
            self.capturer();
        }
    }

    /// Les evenements de l'affichage en cours, et sa fin.
    fn suivre(&mut self) {
        let Some(e) = &self.en_cours else { return };
        let mut connectee = false;
        for x in e.evenements.try_iter() {
            match x {
                Evenement::Connectee => connectee = true,
                Evenement::Mesures(m) => (self.dire)(Nouvelle::Cadence(m.images_par_seconde().round() as i32)),
                _ => {}
            }
        }
        if e.direct.fini() {
            let e = self.en_cours.take().unwrap();
            drop(e.capture);
            if let Err(e) = e.direct.arreter() {
                noter(&format!("liaison finie : {e}"));
                self.ancienne = matches!(e, Erreur::Version(_));
            }
            // TITURBO quitte, ou cable retire : laisser Windows s'en rendre compte
            self.prochain = Instant::now() + Duration::from_millis(800);
        } else if connectee {
            self.montrer(Vue::Direct, String::new());
        }
    }

    fn titurbo(&mut self) {
        self.connue = None;
        if self.verrou {
            self.montrer(Vue::Verrouille, String::new());
        } else if self.ancienne {
            self.montrer(Vue::Ancienne, t("Close it on the calculator").into());
            self.signaler("ancienne", t("TITURBO is out of date"));
        } else if self.arretee {
            self.montrer(Vue::Arretee, String::new());
        } else if let Some(e) = self.erreur.clone() {
            self.montrer(Vue::Echec, e);
        } else if self.sans_parsec() {
            self.montrer(Vue::PiloteEcran, String::new());
            self.signaler("pilote-ecran", t("Virtual screen driver missing"));
        } else if Instant::now() >= self.prochain {
            self.lancer();
        }
    }

    /// L'ecran virtuel est demande, mais son pilote n'est pas pret.
    fn sans_parsec(&self) -> bool {
        self.ecran.is_none() && self.commun.prefs.lock().unwrap().source == VIRTUEL && !parsec::pret()
    }

    fn installer_ti(&mut self) {
        self.commun.annuler.store(false, Ordering::Relaxed);
        self.montrer(Vue::Installation, String::new());
        let dire = self.dire.clone();
        match pilote_ti::installer(&self.commun.annuler, |p| dire(Nouvelle::Progression(p))) {
            Ok(oui) => noter(if oui { "pilote TI installe" } else { "installation refusee ou coupee" }),
            Err(e) => {
                noter(&format!("pilote TI : {e}"));
                self.sans_ti = e;
            }
        }
        self.prochain = Instant::now();
    }

    fn installer_ecran(&mut self) {
        self.montrer(Vue::InstallationEcran, String::new());
        self.commun.annuler.store(false, Ordering::Relaxed);
        match parsec::installer(&self.commun.annuler) {
            Ok(oui) => noter(if oui { "pilote d'ecran virtuel installe" } else { "installation refusee ou coupee" }),
            Err(e) => {
                noter(&format!("pilote d'ecran virtuel : {e}"));
                self.erreur = Some(e);
            }
        }
        self.prochain = Instant::now();
    }

    fn mode_normal(&mut self) {
        self.ancienne = false;
        let mut branchement = ti_gestion::chercher();
        if simuler("sans-ti") {
            branchement = Branchement::SansPilote;
        }
        if !matches!(branchement, Branchement::SansPilote) {
            self.sans_pilote = None;
        }
        let chemin = match branchement {
            Branchement::Aucune => {
                (self.connue, self.refus, self.prise, self.erreur) = (None, 0, false, None);
                self.montrer(Vue::Attente, String::new());
                return;
            }
            Branchement::SansPilote => {
                // Windows met un instant a poser le pilote apres un branchement
                if self.sans_pilote.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(4) {
                    return;
                }
                self.montrer(Vue::Pilote, self.sans_ti.clone());
                self.signaler("pilote", sans_droit());
                return;
            }
            Branchement::Prete(c) => c,
        };
        if let Some(e) = self.erreur.clone() {
            return self.montrer(Vue::Echec, e);
        }
        if self.connue.as_ref().is_none_or(|(c, _)| *c != chemin) {
            if Instant::now() < self.prochain {
                return;
            }
            self.montrer(Vue::Verification, if self.prise { occupee().into() } else if self.refus > 1 { t("Exit the running program").into() } else { String::new() });
            match ti_gestion::Calculatrice::ouvrir(&chemin).and_then(|mut ti| kit::verifier(&mut ti)) {
                Ok(v) => {
                    // sans son identifiant : le journal se joint aux issues
                    noter(&format!("{}, OS {}, {:?}", v.infos.modele, v.infos.os, v.etat));
                    (self.connue, self.refus, self.prise) = (Some((chemin, v)), 0, false);
                }
                // occupee, en examen, ou a peine branchee : sans insister
                Err(e) => {
                    let prise = e == ti_gestion::Erreur::Prise;
                    if !(prise && self.prise) {
                        noter(&format!("verification : {e}"));
                    }
                    self.prise = prise;
                    if self.prise {
                        self.montrer(Vue::Verification, occupee().into());
                        self.signaler("ti-connect", occupee());
                        self.prochain = Instant::now() + Duration::from_secs(1);
                        return;
                    }
                    self.refus += 1;
                    self.prochain = Instant::now() + Duration::from_secs(if self.refus > 3 { 15 } else { 2 });
                    return;
                }
            }
        }
        let Some((_, v)) = &self.connue else { return };
        let numero = v.numero();
        match v.etat.clone() {
            Etat::Complet => self.montrer(Vue::Prete, String::new()),
            Etat::Incomplet => {
                self.montrer(Vue::Installer, String::new());
                self.signaler(&format!("{numero}:installer"), t("Install TITURBO on the calculator"));
            }
            Etat::Ancien => {
                self.montrer(Vue::MettreAJour, String::new());
                self.signaler(&format!("{numero}:maj:{}", env!("CARGO_PKG_VERSION")), t("Update TITURBO"));
            }
            Etat::AutreA => {
                self.montrer(Vue::Remplacer, t("arTIfiCE is installed under this name").into());
                self.signaler(&format!("{numero}:installer"), t("Install TITURBO on the calculator"));
            }
            Etat::NonGere(m) => self.montrer(Vue::NonGere, m),
        }
    }

    fn installer(&mut self) {
        let Some((chemin, v)) = self.connue.take() else { return };
        self.commun.annuler.store(false, Ordering::Relaxed);
        self.montrer(Vue::Installation, String::new());
        let dire = self.dire.clone();
        if let Err(e) = kit::installer(&chemin, &v, &self.commun.annuler, |p| dire(Nouvelle::Progression(p))) {
            if !self.commun.visible.load(Ordering::Relaxed) {
                tray::notifier(t("Installation failed"));
            }
            self.erreur = Some(e);
        }
        // `connue` est vide : le tour suivant relit la calculatrice
        self.prochain = Instant::now();
    }

    fn lancer(&mut self) {
        let p = self.commun.prefs.lock().unwrap().clone();
        let clavier = [None, Some("bureau"), Some("souris"), Some("jeu")][p.touches].and_then(Profil::fourni).and_then(|t| t.parse::<Profil>().ok()).map(Clavier::new);
        let reglages = Reglages { qualite: Qualite::Priorites(p.priorites), touches: clavier.is_some(), reconnecter: false, ..Default::default() };
        let (tx, evenements) = channel();
        let direct = Direct::lancer(reglages, move |e| match (e, &clavier) {
            (Evenement::Touche(t, enfoncee), Some(k)) => k.touche(t, enfoncee),
            (e, _) => { let _ = tx.send(e); }
        });
        self.en_cours = Some(EnCours { direct, evenements, capture: None });
        self.capturer();
    }

    fn capturer(&mut self) {
        let r = self.source().and_then(|s| {
            let entree = self.en_cours.as_ref().unwrap().direct.entree();
            let (commun, dire) = (self.commun.clone(), self.dire.clone());
            let derniere = Arc::new(Mutex::new(None));
            Capture::lancer(s, move |im| {
                // l'apercu ne coute rien quand la fenetre est fermee
                let copie = commun.visible.load(Ordering::Relaxed).then(|| im.clone());
                // la calculatrice d'abord
                entree.montrer(im);
                if copie.is_some() && std::mem::replace(&mut *derniere.lock().unwrap(), copie).is_none() {
                    dire(Nouvelle::Apercu(derniere.clone()));
                }
            })
        });
        match r {
            Ok(c) => self.en_cours.as_mut().unwrap().capture = Some(c),
            Err(e) => {
                noter(&format!("capture : {e}"));
                self.couper();
                self.erreur = Some(libre(&e.to_string()));
            }
        }
    }

    fn source(&mut self) -> Result<Source, Erreur> {
        let voulue = self.commun.prefs.lock().unwrap().source.clone();
        if voulue == VIRTUEL {
            if self.ecran.is_none() {
                // trois pixels Windows pour un pixel de la calculatrice
                let v = EcranVirtuel::creer(TAILLE.0, TAILLE.1, 150)?;
                noter(&format!("ecran virtuel {} cree", v.nom));
                *self.commun.virtuel.lock().unwrap() = v.nom.clone();
                self.ecran = Some(v);
            }
            return Ok(Source::virtuel(self.ecran.as_ref().unwrap()));
        }
        let ecrans = ecrans::lister("");
        let e = ecrans.iter().find(|e| e.nom == voulue).or(ecrans.iter().find(|e| e.principal));
        Ok(Source::ecran(e.map_or(Ecran::Numero(0), |e| Ecran::Nom(e.nom.clone()))))
    }

    fn couper(&mut self) {
        if let Some(e) = self.en_cours.take() {
            drop(e.capture);
            let _ = e.direct.arreter();
            self.prochain = Instant::now() + Duration::from_millis(300);
        }
    }

    fn rendre_ecran(&mut self) {
        if let Some(e) = self.ecran.take() {
            noter(&format!("ecran virtuel {} rendu", e.nom));
        }
        self.commun.virtuel.lock().unwrap().clear();
    }

    fn montrer(&mut self, v: Vue, message: String) {
        let neuf = Some((v, message));
        if self.montre == neuf {
            return;
        }
        self.montre = neuf;
        self.commun.direct.store(v == Vue::Direct, Ordering::Relaxed);
        let message = self.montre.as_ref().unwrap().1.clone();
        noter(&format!("{v:?} {message}"));
        let (icone, texte) = match v {
            Vue::Attente | Vue::Verification | Vue::NonGere => (Icone::Grise, "TI-SCREEN-TURBO"),
            Vue::Prete => (Icone::Prete, t("Ready")),
            Vue::Installation | Vue::InstallationEcran => (Icone::Prete, t("Installing…")),
            Vue::Direct => (Icone::Direct, t("Live")),
            Vue::Arretee | Vue::Verrouille => (Icone::Arretee, t("Stopped")),
            _ => (Icone::Point, t("Action needed")),
        };
        tray::montrer(icone, texte);
        let etapes = self.connue.as_ref().map_or(vec![], |(_, v)| v.etapes());
        (self.dire)(Nouvelle::Vue(v, message, etapes));
    }

    /// Une seule fois par sujet, et seulement si la fenetre est fermee.
    fn signaler(&self, sujet: &str, texte: &str) {
        if self.commun.visible.load(Ordering::Relaxed) {
            return;
        }
        let mut p = self.commun.prefs.lock().unwrap();
        if !p.signales.iter().any(|s| s == sujet) {
            p.signales.push(sujet.into());
            p.ecrire();
            tray::notifier(texte);
        }
    }
}
