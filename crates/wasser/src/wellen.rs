//! Windwellen aus einem Spektrum, mit schneller Fouriertransformation auf der
//! Grafikkarte.
//!
//! Drei Kacheln verschiedener Grösse decken zusammen Wellenlängen von 14 m bis
//! 4,5 cm ab. Längere Wellen liefert [`crate::seegang`], kürzere stecken nur
//! noch in der Rauheit. Eine vierte trägt die langen Wellen starker Winde, siehe
//! [`crate::lange`]. Die Verkleinerungsstufen tragen neben der Neigung auch
//! deren Quadrat. Was ein Bildpunkt nicht mehr auflöst, wird so zu Rauheit
//! statt zu Flimmern.

use crate::{
    lange::{self, Lange},
    rechner::Rechner,
    seegang::{TAKTE_PRO_SEKUNDE, UMLAUF},
    seewind::{GESAETTIGT, Seewind},
};
use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use grafik::{Geraet, wgpu, wgpu::TextureFormat};
use std::f32::consts::TAU;
use szene::{rauschen::zufall, wind::STAERKE};

pub const N: u32 = 256;
pub const KACHELN: u32 = 3;
/// Dazu die Kachel der langen Wellen.
const LAGEN: u32 = KACHELN + 1;
/// Kantenlängen der Kacheln in m, entspricht `KACHEL` in `wellen_lesen.wgsl`.
/// Die krummen Verhältnisse verhindern sichtbare Wiederholung.
pub const LAENGEN: [f32; 3] = [97.0, 23.0, 5.3];
/// Grenzen der Wellenlängen je Kachel in m, von lang nach kurz.
const GRENZEN: [f32; 4] = [14.0, 3.0, 0.7, 0.045];
const STUFEN: u32 = 9;

/// Zugriff auf die Kacheln in Zeichenshadern.
pub const WELLEN_LESEN_WGSL: &str = include_str!("wellen_lesen.wgsl");

/// Ein Eintrag des Spektrums, entspricht `Eintrag` in `wellen.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Eintrag {
    /// Anteil der Welle mit Wellenzahl k zur Zeit 0.
    pub hin: Vec2,
    /// Konjugierter Anteil der Welle mit -k.
    pub her: Vec2,
    pub k: Vec2,
    /// Umläufe je [`UMLAUF`] Takte.
    pub umlaeufe: u32,
    pub frei: u32,
}

/// Stärke der Windwellen: Sättigung des Spektrums, das Mass für die Steilheit
/// je Bereich der Wellenlängen.
const SAETTIGUNG: f32 = 0.0034;
/// Wellenlänge mit der meisten Energie in m und Windrichtung als Winkel zur
/// Achse +z.
const SPITZE: f32 = 7.5;
const WIND: f32 = 0.42;

/// Was der Wind am Spektrum ändert. Phasen und Wellenzahlen bleiben, nur die Höhen
/// wechseln. Deshalb springt die Fläche nie.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Windsee {
    saettigung: f32,
    spitze: f32,
    richtung: f32,
}

impl Windsee {
    const VORGABE: Self = Self {
        saettigung: SAETTIGUNG,
        spitze: SPITZE,
        richtung: WIND,
    };

    #[expect(clippy::cast_possible_truncation)]
    fn aus(see: &Seewind) -> Self {
        if *see == Seewind::default() {
            return Self::VORGABE;
        }
        let u = see.staerke().min(GESAETTIGT);
        // Die mittlere Neigung wächst nach Cox und Munk geradlinig mit dem Wind.
        // Steiler als das Dreifache von heute brechen die kurzen Wellen.
        let neigung = |u: f64| 0.003 + 0.005_12 * u;
        let mehr = (neigung(u) / neigung(STAERKE)).min(3.0);
        // Die Länge an der Spitze geht mit dem Quadrat des Winds.
        let lang = (u / STAERKE).powi(2).max(0.01);
        Self {
            saettigung: (f64::from(SAETTIGUNG) * mehr) as f32,
            spitze: (f64::from(SPITZE) * lang) as f32,
            richtung: see.richtung() as f32,
        }
    }
}

