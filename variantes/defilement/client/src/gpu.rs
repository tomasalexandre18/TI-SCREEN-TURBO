//! Capture de l'ecran, reduite par la carte graphique : seuls les 320x240 pixels finaux (150 Ko), deja en RGB565
//! et ranges en colonnes, passent en memoire. L'image entiere ne quitte jamais la carte.
use crate::flux::PIXELS;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result as W, s};

/// Un mot = deux pixels voisins d'une colonne. Memes calculs entiers, memes arrondis que la version processeur.
const REDUIRE: &str = "
Texture2D<float4> ecran : register(t0);
RWStructuredBuffer<uint> sortie : register(u0);
cbuffer Reglages : register(b0) { uint2 taille; uint sens; uint proche; };

uint3 lire(uint2 p) {
    // l'image est livree comme la dalle la recoit : on remet a l'endroit les ecrans tournes
    if (sens == 1) p = uint2(p.y, taille.x - 1 - p.x);
    else if (sens == 2) p = taille - 1 - p;
    else if (sens == 3) p = uint2(taille.y - 1 - p.y, p.x);
    return uint3(ecran.Load(int3(p, 0)).rgb * 255 + 0.5);
}

uint pixel(uint2 p) {
    uint2 a = p * taille / uint2(320, 240);
    uint2 b = max((p + 1) * taille / uint2(320, 240), a + 1);
    uint3 c = 0;
    if (proche) c = lire(a);
    else {
        for (uint y = a.y; y < b.y; y++)
            for (uint x = a.x; x < b.x; x++)
                c += lire(uint2(x, y));
        uint n = (b.x - a.x) * (b.y - a.y);
        c = (c + n / 2) / n;
    }
    c = (c * uint3(31, 63, 31) + 127) / 255;
    return c.r << 11 | c.g << 5 | c.b;
}

[numthreads(8, 8, 1)]
void main(uint3 g : SV_DispatchThreadID) {
    uint2 p = uint2(g.x, g.y * 2);
    sortie[g.x * 120 + g.y] = pixel(p) | pixel(p + uint2(0, 1)) << 16;
}
";

pub enum Ecran {
    /// n-ieme ecran de la premiere carte qui en a assez
    Numero(usize),
    /// \\.\DISPLAYn
    Nom(String),
}

pub enum Erreur {
    /// rien de neuf, ou seulement la souris
    Rien,
    /// changement de resolution, plein ecran, veille : il faut rouvrir
    Perdu,
}

pub struct Reducteur {
    carte: ID3D11Device,
    ordres: ID3D11DeviceContext,
    calcul: ID3D11ComputeShader,
    reglages: ID3D11Buffer,
    sortie: ID3D11Buffer,
    vue: ID3D11UnorderedAccessView,
    /// copie de `sortie` lisible par le processeur
    retour: ID3D11Buffer,
}

impl Reducteur {
    pub fn new(adaptateur: Option<&IDXGIAdapter>, genre: D3D_DRIVER_TYPE) -> W<Self> {
        unsafe {
            let (mut carte, mut ordres) = (None, None);
            D3D11CreateDevice(adaptateur, genre, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut carte), None, Some(&mut ordres))?;
            let (carte, ordres): (ID3D11Device, ID3D11DeviceContext) = (carte.unwrap(), ordres.unwrap());
            // passer avant le jeu si Windows le permet
            let _ = carte.cast::<IDXGIDevice>()?.SetGPUThreadPriority(7);
            let mut code = None;
            D3DCompile(REDUIRE.as_ptr().cast(), REDUIRE.len(), None, None, None, s!("main"), s!("cs_5_0"), 0, 0, &mut code, None)?;
            let code = code.unwrap();
            let mut calcul = None;
            carte.CreateComputeShader(std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()), None, Some(&mut calcul))?;
            let tampon = |d: D3D11_BUFFER_DESC| -> W<ID3D11Buffer> {
                let mut b = None;
                carte.CreateBuffer(&d, None, Some(&mut b))?;
                Ok(b.unwrap())
            };
            let reglages = tampon(D3D11_BUFFER_DESC { ByteWidth: 16, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() })?;
            let sortie = tampon(D3D11_BUFFER_DESC {
                ByteWidth: 2 * PIXELS as u32,
                BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                StructureByteStride: 4,
                ..Default::default()
            })?;
            let retour = tampon(D3D11_BUFFER_DESC { ByteWidth: 2 * PIXELS as u32, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() })?;
            let mut vue = None;
            carte.CreateUnorderedAccessView(&sortie, None, Some(&mut vue))?;
            Ok(Self { calcul: calcul.unwrap(), vue: vue.unwrap(), carte, ordres, reglages, sortie, retour })
        }
    }

    /// Donne le travail a la carte, sans attendre le resultat. `sens` : quarts de tour de l'ecran.
    fn lancer(&self, image: &ID3D11Texture2D, sens: u32, proche: bool) -> W<()> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            image.GetDesc(&mut d);
            let (l, h) = if sens % 2 == 1 { (d.Height, d.Width) } else { (d.Width, d.Height) };
            let mut lecture = None;
            self.carte.CreateShaderResourceView(image, None, Some(&mut lecture))?;
            let o = &self.ordres;
            o.UpdateSubresource(&self.reglages, 0, None, [l, h, sens, proche as u32].as_ptr().cast(), 0, 0);
            o.CSSetShader(&self.calcul, None);
            o.CSSetConstantBuffers(0, Some(&[Some(self.reglages.clone())]));
            o.CSSetShaderResources(0, Some(&[lecture]));
            o.CSSetUnorderedAccessViews(0, 1, Some(&Some(self.vue.clone())), None);
            o.Dispatch(320 / 8, 120 / 8, 1);
            o.CSSetShaderResources(0, Some(&[None]));
            o.CopyResource(&self.retour, &self.sortie);
            o.Flush();
        }
        Ok(())
    }

    fn lire(&self) -> W<Vec<u16>> {
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ordres.Map(&self.retour, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let im = std::slice::from_raw_parts(m.pData.cast::<u16>(), PIXELS).to_vec();
            self.ordres.Unmap(&self.retour, 0);
            Ok(im)
        }
    }
}

