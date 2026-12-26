//! Fallender und wegspritzender Boden als Partikel. Rein optisch, die Menge
//! bucht allein das Nahfeld.

use crate::{
    grob::Grob,
    rechnen::{Kern, gruppen},
};
use glam::Vec4;
use grafik::{Art, Geraet, wgpu};
use stoffe::ERDTON_WGSL;
use szene::{FELDER_WGSL, GEMEINSAM_WGSL, Szene, flaeche};

/// Wie im Shader: 4608 für den Schwall, viermal 1024 für Spritzer.
const ZAHL: u32 = 8704;

pub struct Koerner {
    fliegen: Kern,
    bild: grafik::Zeichenpipeline,
    rechnen_gruppe: wgpu::BindGroup,
    bild_gruppe: wgpu::BindGroup,
}

impl Koerner {
    pub fn neu(g: &Geraet, szene: &Szene, grob: &Grob, zustand: &wgpu::Buffer) -> Self {
        let koerner = g.speicher("Fliegende Körner", u64::from(ZAHL) * 48);
        let rechnen = g.layout(
            "Körner fliegen",
            &[Art::Schreiben, Art::Lesen, Art::Uniform, Art::Textur],
        );
        let zeigen = g.layout("Körner zeigen", &[Art::Lesen]);
        let ton = g.uniform::<Vec4>("Sandton");
        g.schreiben(&ton, &[crate::aussehen::sandton(szene)]);
        let m = g.shader(
            "Körner",
            &[
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                include_str!("zone.wgsl"),
                ERDTON_WGSL,
                landbild::ERDBODEN_WGSL,
                include_str!("koerner.wgsl"),
            ],
        );
        let (b, f) = (&szene.bild_layout, &szene.felder.layout);
        Self {
            fliegen: Kern::neu(g, &m, "fliegen", &[b, f, &rechnen]),
            bild: flaeche::pipeline(g, &m, "korn_ecken", Some("korn_farbe"), &[b, f, &zeigen]),
            rechnen_gruppe: g.gruppe(
                "Körner fliegen",
                &rechnen,
                &[
                    koerner.as_entire_binding(),
                    zustand.as_entire_binding(),
                    ton.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&grob.erde.sicht),
                ],
            ),
            bild_gruppe: g.gruppe("Körner zeigen", &zeigen, &[koerner.as_entire_binding()]),
        }
    }

    pub fn vorbereiten(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder) {
        self.fliegen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[
                &szene.bild_gruppe,
                &szene.felder.gruppe,
                &self.rechnen_gruppe,
            ],
            [0; 8],
            [gruppen(ZAHL, 64), 1],
        );
    }

    /// Setzt Bilddaten und Felder in den Gruppen 0 und 1 voraus.
    pub fn zeichnen(&self, d: &mut wgpu::RenderPass<'_>) {
        d.set_pipeline(&self.bild);
        d.set_bind_group(2, &self.bild_gruppe, &[]);
        d.draw(0..6, 0..ZAHL);
    }
}