/// Rauheit der kleinsten Wellen gegenüber der Vorgabe. Sie wächst wie die Neigung der
/// Wellen, die noch zu sehen sind.
#[must_use]
pub fn rauheit(see: &Seewind) -> f32 {
    Windsee::aus(see).saettigung / SAETTIGUNG
}

fn richtungsverteilung(winkel: f32, schaerfe: f32) -> f32 {
    let form = |a: f32| (a * 0.5).cos().abs().powf(2.0 * schaerfe);
    #[expect(clippy::cast_precision_loss)]
    let summe: f32 = (0..64).map(|i| form((i as f32 / 64.0 - 0.5) * TAU)).sum();
    form(winkel) / (summe * TAU / 64.0)
}

/// Energiedichte im Raum der Wellenzahlen in m⁴.
fn energie(k: Vec2, w: &Windsee) -> f32 {
    let b = k.length();
    let spitze = TAU / w.spitze;
    let kurz = (b / spitze).ln().clamp(0.0, 4.0) / 4.0;
    let mut winkel = k.x.atan2(k.y) - w.richtung;
    winkel -= TAU * (winkel / TAU).round();
    let schaerfe = 7.0 + (1.3 - 7.0) * kurz;
    w.saettigung
        * b.powi(-4)
        * (-1.25 * (spitze / b).powi(2)).exp()
        * richtungsverteilung(winkel, schaerfe)
}

/// Höhe und Phase der Welle an Platz `[i, j]` einer Kachel als Zeiger.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
fn zeiger(kachel: usize, saat: u32, windsee: &Windsee, [i, j]: [i32; 2]) -> Vec2 {
    let n = N as i32;
    let dk = TAU / LAENGEN[kachel];
    let (von, bis) = (TAU / GRENZEN[kachel], TAU / GRENZEN[kachel + 1]);
    let mitte = |i: i32| if i < n / 2 { i } else { i - n };
    let k = Vec2::new(mitte(i) as f32, mitte(j) as f32) * dk;
    let b = k.length();
    if b < von || b >= bis {
        return Vec2::ZERO;
    }
    // Zwei normalverteilte Zahlen nach Box und Muller.
    let z = |m| zufall(j * n + i, m, saat ^ (kachel as u32 * 7919));
    let r = (-2.0 * z(0).max(1e-7).ln()).sqrt();
    Vec2::from_angle(z(1) * TAU) * r * 0.5 * (energie(k, windsee) * dk * dk).sqrt()
}

/// Höhe der Wellen an diesen Plätzen von [`spektrum_bei`] in m, ohne das ganze
/// Spektrum zu rechnen. Hin- und zurücklaufender Anteil zählen zusammen.
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn hoehen_bei(kachel: usize, saat: u32, see: &Seewind, plaetze: &[usize]) -> Vec<f64> {
    let windsee = Windsee::aus(see);
    let n = N as i32;
    plaetze
        .iter()
        .map(|p| {
            let platz = [*p as i32 % n, *p as i32 / n];
            2.0 * f64::from(zeiger(kachel, saat, &windsee, platz).length())
        })
        .collect()
}

/// Startwerte einer Kachel zur Vorgabe des Winds, zeilenweise mit k = 0 am Anfang.
#[must_use]
pub fn spektrum(kachel: usize, saat: u32) -> Vec<Eintrag> {
    spektrum_bei(kachel, saat, &Seewind::default())
}

