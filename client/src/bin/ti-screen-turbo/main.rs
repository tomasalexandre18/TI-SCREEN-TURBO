//! Client TI-SCREEN turbo, en ligne de commande. Tout le travail est dans la bibliotheque `ti_screen_turbo`.
mod clip;
mod outils;

use clip::Clip;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ti_screen_turbo::capture::{Capture, Ecran, Reglages as Source};
use ti_screen_turbo::clavier::{Clavier, Profil};
use ti_screen_turbo::virtuel::EcranVirtuel;
use ti_screen_turbo::{Bilan, Direct, Evenement, Mesures, Priorites, Qualite, Reglages};

const AIDE: &str = "\
ti-screen-turbo                      l'ecran du PC sur la calculatrice, Ctrl+C pour arreter

Quoi montrer
  --ecran N                          autre ecran (0 par defaut)
  --virtuel [LxH] [--echelle N]      ecran virtuel, 960x720 par defaut (voir LISEZMOI-ECRAN.md)
  --proche                           reduction sans moyenne
  --rejouer CLIP                     un clip enregistre, avec verification a la fin

Qualite (exacte si rien n'est demande)
  --mode reactif|fluide|net          se change aussi en direct : tape le mode, ou l 8 / f 10 / n 3
  --latence N --fluidite N --nettete N   de 0 a 10
  --cible N                          images/s a tenir en degradant le moins possible
  --perte 1..5                       perte maximale permise (5 par defaut)

Touches de la calculatrice (voir LISEZMOI-TOUCHES.md)
  --touches jeu|bureau|souris|FICHIER    clavier et souris du PC ; [on] quitte alors TITURBO
  --touches voir                     les affiche seulement

Divers
  --duree S                          s'arreter au bout de S secondes
  --enregistrer CLIP [--duree S]     enregistrer l'ecran, sans calculatrice (10 s par defaut)
  --debit                            comparer les ports USB du PC

Mesures sur la calculatrice
  --essai  --mire  --balayage  --coupure  --registre ADRESSE,OCTET,OCTET
  --rejouer CLIP --banc [--cible N]  duree reelle contre duree prevue";

pub const J_ATTENDS: &str = "J'attends la calculatrice : branche-la et lance TITURBO (Ctrl+C pour arreter)";

/// L'allocateur de Windows rend la memoire a chaque image et la redemande : une milliseconde de perdue.
#[global_allocator]
static MEMOIRE: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Ctrl+C : on laisse partir les transferts en cours avant de quitter.
/// Couper le programme avec des transferts en route peut le laisser bloque dans le pilote USB.
pub static ARRET: AtomicBool = AtomicBool::new(false);

pub type R<T> = Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(f: Option<extern "system" fn(u32) -> i32>, ajouter: i32) -> i32;
}

#[cfg(windows)]
extern "system" fn sur_ctrl(evenement: u32) -> i32 {
    ARRET.store(true, Ordering::Relaxed);
    if evenement >= 2 {
        // fenetre fermee : Windows tue le programme au retour de cette fonction
        std::thread::sleep(Duration::from_secs(2));
    }
    1
}

#[cfg(windows)]
fn ecouter_arret() {
    unsafe { SetConsoleCtrlHandler(Some(sur_ctrl), 1) };
}

#[cfg(unix)]
fn ecouter_arret() {
    unsafe extern "C" {
        fn signal(numero: i32, f: extern "C" fn(i32)) -> usize;
    }
    extern "C" fn sur_signal(_: i32) {
        ARRET.store(true, Ordering::Relaxed);
    }
    // terminal ferme, Ctrl+C, arret demande
    for numero in [1, 2, 15] {
        unsafe { signal(numero, sur_signal) };
    }
}

pub fn arret() -> bool {
    ARRET.load(Ordering::Relaxed)
}

struct Arguments(Vec<String>);