pub struct Capture {
    reducteur: Reducteur,
    copie: IDXGIOutputDuplication,
    sens: u32,
    premiere: bool,
}

impl Capture {
    pub fn ouvrir(ecran: &Ecran) -> Result<Self, String> {
        let (adaptateur, sortie) = trouver(ecran)?;
        (|| unsafe {
            let reducteur = Reducteur::new(Some(&adaptateur.cast()?), D3D_DRIVER_TYPE_UNKNOWN)?;
            let copie = sortie.cast::<IDXGIOutput1>()?.DuplicateOutput(&reducteur.carte)?;
            let sens = match copie.GetDesc().Rotation {
                DXGI_MODE_ROTATION_ROTATE90 => 1,
                DXGI_MODE_ROTATION_ROTATE180 => 2,
                DXGI_MODE_ROTATION_ROTATE270 => 3,
                _ => 0,
            };
            W::Ok(Self { reducteur, copie, sens, premiere: true })
        })()
        .map_err(|e| format!("capture impossible : {e}"))
    }

    /// Image suivante, 320 colonnes de 240 pixels.
    pub fn image(&mut self, attente_ms: u32, proche: bool) -> Result<Vec<u16>, Erreur> {
        let perdu = |_: windows::core::Error| Erreur::Perdu;
        let (mut infos, mut image) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        match unsafe { self.copie.AcquireNextFrame(attente_ms, &mut infos, &mut image) } {
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Err(Erreur::Rien),
            r => r.map_err(perdu)?,
        }
        // sans date, seule la souris a bouge
        let neuve = self.premiere || infos.LastPresentTime != 0;
        let r = if neuve { image.unwrap().cast().and_then(|t| self.reducteur.lancer(&t, self.sens, proche)) } else { Ok(()) };
        // rendue tout de suite : Windows peut preparer la suivante pendant que la carte reduit celle-ci
        let rendue = unsafe { self.copie.ReleaseFrame() };
        r.and(rendue).map_err(perdu)?;
        if !neuve {
            return Err(Erreur::Rien);
        }
        self.premiere = false;
        self.reducteur.lire().map_err(perdu)
    }
}