/// Wie [`spektrum`] bei diesem Seewind. Jeder Eintrag behält Wellenzahl, Phase und
/// Umläufe, nur seine Höhe folgt dem Wind.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
pub fn spektrum_bei(kachel: usize, saat: u32, see: &Seewind) -> Vec<Eintrag> {
    let windsee = Windsee::aus(see);
    let n = N as i32;
    let dk = TAU / LAENGEN[kachel];
    let mitte = |i: i32| if i < n / 2 { i } else { i - n };
    let anteil = |i: i32, j: i32| zeiger(kachel, saat, &windsee, [i, j]);
    (0..n * n)
        .map(|s| {
            let (i, j) = (s % n, s / n);
            let k = Vec2::new(mitte(i) as f32, mitte(j) as f32) * dk;
            let omega = (9.81 * k.length() * (1.0 + (k.length() / 370.0).powi(2))).sqrt();
            let her = anteil((n - i) % n, (n - j) % n);
            Eintrag {
                hin: anteil(i, j),
                her: Vec2::new(her.x, -her.y),
                k,
                umlaeufe: (omega / TAU * UMLAUF as f32 / TAKTE_PRO_SEKUNDE as f32).round() as u32,
                frei: 0,
            }
        })
        .collect()
}

/// Alle Kacheln hintereinander, wie die Karte sie liest.
#[must_use]
pub fn spektren(saat: u32, see: &Seewind, lange: &Lange) -> Vec<Eintrag> {
    (0..KACHELN as usize)
        .flat_map(|c| spektrum_bei(c, saat, see))
        .chain(spektrum_lang(lange, see))
        .collect()
}

#[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn spektrum_lang(lange: &Lange, see: &Seewind) -> Vec<Eintrag> {
    let n = N.cast_signed();
    let zeiger = lange.spektrum(see);
    let dk = (std::f64::consts::TAU / lange::KACHEL) as f32;
    let mitte = |i: i32| if i < n / 2 { i } else { i - n };
    let platz = |i: i32, j: i32| (j.rem_euclid(n) * n + i.rem_euclid(n)) as usize;
    let mut s: Vec<Eintrag> = (0..n * n)
        .map(|p| {
            let (i, j) = (p % n, p / n);
            let her = zeiger[platz(-i, -j)];
            Eintrag {
                hin: zeiger[platz(i, j)],
                her: Vec2::new(her.x, -her.y),
                k: Vec2::new(mitte(i) as f32, mitte(j) as f32) * dk,
                umlaeufe: 0,
                frei: 0,
            }
        })
        .collect();
    // Gegenläufige Plätze haben denselben Betrag und damit dasselbe Tempo.
    for ([i, j], umlaeufe) in lange.umlaeufe() {
        s[platz(i, j)].umlaeufe = umlaeufe;
        s[platz(-i, -j)].umlaeufe = umlaeufe;
    }
    s
}

/// Neigungsstreuung (mittleres Quadrat) der Wellen, die kürzer sind als die
/// feinste Kachel. Ergänzt die aufgelösten Wellen auf den Wert von Cox und Munk
/// bei schwachem Wind.
pub const FEINE_STREUUNG: f32 = 0.0035;

pub struct Wellen {
    pub hoehe: wgpu::TextureView,
    pub neigung: wgpu::TextureView,
    pub filter: wgpu::Sampler,
    zeilen: Rechner,
    spalten: Rechner,
    stufen: Rechner,
    /// Spektrum, von dem das Bild kommt, und das, zu dem es geht.
    start: [wgpu::Buffer; 2],
    /// Je Reihenfolge der beiden eine Gruppe, `vorn` nennt das alte.
    rechnen: [wgpu::BindGroup; 2],
    vorn: usize,
    verkleinern: [wgpu::BindGroup; 2],
}

fn stapel(g: &Geraet, name: &str) -> wgpu::Texture {
    use wgpu::TextureUsages as V;
    g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size: wgpu::Extent3d {
            width: N,
            height: N,
            depth_or_array_layers: LAGEN,
        },
        mip_level_count: STUFEN,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba16Float,
        usage: V::STORAGE_BINDING | V::TEXTURE_BINDING | V::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn stufe(t: &wgpu::Texture, stufe: u32) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_mip_level: stufe,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

fn layout(g: &Geraet, name: &str, arten: &[wgpu::BindingType]) -> wgpu::BindGroupLayout {
    let eintraege: Vec<_> = (0..)
        .zip(arten)
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: *ty,
            count: None,
        })
        .collect();
    g.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(name),
            entries: &eintraege,
        })
}

