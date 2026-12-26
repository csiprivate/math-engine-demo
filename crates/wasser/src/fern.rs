//! Wasser ausserhalb des Gebiets: derselbe Seegang über demselben Strand, aber
//! ohne Steine, mit doppelt so grossen Zellen und halb so vielen Zeitschritten.
//!
//! Würde sich stattdessen das Feld von innen fortsetzen, stünden draussen die
//! Löcher und Wellenschatten von Felsen, die es dort nicht gibt.

use crate::{
    brecher::Fronten,
    eintauchen,
    loeser::{Einstellung, Loeser, Untergrund},
    rechner::Rechner,
    schaum::{Quellen, Schaum},
    seegang::Seegang,
};
use glam::Vec2;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::Schritt;
use szene::{
    Szene,
    felder::{FERN_N, GEBIET, MASSE_WGSL, abtasten},
};

/// Bereitet aus dem Stand eines Lösers die Fläche fürs Bild auf.
pub struct Flaeche {
    pub spiegel: [Textur; 2],
    pub gefaelle: Textur,
    aufbereiten: Rechner,
    gruppen: [wgpu::BindGroup; 2],
    /// Welcher `spiegel` zum laufenden Bild gehört.
    pub aktuell: usize,
    n: u32,
}

impl Flaeche {
    pub fn neu(g: &Geraet, wasser: &Textur, sohle: &Textur) -> Self {
        let n = wasser.textur.width();
        let voll = TextureFormat::Rgba32Float;
        let halb = TextureFormat::Rgba16Float;
        let spiegel =
            ["Wasserfläche A", "Wasserfläche B"].map(|name| Textur::feld(g, name, n, n, voll));
        let gefaelle = Textur::feld(g, "Wassergefälle", n, n, halb);
        let l = g.layout(
            "Wasserfläche",
            &[
                Art::Textur,
                Art::Textur,
                Art::Feld(voll),
                Art::Feld(halb),
                Art::Textur,
            ],
        );
        let m = g.shader("Wasserfläche", &[MASSE_WGSL, include_str!("flaeche.wgsl")]);
        let gruppen = [0, 1].map(|i: usize| {
            g.gruppe(
                "Wasserfläche",
                &l,
                &[
                    wasser.into(),
                    (&spiegel[1 - i]).into(),
                    (&spiegel[i]).into(),
                    (&gefaelle).into(),
                    sohle.into(),
                ],
            )
        });
        Self {
            aufbereiten: Rechner::neu(g, &m, "aufbereiten", &[&l]),
            spiegel,
            gefaelle,
            gruppen,
            aktuell: 0,
            n,
        }
    }

    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>) {
        self.aktuell = 1 - self.aktuell;
        let n = self.n / 16;
        self.aufbereiten
            .starten(d, &[&self.gruppen[self.aktuell]], [0; 4], [n, n, 1]);
    }

    pub fn jetzt(&self) -> &Textur {
        &self.spiegel[self.aktuell]
    }
}

pub struct Fern {
    pub loeser: Loeser,
    pub fronten: Fronten,
    pub schaum: Schaum,
    pub flaeche: Flaeche,
}

fn schreiben(g: &Geraet, t: &Textur, bytes_je_zelle: u32, werte: &[f32]) {
    g.textur_schreiben(
        t.textur.as_image_copy(),
        bytemuck::cast_slice(werte),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(t.textur.width() * bytes_je_zelle),
            rows_per_image: None,
        },
        t.textur.size(),
    );
}

impl Fern {
    pub fn neu(g: &Geraet, szene: &Szene, seegang: &Seegang, manning: f32) -> Self {
        let n = 2 * FERN_N;
        let zahl = (n * n) as usize;
        let einzel = TextureFormat::R32Float;
        // Der Strand, wie er ohne Spieler liegt. Gruben im Gebiet sollen sich
        // draussen ebenso wenig wiederholen wie dessen Steine.
        let grund = Textur::feld(g, "Strand fern", n, n, einzel);
        let hoehen = abtasten(n, GEBIET, |p| szene.bucht.sandhoehe(p));
        schreiben(g, &grund, 4, &hoehen);
        let sand = Textur::feld(g, "Sand fern", n, n, einzel);
        let feuchte = Textur::feld(g, "Feuchte fern", n, n, einzel);
        schreiben(g, &sand, 4, &vec![0.0; zahl]);
        schreiben(g, &feuchte, 4, &vec![1.0; zahl]);
        let sohle = Textur::feld(g, "Sohle fern", n, n, TextureFormat::Rg32Float);
        schreiben(g, &sohle, 8, &[-1000.0, 1000.0].repeat(zahl));

        let f = &szene.felder;
        let loeser = Loeser::neu(
            g,
            &Untergrund {
                grund: &grund,
                sand: &sand,
                hindernis: &sohle,
                feuchte: &feuchte,
            },
            seegang,
            &f.wasser_fern,
            &Einstellung {
                gebiet: GEBIET,
                manning,
                sickern: 0.0,
                seegang: true,
                takte: 2,
                zufluss: None,
                ueberhang: None,
                kacheln: None,
            },
        );
        let fronten = Fronten::neu(g, &f.wasser_fern, &sohle);
        let quellen = Quellen {
            wasser: &f.wasser_fern,
            sohle: &sohle,
            schaum: &f.schaum_fern,
            // Draussen wirft niemand etwas hinein, der Puffer bleibt leer.
            einschlaege: &g.speicher("Einschläge fern", eintauchen::BYTES),
        };
        Self {
            loeser,
            schaum: Schaum::neu(g, &quellen, &fronten.glatt),
            flaeche: Flaeche::neu(g, &f.wasser_fern, &sohle),
            fronten,
        }
    }

    /// Rechnet 1/60 s, also jeden zweiten Schritt.
    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>, nr: Schritt, lange: u32) {
        self.loeser.rechnen_mit(d, lange);
        self.fronten.rechnen(d, nr, Vec2::ZERO);
        self.schaum.rechnen(d, self.loeser.takt(), Vec2::ZERO);
    }
}
