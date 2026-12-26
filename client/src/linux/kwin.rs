//! Ce qu'on demande a KWin, le compositeur de KDE : la liste des ecrans, et l'image d'un ecran existant ou cree pour nous.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_callback, wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};
use wayland_protocols_plasma::output_order::v1::client::kde_output_order_v1 as rang;
use wayland_protocols_plasma::screencast::v1::client::{zkde_screencast_stream_unstable_v1 as flux, zkde_screencast_unstable_v1 as cast};

/// Un ecran du bureau.
#[derive(Clone, Debug, Default)]
pub struct Sortie {
    pub nom: String,
    pub taille: (u32, u32),
}

#[derive(Default)]
struct Etat {
    sorties: Vec<(wl_output::WlOutput, Sortie)>,
    /// noms, l'ecran principal en premier
    ordre: Vec<String>,
    cast: Option<cast::ZkdeScreencastUnstableV1>,
    /// ou dire le numero PipeWire, ou pourquoi il n'y en a pas
    reponse: Option<Sender<Result<u32, String>>>,
    ferme: Arc<AtomicBool>,
    fini: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Etat {
    fn event(e: &mut Self, r: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = ev else { return };
        if interface == wl_output::WlOutput::interface().name {
            e.sorties.push((r.bind(name, version.min(4), q, ()), Sortie::default()));
        } else if interface == cast::ZkdeScreencastUnstableV1::interface().name {
            e.cast = Some(r.bind(name, version.min(cast::ZkdeScreencastUnstableV1::interface().version), q, ()));
        } else if interface == rang::KdeOutputOrderV1::interface().name {
            r.bind::<rang::KdeOutputOrderV1, _, _>(name, 1, q, ());
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for Etat {
    fn event(e: &mut Self, o: &wl_output::WlOutput, ev: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some((_, s)) = e.sorties.iter_mut().find(|(x, _)| x == o) else { return };
        match ev {
            wl_output::Event::Name { name } => s.nom = name,
            wl_output::Event::Mode { flags: WEnum::Value(f), width, height, .. } if f.contains(wl_output::Mode::Current) => s.taille = (width as u32, height as u32),
            _ => {}
        }
    }
}

impl Dispatch<rang::KdeOutputOrderV1, ()> for Etat {
    fn event(e: &mut Self, _: &rang::KdeOutputOrderV1, ev: rang::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let rang::Event::Output { output_name } = ev {
            e.ordre.push(output_name);
        }
    }
}

impl Dispatch<cast::ZkdeScreencastUnstableV1, ()> for Etat {
    fn event(_: &mut Self, _: &cast::ZkdeScreencastUnstableV1, _: cast::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    event_created_child!(Etat, cast::ZkdeScreencastUnstableV1, []);
}

impl Dispatch<flux::ZkdeScreencastStreamUnstableV1, ()> for Etat {
    fn event(e: &mut Self, _: &flux::ZkdeScreencastStreamUnstableV1, ev: flux::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let mut dire = |r| if let Some(t) = e.reponse.take() { let _ = t.send(r); };
        match ev {
            flux::Event::Created { node } => dire(Ok(node)),
            flux::Event::Failed { error } => dire(Err(error)),
            flux::Event::Closed => {
                dire(Err("KDE closed the screen".into()));
                e.ferme.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

/// La reponse a notre dernier message : tout ce qui precede est fait.
impl Dispatch<wl_callback::WlCallback, ()> for Etat {
    fn event(e: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        e.fini = true;
    }
}

struct Bureau {
    connexion: Connection,
    file: wayland_client::EventQueue<Etat>,
    etat: Etat,
}

impl Bureau {
    fn ouvrir() -> Result<Self, String> {
        let connexion = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let mut file = connexion.new_event_queue();
        let _registre = connexion.display().get_registry(&file.handle(), ());
        let mut etat = Etat::default();
        // les objets, puis ce qu'ils racontent
        for _ in 0..2 {
            file.roundtrip(&mut etat).map_err(|e| e.to_string())?;
        }
        let ordre = std::mem::take(&mut etat.ordre);
        etat.sorties.sort_by_key(|(_, s)| ordre.iter().position(|n| *n == s.nom).unwrap_or(usize::MAX));
        Ok(Self { connexion, file, etat })
    }
}

/// L'ecran principal en premier.
pub fn sorties() -> Vec<Sortie> {
    Bureau::ouvrir().map_or(vec![], |b| b.etat.sorties.into_iter().map(|(_, s)| s).filter(|s| !s.nom.is_empty()).collect())
}

/// L'image d'un ecran, sous forme de source PipeWire. S'arrete avec cette valeur ; un ecran cree pour nous disparait avec.
pub struct Flux {
    /// numero PipeWire
    pub noeud: u32,
    connexion: Connection,
    objet: flux::ZkdeScreencastStreamUnstableV1,
    poignee: QueueHandle<Etat>,
    ferme: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl Flux {
    /// `echelle` 1.5 = 150 %. `l` x `h` : taille ressentie pour KWin 6.8, pixels reels pour KWin 6.7.
    pub fn virtuel(nom: &str, l: u32, h: u32, echelle: f64) -> Result<Self, String> {
        Self::ouvrir(|c, _, q| Ok(c.stream_virtual_output(nom.into(), l as i32, h as i32, echelle, cast::Pointer::Embedded.into(), q, ())))
    }

    pub fn ecran(choisi: impl Fn(usize, &Sortie) -> bool) -> Result<Self, String> {
        Self::ouvrir(|c, sorties, q| {
            let (_, (o, _)) = sorties.iter().enumerate().find(|(i, (_, s))| choisi(*i, s)).ok_or_else(|| {
                let noms: Vec<_> = sorties.iter().map(|(_, s)| &s.nom[..]).collect();
                format!("Screen not found, available: {}", noms.join(", "))
            })?;
            Ok(c.stream_output(o, cast::Pointer::Embedded.into(), q, ()))
        })
    }

    fn ouvrir(demander: impl FnOnce(&cast::ZkdeScreencastUnstableV1, &[(wl_output::WlOutput, Sortie)], &QueueHandle<Etat>) -> Result<flux::ZkdeScreencastStreamUnstableV1, String>) -> Result<Self, String> {
        // KWin avant la 6.8 met jusqu'a 3 s a reconnaitre un programme tout juste installe
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|b| b.split(':').any(|b| b == "KDE"));
        let debut = Instant::now();
        let Bureau { connexion, mut file, mut etat } = loop {
            let b = Bureau::ouvrir()?;
            if b.etat.cast.is_some() || !kde || debut.elapsed() > Duration::from_secs(5) {
                break b;
            }
            std::thread::sleep(Duration::from_millis(400));
        };
        let poignee = file.handle();
        let c = etat.cast.clone().filter(|c| c.version() >= 2).ok_or("KDE Plasma is required")?;
        let (envoi, reponse) = channel();
        etat.reponse = Some(envoi);
        let ferme = etat.ferme.clone();
        let objet = demander(&c, &etat.sorties, &poignee)?;
        let fil = std::thread::spawn(move || {
            while !etat.fini && file.blocking_dispatch(&mut etat).is_ok() {}
            // liaison perdue avec le bureau : l'ecran n'est plus la
            etat.ferme.store(true, Ordering::Relaxed);
        });
        let mut f = Self { noeud: 0, connexion, objet, poignee, ferme, fil: Some(fil) };
        f.noeud = reponse.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|_| Err("KDE did not answer".into()))?;
        Ok(f)
    }

    pub fn ouvert(&self) -> bool {
        !self.ferme.load(Ordering::Relaxed)
    }
}

impl Drop for Flux {
    fn drop(&mut self) {
        self.objet.close();
        self.connexion.display().sync(&self.poignee, ());
        let _ = self.connexion.flush();
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}
