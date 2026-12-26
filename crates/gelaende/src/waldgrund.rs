//! Sanftes Gelände für einen Waldboden: lange Wellen, darauf Buckel und Mulden,
//! dazu ein leichtes Gefälle. Auf Wunsch liegt er in einer Senke, dann sieht man
//! zwischen den Stämmen Hang statt Horizont. Ringsum läuft alles in die Umgebung aus.
//!
//! Die Höhe ist eine reine Funktion des Orts. Wer gräbt oder schüttet, speichert die
//! Änderung gegenüber [`crate::Gelaende::hoehe`], nie eine absolute Höhe.

use crate::zufall::{lagen, weich, zufall};
use glam::DVec2;

/// Länge der Wellen und Ausschlag je Seite in m, geschätzt.
const WELLEN: [(f64, f64); 2] = [(30.0, 0.62), (12.0, 0.23)];
/// In diesem Abstand vergleicht [`Waldgrund::mulde`] die Umgebung, in m.
const UMGEBUNG: f64 = 5.0;

/// Ringsum ansteigender Boden mit unregelmässigem Kamm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Senke {
    /// Hier beginnt im Mittel der Hang, in m um die Mitte.
    pub fuss: f64,
    /// Mittlerer Abstand des Kamms in m
    pub kamm: f64,
    /// Mittlere Höhe des Kamms in m
    pub hoch: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waldgrund {
    pub saat: u64,
    pub mitte: DVec2,
    /// Steigung nach `x` und `z` um die Mitte, 0,03 sind 3 %.
    pub gefaelle: DVec2,
    /// Bis hierhin gilt das volle Gelände, in m um die Mitte.
    pub innen: f64,
    /// Ab hier ist der Beitrag genau 0.
    pub aussen: f64,
    pub senke: Option<Senke>,
}

impl Waldgrund {
    /// Beitrag zur Höhe der Umgebung in m.
    #[must_use]
    pub fn hoehe(&self, p: DVec2) -> f64 {
        let q = p - self.mitte;
        let weit = q.length();
        if weit >= self.aussen {
            return 0.0;
        }
        let wellen: f64 = (0_u64..)
            .zip(WELLEN)
            .map(|(i, (weite, hoch))| hoch * f64::from(lagen(p, weite, 1, self.saat ^ (0x57 + i))))
            .sum();
        // Hinter `innen` steigt der Hang kaum weiter, sonst fiele er am Rand steil ab.
        // Der Übergang ist rund, ein Knick wäre als Kante zu sehen.
        let am_hang = q / (1.0 + (weit / self.innen).powi(4)).sqrt().sqrt();
        let t = ((self.aussen - weit) / (self.aussen - self.innen)).clamp(0.0, 1.0);
        let sanft = (wellen + self.gefaelle.dot(am_hang)) * t * t * (3.0 - 2.0 * t);
        sanft + self.senke.map_or(0.0, |s| self.hang(&s, q))
    }

    /// Hang der Senke, `q` m neben der Mitte.
    fn hang(&self, s: &Senke, q: DVec2) -> f64 {
        let weit = q.length();
        // Innerhalb liegt nie Hang, und in der Mitte gäbe es keine Richtung.
        if weit < 0.3 * s.fuss {
            return 0.0;
        }
        let r = q / weit;
        // Rauschen längs des Rings, so schliesst er sich ohne Naht.
        let ring = |weite: f64, nr: u64| f64::from(lagen(r * s.kamm, weite, 2, self.saat ^ nr));
        // Ein Sattel im Kamm und ein Sporn, der weit in die Senke reicht.
        let richtung = |nr: u64| {
            let w = std::f64::consts::TAU * f64::from(zufall(0, 0, self.saat ^ nr));
            DVec2::from_angle(w)
        };
        let nahe = |nr: u64, breit: f64| (-(r - richtung(nr)).length_squared() / breit).exp();
        let hoch = s.hoch * (1.0 + 0.30 * ring(70.0, 0x61) - 0.22 * nahe(0x62, 0.10));
        let fuss = s.fuss * (1.0 + 0.35 * ring(55.0, 0x63) - 0.35 * nahe(0x64, 0.06));
        let kamm = s.kamm * (1.0 + 0.12 * ring(80.0, 0x65));
        let t = if weit < kamm {
            (weit - fuss) / (kamm - fuss)
        } else {
            (self.aussen - weit) / (self.aussen - kamm)
        };
        let t = t.clamp(0.0, 1.0);
        hoch * t * t * (3.0 - 2.0 * t)
    }

    /// Wie sehr der Ort in einer Senke liegt: 0 auf einer Kuppe, 0,5 in der Ebene und
    /// am gleichmässigen Hang, 1 in einer Mulde. Dort sammeln sich Laub und Wasser.
    #[must_use]
    pub fn mulde(&self, p: DVec2) -> f32 {
        let ringsum: f64 = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y]
            .map(|r| self.hoehe(p + r * UMGEBUNG))
            .iter()
            .sum();
        weich(-0.06, 0.06, (0.25 * ringsum - self.hoehe(p)) as f32)
    }
}
