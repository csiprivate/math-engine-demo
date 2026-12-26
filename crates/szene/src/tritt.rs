//! Was ein Tritt im Boden hinterlässt, für alle, die darauf liegen oder wachsen.

use glam::{Vec2, Vec3};

/// Ein aufgesetzter Fuss. Die Sohle ist rund 28 cm lang und 9 cm breit. Die Mulde
/// selbst rechnet nur der Sand, sie entsteht in den nächsten 22 Schritten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trittspur {
    /// Mitte der Sohle in m.
    pub ort: Vec3,
    /// Wohin der Fuss zeigt, Länge 1.
    pub richtung: Vec2,
    /// Erwartete grösste Tiefe der Mulde in m, unter dem Laub gemessen.
    pub tiefe: f32,
    /// Porenfüllung des Bodens, 0 bis 1.
    pub feuchte: f32,
    /// Tempo beim Aufkommen in m/s, 0 beim Gehen.
    pub landung: f32,
}

impl Trittspur {
    /// Dieselbe Regel wie `fuss_druck` im Paket `sand`, ohne den Zufall je Tritt.
    #[must_use]
    pub fn neu(ort: Vec3, richtung: Vec3, landung: f32, feuchte: f32, erde: bool) -> Self {
        let weich = |a: f32, b: f32| {
            let t = ((feuchte - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mischen = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let tiefe = if erde {
            let feucht = mischen(0.0015, 0.008, weich(0.12, 0.40));
            mischen(feucht, 0.034, weich(0.60, 0.95))
        } else {
            let feucht = mischen(0.020, 0.0095, weich(0.08, 0.30));
            mischen(feucht, 0.020, weich(0.80, 0.98))
        };
        Self {
            ort,
            richtung: Vec2::new(richtung.x, richtung.z).normalize_or(Vec2::NEG_Y),
            tiefe: tiefe * (1.0 + 0.22 * landung.clamp(0.0, 4.5)),
            feuchte,
            landung,
        }
    }
}
