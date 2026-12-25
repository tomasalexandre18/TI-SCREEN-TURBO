//! Recherche grossiere de mouvement sur une carte graphique : l'ecart de chaque carre pour chaque deplacement.
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use std::time::{Duration, Instant};
use windows::core::{Interface, Result as W, s};

const L: usize = 120;
const H: usize = 160;
const CARRES: usize = (L / 8) * (H / 8);

/// Une ligne de la sortie = un carre ; deux ecarts de 16 bits par mot. Memes calculs entiers que la version processeur.
const CHERCHER: &str = "
StructuredBuffer<uint> images : register(t0);
StructuredBuffer<int2> vecteurs : register(t1);
RWStructuredBuffer<uint> sortie : register(u0);
cbuffer Reglages : register(b0) { uint mots; uint3 rien; };
groupshared int carre[64];

int lire(uint base, uint i) { return images[base + i / 2] >> (i % 2 * 16) & 0xFFFF; }

uint ecart(uint2 c, int2 d) {
    uint s = 0;
    for (uint q = 0; q < 64; q++) {
        int2 p = int2(c * 8 + uint2(q % 8, q / 8)) + d;
        s += any(p < 0) || p.x >= 120 || p.y >= 160 ? 300 : (uint)abs(lire(0, p.y * 120 + p.x) - carre[q]);
    }
    return s;
}

[numthreads(64, 1, 1)]
void main(uint3 g : SV_GroupID, uint t : SV_GroupIndex) {
    uint2 c = uint2(g.y % 15, g.y / 15);
    carre[t] = lire(9600, (c.y * 8 + t / 8) * 120 + c.x * 8 + t % 8);
    GroupMemoryBarrierWithGroupSync();
    uint k = g.x * 64 + t;
    if (k < mots) sortie[g.y * mots + k] = ecart(c, vecteurs[2 * k]) | ecart(c, vecteurs[2 * k + 1]) << 16;
}
";

pub struct Chercheur {
    ordres: ID3D11DeviceContext,
    calcul: ID3D11ComputeShader,
    images: ID3D11Buffer,
    lectures: [Option<ID3D11ShaderResourceView>; 2],
    reglages: ID3D11Buffer,
    sortie: ID3D11Buffer,
    vue: ID3D11UnorderedAccessView,
    retour: ID3D11Buffer,
    nv: usize,
    mots: usize,
}

// un seul fil s'en sert a la fois : `lancer`, puis `lire`
unsafe impl Send for Chercheur {}
unsafe impl Sync for Chercheur {}

