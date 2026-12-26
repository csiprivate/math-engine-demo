//! Reibung und Rückprall je Stoffpaar.
//!
//! Die Werte gelten für die Berührung zweier Stoffe, darum stehen sie nicht beim
//! einzelnen Stoff. Zusammengefasst sind sie nach [`Griffart`]. Für Paare ohne
//! Werte gibt es [`None`] statt einer stillen Annahme.

use crate::{
    Beleg::Belegt,
    StoffId, Wert,
    wert::{Quelle, ca, mit},
};

/// Stoffe, die sich beim Reiben und Stossen ähnlich verhalten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Griffart {
    /// Festes Gestein, auch Kalk und Koralle.
    Stein,
    Holz,
    /// Lose Körner.
    Sand,
}

/// `None` für Stoffe, zu denen noch keine Werte vorliegen.
#[must_use]
pub const fn griffart(id: StoffId) -> Option<Griffart> {
    crate::stoff(id).griff
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kontakt {
    /// Reibwert, solange nichts rutscht.
    pub haften: Wert,
    /// Reibwert im Rutschen.
    pub gleiten: Wert,
    /// Verhältnis der Geschwindigkeiten nach und vor dem Stoss.
    pub rueckprall: Wert,
}

/// Ein Paar trocken und nass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paar {
    pub trocken: Kontakt,
    /// Mit Wasserfilm. Saftfrisches Holz zählt auch ohne Film als nass.
    pub nass: Kontakt,
}

impl Paar {
    /// Haften, Gleiten und Rückprall bei einer Nässe von 0 bis 1. Wo trocken und
    /// nass gleich sind, kommt genau dieser Wert heraus.
    #[must_use]
    pub fn bei(&self, naesse: f32) -> [f32; 3] {
        let n = naesse.clamp(0.0, 1.0);
        let misch = |a: Wert, b: Wert| a.start + (b.start - a.start) * n;
        let (t, w) = (&self.trocken, &self.nass);
        [
            misch(t.haften, w.haften),
            misch(t.gleiten, w.gleiten),
            misch(t.rueckprall, w.rueckprall),
        ]
    }
}

/// Lose Körner schlucken den Stoss ganz.
const KEINER: Wert = ca(0.0, 0.0, 0.1);

/// Wie bisher in `physik`, dort ohne Herkunft und ohne Unterschied zwischen Haften
/// und Gleiten. Geschätzt.
const STEIN_STEIN: Kontakt = Kontakt {
    haften: ca(0.6, 0.5, 0.7),
    gleiten: ca(0.6, 0.4, 0.7),
    rueckprall: ca(0.35, 0.2, 0.6),
};

/// Tangens des Böschungswinkels von 36° für Strandsand, wie bisher in `physik`.
const STEIN_SAND: Kontakt = Kontakt {
    haften: mit(0.73, 0.6, 0.8, Belegt(Quelle::Strandsand)),
    gleiten: ca(0.73, 0.5, 0.8),
    rueckprall: KEINER,
};

// Die Quelle für Holz nennt Bereiche und trennt Haften nicht von Gleiten. Der
// Startwert darin ist gewählt. Für den Rückprall fand sich keine Quelle.
const HOLZ_HOLZ: Paar = Paar {
    trocken: Kontakt {
        haften: mit(0.45, 0.25, 0.5, Belegt(Quelle::Reibwerte)),
        gleiten: mit(0.35, 0.25, 0.5, Belegt(Quelle::Reibwerte)),
        rueckprall: ca(0.35, 0.2, 0.5),
    },
    nass: Kontakt {
        haften: ca(0.35, 0.2, 0.5),
        gleiten: ca(0.25, 0.15, 0.4),
        rueckprall: ca(0.2, 0.1, 0.35),
    },
};

/// Nach oben reicht der Bereich bis zum Wert für Holz auf Backstein.
const HOLZ_STEIN: Paar = Paar {
    trocken: Kontakt {
        haften: mit(0.5, 0.2, 0.6, Belegt(Quelle::Reibwerte)),
        gleiten: mit(0.4, 0.2, 0.6, Belegt(Quelle::Reibwerte)),
        rueckprall: ca(0.35, 0.2, 0.5),
    },
    nass: HOLZ_HOLZ.nass,
};

/// Nach `docs/recherche/insel/hoelzer.md`, dort 0,4 bis 0,5 und geschätzt.
const HOLZ_SAND: Kontakt = Kontakt {
    haften: ca(0.5, 0.4, 0.6),
    gleiten: ca(0.45, 0.35, 0.55),
    rueckprall: KEINER,
};

const fn gleich(k: Kontakt) -> Paar {
    Paar {
        trocken: k,
        nass: k,
    }
}

/// Werte für zwei Arten, die Reihenfolge ist gleichgültig. Sand auf Sand rechnet
/// der Boden selbst und fehlt darum.
#[must_use]
pub const fn paar(a: Griffart, b: Griffart) -> Option<Paar> {
    use Griffart::{Holz, Sand, Stein};
    Some(match (a, b) {
        (Stein, Stein) => gleich(STEIN_STEIN),
        (Stein, Sand) | (Sand, Stein) => gleich(STEIN_SAND),
        (Holz, Holz) => HOLZ_HOLZ,
        (Holz, Stein) | (Stein, Holz) => HOLZ_STEIN,
        (Holz, Sand) | (Sand, Holz) => gleich(HOLZ_SAND),
        (Sand, Sand) => return None,
    })
}

/// Wie [`paar`], für zwei Stoffe.
#[must_use]
pub fn kontakt(a: StoffId, b: StoffId) -> Option<Paar> {
    paar(griffart(a)?, griffart(b)?)
}
