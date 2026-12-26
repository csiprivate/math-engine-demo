//! Der Wind, dem die See gehorcht: träge gegenüber dem Wind in der Luft.
//!
//! Er folgt nur aus Rechenschritten und dem Wind je Schritt, nie aus der Bildzeit.
//! Server, Spieler und Schiff kommen deshalb auf denselben Stand. Weil er von der
//! Vorgeschichte abhängt, gehört er zum Spielstand und zum Beitritt eines Spielers.

use kern::zeit::SCHRITTE_PRO_SEKUNDE;
use szene::wind::{RICHTUNG, STAERKE};

/// So viele Sekunden braucht die See für zwei Drittel des Wegs. In der Natur sind
/// es Stunden. Wer am Regler dreht, soll die Wirkung sehen.
const WACHSEN: f64 = 20.0;
/// Eine See klingt langsamer ab, als sie sich aufbaut.
const ABKLINGEN: f64 = 45.0;
/// Näher als das gilt der Wind als erreicht, in m/s. Sonst käme die See nie genau
/// auf den alten Stand zurück.
const NAH: f64 = 1e-4;

/// Ab hier wächst die See nicht mehr, in m/s. Der Wind reisst dann die Kämme ab,
/// statt die Wellen weiter zu heben, und der Reibungsbeiwert der See sinkt. Mehr
/// Wind heisst nur noch mehr Schaum und Gischt.
pub const GESAETTIGT: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seewind {
    /// `[x, z]` in m/s, wie [`szene::wind::Wind::mittel`].
    pub mittel: [f64; 2],
}

impl Default for Seewind {
    /// Die See zur Vorgabe des Winds an der Küste.
    fn default() -> Self {
        let (s, c) = RICHTUNG.sin_cos();
        Self {
            mittel: [STAERKE * s, STAERKE * c],
        }
    }
}

impl Seewind {
    #[must_use]
    pub fn staerke(&self) -> f64 {
        self.mittel[0].hypot(self.mittel[1])
    }

    /// Wohin er weht, als Winkel von `+z` nach `+x`.
    #[must_use]
    pub fn richtung(&self) -> f64 {
        self.mittel[0].atan2(self.mittel[1])
    }

    /// Rückt um einen Rechenschritt an den Wind in der Luft heran.
    pub fn folgen(&mut self, wind: [f64; 2]) {
        if self.mittel == wind {
            return;
        }
        let weg = [0, 1].map(|i| wind[i] - self.mittel[i]);
        if weg[0].hypot(weg[1]) < NAH {
            self.mittel = wind;
            return;
        }
        let dauer = if wind[0].hypot(wind[1]) >= self.staerke() {
            WACHSEN
        } else {
            ABKLINGEN
        };
        #[expect(clippy::cast_precision_loss)]
        let anteil = 1.0 / (dauer * SCHRITTE_PRO_SEKUNDE as f64);
        for (m, w) in self.mittel.iter_mut().zip(weg) {
            *m += w * anteil;
        }
    }
}