impl Chercheur {
    /// `v` : (deplacement dans la colonne, entre colonnes)
    pub fn new(adaptateur: &IDXGIAdapter1, v: &[(i32, i32)]) -> W<Self> {
        unsafe {
            let (mut carte, mut ordres) = (None, None);
            D3D11CreateDevice(&adaptateur.cast::<IDXGIAdapter>()?, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut carte), None, Some(&mut ordres))?;
            let (carte, ordres): (ID3D11Device, ID3D11DeviceContext) = (carte.unwrap(), ordres.unwrap());
            let _ = carte.cast::<IDXGIDevice>()?.SetGPUThreadPriority(7);
            let mut code = None;
            D3DCompile(CHERCHER.as_ptr().cast(), CHERCHER.len(), None, None, None, s!("main"), s!("cs_5_0"), 1 << 15, 0, &mut code, None)?;
            let code = code.unwrap();
            let mut calcul = None;
            carte.CreateComputeShader(std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()), None, Some(&mut calcul))?;
            let mots = v.len().div_ceil(2);
            let mut v: Vec<[i32; 2]> = v.iter().map(|v| [v.0, v.1]).collect();
            v.resize(2 * mots, [0, 0]);
            let tampon = |taille: usize, liens: D3D11_BIND_FLAG, pas: u32, donnees: Option<*const core::ffi::c_void>| -> W<ID3D11Buffer> {
                let d = D3D11_BUFFER_DESC {
                    ByteWidth: taille as u32,
                    BindFlags: liens.0 as u32,
                    MiscFlags: if pas > 0 { D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32 } else { 0 },
                    StructureByteStride: pas,
                    Usage: if liens.0 == 0 { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
                    CPUAccessFlags: if liens.0 == 0 { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
                };
                let donnees = donnees.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p, ..Default::default() });
                let mut b = None;
                carte.CreateBuffer(&d, donnees.as_ref().map(|d| d as *const _), Some(&mut b))?;
                Ok(b.unwrap())
            };
            let images = tampon(4 * L * H, D3D11_BIND_SHADER_RESOURCE, 4, None)?;
            let vecteurs = tampon(8 * v.len(), D3D11_BIND_SHADER_RESOURCE, 8, Some(v.as_ptr().cast()))?;
            let reglages = tampon(16, D3D11_BIND_CONSTANT_BUFFER, 0, Some([mots as u32, 0, 0, 0].as_ptr().cast()))?;
            let sortie = tampon(4 * mots * CARRES, D3D11_BIND_UNORDERED_ACCESS, 4, None)?;
            let retour = tampon(4 * mots * CARRES, D3D11_BIND_FLAG(0), 0, None)?;
            let (mut a, mut b, mut vue) = (None, None, None);
            carte.CreateShaderResourceView(&images, None, Some(&mut a))?;
            carte.CreateShaderResourceView(&vecteurs, None, Some(&mut b))?;
            carte.CreateUnorderedAccessView(&sortie, None, Some(&mut vue))?;
            Ok(Self { ordres, calcul: calcul.unwrap(), images, lectures: [a, b], reglages, sortie, vue: vue.unwrap(), retour, nv: v.len(), mots })
        }
    }

    /// `images` : l'ancienne puis la nouvelle, demi-resolution
    pub fn lancer(&self, images: &[Vec<i16>; 2]) {
        let images = images.concat();
        assert_eq!(images.len(), 2 * L * H);
        unsafe {
            let o = &self.ordres;
            o.UpdateSubresource(&self.images, 0, None, images.as_ptr().cast(), 0, 0);
            o.CSSetShader(&self.calcul, None);
            o.CSSetConstantBuffers(0, Some(&[Some(self.reglages.clone())]));
            o.CSSetShaderResources(0, Some(&self.lectures));
            o.CSSetUnorderedAccessViews(0, 1, Some(&Some(self.vue.clone())), None);
            o.Dispatch(self.mots.div_ceil(64) as u32, CARRES as u32, 1);
            o.CopyResource(&self.retour, &self.sortie);
            o.Flush();
        }
    }

    /// Une ligne d'ecarts par carre, et sa longueur ; None si la carte n'a pas fini a temps (jeu qui la remplit) ou a disparu.
    pub fn lire(&self, patience: Duration) -> Option<(Vec<u16>, usize)> {
        let t = Instant::now();
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            while self.ordres.Map(&self.retour, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)).is_err() {
                if t.elapsed() > patience {
                    return None;
                }
                std::thread::yield_now();
            }
            let r = std::slice::from_raw_parts(m.pData.cast::<u16>(), self.nv * CARRES).to_vec();
            self.ordres.Unmap(&self.retour, 0);
            Some((r, self.nv))
        }
    }
}

/// La carte la plus puissante : celle qui a le plus de memoire a elle. Le GPU integre a un processeur est trop lent.
pub fn meilleure(v: &[(i32, i32)]) -> Option<Chercheur> {
    let cartes: Vec<_> = unsafe { let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?; (0..).map_while(|i| f.EnumAdapters1(i).ok()).collect() };
    let (a, m) = cartes.into_iter().filter_map(|a| { let m = unsafe { a.GetDesc1() }.ok()?.DedicatedVideoMemory; Some((a, m)) }).max_by_key(|x| x.1)?;
    (m >= 1 << 30).then(|| Chercheur::new(&a, v).ok()).flatten()
}
