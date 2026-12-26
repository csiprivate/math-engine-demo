//! Laub und Gras von oben, einmal beim Start in eine nahtlose Kachel gerechnet.
//!
//! Ab rund 0,6 mm je Bildpunkt liest `stoff_laub` die Kachel, statt je Bildpunkt
//! elf Lagen Blätter zu malen. Näher am Auge bleibt die Rechnung, dort zählt
//! jede Zacke. Drei Dichten Laub liegen bereit und eine Wiese, je eine Lage Farbe
//! und Form.

use crate::{Raummuster, STOFFE_WGSL, raummuster};
use grafik::{Art, Geraet, Rechnung, wgpu, wgpu::TextureFormat};
use std::sync::Arc;

/// Kantenlänge in Texeln.
const N: u32 = 2048;
/// Breite eines Texels in m.
const TEXEL: f32 = 0.00064;
/// Bis zu diesen Laubmengen gilt die dünne und die mittlere Dichte. Darüber
/// liegt die dichte, ab ihrer Menge ist jede Zelle belegt.
const MENGEN: [f32; 3] = [0.25, 0.50, 0.74];
/// Tiefste und höchste Lage der Blätter in m.
const HOEHE: [f32; 2] = [-0.006, 0.016];
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// Arten der vier Bindungen in der Reihenfolge von [`Laubkachel::bindungen`].
pub const ARTEN: [Art; 4] = [
    Art::TexturRaum,
    Art::TexturRaum,
    Art::Filter,
    Art::TexturStapel,
];

/// Ersatz ohne Kachel, dann rechnet jeder Bildpunkt sein Laub selbst.
pub(crate) const OHNE_WGSL: &str = "\
const STOFF_KACHEL_DA = false;
const STOFF_KACHELPUNKT = 1.0;
const STOFF_KACHELWEITE = 1.0;
const STOFF_KACHELMENGEN = vec2f(1.0);
const STOFF_KACHELVOLL = 1.0;
const STOFF_KACHELHOEHE = vec2f(0.0);
fn stoff_kachelabruf(uv: vec2f, lage: i32, lod: f32) -> vec4f { return vec4f(0.0); }
";

/// Was in welcher Reihenfolge in die Lagen kommt und wie es kleiner wird.
const BACKEN: [[&str; 2]; 4] = [
    ["backen_duenn", "laub_halbieren"],
    ["backen_mittel", "laub_halbieren"],
    ["backen_dicht", "laub_halbieren"],
    ["backen_gras", "gras_halbieren"],
];

pub struct Laubkachel {
    sicht: wgpu::TextureView,
}

/// Vereinbart die Bindungen des Raummusters und danach die Kachel.
#[must_use]
pub fn bindungen_wgsl(gruppe: u32, ab: u32) -> String {
    let [duenn, mittel, voll] = MENGEN;
    let [tief, hoch] = HOEHE;
    raummuster::raum_wgsl(gruppe, ab)
        + &format!(
            "@group({gruppe}) @binding({}) var stoff_kachel: texture_2d_array<f32>;\n\
             const STOFF_KACHEL_DA = true;\n\
             const STOFF_KACHELPUNKT = {TEXEL};\n\
             const STOFF_KACHELWEITE = {};\n\
             const STOFF_KACHELMENGEN = vec2f({duenn}, {mittel});\n\
             const STOFF_KACHELVOLL = {voll};\n\
             const STOFF_KACHELHOEHE = vec2f({tief}, {hoch});\n\
             fn stoff_kachelabruf(uv: vec2f, lage: i32, lod: f32) -> vec4f {{\n\
             return textureSampleLevel(stoff_kachel, stoff_filter, uv, lage, lod); }}\n",
            ab + 3,
            N as f32 * TEXEL,
        )
}

pub(crate) fn backen_wgsl() -> String {
    let [a, b, c] = MENGEN;
    let [tief, hoch] = HOEHE;
    let kopf = format!(
        "const TEXEL = {TEXEL};\nconst WEITE = {};\nconst HOEHE = vec2f({tief}, {hoch});\n\
         const MENGEN = array<f32, 3>({a}, {b}, {c});\n",
        N as f32 * TEXEL
    );
    kopf + include_str!("wgsl/laubkachel.wgsl")
}

impl Laubkachel {
    /// Eine für alle auf dieser Karte, sie braucht rund 171 MiB.
    #[must_use]
    pub fn geteilt(g: &Geraet) -> Arc<Self> {
        g.teilen(|| Self::backen(g, &Raummuster::geteilt(g)))
    }

    fn backen(g: &Geraet, raum: &Raummuster) -> Self {
        let modul = g.shader(
            "Laubkachel",
            &[
                szene::GEMEINSAM_WGSL,
                &raummuster::bindungen_wgsl(1, 0),
                STOFFE_WGSL,
                &backen_wgsl(),
            ],
        );
        let ziele = g.layout("Laubkachel", &[Art::Feld(FORMAT), Art::Feld(FORMAT)]);
        let muster = g.layout("Laubkachel Muster", &raummuster::ARTEN);
        let feiner = g.layout("Laubkachel fein", &[Art::Textur, Art::Textur]);
        let muster_gruppe = g.gruppe("Laubkachel Muster", &muster, &raum.bindungen());
        let schritte = BACKEN.map(|[backen, halbieren]| {
            [
                Rechnung::neu(g, &modul, backen, &[&ziele, &muster]),
                Rechnung::neu(g, &modul, halbieren, &[&ziele, &muster, &feiner]),
            ]
        });
        let textur = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Laubkachel"),
            size: wgpu::Extent3d {
                width: N,
                height: N,
                depth_or_array_layers: 2 * BACKEN.len() as u32,
            },
            mip_level_count: N.ilog2() + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // Farbe und Form einer Dichte in einer Verkleinerung.
        let paar = |dichte: usize, stufe: u32| {
            [0, 1].map(|art| {
                textur.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_mip_level: stufe,
                    mip_level_count: Some(1),
                    base_array_layer: 2 * dichte as u32 + art,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
        };
        let mut befehle = g.device.create_command_encoder(&Default::default());
        for (dichte, [backen, halbieren]) in schritte.iter().enumerate() {
            for stufe in 0..textur.mip_level_count() {
                let grob = paar(dichte, stufe);
                let grob = grob.each_ref().map(wgpu::BindingResource::TextureView);
                let grob = g.gruppe("Laubkachel", &ziele, &grob);
                let gruppen = (N >> stufe).div_ceil(8).max(1);
                let gruppen = [gruppen, gruppen, 1];
                let mut d = befehle.begin_compute_pass(&Default::default());
                if stufe == 0 {
                    backen.starten(&mut d, &[&grob, &muster_gruppe], gruppen);
                } else {
                    let fein = paar(dichte, stufe - 1);
                    let fein = fein.each_ref().map(wgpu::BindingResource::TextureView);
                    let fein = g.gruppe("Laubkachel fein", &feiner, &fein);
                    halbieren.starten(&mut d, &[&grob, &muster_gruppe, &fein], gruppen);
                }
            }
        }
        g.sofort_einreichen([befehle.finish()]);
        Self {
            sicht: textur.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
        }
    }

    /// Alle vier Bindungen für [`bindungen_wgsl`], `raum` ist
    /// [`Raummuster::geteilt`].
    #[must_use]
    pub fn bindungen<'a>(&'a self, raum: &'a Raummuster) -> [wgpu::BindingResource<'a>; 4] {
        let [muster, gefaelle, filter] = raum.bindungen();
        let kachel = wgpu::BindingResource::TextureView(&self.sicht);
        [muster, gefaelle, filter, kachel]
    }
}
