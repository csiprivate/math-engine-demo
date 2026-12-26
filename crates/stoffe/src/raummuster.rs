//! Rauschen und Näpfe, einmal beim Start in zwei kachelbare Raumtexturen
//! gerechnet, die zweite hält das Gefälle zum Verbiegen. Ein Abruf liefert drei Lagen Rauschen, das kostet einen Bruchteil
//! der Rechnung je Bildpunkt.

use grafik::{Art, Geraet, Rechnung, wgpu, wgpu::TextureFormat};
use std::sync::Arc;
use szene::GEMEINSAM_WGSL;

const N: u32 = 128;
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Arten der drei Bindungen in der Reihenfolge von [`Raummuster::bindungen`].
pub const ARTEN: [Art; 3] = [Art::TexturRaum, Art::TexturRaum, Art::Filter];

pub struct Raummuster {
    sicht: wgpu::TextureView,
    gefaelle: wgpu::TextureView,
    filter: wgpu::Sampler,
}

/// Vereinbart die drei Bindungen, die [`crate::STOFFE_WGSL`] braucht. Laub entsteht
/// damit ganz im Bildpunkt. Wer viel Waldboden zeigt, nimmt
/// [`crate::laubkachel::bindungen_wgsl`].
#[must_use]
pub fn bindungen_wgsl(gruppe: u32, ab: u32) -> String {
    raum_wgsl(gruppe, ab) + crate::laubkachel::OHNE_WGSL
}

pub(crate) fn raum_wgsl(gruppe: u32, ab: u32) -> String {
    format!(
        "@group({gruppe}) @binding({ab}) var stoff_raum: texture_3d<f32>;\n\
         @group({gruppe}) @binding({}) var stoff_gefaelle: texture_3d<f32>;\n\
         @group({gruppe}) @binding({}) var stoff_filter: sampler;\n",
        ab + 1,
        ab + 2
    )
}

/// Der Zufall aus `gemeinsam.wgsl` ohne die Bilddaten in Gruppe 0.
fn zufall_wgsl() -> &'static str {
    let ab = GEMEINSAM_WGSL.find("fn streuen").unwrap_or(0);
    let bis = GEMEINSAM_WGSL
        .find("// Gradientenrauschen")
        .unwrap_or(GEMEINSAM_WGSL.len());
    &GEMEINSAM_WGSL[ab..bis]
}

/// Rechnet das Muster und seine Verkleinerungen.
pub(crate) fn fuellen_wgsl() -> String {
    [zufall_wgsl(), include_str!("wgsl/raummuster.wgsl")].join("\n")
}

impl Raummuster {
    /// Eines für alle auf dieser Karte, es braucht rund 36 MiB.
    #[must_use]
    pub fn geteilt(g: &Geraet) -> Arc<Self> {
        g.teilen(|| Self::backen(g))
    }

    fn backen(g: &Geraet) -> Self {
        let modul = g.shader("Stoffmuster", &[&fuellen_wgsl()]);
        let ziel = g.layout("Stoffmuster", &[Art::FeldRaum(FORMAT)]);
        let quelle = g.layout("Stoffmuster fein", &[Art::TexturRaum]);
        let halbieren = Rechnung::neu(g, &modul, "halbieren", &[&ziel, &quelle]);
        let [sicht, gefaelle] = ["fuellen", "gefaelle"].map(|eingang| {
            let fuellen = Rechnung::neu(g, &modul, eingang, &[&ziel]);
            let textur = g.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Stoffmuster"),
                size: wgpu::Extent3d {
                    width: N,
                    height: N,
                    depth_or_array_layers: N,
                },
                mip_level_count: N.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let stufe = |nr| {
                textur.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: nr,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            };
            let mut befehle = g.device.create_command_encoder(&Default::default());
            for k in 0..textur.mip_level_count() {
                let grob = stufe(k);
                let grob = g.gruppe(
                    "Stoffmuster",
                    &ziel,
                    &[wgpu::BindingResource::TextureView(&grob)],
                );
                let gruppen = [(N >> k).div_ceil(4).max(1); 3];
                let mut d = befehle.begin_compute_pass(&Default::default());
                if k == 0 {
                    fuellen.starten(&mut d, &[&grob], gruppen);
                } else {
                    let fein = stufe(k - 1);
                    let fein = [wgpu::BindingResource::TextureView(&fein)];
                    let fein = g.gruppe("Stoffmuster fein", &quelle, &fein);
                    halbieren.starten(&mut d, &[&grob, &fein], gruppen);
                }
            }
            g.sofort_einreichen([befehle.finish()]);
            textur.create_view(&Default::default())
        });
        let kachel = wgpu::AddressMode::Repeat;
        Self {
            sicht,
            gefaelle,
            filter: g.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Stoffmuster"),
                address_mode_u: kachel,
                address_mode_v: kachel,
                address_mode_w: kachel,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    #[must_use]
    pub fn bindungen(&self) -> [wgpu::BindingResource<'_>; 3] {
        [
            wgpu::BindingResource::TextureView(&self.sicht),
            wgpu::BindingResource::TextureView(&self.gefaelle),
            wgpu::BindingResource::Sampler(&self.filter),
        ]
    }
}
