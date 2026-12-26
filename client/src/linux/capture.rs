//! Capture d'un ecran : KWin donne l'image par PipeWire, seulement quand elle change, souris comprise.
use super::kwin::{self, Flux};
use super::reduire::{Ordre, reduire};
use super::virtuel::EcranVirtuel;
use crate::erreur::Erreur;
use crate::image::Image;
use pipewire as pw;
use pw::spa::param::ParamType;
use pw::spa::param::format::{FormatProperties, MediaSubtype, MediaType};
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use pw::spa::pod::{Pod, Value, object, property, serialize::PodSerializer};
use pw::spa::utils::{Direction, Fraction, Rectangle, SpaTypes};
use pw::stream::{StreamBox, StreamFlags, StreamState};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

pub use kwin::{Sortie, sorties};

#[derive(Clone, Debug)]
pub enum Ecran {
    /// n-ieme ecran du bureau
    Numero(usize),
    Nom(String),
}

#[derive(Clone, Debug)]
pub struct Reglages {
    pub ecran: Ecran,
    /// un pixel sur n au lieu d'une moyenne
    pub proche: bool,
    /// l'ecran virtuel est deja une source PipeWire
    noeud: Option<u32>,
}

impl Reglages {
    pub fn ecran(ecran: Ecran) -> Self {
        Self { ecran, proche: false, noeud: None }
    }

    pub fn virtuel(v: &EcranVirtuel) -> Self {
        Self { ecran: Ecran::Nom(v.nom.clone()), proche: false, noeud: Some(v.noeud()) }
    }
}

/// Capture en cours ; elle s'arrete quand cette valeur disparait.
pub struct Capture {
    arret: pw::channel::Sender<()>,
    fil: Option<JoinHandle<()>>,
    // apres le fil, qui s'en sert
    _flux: Option<Flux>,
}

impl Capture {
    /// `sur_image` recoit chaque image neuve, depuis le fil de capture.
    pub fn lancer(reglages: Reglages, sur_image: impl FnMut(Image) + Send + 'static) -> Result<Self, Erreur> {
        let flux = match (reglages.noeud, &reglages.ecran) {
            (Some(_), _) => None,
            (None, Ecran::Numero(n)) => Some(Flux::ecran(|i, _| i == *n)),
            (None, Ecran::Nom(nom)) => Some(Flux::ecran(|_, s| s.nom == *nom)),
        }.transpose().map_err(Erreur::Capture)?;
        let noeud = reglages.noeud.or(flux.as_ref().map(|f| f.noeud)).unwrap();
        let (arret, ordre) = pw::channel::channel();
        let (pret, resultat) = channel();
        let fil = std::thread::spawn(move || {
            if let Err(e) = suivre(noeud, reglages.proche, ordre, pret.clone(), sur_image) {
                let _ = pret.send(Err(e.to_string()));
            }
        });
        let c = Self { arret, fil: Some(fil), _flux: flux };
        resultat.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|_| Err("Screen capture did not start".into())).map_err(Erreur::Capture)?;
        Ok(c)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.arret.send(());
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

fn ordre(f: VideoFormat) -> Option<Ordre> {
    Some(match f {
        VideoFormat::BGRx | VideoFormat::BGRA => Ordre { r: 2, v: 1, b: 0 },
        VideoFormat::RGBx | VideoFormat::RGBA => Ordre { r: 0, v: 1, b: 2 },
        VideoFormat::xRGB | VideoFormat::ARGB => Ordre { r: 1, v: 2, b: 3 },
        VideoFormat::xBGR | VideoFormat::ABGR => Ordre { r: 3, v: 2, b: 1 },
        _ => return None,
    })
}

fn suivre(noeud: u32, proche: bool, arret: pw::channel::Receiver<()>, pret: Sender<Result<(), String>>, sur_image: impl FnMut(Image) + 'static) -> Result<(), pw::Error> {
    pw::init();
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let coeur = pw::context::ContextRc::new(&boucle, None)?.connect_rc(None)?;
    let b = boucle.clone();
    let _arret = arret.attach(boucle.loop_(), move |_| b.quit());
    let flux = StreamBox::new(&coeur, "ti-screen-turbo", pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
    })?;
    let dire = pret.clone();
    let _ecoute = flux.add_local_listener_with_user_data((VideoInfoRaw::default(), sur_image))
        .state_changed(move |_, _, _, neuf| match neuf {
            StreamState::Paused | StreamState::Streaming => { let _ = dire.send(Ok(())); }
            StreamState::Error(e) => { let _ = dire.send(Err(e)); }
            _ => {}
        })
        .param_changed(|_, (format, _), id, p| {
            if let Some(p) = p && id == ParamType::Format.as_raw() {
                let _ = format.parse(p);
            }
        })
        .process(move |s, (format, sur_image)| {
            // seule la derniere compte
            let mut dernier = None;
            while let Some(t) = s.dequeue_buffer() {
                dernier = Some(t);
            }
            let Some(mut t) = dernier else { return };
            let Some(d) = t.datas_mut().first_mut() else { return };
            let (debut, taille, pas) = (d.chunk().offset() as usize, d.chunk().size() as usize, d.chunk().stride() as usize);
            // vide : seulement une nouvelle place de la souris, ou une image abimee
            if taille == 0 {
                return;
            }
            let (l, h) = (format.size().width as usize, format.size().height as usize);
            let (Some(o), Some(src)) = (ordre(format.format()), d.data().and_then(|m| m.get(debut..))) else { return };
            if let Some(im) = reduire(src, (l, h), pas, o, proche) {
                sur_image(Image::depuis_colonnes(im).unwrap());
            }
        })
        .register()?;
    let voulu = object!(
        SpaTypes::ObjectParamFormat, ParamType::EnumFormat,
        property!(FormatProperties::MediaType, Id, MediaType::Video),
        property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        property!(FormatProperties::VideoFormat, Choice, Enum, Id, VideoFormat::BGRx, VideoFormat::BGRx, VideoFormat::BGRA, VideoFormat::RGBx, VideoFormat::RGBA),
        property!(FormatProperties::VideoSize, Choice, Range, Rectangle, Rectangle { width: 960, height: 720 }, Rectangle { width: 1, height: 1 }, Rectangle { width: 16384, height: 16384 }),
        property!(FormatProperties::VideoFramerate, Choice, Range, Fraction, Fraction { num: 60, denom: 1 }, Fraction { num: 0, denom: 1 }, Fraction { num: 60, denom: 1 }),
    );
    let octets = PodSerializer::serialize(std::io::Cursor::new(vec![]), &Value::Object(voulu)).unwrap().0.into_inner();
    flux.connect(Direction::Input, Some(noeud), StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS, &mut [Pod::from_bytes(&octets).unwrap()])?;
    boucle.run();
    Ok(())
}
