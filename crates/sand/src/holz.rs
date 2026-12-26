//! Brett und Stock im Bild. Führung und Lage rechnet das Nahfeld, siehe
//! `geraet.wgsl`.

use crate::rechnen::Kern;
use grafik::{Art, Geraet, wgpu};
use szene::{FELDER_WGSL, GEMEINSAM_WGSL, Szene, flaeche};

/// Ecken: sechs Seiten zu 48 × 10 Feldern, beim Stock 64 Ringe zu 12.
const BRETT: u32 = 6 * 48 * 10 * 6;
const STOCK: u32 = 64 * 12 * 6;

pub struct Holz {
    stellen: Kern,
    bild: [grafik::Zeichenpipeline; 2],
    tiefe: [grafik::Zeichenpipeline; 2],
    stellen_gruppe: wgpu::BindGroup,
    zeigen_gruppe: wgpu::BindGroup,
}

impl Holz {
    pub fn neu(g: &Geraet, szene: &Szene, zustand: &wgpu::Buffer) -> Self {
        let lagen = g.speicher("Lage von Brett und Stock", 2 * 4 * 16);
        let stellen = g.layout("Holz stellen", &[Art::Schreiben, Art::Lesen]);
        let zeigen = g.layout("Holz zeigen", &[Art::Lesen]);
        let m = g.shader(
            "Holz",
            &[
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                include_str!("zone.wgsl"),
                include_str!("holz.wgsl"),
            ],
        );
        let (b, f) = (&szene.bild_layout, &szene.felder.layout);
        let l = [b, f, &zeigen];
        Self {
            stellen: Kern::neu(g, &m, "stellen", &[b, f, &stellen]),
            bild: ["brett_ecken", "stock_ecken"]
                .map(|e| flaeche::pipeline(g, &m, e, Some("holz_farbe"), &l)),
            tiefe: ["brett_schatten", "stock_schatten"]
                .map(|e| flaeche::pipeline(g, &m, e, None, &l)),
            stellen_gruppe: g.gruppe(
                "Holz stellen",
                &stellen,
                &[lagen.as_entire_binding(), zustand.as_entire_binding()],
            ),
            zeigen_gruppe: g.gruppe("Holz zeigen", &zeigen, &[lagen.as_entire_binding()]),
        }
    }

    pub fn vorbereiten(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder) {
        self.stellen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[
                &szene.bild_gruppe,
                &szene.felder.gruppe,
                &self.stellen_gruppe,
            ],
            [0; 8],
            [1, 1],
        );
    }

    /// Setzt Bilddaten und Felder in den Gruppen 0 und 1 voraus. Ohne `stufe` ins
    /// Bild, sonst in diese Schattenstufe.
    pub fn zeichnen(&self, d: &mut wgpu::RenderPass<'_>, stufe: Option<u32>) {
        let bahnen = if stufe.is_some() {
            &self.tiefe
        } else {
            &self.bild
        };
        for (bahn, ecken) in bahnen.iter().zip([BRETT, STOCK]) {
            d.set_pipeline(bahn);
            d.set_bind_group(2, &self.zeigen_gruppe, &[]);
            d.set_immediates(0, bytemuck::cast_slice(&[stufe.unwrap_or(0), 0, 0, 0]));
            d.draw(0..ecken, 0..1);
        }
    }
}
