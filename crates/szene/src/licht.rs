//! Lichtwerte, die alle Shader lesen können. Der Baustein Licht füllt sie.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::Vec4;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureUsages};

use crate::{
    bild::{SCHATTEN_STUFEN, TIEFE_FORMAT},
    lampen::Lampenknoten,
    lichtraum::{Lichtraum, Raumlage, packen},
};

/// Breite und Höhe der Himmelsansicht.
pub const HIMMEL_GROESSE: [u32; 2] = [256, 128];
/// Kante des Umgebungswürfels, dazu Rauheitsstufen bis 4 × 4.
pub const UMGEBUNG_N: u32 = 128;
pub const UMGEBUNG_STUFEN: u32 = 6;
pub const SCHATTEN_N: u32 = 2048;
/// Zellen zu 16 m, wie in `licht.wgsl`.
pub const WOLKENSCHATTEN_N: u32 = 1024;

/// Zellen des Kronenlichts zu 2 m je Achse und Schichten in die Höhe.
pub const KRONEN_N: u32 = 128;
pub const KRONEN_HOCH: u32 = 8;

/// Lichtzugriff als Gruppe 2. Setzt `gemeinsam.wgsl` voraus.
pub const LICHT_WGSL: &str = concat!(
    include_str!("licht.wgsl"),
    include_str!("regenschleier.wgsl")
);

/// Entspricht `LichtDaten` in `licht.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct LichtDaten {
    /// Beleuchtungsstärke der Sonne am Boden in lx je Farbkanal, w Faktor der
    /// Belichtung: gespeicherte Helligkeit = cd/m² × w.
    pub sonne: Vec4,
    /// Einstrahlung des Himmels ohne Sonne als neun Kugelfunktionen, bereits
    /// mit dem Kosinus gefaltet, in lx.
    pub himmel_sh: [Vec4; 9],
    /// Weg der Luft xz in m, z ist 1, wenn Haufenwolken Schatten werfen.
    pub wolken: Vec4,
    /// Fenster des Kronenlichts: Ecke xz in m, Kehrwert der Kante, Höhe. Null ohne Bäume.
    pub kronen: Vec4,
}

pub struct LichtBindung {
    pub daten: wgpu::Buffer,
    /// Leuchtdichte des Himmels ohne Sonnenscheibe in cd/m² × Belichtung.
    pub himmel: Textur,
    /// Vorgefilterte Umgebung, Stufe = Rauheit × (Stufen - 1).
    pub umgebung: wgpu::Texture,
    /// Eine Tiefenkarte je Schattenstufe.
    pub schatten: wgpu::Texture,
    /// Sonnenlicht unter den Haufenwolken, siehe `wolken_sonne` in `licht.wgsl`.
    pub wolken: Textur,
    /// Offener Himmel unter Bäumen, `Rgba16Float`: Richtung xyz und Mittel. Dazu der Boden
    /// je Säule in m. Siehe `kronenlicht_bei` in `licht.wgsl`.
    pub kronen: wgpu::Texture,
    pub kronenboden: wgpu::Texture,
    /// Baum der Flammen und Laternen, siehe [`crate::lampen`]. Vorne steht die Zahl.
    lampen: wgpu::Buffer,
    /// Hohlräume, siehe [`crate::hohlraum`]. Vorne steht die Zahl.
    raeume: wgpu::Buffer,
    /// Was zuletzt hineinging. Fahren die Räume nur, bleiben ihre Raster stehen.
    darin: Vec<Arc<Lichtraum>>,
    /// Umgebung, Schatten, Kronen, Kronenboden
    sichten: [wgpu::TextureView; 4],
    abtaster: [wgpu::Sampler; 2],
    pub layout: wgpu::BindGroupLayout,
    pub gruppe: wgpu::BindGroup,
}

pub(crate) fn layout(g: &Geraet) -> wgpu::BindGroupLayout {
    g.layout(
        "Licht",
        &[
            Art::Uniform,
            Art::Textur,
            Art::Wuerfel,
            Art::TiefeStapel,
            Art::Filter,
            Art::Vergleich,
            Art::Textur,
            Art::TexturRaum,
            Art::Textur,
            Art::Lesen,
            Art::Lesen,
        ],
    )
}

