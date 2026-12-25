//! Le moteur : on lui depose des images, il tient l'ecran de la calculatrice a jour.
use crate::codec::{self, Codeur};
use crate::erreur::Erreur;
use crate::image::{Image, psnr, somme};
use crate::reglages::{Qualite, Reglages};
use crate::touches::Touche;
use crate::usb::Calculatrice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Morceaux encore en route quand on code l'image suivante, au minimum. Un morceau part en 2 ms, le codage en prend 7 :
/// 4 ne creent pas de trou ; 3 font perdre 3 images/s, et plus n'ajoute que de la latence.
const AVANCE: usize = 4;

/// Ce que le moteur raconte. Appele depuis ses fils, un evenement a la fois : a traiter vite, ou a passer ailleurs.
#[derive(Debug)]
#[non_exhaustive]
pub enum Evenement {
    /// pas de calculatrice : on l'attend
    Attente,
    Connectee,
    /// touche enfoncee (vrai) ou relachee, avec [`Reglages::touches`] ; tout est relache si la liaison tombe
    Touche(Touche, bool),
    /// la liaison est tombee ; elle reprendra au retour de la calculatrice
    Perdue(Erreur),
    /// toutes les deux secondes, si quelque chose a ete envoye
    Mesures(Mesures),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mesures {
    pub duree: Duration,
    pub images: usize,
    pub octets: usize,
    /// temps total de codage
    pub codage: Duration,
    /// temps total passe a attendre la dalle ou une image
    pub attente: Duration,
    /// images dont les mouvements ont ete cherches par la carte graphique
    pub aidees: usize,
}

impl Mesures {
    pub fn images_par_seconde(&self) -> f64 {
        self.images as f64 / self.duree.as_secs_f64().max(1e-9)
    }
    pub fn octets_par_seconde(&self) -> f64 {
        self.octets as f64 / self.duree.as_secs_f64().max(1e-9)
    }
    pub fn octets_par_image(&self) -> usize {
        self.octets / self.images.max(1)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Bilan {
    /// temps connecte, debranchements deduits
    pub total: Mesures,
    pub verification: Option<Verification>,
}

/// Avec [`Reglages::verifier`].
#[derive(Clone, Copy, Debug)]
pub struct Verification {
    /// fidelite moyenne en dB, 60 = exact
    pub fidelite: f64,
    /// l'ecran de la calculatrice est exactement celui prevu
    pub juste: bool,
}

struct Partage {
    /// derniere image deposee, pas encore prise par l'envoi
    image: Mutex<Option<Image>>,
    nouvelle: Condvar,
    qualite: Mutex<Qualite>,
    arret: AtomicBool,
}

/// Affichage en cours, dans son propre fil. Le lacher l'arrete proprement.
pub struct Direct {
    partage: Arc<Partage>,
    fil: Option<JoinHandle<Result<Bilan, Erreur>>>,
}

/// Pour deposer des images depuis un autre fil.
#[derive(Clone)]
pub struct Entree(Arc<Partage>);

impl Entree {
    /// Ne bloque jamais. Une image pas encore envoyee est remplacee : la calculatrice montre toujours la plus recente.
    pub fn montrer(&self, image: Image) {
        *self.0.image.lock().unwrap() = Some(image);
        self.0.nouvelle.notify_one();
    }
}

impl Direct {
    /// Attend la calculatrice s'il le faut, puis affiche ce qu'on lui montre.
    pub fn lancer(reglages: Reglages, evenements: impl FnMut(Evenement) + Send + 'static) -> Self {
        Self::avec(reglages, |arret: &AtomicBool, absente: &mut dyn FnMut()| Calculatrice::attendre(arret, absente), evenements)
    }

    fn avec<L: Liaison>(reglages: Reglages, connecter: impl Connecter<L>, evenements: impl FnMut(Evenement) + Send + 'static) -> Self {
        let partage = Arc::new(Partage {
            image: Mutex::new(None),
            nouvelle: Condvar::new(),
            qualite: Mutex::new(reglages.qualite),
            arret: AtomicBool::new(false),
        });
        let p = partage.clone();
        let fil = std::thread::spawn(move || {
            let r = tenir(&p, &reglages, connecter, evenements);
            p.arret.store(true, Ordering::Relaxed);
            r
        });
        Self { partage, fil: Some(fil) }
    }

    pub fn entree(&self) -> Entree {
        Entree(self.partage.clone())
    }

    /// Voir [`Entree::montrer`].
    pub fn montrer(&self, image: Image) {
        self.entree().montrer(image);
    }

    /// Change la qualite sans interrompre l'affichage.
    pub fn regler(&self, qualite: Qualite) {
        *self.partage.qualite.lock().unwrap() = qualite;
    }

    /// Le moteur s'est arrete tout seul : [`Self::arreter`] dit pourquoi.
    pub fn fini(&self) -> bool {
        self.partage.arret.load(Ordering::Relaxed)
    }

    /// Laisse finir l'envoi en cours et ferme la session.
    pub fn arreter(mut self) -> Result<Bilan, Erreur> {
        self.partage.arret.store(true, Ordering::Relaxed);
        self.fil.take().unwrap().join().unwrap_or_else(|panique| std::panic::resume_unwind(panique))
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.partage.arret.store(true, Ordering::Relaxed);
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

/// Ce que le moteur demande a la calculatrice : la vraie, ou celle des tests.
trait Liaison {
    fn sur_touche(&mut self, f: Box<dyn FnMut(Touche, bool) + Send>);
    fn envoyer(&mut self, octets: Vec<u8>) -> Result<(), Erreur>;
    fn deposer(&mut self, octets: &[u8]);
    fn attendre_file(&mut self, maxi: usize) -> Result<(), Erreur>;
    fn controler(&mut self) -> Result<(), Erreur>;
    fn vider(&mut self);
    fn noircir(&mut self) -> Result<Image, Erreur>;
    fn somme(&mut self) -> Result<(u32, u32), Erreur>;
    fn dire_bilan(&mut self, bilan: String);
}

impl Liaison for Calculatrice {
    fn sur_touche(&mut self, f: Box<dyn FnMut(Touche, bool) + Send>) {
        self.sur_touche(f)
    }
    fn envoyer(&mut self, octets: Vec<u8>) -> Result<(), Erreur> {
        self.envoyer(octets)
    }
    fn deposer(&mut self, octets: &[u8]) {
        self.deposer(octets)
    }
    fn attendre_file(&mut self, maxi: usize) -> Result<(), Erreur> {
        self.attendre_file(maxi)
    }
    fn controler(&mut self) -> Result<(), Erreur> {
        self.controler()
    }
    fn vider(&mut self) {
        self.vider()
    }
    fn noircir(&mut self) -> Result<Image, Erreur> {
        self.noircir()
    }
    fn somme(&mut self) -> Result<(u32, u32), Erreur> {
        self.somme()
    }
    fn dire_bilan(&mut self, bilan: String) {
        self.bilan = bilan;
    }
}

/// Attend une calculatrice : drapeau d'arret, et fonction a appeler si elle n'est pas la.
trait Connecter<L>: FnMut(&AtomicBool, &mut dyn FnMut()) -> Result<Option<L>, Erreur> + Send + 'static {}
impl<L, F: FnMut(&AtomicBool, &mut dyn FnMut()) -> Result<Option<L>, Erreur> + Send + 'static> Connecter<L> for F {}

fn tenir<L: Liaison>(p: &Partage, reglages: &Reglages, mut connecter: impl Connecter<L>, evenements: impl FnMut(Evenement) + Send + 'static) -> Result<Bilan, Erreur> {
    let evenements = Arc::new(Mutex::new(evenements));
    let mut dire = |e| (evenements.lock().unwrap())(e);
    let mut suivi = Suivi::default();
    loop {
        let Some(mut c) = connecter(&p.arret, &mut || dire(Evenement::Attente))? else { return Ok(suivi.bilan(None)) };
        dire(Evenement::Connectee);
        if reglages.touches {
            let e = evenements.clone();
            c.sur_touche(Box::new(move |t, enfoncee| (e.lock().unwrap())(Evenement::Touche(t, enfoncee))));
        }
        let debut = Instant::now();
        let r = envoyer(p, reglages, &mut c, &mut suivi, &mut dire);
        suivi.total.duree += suivi.debut.take().map_or(Duration::ZERO, |d| d.elapsed());
        let juste = match r {
            Ok(avant) => {
                if suivi.total.images > 0 {
                    c.dire_bilan(resumer(&suivi.total));
                }
                if !reglages.verifier {
                    return Ok(suivi.bilan(None));
                }
                c.vider();
                c.somme()? == somme(avant.colonnes())
            }
            Err(e) if reglages.reconnecter && !p.arret.load(Ordering::Relaxed) => {
                drop(c);
                dire(Evenement::Perdue(e));
                // une calculatrice qui lache aussitot : on ne boucle pas a toute vitesse
                let fin = debut + Duration::from_secs(1);
                while Instant::now() < fin && !p.arret.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                continue;
            }
            Err(e) => return Err(e),
        };
        return Ok(suivi.bilan(Some(juste)));
    }
}

/// Une ligne pour l'accueil de la calculatrice.
fn resumer(m: &Mesures) -> String {
    let s = m.duree.as_secs();
    let duree = match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02}", s / 60, s % 60),
        _ => format!("{} h {:02}", s / 3600, s / 60 % 60),
    };
    format!("{duree}, {:.0} images/s en moyenne", m.images_par_seconde())
}

/// Ce qui survit a un debranchement.
#[derive(Default)]
struct Suivi {
    derniere: Option<Image>,
    /// premiere image possible de cette connexion
    debut: Option<Instant>,
    total: Mesures,
    fidelite: f64,
}

impl Suivi {
    fn bilan(&self, juste: Option<bool>) -> Bilan {
        Bilan { total: self.total, verification: juste.map(|juste| Verification { fidelite: self.fidelite / self.total.images.max(1) as f64, juste }) }
    }
}

/// Une connexion, jusqu'a l'arret ou l'echec. Rend ce que la calculatrice affiche.
fn envoyer(p: &Partage, reglages: &Reglages, c: &mut impl Liaison, suivi: &mut Suivi, dire: &mut impl FnMut(Evenement)) -> Result<Image, Erreur> {
    let mut qualite = *p.qualite.lock().unwrap();
    let mut k = Codeur::new(qualite.cible(), reglages.perte);
    if reglages.carte_graphique {
        k = k.avec_carte();
    }
    qualite.appliquer(&mut k);
    c.envoyer(codec::ouvrir_session(true, reglages.touches))?;
    let mut avant = c.noircir()?;
    suivi.debut = Some(Instant::now());
    let mut signe = Instant::now();
    let mut dernier_envoi = Instant::now();
    let mut depart_image = Instant::now();
    let (mut t0, mut m) = (Instant::now(), Mesures::default());
    let mut codage_lisse = 0f32;
    let mut pc_lent = false;
    while !p.arret.load(Ordering::Relaxed) {
        let voulue = *p.qualite.lock().unwrap();
        if voulue != qualite {
            qualite = voulue;
            qualite.appliquer(&mut k);
        }
        // PC fige ou en veille : la calculatrice est peut-etre revenue a l'accueil, on redessine tout
        if signe.elapsed().as_millis() >= 2000 {
            c.vider();
            c.envoyer(codec::ouvrir_session(true, reglages.touches))?;
            avant = c.noircir()?;
            k.recommencer();
            signe = Instant::now();
        } else if signe.elapsed().as_millis() >= 500 {
            // un cable debranche se voit ici meme si l'image ne bouge pas
            c.controler()?;
            c.deposer(&codec::vivant());
            signe = Instant::now();
        }
        // PC charge : le codage s'allonge, il faut plus d'avance pour que l'USB ne se vide pas
        let avance = ((codage_lisse * 0.5).ceil() as usize).clamp(AVANCE, 12);
        c.attendre_file(avance)?;
        let pause = Instant::now();
        // la dalle ne montre que 60 images par seconde : en envoyer plus les empilerait, donc de la latence.
        // un retard ponctuel se rattrape, dans la limite d'une demi-image
        // un peu plus lent que la dalle (60,2) : plus rapide, les images legeres s'empileraient dans la calculatrice
        let periode = 16667 + 25 * qualite.latence() as u64; // et un retard pris se resorbe plus vite
        depart_image = (depart_image + Duration::from_micros(periode)).max(Instant::now() - Duration::from_millis(8));
        std::thread::sleep(depart_image.saturating_duration_since(Instant::now()));
        let neuve = {
            let g = p.image.lock().unwrap();
            let patience = Duration::from_millis(if k.cible.is_some() { 16 } else { 200 });
            p.nouvelle.wait_timeout_while(g, patience, |g| g.is_none()).unwrap().0.take()
        };
        let attendu = pause.elapsed();
        if attendu.as_millis() >= 4 {
            k.retard = 0.; // la calculatrice a eu le temps de finir
        }
        m.attente += attendu;
        suivi.total.attente += attendu;
        if neuve.is_some() {
            suivi.derniere = neuve;
        }
        // sans image neuve, on continue a corriger celle qui est affichee, jusqu'a l'exact
        if let Some(im) = &suivi.derniere {
            let t = Instant::now();
            let e = (*im != avant).then(|| k.image(avant.colonnes(), im.colonnes()));
            let codage = t.elapsed();
            let ms = codage.as_secs_f32() * 1000.;
            // codage plus long que ce qui restait a envoyer : l'USB s'est vide, le retard vient du PC
            let pc_en_retard = std::mem::replace(&mut pc_lent, ms > 2. * avance as f32 + 1.) || pc_lent;
            // monte vite, redescend lentement
            codage_lisse += (ms - codage_lisse) * if ms > codage_lisse { 0.2 } else { 0.03 };
            // au-dela d'une image, aucune avance ne suffit ; ecart large entre les deux seuils pour ne pas osciller
            let palier = k.econome;
            k.econome = match palier {
                0 if codage_lisse > 11.5 => 1,
                1 if codage_lisse > 15.5 => 2,
                1 | 2 if codage_lisse < 8.2 => palier - 1,
                _ => palier,
            }.max(qualite.econome());
            if k.econome != palier {
                codage_lisse = 10.; // on juge le nouveau palier sur ses propres mesures
            }
            if let Some(e) = e {
                signe = Instant::now();
                if let Some(cible) = k.cible {
                    // asservissement : le budget suit la cadence vraiment obtenue
                    let dt = dernier_envoi.elapsed().as_secs_f32();
                    // un balayage rate fait nettement baisser le budget ; il remonte tres lentement (1 % de rates toleres)
                    let rate = attendu.as_millis() < 4 && k.m.is_finite() && dt < 0.5 && dt * cible > 1.4;
                    let maxi = codec::marge_max(cible);
                    k.marge = match rate {
                        true if pc_en_retard => k.marge,
                        true => k.marge * 0.985,
                        // loin du maximum, c'est un incident passe : on revient vite
                        false => k.marge * if k.marge < maxi - 0.06 { 1.002 } else { 1.0002 },
                    }.clamp(0.5, maxi);
                }
                dernier_envoi = Instant::now();
                if reglages.verifier {
                    suivi.fidelite += psnr(&e.image, im.colonnes());
                }
                let aidees = std::mem::take(&mut k.aidees) as usize;
                for x in [&mut m, &mut suivi.total] {
                    x.codage += codage;
                    x.aidees += aidees;
                    x.images += 1;
                    x.octets += e.octets.len();
                }
                c.deposer(&e.octets);
                avant = Image::depuis_colonnes(e.image).unwrap();
            }
        }
        if t0.elapsed().as_secs() >= 2 {
            m.duree = t0.elapsed();
            if m.images > 0 {
                dire(Evenement::Mesures(m));
            }
            (t0, m) = (Instant::now(), Mesures::default());
        }
    }
    Ok(avant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::BLOC;
    use crate::emulateur::Ecran;
    use crate::image::PIXELS;

    /// Etat commun aux connexions successives : la calculatrice garde son ecran quand on la debranche.
    struct Etat {
        ecran: Ecran,
        recus: usize,
        /// tombe en panne apres tant d'octets
        panne: Option<usize>,
        sessions: Vec<(u8, u8)>,
        bilan: String,
        reaction: Option<Box<dyn FnMut(Touche, bool) + Send>>,
    }
    struct Fausse(Arc<Mutex<Etat>>);
    impl Liaison for Fausse {
        fn sur_touche(&mut self, f: Box<dyn FnMut(Touche, bool) + Send>) {
            self.0.lock().unwrap().reaction = Some(f);
        }
        fn envoyer(&mut self, octets: Vec<u8>) -> Result<(), Erreur> {
            self.deposer(&octets);
            let mut e = self.0.lock().unwrap();
            let s = e.ecran.session();
            if e.sessions.last() != Some(&(s.0, s.1)) {
                e.sessions.push((s.0, s.1));
            }
            drop(e);
            self.controler()
        }
        fn deposer(&mut self, octets: &[u8]) {
            let mut e = self.0.lock().unwrap();
            e.recus += octets.len();
            if e.panne.is_none_or(|p| e.recus < p) {
                assert_eq!(octets.len() % BLOC, 0);
                e.ecran.lire(octets);
                // debit reel de l'USB
                drop(e);
                std::thread::sleep(Duration::from_nanos(1000 * octets.len() as u64));
            }
        }
        fn attendre_file(&mut self, _: usize) -> Result<(), Erreur> {
            self.controler()
        }
        fn controler(&mut self) -> Result<(), Erreur> {
            let e = self.0.lock().unwrap();
            if e.panne.is_some_and(|p| e.recus >= p) { Err(Erreur::Muette) } else { Ok(()) }
        }
        fn vider(&mut self) {}
        fn noircir(&mut self) -> Result<Image, Erreur> {
            let noir = Image::noire();
            self.envoyer(Codeur::new(None, 5).image(&[1; PIXELS], noir.colonnes()).octets)?;
            Ok(noir)
        }
        fn somme(&mut self) -> Result<(u32, u32), Erreur> {
            self.envoyer(codec::demander_somme())?;
            Ok(self.0.lock().unwrap().ecran.sommes.pop().unwrap())
        }
        fn dire_bilan(&mut self, bilan: String) {
            self.0.lock().unwrap().bilan = bilan;
        }
    }

    fn simuler(reglages: Reglages, panne: Option<usize>) -> (Direct, Arc<Mutex<Etat>>, Arc<Mutex<Vec<String>>>) {
        let etat = Arc::new(Mutex::new(Etat { ecran: Ecran::new(), recus: 0, panne, sessions: vec![], bilan: String::new(), reaction: None }));
        let journal = Arc::new(Mutex::new(vec![]));
        let (e, j) = (etat.clone(), journal.clone());
        let mut premiere = true;
        let connecter = move |_: &AtomicBool, absente: &mut dyn FnMut()| {
            if !std::mem::take(&mut premiere) {
                absente();
                e.lock().unwrap().panne = None; // rebranchee
            }
            Ok(Some(Fausse(e.clone())))
        };
        let d = Direct::avec(reglages, connecter, move |ev| {
            j.lock().unwrap().push(match ev {
                Evenement::Attente => "attente".into(),
                Evenement::Connectee => "connectee".into(),
                Evenement::Perdue(e) => format!("perdue : {e}"),
                Evenement::Touche(t, e) => format!("{t} {e}"),
                Evenement::Mesures(_) => "mesures".into(),
            })
        });
        (d, etat, journal)
    }

    fn photo(t: usize) -> Image {
        Image::dessiner(|x, y| ((x + 3 * t) * 7 ^ (y + t) * 211) as u16)
    }

    fn patienter(quoi: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed().as_secs() < 20, "{quoi} : jamais");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn finit_exact() {
        let (d, etat, _) = simuler(Reglages { verifier: true, carte_graphique: false, ..Default::default() }, None);
        for t in 0..20 {
            d.montrer(photo(t));
            std::thread::sleep(Duration::from_millis(16));
        }
        d.regler(Qualite::Priorites(crate::Priorites::NET));
        let derniere = photo(20);
        d.montrer(derniere.clone());
        patienter("image exacte", || etat.lock().unwrap().ecran.image() == derniere.colonnes());
        let b = d.arreter().unwrap();
        let v = b.verification.unwrap();
        assert!(v.juste && v.fidelite > 15. && b.total.images > 5);
        let e = etat.lock().unwrap();
        assert!(e.bilan.contains("images/s") && e.sessions == [(1, 1)]);
    }

    /// Un cable qui lache : la derniere image revient toute seule, sans qu'on la redonne.
    #[test]
    fn reprise() {
        let (d, etat, journal) = simuler(Reglages { carte_graphique: false, ..Default::default() }, Some(300_000));
        for t in 0..60 {
            d.montrer(photo(t));
            std::thread::sleep(Duration::from_millis(16));
        }
        patienter("retour de l'image", || etat.lock().unwrap().panne.is_none() && etat.lock().unwrap().ecran.image() == photo(59).colonnes());
        assert!(!d.fini());
        d.arreter().unwrap();
        let j = journal.lock().unwrap();
        let j: Vec<_> = j.iter().filter(|x| *x != "mesures").collect();
        assert_eq!(j, ["connectee", "perdue : la calculatrice ne repond plus", "attente", "connectee"]);
    }

    #[test]
    fn sans_reprise() {
        let (d, ..) = simuler(Reglages { reconnecter: false, carte_graphique: false, ..Default::default() }, Some(300_000));
        let n = std::cell::Cell::new(0);
        patienter("arret", || { n.set(n.get() + 1); d.montrer(photo(n.get())); d.fini() });
        assert!(matches!(d.arreter(), Err(Erreur::Muette)));
    }

    #[test]
    fn touches() {
        let (d, etat, journal) = simuler(Reglages { touches: true, carte_graphique: false, ..Default::default() }, None);
        patienter("session", || etat.lock().unwrap().sessions == [(1, 3)]);
        let mut f = etat.lock().unwrap().reaction.take().unwrap();
        f(Touche::Haut, true);
        f(Touche::Haut, false);
        drop(f);
        d.arreter().unwrap();
        assert_eq!(*journal.lock().unwrap(), ["connectee", "haut true", "haut false"]);
    }

    /// Image fixe : la calculatrice doit quand meme recevoir des signes de vie.
    #[test]
    fn signes_de_vie() {
        let (d, etat, _) = simuler(Reglages { carte_graphique: false, ..Default::default() }, None);
        d.montrer(Image::unie(0x1234));
        patienter("image", || etat.lock().unwrap().ecran.image()[0] == 0x1234);
        std::thread::sleep(Duration::from_millis(100));
        let n = etat.lock().unwrap().recus;
        std::thread::sleep(Duration::from_millis(1700));
        assert_eq!((etat.lock().unwrap().recus - n) / BLOC, 3);
        drop(d);
    }
}
