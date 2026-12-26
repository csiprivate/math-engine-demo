//! Wo im Kleinen das Wasser zusammenläuft: Rinnen und Pfützen rund um einen Ort.
//!
//! Das Blatt kennt den Abfluss nur in seinen groben Zellen. Für Laub, Moos und feuchte
//! Erde rechnet [`Zulauf`] ein Fenster mit feinen Zellen nach. Was von ausserhalb
//! hereinläuft, kommt aus [`Gelaende::zulauf`].

use glam::DVec2;

use crate::{
    Gelaende,
    abfluss::{Flut, Landmaske, versatz},
    gitter::{Gitter, Raster},
    versickern::senken,
};

/// Kante einer Zelle in m.
pub const ZELLE: f64 = 0.5;
/// So weit steigt eine volle Senke zu ihrem Überlauf hin an, in m je m. Sonst wüsste das
/// Wasser darin nicht, wohin.
const GEFAELLE: f32 = 2e-4;
const RAND: usize = 2;
/// Ab so vielen m² läuft das Wasser in einer Rinne statt breit über den Hang [V].
const RINNE: f32 = 40.0;

/// Fenster rund um einen Ort. Ausserhalb gilt der grobe Wert des Blatts.
#[derive(Clone, Debug)]
pub struct Zulauf {
    /// Fläche in m², deren Regen durch die Zelle läuft, die Zelle selbst eingeschlossen.
    pub flaeche: Gitter<f32>,
    /// So tief steht das Wasser in m nach starkem Regen. Senken füllen sich nur so weit,
    /// bis ebenso viel versickert, wie zuläuft.
    pub pfuetze: Gitter<f32>,
}

impl Zulauf {
    /// Quadrat mit mindestens `kante` m um `mitte`. Kostet rund eine Höhe je Zelle.
    #[must_use]
    pub fn um(form: &dyn Gelaende, mitte: DVec2, kante: f64) -> Self {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (kante / ZELLE).ceil().max(1.0) as usize + 2 * RAND;
        #[expect(clippy::cast_precision_loss)]
        let ecke = ((mitte / ZELLE).round() - DVec2::splat((n / 2) as f64)) * ZELLE;
        let raster = Raster {
            n,
            weite: ZELLE,
            ecke,
        };
        // Gerechnet wird ab der Mitte, so zählen auch am Hang noch Bruchteile von 1 mm.
        let null = form.hoehe(mitte);
        #[expect(clippy::cast_possible_truncation)]
        let hoehen = Gitter::aus(raster, |i, j| (form.hoehe(raster.ort(i, j)) - null) as f32);
        let h = &hoehen.werte;
        let tief = 1.0 - h.iter().copied().fold(0.0, f32::min);
        // Am Rand des Fensters verlässt das Wasser die Rechnung. Er ist zwei Zellen breit,
        // die äusserste schaut die Flut nie an.
        let innen: Vec<bool> = (0..n * n)
            .map(|k| [k % n, k / n].iter().all(|a| (RAND..n - RAND).contains(a)))
            .collect();
        let mut maske = Landmaske::neu(innen, n);
        #[expect(clippy::cast_possible_truncation)]
        let weite = ZELLE as f32;
        let nachbarn = versatz(n);
        let herein = |k: usize| {
            let nachbar = |v: &isize| k.wrapping_add_signed(*v);
            let mut von = nachbarn[..4].iter().map(nachbar);
            if von.any(|m| !maske.land[m] && h[m] > h[k]) {
                form.zulauf(raster.ort_von(k)) * weite
            } else {
                0.0
            }
        };
        let quelle: Vec<f32> = (0..n * n)
            .map(|k| {
                if maske.land[k] {
                    weite * weite + herein(k)
                } else {
                    0.0
                }
            })
            .collect();
        let nass = senken(h, &maske.land, n, weite, |k| quelle[k]);
        // Wo Wasser versickert, endet sein Lauf.
        if !nass.schlucken.is_empty() {
            let mut land = maske.land;
            for k in &nass.schlucken {
                land[*k as usize] = false;
            }
            maske = Landmaske::neu(land, n);
        }
        let flut = Flut::ueber(h, tief, &maske, n, weite, |_| GEFAELLE);
        let mut flaeche = flut.sammeln(RINNE, |k| quelle[k]);
        for k in &nass.schlucken {
            flaeche[*k as usize] += quelle[*k as usize];
        }
        Self {
            pfuetze: Gitter {
                raster,
                werte: nass.tiefe,
            },
            flaeche: Gitter {
                raster,
                werte: flaeche,
            },
        }
    }
}