impl Wellen {
    #[must_use]
    pub fn neu(g: &Geraet, saat: u32, lange: &Lange) -> Self {
        let texturen = [
            stapel(g, "Windwellen Höhe"),
            stapel(g, "Windwellen Neigung"),
        ];
        let speicher = |read_only| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let ziel = wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: TextureFormat::Rgba16Float,
            view_dimension: wgpu::TextureViewDimension::D2Array,
        };
        let lesen = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let rechnen_l = layout(
            g,
            "Windwellen",
            &[speicher(true), speicher(false), ziel, ziel, speicher(true)],
        );
        let klein_l = layout(
            g,
            "Windwellen Stufen",
            &[lesen, lesen, ziel, ziel, ziel, ziel, ziel, ziel, ziel, ziel],
        );

        let werte = spektren(saat, &Seewind::default(), lange);
        let start = ["Spektrum A", "Spektrum B"].map(|name| {
            let puffer = g.speicher(name, size_of_val(&werte[..]) as u64);
            g.schreiben(&puffer, &werte);
            puffer
        });
        let zwischen = g.speicher("Windwellen Zwischenstand", u64::from(N * N * LAGEN) * 32);
        let voll = texturen.each_ref().map(|t| stufe(t, 0));
        let rechnen = [0, 1].map(|vorn: usize| {
            g.gruppe(
                "Windwellen",
                &rechnen_l,
                &[
                    start[vorn].as_entire_binding(),
                    zwischen.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&voll[0]),
                    wgpu::BindingResource::TextureView(&voll[1]),
                    start[1 - vorn].as_entire_binding(),
                ],
            )
        });
        let verkleinern = [0, 4].map(|von| {
            let sichten: Vec<_> = (von..von + 5)
                .flat_map(|s| texturen.each_ref().map(|t| stufe(t, s)))
                .collect();
            let teile: Vec<_> = sichten
                .iter()
                .map(wgpu::BindingResource::TextureView)
                .collect();
            g.gruppe("Windwellen Stufen", &klein_l, &teile)
        });
        let m = g.shader("Windwellen", &[include_str!("wellen.wgsl")]);
        let k = g.shader("Windwellen Stufen", &[include_str!("stufen.wgsl")]);
        let sicht = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        Self {
            hoehe: sicht(&texturen[0]),
            neigung: sicht(&texturen[1]),
            filter: g.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Windwellen"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            }),
            zeilen: Rechner::neu(g, &m, "zeilen", &[&rechnen_l]),
            spalten: Rechner::neu(g, &m, "spalten", &[&rechnen_l]),
            stufen: Rechner::neu(g, &k, "stufen", &[&klein_l]),
            start,
            rechnen,
            vorn: 0,
            verkleinern,
        }
    }

    /// Das neue Spektrum wird zum alten. `neu` folgt ihm, ohne Angabe bleibt es dabei.
    pub fn wechseln(&mut self, g: &Geraet, neu: Option<&[Eintrag]>) {
        self.vorn = 1 - self.vorn;
        if let Some(neu) = neu {
            g.schreiben(&self.start[1 - self.vorn], neu);
        }
    }

    /// Ersetzt altes und neues Spektrum.
    pub fn laden(&self, g: &Geraet, [alt, neu]: &[Vec<Eintrag>; 2]) {
        g.schreiben(&self.start[self.vorn], alt);
        g.schreiben(&self.start[1 - self.vorn], neu);
    }

    /// `anteil` 0 zeigt das alte Spektrum, 1 das neue.
    pub fn rechnen(&self, d: &mut wgpu::ComputePass<'_>, takt: u32, anteil: f32) {
        let g = [&self.rechnen[self.vorn]];
        let direkt = [takt, anteil.to_bits(), 0, 0];
        self.zeilen.starten(d, &g, direkt, [N, LAGEN, 1]);
        self.spalten.starten(d, &g, direkt, [N, LAGEN, 1]);
        self.stufen
            .starten(d, &[&self.verkleinern[0]], direkt, [8, 8, LAGEN]);
        self.stufen
            .starten(d, &[&self.verkleinern[1]], direkt, [1, 1, LAGEN]);
    }
}
