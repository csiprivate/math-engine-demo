//! Der Boden unter einem Punkt.
//!
//! Wer wissen will, worauf etwas steht oder fällt, fragt hier mit Ort und Höhe. Unter einem
//! Felsdach ist das eine andere Antwort als die Höhe des Geländes an dieser Stelle. Noch
//! kennt das Gelände je Stelle nur eine Höhe.

use crate::Landschaft;
use crate::landschaft::SANDTIEFE;
use glam::{DVec3, Vec3Swizzles};

/// Höhen im Blatt in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bodentreffer {
    /// Oberfläche.
    pub hoehe: f32,
    /// Fester Grund unter dem Losen.
    pub fest: f32,
}

impl Landschaft {
    /// Gewachsener Boden unter `p`, in m ab der Mitte des Blatts. Liegt `p` selbst im Boden,
    /// ist es vorerst die Oberfläche darüber. `None` heisst, dass darunter keiner kommt, das
    /// gibt es auf einer Insel nicht.
    ///
    /// An den Klippen der alten Bucht ist die Oberfläche der Fels. `sandhoehe` nennt dort den
    /// Sand darunter, sonst sind beide gleich.
    ///
    /// Die Meter sind `f64` und kein `Feldort`: Der rundet auf 8 µm, und ein alter Aufrufer
    /// bekäme andere letzte Stellen. Mit Schritt P4 fällt das weg.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn boden_unter(&self, p: DVec3) -> Option<Bodentreffer> {
        let form = self.gelaende();
        let hoehe = form.hoehe(p.xz()) as f32;
        let fest = form.fest(p.xz()) as f32;
        let fest = if self.landzungen {
            fest
        } else {
            fest.max(hoehe - SANDTIEFE)
        };
        Some(Bodentreffer { hoehe, fest })
    }
}
