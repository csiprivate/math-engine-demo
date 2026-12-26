//! Bewegter Träger aus Sicht einer Szene.
//!
//! Eine Szene rechnet in Metern ab einem festen Ort. [`Traegerlage`] gibt zu
//! jedem Punkt der Szene Abstand, Normale und Tempo der Trägerform. Damit
//! behandelt ein Spieler ein fahrendes Deck wie einen festen Felsen und kommt
//! mit, sobald er darauf steht.

use bauteile::abstand::{Abstandsform, Treffer};
use kern::raum::{Bezug, Drehung, Ort, Vektor};

/// Lage und Bewegung des Trägers in Szenenkoordinaten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traegerlage {
    /// Ursprung der Trägerkoordinaten.
    pub ursprung: Vektor,
    pub drehung: Drehung,
    pub v: Vektor,
    pub omega: Vektor,
}

impl Traegerlage {
    /// `szene` ist der Nullpunkt der Szene. `None`, wenn Träger und Szene in
    /// verschiedenen Bezugssystemen liegen.
    #[must_use]
    pub fn neu(bezug: &Bezug, szene: &Ort) -> Option<Self> {
        Some(Self {
            ursprung: bezug.ort.minus(szene)?,
            drehung: bezug.drehung,
            v: bezug.v,
            omega: bezug.omega,
        })
    }

    /// Zwischen zwei Schritten, `anteil` 0 bis 1. Nur fürs Bild.
    #[must_use]
    pub fn zwischen(&self, spaeter: &Self, anteil: f64) -> Self {
        let mischen = |a: Vektor, b: Vektor| a + (b - a) * anteil;
        let (a, b) = (self.drehung, spaeter.drehung);
        // Beide Vorzeichen stehen für dieselbe Drehung, der kurze Weg zählt.
        let nah = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
        let f = if nah < 0.0 { -anteil } else { anteil };
        let drehung = |a: f64, b: f64| a * (1.0 - anteil) + b * f;
        Self {
            ursprung: mischen(self.ursprung, spaeter.ursprung),
            drehung: Drehung {
                x: drehung(a.x, b.x),
                y: drehung(a.y, b.y),
                z: drehung(a.z, b.z),
                w: drehung(a.w, b.w),
            }
            .normiert(),
            v: mischen(self.v, spaeter.v),
            omega: mischen(self.omega, spaeter.omega),
        }
    }

    /// Punkt der Szene in Trägerkoordinaten.
    #[must_use]
    pub fn hinein(&self, p: Vektor) -> Vektor {
        self.drehung.umgekehrt().drehen(p - self.ursprung)
    }

    #[must_use]
    pub fn hinaus(&self, p: Vektor) -> Vektor {
        self.ursprung + self.drehung.drehen(p)
    }

    /// Tempo, mit dem sich der Träger an diesem Punkt der Szene bewegt.
    #[must_use]
    pub fn tempo(&self, p: Vektor) -> Vektor {
        self.v + self.omega.kreuz(p - self.ursprung)
    }

    /// Wohin ein Punkt der Szene bis `spaeter` mitgetragen wird. Genauer als
    /// `tempo` mal Zeit, wer steht, bleibt damit auf der Stelle.
    #[must_use]
    pub fn mitnehmen(&self, spaeter: &Self, p: Vektor) -> Vektor {
        spaeter.hinaus(self.hinein(p))
    }

    /// Nächster Punkt der Form, Punkt und Normale in Szenenkoordinaten.
    #[must_use]
    pub fn suchen(&self, form: &Abstandsform, p: Vektor, weit: f64) -> Option<Treffer> {
        form.suchen(self.hinein(p), weit).map(|t| Treffer {
            normale: self.drehung.drehen(t.normale),
            punkt: self.hinaus(t.punkt),
            ..t
        })
    }

    /// Abstand in m, negativ im Träger, höchstens `weit`.
    #[must_use]
    pub fn abstand(&self, form: &Abstandsform, p: Vektor, weit: f64) -> f64 {
        form.abstand(self.hinein(p), weit)
    }
}