impl Arguments {
    fn a(&self, nom: &str) -> bool {
        self.0.iter().any(|x| x == nom)
    }
    /// Valeur qui suit l'option, si ce n'en est pas une autre.
    fn texte(&self, nom: &str) -> Option<&str> {
        let i = self.0.iter().position(|x| x == nom)?;
        self.0.get(i + 1).map(String::as_str).filter(|v| !v.starts_with("--"))
    }
    /// `None` si l'option manque ; une valeur illisible est une erreur, pas un defaut silencieux.
    fn valeur<T: std::str::FromStr>(&self, nom: &str) -> R<Option<T>> {
        if !self.a(nom) {
            return Ok(None);
        }
        let v = self.texte(nom).ok_or(format!("{nom} : valeur manquante"))?;
        v.parse().map(Some).map_err(|_| format!("{nom} : valeur illisible ({v})").into())
    }
}

fn mode(nom: &str) -> Option<Priorites> {
    match nom {
        "reactif" => Some(Priorites::REACTIF),
        "fluide" => Some(Priorites::FLUIDE),
        "net" => Some(Priorites::NET),
        _ => None,
    }
}

/// Commande tapee pendant le direct : un mode, ou l, f, n suivi d'une note.
fn changer(p: Priorites, ligne: &str) -> Option<Priorites> {
    let ligne = ligne.trim().to_lowercase();
    if let Some(p) = mode(&ligne) {
        return Some(p);
    }
    let lettre = ligne.chars().next()?;
    let note = ligne[lettre.len_utf8()..].trim().parse::<u8>().ok()?.min(10);
    match lettre {
        'l' => Some(Priorites { latence: note, ..p }),
        'f' => Some(Priorites { fluidite: note, ..p }),
        'n' => Some(Priorites { nettete: note, ..p }),
        _ => None,
    }
}

fn dire_priorites(p: Priorites) {
    println!("latence {}  fluidite {}  nettete {}  ->  {} images/s, images remplies a {:.0} %", p.latence, p.fluidite, p.nettete, p.cadence(), p.charge() * 100.);
}

fn qualite(a: &Arguments) -> R<Qualite> {
    let notes = [a.valeur::<u8>("--latence")?, a.valeur("--fluidite")?, a.valeur("--nettete")?];
    let choisi = a.valeur::<String>("--mode")?.map(|m| mode(&m).ok_or("modes : reactif, fluide, net")).transpose()?;
    if choisi.is_some() || notes.iter().any(Option::is_some) {
        let p = choisi.unwrap_or(Priorites::FLUIDE);
        let [l, f, n] = notes.map(|n| n.map(|n| n.min(10)));
        return Ok(Qualite::Priorites(Priorites { latence: l.unwrap_or(p.latence), fluidite: f.unwrap_or(p.fluidite), nettete: n.unwrap_or(p.nettete) }));
    }
    Ok(a.valeur("--cible")?.map_or(Qualite::Exacte, Qualite::Cadence))
}

fn profil(a: &Arguments) -> R<Option<Profil>> {
    let Some(nom) = a.valeur::<String>("--touches")? else { return Ok(None) };
    let texte = match Profil::fourni(&nom) {
        Some(t) => t.to_string(),
        None => std::fs::read_to_string(&nom).map_err(|e| format!("--touches : jeu, bureau, souris, ou un fichier ({nom} : {e})"))?,
    };
    Ok(Some(texte.parse()?))
}

fn dire_mesures(m: &Mesures) {
    let ms = |d: Duration| d.as_secs_f64() * 1000. / m.images as f64;
    println!("{:.1} images/s, {:.0} Ko/s, {} octets/image, codage {:.1} ms, attente d'une image {:.1} ms, mouvements par la carte graphique {:.0} %",
             m.images_par_seconde(), m.octets_par_seconde() / 1000., m.octets_par_image(), ms(m.codage), ms(m.attente), m.aidees as f64 * 100. / m.images as f64);
}

fn dire_bilan(b: &Bilan) {
    let t = &b.total;
    if t.images == 0 {
        return println!("Rien n'a ete affiche");
    }
    println!("Bilan : {:.1} images/s, {:.0} Ko/s, {} octets/image, {} images en {:.1} s", t.images_par_seconde(), t.octets_par_seconde() / 1000., t.octets_par_image(), t.images, t.duree.as_secs_f64());
    if let Some(v) = b.verification {
        println!("Qualite moyenne : {:.1} dB (60 = exact)", v.fidelite);
        println!("Image finale sur la calculatrice : {}", if v.juste { "juste" } else { "FAUSSE" });
    }
}