fn trouver(ecran: &Ecran) -> Result<(IDXGIAdapter1, IDXGIOutput), String> {
    let mut vus = vec![];
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().map_err(|e| e.to_string())?;
        for a in (0..).map_while(|i| f.EnumAdapters1(i).ok()) {
            let actifs = (0..).map_while(|i| a.EnumOutputs(i).ok()).filter_map(|s| s.GetDesc().ok().map(|d| (s, d))).filter(|(_, d)| d.AttachedToDesktop.as_bool());
            for (i, (s, d)) in actifs.enumerate() {
                let nom = String::from_utf16_lossy(&d.DeviceName).trim_end_matches('\0').to_string();
                if match ecran { Ecran::Numero(n) => *n == i, Ecran::Nom(n) => *n == nom } {
                    return Ok((a, s));
                }
                vus.push(nom);
            }
        }
    }
    Err(format!("ecran introuvable, disponibles : {}", vus.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Reference : une moyenne simple au processeur, sur l'image vue a l'endroit.
    fn reference(src: &[u32], l: usize, h: usize, proche: bool) -> Vec<u16> {
        let mut im = Vec::with_capacity(PIXELS);
        for x in 0..320 {
            let (x0, x1) = (x * l / 320, ((x + 1) * l / 320).max(x * l / 320 + 1));
            for y in 0..240 {
                let (y0, y1) = (y * h / 240, ((y + 1) * h / 240).max(y * h / 240 + 1));
                let (x1, y1) = if proche { (x0 + 1, y0 + 1) } else { (x1, y1) };
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                let c = [(16, 31), (8, 63), (0, 31)].map(|(d, m)| {
                    let s: u32 = (y0..y1).flat_map(|v| &src[v * l + x0..v * l + x1]).map(|p| p >> d & 255).sum();
                    ((s + n / 2) / n * m + 127) / 255
                });
                im.push((c[0] << 11 | c[1] << 5 | c[2]) as u16);
            }
        }
        im
    }

    fn texture(r: &Reducteur, pixels: Option<&[u32]>, l: usize, h: usize, usage: D3D11_USAGE) -> ID3D11Texture2D {
        let lisible = usage == D3D11_USAGE_STAGING;
        let d = D3D11_TEXTURE2D_DESC {
            Width: l as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: usage,
            BindFlags: if lisible { 0 } else { D3D11_BIND_SHADER_RESOURCE.0 as u32 },
            CPUAccessFlags: if lisible { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 }, MiscFlags: 0,
        };
        let donnees = pixels.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr().cast(), SysMemPitch: 4 * l as u32, SysMemSlicePitch: 0 });
        let mut t = None;
        unsafe { r.carte.CreateTexture2D(&d, donnees.as_ref().map(|d| d as *const _), Some(&mut t)) }.unwrap();
        t.unwrap()
    }

    fn hasard(n: usize) -> Vec<u32> {
        (0..n as u32).map(|i| { let v = i.wrapping_mul(2654435761); v ^ v >> 15 }).collect()
    }

    /// Au pixel pres, sur la carte graphique et sur l'emulation de Windows, dans les quatre sens.
    #[test]
    fn reduction() {
        for genre in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let r = Reducteur::new(None, genre).unwrap();
            for (l, h) in [(960, 720), (2560, 1440), (1920, 1080), (3840, 2160), (1366, 768), (300, 200)] {
                let src = hasard(l * h);
                let t = texture(&r, Some(&src), l, h, D3D11_USAGE_DEFAULT);
                for sens in 0..4 {
                    let (vl, vh) = if sens % 2 == 1 { (h, l) } else { (l, h) };
                    let droite: Vec<u32> = (0..vl * vh).map(|i| {
                        let (x, y) = (i % vl, i / vl);
                        let (u, v) = [(x, y), (y, h - 1 - x.min(h - 1)), (l - 1 - x.min(l - 1), h - 1 - y.min(h - 1)), (l - 1 - y.min(l - 1), x)][sens];
                        src[v * l + u]
                    }).collect();
                    for proche in [false, true] {
                        r.lancer(&t, sens as u32, proche).unwrap();
                        assert!(r.lire().unwrap() == reference(&droite, vl, vh, proche), "{l}x{h} sens {sens} proche {proche}");
                    }
                }
            }
        }
    }

    /// cargo test --release chrono -- --ignored --nocapture : ancienne copie entiere contre reduction sur la carte
    #[test]
    #[ignore]
    fn chrono() {
        let r = Reducteur::new(None, D3D_DRIVER_TYPE_HARDWARE).unwrap();
        for (l, h) in [(960, 720), (1920, 1080), (2560, 1440)] {
            let t = texture(&r, Some(&hasard(l * h)), l, h, D3D11_USAGE_DEFAULT);
            let (mut copie, mut carte) = (vec![], vec![]);
            for _ in 0..300 {
                // cadence reelle : la carte ne reste pas a fond entre deux images
                std::thread::sleep(Duration::from_millis(12));
                let d = Instant::now();
                r.lancer(&t, 0, false).unwrap();
                std::hint::black_box(r.lire().unwrap());
                carte.push(d.elapsed());
                std::thread::sleep(Duration::from_millis(12));
                let d = Instant::now();
                let e = texture(&r, None, l, h, D3D11_USAGE_STAGING);
                let mut v: Vec<u32> = Vec::with_capacity(l * h);
                unsafe {
                    r.ordres.CopyResource(&e, &t);
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    r.ordres.Map(&e, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                    for y in 0..h {
                        v.extend_from_slice(std::slice::from_raw_parts(m.pData.cast::<u8>().add(y * m.RowPitch as usize).cast::<u32>(), l));
                    }
                    r.ordres.Unmap(&e, 0);
                }
                std::hint::black_box(&v);
                copie.push(d.elapsed());
            }
            for (nom, v) in [("copie entiere, sans la reduction", &mut copie), ("reduction sur la carte, complete", &mut carte)] {
                v.sort();
                println!("{l}x{h} {nom} : mediane {:.2} ms, 95 % {:.2} ms", v[150].as_secs_f64() * 1e3, v[285].as_secs_f64() * 1e3);
            }
        }
    }
}
