//! Kronendeckung: Wie viel vom Himmel verdecken Bäume über einem Ort?
//!
//! Alles, was unter Bäumen anders ist, fragt hier: Gras geht zurück, Laub bleibt
//! liegen, der Boden ist feuchter und dunkler. Die Deckung gehört dem Bestand. Wer
//! einen Baum fällt, ändert sie, und Boden und Gras folgen.

use crate::Gelaende;
use crate::zufall::{lagen, weich};
use glam::DVec2;
use kern::pruefsumme::Pruefsumme;
use std::sync::Arc;

/// Kronendach über einer Welt. Darf sich im Spiel ändern.
pub trait Kronendach: Send + Sync {
    /// Anteil des Himmels, den Kronen über dem Ort verdecken: 0 ist freies Feld,
    /// 1 ein geschlossenes Dach. Gemittelt über rund 2 m.
    fn deckung(&self, p: DVec2) -> f32;
    /// Ändert sich mit dem Bestand, für Zwischenspeicher.
    fn kennung(&self) -> Pruefsumme;
}

/// Blattfläche mal Abschwächung über geschlossenem Boden. Damit bleiben 1,5 % des
/// Lichts, gemessen sind im Tieflandwald 1 bis 2 %, siehe
/// `docs/recherche/insel/wald-mangroven.md`.
pub const DICHTES_DACH: f32 = 4.2;

/// Anteil des Tageslichts, der durch das Dach auf den Boden kommt.
#[must_use]
pub fn bodenlicht(deckung: f32) -> f32 {
    1.0 - deckung + deckung * (-DICHTES_DACH).exp()
}

/// Vorläufig, bis das Paket mit dem Bestand die Kronen seiner Bäume liefert: ein
/// Dach überall dort, wo nach Boden, Wasser, Hang und Salz Wald wüchse.
pub struct Standortwald(pub Arc<dyn Gelaende>);

/// Wechselt mit jeder Änderung der Regel unten.
const FASSUNG: u64 = 1;

impl Kronendach for Standortwald {
    fn deckung(&self, p: DVec2) -> f32 {
        let g = &self.0;
        let d = g.ufer(p).abstand;
        if d < 20.0 || g.hoehe(p) < 1.4 {
            return 0.0;
        }
        let s = g.standort(p);
        // Lichtungen: trockene Wiesen im Lee, Flecken im Tal.
        let feucht = 0.95 * s.feuchte.min(1.5) + 0.75 * lagen(p, 330.0, 4, 0xc1);
        let wald = weich(0.62, 0.80, feucht)
            * weich(52.0, 43.0, s.neigung)
            * weich(20.0, 48.0, d + 10.0 * lagen(p, 45.0, 3, 0xc2))
            * weich(0.45, 0.15, s.salz)
            * weich(0.15, 0.50, s.tiefe)
            * (1.0 - s.lichtung)
            * (1.0 - s.flut)
            * (1.0 - s.stoerung);
        // Zwischen den Kronen bleiben Spalten, umgestürzte Bäume lassen Lücken.
        let kronen = 0.90 + 0.22 * lagen(p, 11.0, 2, 0xc3);
        let luecken = weich(0.50, 0.34, lagen(p, 46.0, 2, 0xc4));
        (wald * kronen * luecken).clamp(0.0, 1.0)
    }

    fn kennung(&self) -> Pruefsumme {
        Pruefsumme::von(FASSUNG, &self.0.kennung().0.to_le_bytes())
    }
}
