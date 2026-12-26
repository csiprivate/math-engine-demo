//! Brechende Wellen: Fronten verfolgen und Gischt werfen. Die Form der Welle
//! entsteht erst im Netz aus den Kennwerten, siehe `brecher_lesen.wgsl`.

use crate::{
    gischt::{Gischt, TROPFENPLATZ_WGSL},
    rechner::Rechner,
};
use glam::Vec2;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::Schritt;
use szene::{
    FELDER_WGSL, GEMEINSAM_WGSL, Szene,
    felder::{FERN_N, MASSE_WGSL, WASSER_N},
};

pub const BRECHER_LESEN_WGSL: &str = include_str!("brecher_lesen.wgsl");
/// Gehört zu [`BRECHER_LESEN_WGSL`], wo keine Textur dafür gebunden ist.
pub const WUERFEL_WGSL: &str = include_str!("wuerfel.wgsl");

/// Spalten entlang des Ufers, je 0,256 m.
const SPALTEN: u32 = 256;
/// Wellenfronten, die eine Spalte zugleich führt.
const PLAETZE: u32 = 8;

/// Verfolgt die Wellenfronten eines Wasserfelds.
pub struct Fronten {
    verfolgen: Rechner,
    glaetten: Rechner,
    verfolgen_gruppen: [wgpu::BindGroup; 2],
    glaetten_gruppen: [wgpu::BindGroup; 2],
    /// Kennwerte je Spalte und Platz.
    pub stand: [Textur; 2],
    /// Welcher Stand der jüngste ist.
    pub aktuell: usize,
    /// Geglättete Kennwerte, 1024 Spalten entlang x.
    pub glatt: Textur,
}

impl Fronten {
    #[must_use]
    pub fn neu(g: &Geraet, wasser: &Textur, sohle: &Textur) -> Self {
        let voll = TextureFormat::Rgba32Float;
        let stand = [0, 1].map(|_| Textur::feld(g, "Wellenfronten", SPALTEN, 2 * PLAETZE, voll));
        let glatt = Textur::feld(
            g,
            "Wellenfronten geglättet",
            WASSER_N,
            2 * PLAETZE + 1,
            voll,
        );
        let l = g.layout(
            "Wellenfronten",
            &[Art::Textur, Art::Textur, Art::Feld(voll), Art::Textur],
        );
        let fern = wasser.textur.width() == FERN_N;
        let m = g.shader(
            "Wellenfronten",
            &[
                &format!("const FERN = {fern};"),
                MASSE_WGSL,
                include_str!("brecher.wgsl"),
            ],
        );
        Self {
            verfolgen: Rechner::neu(g, &m, "verfolgen", &[&l]),
            glaetten: Rechner::neu(g, &m, "glaetten", &[&l]),
            verfolgen_gruppen: [0, 1].map(|i: usize| {
                g.gruppe(
                    "Wellenfronten",
                    &l,
                    &[
                        wasser.into(),
                        (&stand[i]).into(),
                        (&stand[1 - i]).into(),
                        sohle.into(),
                    ],
                )
            }),
            glaetten_gruppen: stand.each_ref().map(|s| {
                g.gruppe(
                    "Fronten glätten",
                    &l,
                    &[wasser.into(), s.into(), (&glatt).into(), sohle.into()],
                )
            }),
            stand,
            aktuell: 0,
            glatt,
        }
    }

    /// Rechnet 1/60 s. `mitte` ist die des Wasserfelds in m.
    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>, nr: Schritt, mitte: Vec2) {
        let i = self.aktuell;
        let [nr, ..] = saat(nr);
        let direkt = [nr, mitte.x.to_bits(), mitte.y.to_bits(), 0];
        self.verfolgen
            .starten(d, &[&self.verfolgen_gruppen[i]], direkt, [SPALTEN, 1, 1]);
        self.aktuell = 1 - i;
        self.glaetten.starten(
            d,
            &[&self.glaetten_gruppen[self.aktuell]],
            [0; 4],
            [WASSER_N / 64, PLAETZE + 1, 1],
        );
    }
}

/// Nur Saat für Zufallszahlen, der Überlauf stört nicht.
#[expect(clippy::cast_possible_truncation)]
fn saat(nr: Schritt) -> [u32; 4] {
    [nr.0 as u32, 0, 0, 0]
}

/// Wirft Gischt von den Fronten eines Wasserfelds, innen auch von Steinen.
pub struct Gischtquelle {
    von_fronten: Rechner,
    von_steinen: Option<Rechner>,
    werfen: wgpu::BindGroup,
}

impl Gischtquelle {
    #[must_use]
    pub fn neu(
        g: &Geraet,
        szene: &Szene,
        wasser: &Textur,
        fronten: &Fronten,
        gischt: &Gischt,
    ) -> Self {
        let l = g.layout(
            "Gischtquelle",
            &[Art::Textur, Art::Textur, Art::Schreiben, Art::Schreiben],
        );
        let fern = wasser.textur.width() == FERN_N;
        let m = g.shader(
            "Gischtquelle",
            &[
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                &format!("const FERN = {fern};"),
                TROPFENPLATZ_WGSL,
                WUERFEL_WGSL,
                BRECHER_LESEN_WGSL,
                include_str!("gischtquelle.wgsl"),
            ],
        );
        let layouts = [&l, &szene.felder.layout];
        Self {
            von_fronten: Rechner::neu(g, &m, "von_fronten", &layouts),
            von_steinen: (!fern).then(|| Rechner::neu(g, &m, "von_steinen", &layouts)),
            werfen: g.gruppe(
                "Gischtquelle",
                &l,
                &[
                    wasser.into(),
                    (&fronten.glatt).into(),
                    gischt.tropfen.as_entire_binding(),
                    gischt.kopf.as_entire_binding(),
                ],
            ),
        }
    }

    /// Rechnet 1/60 s. `auge_x` ist das x der Kamera.
    pub fn rechnen(&self, d: &mut wgpu::ComputePass<'_>, szene: &Szene, nr: Schritt, auge_x: f32) {
        let gruppen = [&self.werfen, &szene.felder.gruppe];
        let [nr, ..] = saat(nr);
        let saat = [nr, auge_x.to_bits(), 0, 0];
        self.von_fronten
            .starten(d, &gruppen, saat, [WASSER_N / 64, PLAETZE, 1]);
        if let Some(r) = &self.von_steinen {
            r.starten(d, &gruppen, saat, [WASSER_N / 8, WASSER_N / 8, 1]);
        }
    }
}
