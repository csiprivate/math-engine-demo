//! Netz der Wasserfläche und sein Zeichendurchlauf.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4Swizzles};
use grafik::{Geraet, wgpu};
use szene::{BildDaten, BildPuffer, Bildziele, TIEFE_FORMAT};

use crate::lange::Stau;

const SEKTOREN: u32 = 576;
/// Ringe eines Blocks
const BLOCK: usize = 8;
/// Reichweite in m. Der Horizont liegt bei 1,7 m Augenhöhe in 4,7 km.
const WEITE: f32 = 9000.0;
/// Von einem Berg sieht man weiter. Aus 600 m Höhe liegt der Horizont in 87 km.
const WEITE_INSEL: f32 = 90_000.0;

/// Entspricht `Netz` in `ort.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct NetzDaten {
    mitte: Vec2,
    winkel: f32,
    schritt: f32,
    sektoren: u32,
    takt: u32,
    ringe: u32,
    rauh: f32,
    see: glam::Vec4,
    stau: Stau,
}

/// Wie ein Durchlauf mit Tiefe und Hintergrund umgeht.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Einsatz {
    /// Verdeckt, was dahinter liegt. Schreibt nur Ruhelage und Tiefe.
    Lage,
    /// Farbe der Fläche über das ganze Bild, mit der Tiefe aus [`Self::Lage`].
    Flaeche,
    /// Über das ganze Bild, ohne Tiefenvergleich.
    Vollbild,
    /// Über das ganze Bild auf dem, was schon dasteht. Was dahinter liegt, bleibt weg.
    Film,
    /// Durchscheinend, mit Tiefenvergleich.
    Haut,
    /// Durchscheinend vor allem anderen.
    Linse,
    /// Wasser im Schiff. Verdeckt, was dahinter liegt, die Bewegung bleibt die des Rumpfs.
    Innen,
}

pub struct Netz {
    pub daten: wgpu::Buffer,
    pub ringe: wgpu::Buffer,
    ecken: wgpu::Buffer,
    zahl: u32,
    ring_zahl: u32,
    radien: Vec<f32>,
}

/// Erste Ecke des Blocks, der bis `ab` m oder weiter reicht.
fn erster(radien: &[f32], ab: f32) -> u32 {
    let naeher = radien.partition_point(|r| *r < ab).saturating_sub(1);
    #[expect(clippy::cast_possible_truncation)]
    let block = (naeher / BLOCK) as u32;
    block * BLOCK as u32 * SEKTOREN * 6
}

/// Abstände der Ringe. Zwischen 5 und 60 m, wo die Brandung liegt, wachsen sie
/// so langsam, dass eine Wellenfront viele Ringe trifft.
fn ringe(weite: f32) -> Vec<f32> {
    // Der Ring bei 0 schliesst die Mitte, sonst steht beim Schwimmen ein Loch
    // unter dem Spieler.
    let mut r = vec![0.0, 0.05_f32];
    while let Some(&letzter) = r.last()
        && letzter < weite
    {
        let fern = ((letzter - 45.0) / 400.0).clamp(0.0, 1.0);
        let schritt = (letzter * (0.0043 + 0.03 * fern)).max(0.024);
        r.push(letzter + schritt);
    }
    r
}

/// Winkelbereich um die Hochachse, den das Bild zeigt: Mitte und Breite.
fn blickbereich(proj_sicht: &Mat4, invers: &Mat4, auge: Vec3) -> (f32, f32) {
    let voll = std::f32::consts::TAU;
    let unten = *proj_sicht * (auge - Vec3::Y).extend(1.0);
    if unten.w > 0.0 && unten.xy().abs().max_element() < unten.w * 1.1 {
        return (0.0, voll);
    }
    let strahl = |x: f32, y: f32| {
        let p = *invers * glam::Vec4::new(x, y, 0.5, 1.0);
        p.xyz() / p.w - auge
    };
    let vor = strahl(0.0, 0.0);
    let mitte = vor.x.atan2(-vor.z);
    let mut halb = 0.0_f32;
    for i in 0..=16_u8 {
        let s = f32::from(i) / 8.0 - 1.0;
        for (x, y) in [(s, -1.0), (s, 1.0), (-1.0, s), (1.0, s)] {
            let r = strahl(x, y);
            let mut a = r.x.atan2(-r.z) - mitte;
            a -= voll * (a / voll).round();
            halb = halb.max(a.abs());
        }
    }
    (mitte, (2.0 * halb + 0.16).min(voll))
}

/// Mischt die Farbe wie üblich. In Alpha bleibt stehen, wie viel vom Bild dahinter
/// noch zu sehen ist. Danach richtet sich die Glättung beim Hochrechnen.
pub(crate) const DURCHSICHTIG: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING.color,
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