fn direct(a: &Arguments, source: Source, clip: Option<Clip>) -> R<()> {
    let mut choix = qualite(a)?;
    let duree = a.valeur("--duree")?.unwrap_or(f64::INFINITY);
    let perte = a.valeur("--perte")?.unwrap_or(5);
    let voir = a.texte("--touches") == Some("voir");
    let clavier = if voir { None } else { profil(a)?.map(Clavier::new) };
    let reglages = Reglages { qualite: choix, perte, touches: voir || clavier.is_some(), reconnecter: clip.is_none(), verifier: clip.is_some(), ..Default::default() };
    let (tx, evenements) = channel();
    let avec_touches = clavier.is_some();
    let direct = Direct::lancer(reglages, move |e| match (e, &clavier) {
        (Evenement::Touche(t, enfoncee), Some(k)) => k.touche(t, enfoncee),
        (e, _) => { let _ = tx.send(e); }
    });
    let (lignes, commandes) = channel();
    // l'horloge et la source partent a la premiere connexion
    let mut depart: Option<Instant> = None;
    let mut clip = clip;
    let (mut capture, mut lecture) = (None, None::<JoinHandle<()>>);
    while !arret() && !direct.fini() && depart.is_none_or(|d| d.elapsed().as_secs_f64() < duree) {
        if lecture.as_ref().is_some_and(|l| l.is_finished()) {
            break;
        }
        match evenements.recv_timeout(Duration::from_millis(20)) {
            Ok(Evenement::Attente) => println!("{J_ATTENDS}"),
            Ok(Evenement::Connectee) => {
                println!("En direct, Ctrl+C pour arreter");
                if voir {
                    println!("Appuie sur les touches ; [on] quitte TITURBO");
                } else if avec_touches {
                    println!("La calculatrice pilote le PC ; [on] quitte TITURBO");
                }
                if depart.is_none() {
                    depart = Some(Instant::now());
                    if let Qualite::Priorites(p) = choix {
                        dire_priorites(p);
                        println!("Pour changer : reactif, fluide, net, ou l 8 / f 10 / n 3 (note de 0 a 10), puis Entree");
                        let l = lignes.clone();
                        std::thread::spawn(move || std::io::stdin().lines().map_while(Result::ok).for_each(|x| { let _ = l.send(x); }));
                    }
                    let entree = direct.entree();
                    match clip.take() {
                        Some(c) => lecture = Some(std::thread::spawn(move || clip::rejouer(c, |im| entree.montrer(im)))),
                        None => capture = Some(Capture::lancer(source.clone(), move |im| entree.montrer(im))?),
                    }
                }
            }
            Ok(Evenement::Touche(t, enfoncee)) => println!("{} {t}", if enfoncee { "+" } else { "-" }),
            Ok(Evenement::Perdue(e)) => println!("Connexion perdue ({e}) : l'image reprendra au retour de la calculatrice"),
            Ok(Evenement::Mesures(m)) => dire_mesures(&m),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Qualite::Priorites(p) = &mut choix {
            for l in commandes.try_iter().filter(|l: &String| !l.trim().is_empty()) {
                match changer(*p, &l) {
                    Some(q) => {
                        *p = q;
                        dire_priorites(q);
                        direct.regler(Qualite::Priorites(q));
                    }
                    None => println!("inconnu : {l}"),
                }
            }
        }
    }
    drop(capture);
    dire_bilan(&direct.arreter()?);
    Ok(())
}

fn lancer() -> R<()> {
    let a = Arguments(std::env::args().skip(1).collect());
    if a.a("--aide") || a.a("--help") {
        println!("{AIDE}");
        return Ok(());
    }
    if a.a("--debit") {
        outils::debit();
        return Ok(());
    }
    let clip = a.valeur::<String>("--rejouer")?.map(|c| clip::lire(&c).map_err(|e| format!("clip illisible : {e}"))).transpose()?;

    type Outil = fn(&mut ti_screen_turbo::Calculatrice) -> R<()>;
    let outils: [(&str, Outil); 4] = [("--balayage", outils::balayage), ("--coupure", outils::coupure), ("--mire", outils::mire), ("--essai", outils::essais)];
    if let Some((_, f)) = outils.iter().find(|(nom, _)| a.a(nom)) {
        return f(&mut outils::connecter()?);
    }
    if a.a("--banc") {
        let cible = a.valeur("--cible")?;
        return outils::banc(&mut outils::connecter()?, &clip.ok_or("--banc demande --rejouer CLIP")?, cible);
    }
    if let Some(v) = a.valeur::<String>("--registre")? {
        // registre de la dalle : adresse,octet,octet (en hexa)
        let v = v.split(',').map(|x| u32::from_str_radix(x, 16)).collect::<Result<Vec<_>, _>>()?;
        let [adresse, x, y] = v[..] else { return Err("--registre ADRESSE,OCTET,OCTET en hexa".into()) };
        return Ok(outils::connecter()?.ecrire_registre(adresse, [u8::try_from(x)?, u8::try_from(y)?])?);
    }

    // garde jusqu'a la fin : l'ecran disparait avec cette variable
    let mut _virtuel = None;
    let mut source = Source::ecran(Ecran::Numero(a.valeur("--ecran")?.unwrap_or(0)));
    if a.a("--virtuel") {
        // trois pixels Windows pour un pixel de la calculatrice : net, et 720 lignes pour que les fenetres tiennent
        let taille = a.texte("--virtuel").unwrap_or("960x720");
        let (l, h) = taille.split_once('x').and_then(|(l, h)| Some((l.parse().ok()?, h.parse().ok()?))).ok_or("--virtuel LARGEURxHAUTEUR, par exemple 960x720")?;
        let voulue = a.valeur("--echelle")?.unwrap_or(150);
        let v = EcranVirtuel::creer(l, h, voulue)?;
        println!("Ecran virtuel {} : {l}x{h}, {}", v.nom, match v.echelle {
            Some(x) if x == voulue => format!("echelle {x} %"),
            Some(x) => format!("echelle {x} % (Windows refuse {voulue} %)"),
            None => "echelle a regler dans les parametres Windows".into(),
        });
        source = Source::virtuel(&v);
        _virtuel = Some(v);
    }
    source.proche = a.a("--proche");
    if let Some(chemin) = a.valeur::<String>("--enregistrer")? {
        let images = clip::enregistrer(source, a.valeur("--duree")?.unwrap_or(10.))?;
        clip::ecrire(&chemin, &images)?;
        println!("{} images enregistrees dans {chemin}", images.len());
        return Ok(());
    }
    direct(&a, source, clip)
}

fn main() {
    ecouter_arret();
    // `lancer` a rendu l'ecran virtuel et l'USB quand on arrive a `exit`
    if let Err(e) = lancer() {
        eprintln!("Arret : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes() {
        let p = ["l 8", " N3 ", "f 99"].iter().fold(Priorites::FLUIDE, |p, l| changer(p, l).unwrap());
        assert_eq!(p, Priorites { latence: 8, fluidite: 10, nettete: 3 });
        for mauvais in ["", "x 3", "l", "l abc", "é 2", "n -1"] {
            assert!(changer(p, mauvais).is_none(), "{mauvais}");
        }
        assert_eq!(changer(p, "REACTIF"), Some(Priorites::REACTIF));
    }

    #[test]
    fn arguments() {
        let a = Arguments("--virtuel --cible abc --perte 3 --duree".split(' ').map(String::from).collect());
        assert!(a.texte("--virtuel").is_none() && a.valeur::<f32>("--cible").is_err() && a.valeur::<f64>("--duree").is_err());
        assert_eq!(a.valeur::<usize>("--perte").unwrap(), Some(3));
        assert_eq!(a.valeur::<usize>("--ecran").unwrap(), None);
    }
}