impl LichtBindung {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        let daten = g.uniform::<LichtDaten>("Lichtdaten");
        let halb = wgpu::TextureFormat::Rgba16Float;
        let himmel = Textur::feld(g, "Himmel", HIMMEL_GROESSE[0], HIMMEL_GROESSE[1], halb);
        let umgebung = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Umgebung"),
            size: wgpu::Extent3d {
                width: UMGEBUNG_N,
                height: UMGEBUNG_N,
                depth_or_array_layers: 6,
            },
            mip_level_count: UMGEBUNG_STUFEN,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: halb,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let schatten = Textur::neu(
            g,
            "Schattenkarten",
            [
                SCHATTEN_N,
                SCHATTEN_N,
                u32::try_from(SCHATTEN_STUFEN).unwrap_or(1),
            ],
            TIEFE_FORMAT,
            TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST,
        )
        .textur;
        let r8 = wgpu::TextureFormat::R8Unorm;
        let wolken = Textur::feld(g, "Wolkenschatten", WOLKENSCHATTEN_N, WOLKENSCHATTEN_N, r8);
        let bild = |name, tief, dimension, format| {
            g.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(name),
                size: wgpu::Extent3d {
                    width: KRONEN_N,
                    height: if tief == 1 { KRONEN_N } else { KRONEN_HOCH },
                    depth_or_array_layers: tief,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension,
                format,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let kronen = bild(
            "Kronenlicht",
            KRONEN_N,
            wgpu::TextureDimension::D3,
            wgpu::TextureFormat::Rgba16Float,
        );
        let kronenboden = bild(
            "Boden unter Kronen",
            1,
            wgpu::TextureDimension::D2,
            wgpu::TextureFormat::R32Float,
        );
        let linear = wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        };
        let filter = g.device.create_sampler(&linear);
        let vergleich = g.device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::GreaterEqual),
            ..linear
        });
        let layout = layout(g);
        let wuerfel = umgebung.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let stapel = schatten.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let lampen = g.speicher("Lampen", lampenplatz(1));
        let raeume = g.speicher("Lichträume", 16);
        let sichten = [
            wuerfel,
            stapel,
            kronen.create_view(&Default::default()),
            kronenboden.create_view(&Default::default()),
        ];
        let abtaster = [filter, vergleich];
        let gruppe = gruppe(
            g,
            &layout,
            &daten,
            &himmel,
            &wolken,
            [&lampen, &raeume],
            &sichten,
            &abtaster,
        );
        Self {
            daten,
            himmel,
            umgebung,
            schatten,
            wolken,
            kronen,
            kronenboden,
            lampen,
            raeume,
            darin: Vec::new(),
            sichten,
            abtaster,
            layout,
            gruppe,
        }
    }

    fn binden(&mut self, g: &Geraet) {
        self.gruppe = gruppe(
            g,
            &self.layout,
            &self.daten,
            &self.himmel,
            &self.wolken,
            [&self.lampen, &self.raeume],
            &self.sichten,
            &self.abtaster,
        );
    }

    pub(crate) fn raeume_schreiben(&mut self, g: &Geraet, raeume: &[Raumlage]) {
        if raeume.is_empty() && self.darin.is_empty() {
            return;
        }
        let gleich = raeume.len() == self.darin.len()
            && raeume
                .iter()
                .zip(&self.darin)
                .all(|(r, alt)| Arc::ptr_eq(&r.raum, alt));
        let alles = packen(raeume, !gleich);
        let platz = size_of_val(&*alles) as u64;
        if platz > self.raeume.size() {
            self.raeume = g.speicher("Lichträume", platz.next_power_of_two());
            self.binden(g);
        }
        g.schreiben(&self.raeume, &alles);
        if !gleich {
            self.darin = raeume.iter().map(|r| Arc::clone(&r.raum)).collect();
        }
    }

    pub(crate) fn lampen_schreiben(&mut self, g: &Geraet, [vorn, hinten]: [&[Lampenknoten]; 2]) {
        let zahl = vorn.len() + hinten.len();
        if lampenplatz(zahl) > self.lampen.size() {
            self.lampen = g.speicher("Lampen", lampenplatz(zahl));
            self.binden(g);
        }
        let zahl = u32::try_from(zahl).expect("so viele Lichter fasst kein Speicher");
        g.schreiben(&self.lampen, &[zahl, 0, 0, 0]);
        g.schreiben_ab(&self.lampen, LAMPEN_KOPF, vorn);
        let ab = LAMPEN_KOPF + size_of_val(vorn) as u64;
        g.schreiben_ab(&self.lampen, ab, hinten);
    }
}

const LAMPEN_KOPF: u64 = 16;

fn lampenplatz(zahl: usize) -> u64 {
    LAMPEN_KOPF + (zahl.next_power_of_two() * size_of::<Lampenknoten>()) as u64
}

#[expect(clippy::too_many_arguments)]
fn gruppe(
    g: &Geraet,
    layout: &wgpu::BindGroupLayout,
    daten: &wgpu::Buffer,
    himmel: &Textur,
    wolken: &Textur,
    [lampen, raeume]: [&wgpu::Buffer; 2],
    [wuerfel, stapel, kronen, kronenboden]: &[wgpu::TextureView; 4],
    [filter, vergleich]: &[wgpu::Sampler; 2],
) -> wgpu::BindGroup {
    g.gruppe(
        "Licht",
        layout,
        &[
            daten.as_entire_binding(),
            himmel.into(),
            wgpu::BindingResource::TextureView(wuerfel),
            wgpu::BindingResource::TextureView(stapel),
            wgpu::BindingResource::Sampler(filter),
            wgpu::BindingResource::Sampler(vergleich),
            wolken.into(),
            wgpu::BindingResource::TextureView(kronen),
            wgpu::BindingResource::TextureView(kronenboden),
            lampen.as_entire_binding(),
            raeume.as_entire_binding(),
        ],
    )
}