impl Netz {
    #[must_use]
    pub fn neu(g: &Geraet, insel: bool) -> Self {
        let radien = ringe(if insel { WEITE_INSEL } else { WEITE });
        let ring_zahl = u32::try_from(radien.len()).unwrap_or(0);
        let ringe = g.speicher("Wassernetz Ringe", size_of_val(&radien[..]) as u64);
        g.schreiben(&ringe, &radien);

        // Kleine Blöcke, damit benachbarte Dreiecke ihre Ecken teilen. Die nahen
        // Ringe kommen zuerst, fernes Wasser scheitert dann am Tiefenvergleich.
        let breit = SEKTOREN + 1;
        let mut ecken = Vec::with_capacity((ring_zahl * SEKTOREN * 6) as usize);
        for block in (0..ring_zahl - 1).step_by(BLOCK) {
            for spalte in (0..SEKTOREN).step_by(8) {
                for i in block..(block + BLOCK as u32).min(ring_zahl - 1) {
                    for j in spalte..spalte + 8 {
                        let a = i * breit + j;
                        ecken.extend([a, a + 1, a + breit, a + breit, a + 1, a + breit + 1]);
                    }
                }
            }
        }
        let puffer = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Wassernetz Ecken"),
            size: size_of_val(&ecken[..]) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        g.schreiben(&puffer, &ecken);
        Self {
            daten: g.uniform::<NetzDaten>("Wassernetz"),
            ringe,
            ecken: puffer,
            zahl: u32::try_from(ecken.len()).unwrap_or(0),
            ring_zahl,
            radien,
        }
    }

    /// `seitlich` ist der Winkel, um den das Netz auf jeder Seite über das Bild
    /// hinausreicht. Wellen schieben Netzpunkte zur Seite, ohne Zugabe klaffte dort der
    /// Grund. Nahe der Fläche muss es ringsum reichen.
    pub fn ausrichten(
        &self,
        g: &Geraet,
        bild: &BildDaten,
        takt: u32,
        seitlich: f32,
        rauh: f32,
        (see, stau): (glam::Vec4, Stau),
    ) {
        let auge = bild.auge_zeit.xyz();
        let voll = std::f32::consts::TAU;
        let (mitte, breite) = if seitlich >= 0.5 * voll {
            (0.0, voll)
        } else {
            let (mitte, breite) = blickbereich(&bild.proj_sicht, &bild.proj_sicht_invers, auge);
            (mitte, (breite + 2.0 * seitlich).min(voll))
        };
        #[expect(clippy::cast_precision_loss)]
        let schritt = breite / SEKTOREN as f32;
        // Auf ganze Sektoren gerastet, damit die Ecken beim Umsehen liegen bleiben.
        let winkel = ((mitte - 0.5 * breite) / schritt).floor() * schritt;
        g.schreiben(
            &self.daten,
            &[NetzDaten {
                mitte: auge.xz(),
                winkel,
                schritt,
                sektoren: SEKTOREN,
                takt,
                ringe: self.ring_zahl,
                rauh,
                see,
                stau,
            }],
        );
    }

    #[must_use]
    pub fn pipeline(
        g: &Geraet,
        modul: &wgpu::ShaderModule,
        layouts: &[&wgpu::BindGroupLayout],
        [ecken, farbe]: [&str; 2],
        einsatz: Einsatz,
    ) -> grafik::Zeichenpipeline {
        let layouts: Vec<_> = layouts.iter().map(|l| Some(*l)).collect();
        let layout = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Wasserfläche"),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            });
        let mut ziele: [Option<wgpu::ColorTargetState>; 2] =
            [Bildziele::HELL, BildPuffer::FORMATE[3]].map(|f| Some(f.into()));
        if einsatz != Einsatz::Flaeche
            && let Some(bewegung) = &mut ziele[1]
        {
            bewegung.write_mask = wgpu::ColorWrites::empty();
        }
        if matches!(einsatz, Einsatz::Haut | Einsatz::Linse)
            && let Some(hell) = &mut ziele[0]
        {
            hell.blend = Some(DURCHSICHTIG);
        }
        let ziele: &[_] = if einsatz == Einsatz::Lage {
            &[Some(Bildziele::WASSER_RUHE.into())]
        } else {
            &ziele
        };
        g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Wasserfläche"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: modul,
                entry_point: Some(ecken),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TIEFE_FORMAT,
                depth_write_enabled: Some(matches!(
                    einsatz,
                    Einsatz::Lage | Einsatz::Flaeche | Einsatz::Innen
                )),
                depth_compare: Some(match einsatz {
                    Einsatz::Lage | Einsatz::Haut | Einsatz::Innen => {
                        wgpu::CompareFunction::Greater
                    }
                    Einsatz::Film => wgpu::CompareFunction::GreaterEqual,
                    _ => wgpu::CompareFunction::Always,
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: modul,
                entry_point: Some(farbe),
                compilation_options: Default::default(),
                targets: ziele,
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Lässt die Ringe weg, die ganz näher liegen als `ab` m.
    pub fn zeichnen(&self, d: &mut wgpu::RenderPass<'_>, ab: f32) {
        d.set_index_buffer(self.ecken.slice(..), wgpu::IndexFormat::Uint32);
        d.draw_indexed(erster(&self.radien, ab)..self.zahl, 0, 0..1);
    }
}
