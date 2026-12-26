//! Wo ein Bach in eine Lagune mündet, legt er seinen Kies als kleines Delta ab.
//!
//! Im stehenden Wasser verliert er seine Kraft. Das Grobe bleibt an der Mündung liegen, nach
//! aussen wird es feiner und dünner und läuft in Zungen aus. Quer durch die Lagune gibt es
//! kein Bett, erst im Abfluss zum Meer liegt wieder etwas Kies.

use crate::bach::{Bach, Teich};
use crate::zufall::{rauschen, weich};
use glam::{DVec2, Vec2};

/// So weit reicht das Delta vor der Mündung in m, die längsten Zungen etwas weiter.
const WEIT: f32 = 8.5;
/// Darüber hinaus gibt es sicher keines.
const GRENZE: f32 = 2.6 * WEIT;
/// Tiefe des Schüttkegels an seinem Scheitel und sein Gefälle nach aussen.
const SCHEITEL: f32 = 0.12;
const FLACH: f32 = 0.045;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Muendung {
    pub ort: Vec2,
    /// Richtung, in der der Bach hineinkommt, Länge 1.
    nach: Vec2,
    teich: Teich,
}

/// Alle Mündungen von Bächen in Teiche.
#[must_use]
pub fn finden(baeche: &[Bach], teiche: &[Teich]) -> Vec<Muendung> {
    let mut alle = Vec::new();
    for b in baeche {
        for teich in teiche {
            let drin = |p: Vec2| teich.lage(p.as_dvec2()) < 1.0;
            let Some(nr) = b.punkte.iter().position(|p| drin(p.ort)) else {
                continue;
            };
            if nr == 0 {
                continue;
            }
            // Über einige Punkte gemittelt, sonst zeigt das Delta in die letzte Biegung.
            let [vor, nach] = [nr.saturating_sub(3), (nr + 2).min(b.punkte.len() - 1)];
            alle.push(Muendung {
                ort: b.punkte[nr].ort,
                nach: (b.punkte[nach].ort - b.punkte[vor].ort).normalize_or(Vec2::Y),
                teich: *teich,
            });
        }
    }
    alle
}

impl Muendung {
    /// Weg vom Scheitel in Längen des Deltas, 1 am mittleren Rand. Zungen und Buchten kommen
    /// aus der Richtung.
    fn weg(&self, p: DVec2) -> Option<f32> {
        let q = p.as_vec2() - self.ort;
        if q.length_squared() > GRENZE * GRENZE {
            return None;
        }
        // Der Scheitel liegt etwas im Bach, sonst begänne der Fächer als Spitze.
        let q = q + 1.5 * self.nach;
        let r = q.length();
        let winkel = self.nach.perp_dot(q).atan2(self.nach.dot(q));
        // Seitlich reicht es weniger weit, gegen den Bach gar nicht.
        let offen = (1.0 - 0.36 * winkel * winkel).max(0.12);
        let rand = DVec2::new(f64::from(winkel) * 2.3, 0.0) + self.ort.as_dvec2();
        let zunge = 1.0 + 0.42 * rauschen(rand, 1.0, 0x3d1);
        Some(r / ((WEIT + 1.5) * offen * zunge))
    }

    /// Anteil des Deltas an diesem Ort, 1 an der Mündung.
    fn anteil(&self, p: DVec2) -> f32 {
        // Der Kies franst feiner aus als der Grund, auf dem er liegt. Über Wasser lädt der
        // Bach nichts ab.
        let kraus = 0.26 * rauschen(p, 2.7, 0x3d2) + 0.13 * rauschen(p, 1.1, 0x3d3);
        self.weg(p).map_or(0.0, |w| {
            let w = w + kraus * weich(0.1, 0.4, w);
            weich(1.15, 0.30, w) * weich(1.16, 1.0, self.teich.lage(p))
        })
    }

    /// Oberfläche des Schüttkegels in m, `None` ausserhalb.
    fn kegel(&self, p: DVec2) -> Option<f32> {
        let w = self.weg(p).filter(|w| *w < 2.2)?;
        // Der Fuss folgt keiner glatten Linie: Jede Flut schüttet an einer anderen Stelle.
        let unruhe = 0.20 * rauschen(p, 4.3, 0x3d4) + 0.10 * rauschen(p, 1.9, 0x3d5);
        let w = w + unruhe * weich(0.35, 0.9, w);
        // Aussen fällt die Front steiler ab, als das Delta darauf ansteigt.
        let front = (w - 0.7).max(0.0);
        Some(self.teich.spiegel - SCHEITEL - FLACH * WEIT * w - 0.75 * front * front)
    }
}

/// Lage im nächsten Teich, gross ohne einen.
fn im_teich(teiche: &[Teich], p: DVec2) -> f32 {
    let nah = teiche.iter().filter(|t| {
        p.as_vec2().distance_squared(t.mitte) < 4.0 * t.halb.max_element() * t.halb.max_element()
    });
    nah.map(|t| t.lage(p)).fold(f32::MAX, f32::min)
}

/// Höhe des Teichs, in oder neben dem dieser Ort liegt.
#[must_use]
pub fn teichspiegel(teiche: &[Teich], p: DVec2) -> Option<f32> {
    teiche
        .iter()
        .find(|t| {
            let nah = p.as_vec2().distance_squared(t.mitte) < 4.0 * t.halb.max_element().powi(2);
            nah && t.lage(p) < 1.35
        })
        .map(|t| t.spiegel)
}

/// Wie sehr ein Bach an diesem Ort sein eigenes Bett hat: 1 an Land, 0 im Teich.
#[must_use]
pub fn eigenes_bett(teiche: &[Teich], p: DVec2) -> f32 {
    weich(0.82, 1.12, im_teich(teiche, p))
}

/// Anteil des Deltas, 0 weitab. Das eine Mass für Bodenart, Steine und Form.
#[must_use]
pub fn delta(muendungen: &[Muendung], p: DVec2) -> f32 {
    muendungen.iter().map(|m| m.anteil(p)).fold(0.0, f32::max)
}

/// Hebt den Grund `h` auf den Schüttkegel, wo er darunter liegt. Weich, ohne Kante am Fuss.
#[must_use]
pub fn aufschuetten(muendungen: &[Muendung], p: DVec2, h: f64) -> f64 {
    /// So hoch ist der Übergang am Fuss in m.
    const FUSS: f64 = 0.40;
    muendungen
        .iter()
        .filter_map(|m| m.kegel(p))
        .map(f64::from)
        .fold(h, |h, k| {
            let t = (0.5 + 0.5 * (k - h) / FUSS).clamp(0.0, 1.0);
            // Liegt der Boden schon höher, bleibt er genau, wie er ist.
            h + (k - h) * t + FUSS * t * (1.0 - t)
        })
}
