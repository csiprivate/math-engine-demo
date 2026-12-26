//! Schaum: Entstehen an brechenden Wellen, Treiben mit dem Wasser, Zerfall.

use crate::{
    brecher::{BRECHER_LESEN_WGSL, WUERFEL_WGSL},
    eintauchen::EINSCHLAG_WGSL,
    rechner::Rechner,
};
use glam::Vec2;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use szene::felder::MASSE_WGSL;

/// Kantenlänge des Schaummusters in Bildpunkten.
const MUSTER_N: u32 = 1024;

pub struct Schaum {
    mitteln: Rechner,
    fuehren: Rechner,
    mitteln_gruppe: wgpu::BindGroup,
    lesen: wgpu::BindGroup,
    gruppen: [wgpu::BindGroup; 2],
    /// Verschiebung der beiden Musterlagen in m.
    pub muster: [Textur; 2],
    /// Dichte, Saum, Schwebstoff, Wirbel.
    pub stand: [Textur; 2],
    /// Tempo in m/s, mit dem der Schaum treibt.
    pub strom: Textur,
    /// Welcher Stand der jüngste ist.
    pub aktuell: usize,
    zellen: u32,
}

pub fn muster_backen(g: &Geraet) -> wgpu::TextureView {
    let stufen = MUSTER_N.ilog2() + 1;
    let t = g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Schaummuster"),
        size: wgpu::Extent3d {
            width: MUSTER_N,
            height: MUSTER_N,
            depth_or_array_layers: 1,
        },
        mip_level_count: stufen,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let layout = g.layout(
        "Schaummuster",
        &[Art::Textur, Art::Feld(TextureFormat::Rgba8Unorm)],
    );
    let m = g.shader("Schaummuster", &[include_str!("schaumnetz.wgsl")]);
    let backen = Rechner::neu(g, &m, "backen", &[&layout]);
    let verkleinern = Rechner::neu(g, &m, "verkleinern", &[&layout]);
    let leer = Textur::feld(g, "Leer", 1, 1, TextureFormat::Rgba8Unorm);
    let stufe = |i| {
        t.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: i,
            mip_level_count: Some(1),
            ..Default::default()
        })
    };
    let mut b = g.device.create_command_encoder(&Default::default());
    let mut d = b.begin_compute_pass(&Default::default());
    for i in 0..stufen {
        let ziel = stufe(i);
        let quelle = if i == 0 { None } else { Some(stufe(i - 1)) };
        let gruppe = g.gruppe(
            "Schaummuster",
            &layout,
            &[
                wgpu::BindingResource::TextureView(quelle.as_ref().unwrap_or(&leer.sicht)),
                wgpu::BindingResource::TextureView(&ziel),
            ],
        );
        let n = (MUSTER_N >> i).div_ceil(8);
        let r = if i == 0 { &backen } else { &verkleinern };
        r.starten(&mut d, &[&gruppe], [0; 4], [n, n, 1]);
    }
    drop(d);
    g.sofort_einreichen([b.finish()]);
    t.create_view(&Default::default())
}

/// Felder, aus denen und in die ein Schaum rechnet.
pub struct Quellen<'a> {
    pub wasser: &'a Textur,
    pub sohle: &'a Textur,
    pub schaum: &'a Textur,
    pub einschlaege: &'a wgpu::Buffer,
}

impl Schaum {
    #[must_use]
    pub fn neu(g: &Geraet, q: &Quellen<'_>, fronten: &Textur) -> Self {
        let zellen = q.wasser.textur.width();
        let halb = TextureFormat::Rgba16Float;
        let paar = |name, format| [0, 1].map(|_| Textur::feld(g, name, zellen, zellen, format));
        let stand = paar("Schaumstand", halb);
        // Halbe Genauigkeit gäbe Stufen von 2 bis 4 mm, so gross wie die Blasen.
        let voll = TextureFormat::Rgba32Float;
        let muster = paar("Schaumverschiebung", voll);
        let strom = Textur::feld(g, "Mittlere Strömung", zellen / 8, zellen / 8, halb);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Schaum"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let wasser_l = g.layout(
            "Schaum Wasser",
            &[Art::Textur, Art::Filter, Art::Feld(halb)],
        );
        // `fuehren` liest die mittlere Strömung, die `mitteln` schreibt. Beide
        // Zugriffe in einer Gruppe verbietet wgpu.
        let lesen_l = g.layout(
            "Schaum lesen",
            &[
                Art::Textur,
                Art::Filter,
                Art::Textur,
                Art::Textur,
                Art::Lesen,
            ],
        );
        let eigen_l = g.layout(
            "Schaum",
            &[
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Feld(halb),
                Art::Feld(voll),
                Art::Feld(halb),
            ],
        );
        let m = g.shader(
            "Schaum",
            &[
                MASSE_WGSL,
                WUERFEL_WGSL,
                BRECHER_LESEN_WGSL,
                EINSCHLAG_WGSL,
                include_str!("schaum.wgsl"),
            ],
        );
        let filter_r = || wgpu::BindingResource::Sampler(&filter);
        let gruppen = [0, 1].map(|i: usize| {
            g.gruppe(
                "Schaum",
                &eigen_l,
                &[
                    (&strom).into(),
                    (&stand[i]).into(),
                    (&muster[i]).into(),
                    (&stand[1 - i]).into(),
                    (&muster[1 - i]).into(),
                    q.schaum.into(),
                ],
            )
        });
        Self {
            mitteln: Rechner::neu(g, &m, "mitteln", &[&wasser_l]),
            fuehren: Rechner::neu(g, &m, "fuehren", &[&lesen_l, &eigen_l]),
            mitteln_gruppe: g.gruppe(
                "Schaum Wasser",
                &wasser_l,
                &[q.wasser.into(), filter_r(), (&strom).into()],
            ),
            lesen: g.gruppe(
                "Schaum lesen",
                &lesen_l,
                &[
                    q.wasser.into(),
                    filter_r(),
                    fronten.into(),
                    q.sohle.into(),
                    q.einschlaege.as_entire_binding(),
                ],
            ),
            gruppen,
            stand,
            muster,
            strom,
            aktuell: 0,
            zellen,
        }
    }

    /// Rechnet 1/60 s. `takt` zählt die Teilschritte des Lösers, `mitte` ist die des Felds in m.
    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>, takt: u32, mitte: Vec2) {
        let n = self.zellen / 8;
        self.mitteln
            .starten(d, &[&self.mitteln_gruppe], [0; 4], [n / 8, n / 8, 1]);
        self.fuehren.starten(
            d,
            &[&self.lesen, &self.gruppen[self.aktuell]],
            [takt, mitte.x.to_bits(), mitte.y.to_bits(), 0],
            [n, n, 1],
        );
        self.aktuell = 1 - self.aktuell;
    }
}
