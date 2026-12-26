//! Einzelteile mit Form, Stoff und Verbindungen.
//!
//! Was ein Teil bedeutet, legt das Spiel über den Typ `A` fest. Schäden
//! entfernen oder ersetzen einzelne Teile, Masse und Schwerpunkt folgen aus
//! dem, was übrig ist.

use kern::raum::Vektor;
use stoffwerte::{StoffId, stoff};

use crate::{
    mathe::einheit,
    netz::{Masse, Netz},
};

/// Nummer eines Teils in seinem Bauplan. Sie bleibt gültig, auch wenn andere
/// Teile fehlen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TeilId(pub u32);

/// Rechteck oder Ellipse quer zur Längsrichtung eines Strangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Querschnitt {
    pub mitte: Vektor,
    /// Halbe Breite und halbe Höhe als Vektoren.
    pub breite: Vektor,
    pub hoehe: Vektor,
}

/// Körper aus aufeinanderfolgenden Querschnitten.
#[derive(Clone, Debug, PartialEq)]
pub struct Strang {
    pub rund: bool,
    pub schnitte: Vec<Querschnitt>,
}

/// Querschnitte entlang einer Linie. `quer` gibt grob die Richtung der Breite
/// an, `masse` Breite und Höhe an jedem Punkt.
#[must_use]
pub fn entlang(
    punkte: &[Vektor],
    quer: Vektor,
    masse: impl Fn(usize) -> [f64; 2],
) -> Vec<Querschnitt> {
    let letzter = punkte.len().saturating_sub(1);
    punkte
        .iter()
        .enumerate()
        .map(|(i, mitte)| {
            let lang = einheit(punkte[(i + 1).min(letzter)] - punkte[i.saturating_sub(1)]);
            let hoehe = einheit(quer.kreuz(lang));
            let breite = lang.kreuz(hoehe);
            let [b, h] = masse(i);
            Querschnitt {
                mitte: *mitte,
                breite: breite * (b / 2.0),
                hoehe: hoehe * (h / 2.0),
            }
        })
        .collect()
}

impl Strang {
    #[must_use]
    pub const fn eckig(schnitte: Vec<Querschnitt>) -> Self {
        Self {
            rund: false,
            schnitte,
        }
    }

    #[must_use]
    pub const fn rund(schnitte: Vec<Querschnitt>) -> Self {
        Self {
            rund: true,
            schnitte,
        }
    }

    /// Geschlossene Aussenform für Masse, Kontakte und Bild.
    #[must_use]
    pub fn netz(&self) -> Netz {
        let ecken: Vec<(f64, f64)> = if self.rund {
            (0..12)
                .map(|i| (std::f64::consts::TAU * f64::from(i) / 12.0).sin_cos())
                .collect()
        } else {
            vec![(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
        };
        let ringe: Vec<Vec<Vektor>> = self
            .schnitte
            .iter()
            .map(|q| {
                ecken
                    .iter()
                    .map(|(b, h)| q.mitte + q.breite * *b + q.hoehe * *h)
                    .collect()
            })
            .collect();
        let mut netz = Netz::aus_ringen(&ringe);
        // Je nach Lage der Achsen laufen die Ringe andersherum.
        if netz.kenngroessen().masse < 0.0 {
            netz.dreiecke.iter_mut().for_each(|d| d.swap(1, 2));
        }
        netz
    }
}

/// Woraus ein Teil besteht und wie feucht es verbaut ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Werkstoff {
    pub stoff: StoffId,
    /// Wasser je trockener Masse bei Holz, bei allem anderen je lufttrockener. `None` ist
    /// lufttrocken, wie der Katalog die Stoffe führt.
    pub feuchte: Option<f32>,
}

impl From<StoffId> for Werkstoff {
    fn from(stoff: StoffId) -> Self {
        Self {
            stoff,
            feuchte: None,
        }
    }
}

impl Werkstoff {
    #[must_use]
    pub const fn feucht(stoff: StoffId, feuchte: f32) -> Self {
        Self {
            stoff,
            feuchte: Some(feuchte),
        }
    }

    /// kg/m³, höchstens mit so viel Wasser, wie der Stoff aufnimmt.
    #[must_use]
    pub fn dichte(self) -> f64 {
        let s = stoff(self.stoff);
        let k = &s.koerper;
        f64::from(match self.feuchte {
            None => k.dichte.start,
            Some(u) => (s.dichte_bei_feuchte(u))
                .unwrap_or_else(|| k.dichte.start * (1.0 + u.clamp(0.0, k.wasser))),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Teil<A> {
    pub id: TeilId,
    pub art: A,
    pub werkstoff: Werkstoff,
    pub strang: Strang,
}

impl<A> Teil<A> {
    #[must_use]
    pub fn masse(&self) -> Masse {
        self.strang
            .netz()
            .kenngroessen()
            .mal_dichte(self.werkstoff.dichte())
    }
}

/// Was zwei Teile zusammenhält.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verbindung {
    pub teile: [TeilId; 2],
    pub ort: Vektor,
    /// Zahl und Durchmesser der Nägel, Bolzen oder Nieten, Durchmesser in m.
    pub anzahl: u8,
    pub durchmesser: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bauplan<A> {
    pub teile: Vec<Teil<A>>,
    pub verbindungen: Vec<Verbindung>,
}

impl<A> Default for Bauplan<A> {
    fn default() -> Self {
        Self {
            teile: Vec::new(),
            verbindungen: Vec::new(),
        }
    }
}

impl<A> Bauplan<A> {
    /// Legt ein Teil mit der nächsten freien Nummer an.
    pub fn dazu(&mut self, art: A, werkstoff: impl Into<Werkstoff>, strang: Strang) -> TeilId {
        let id = self.teile.last().map_or(TeilId(0), |t| TeilId(t.id.0 + 1));
        self.teile.push(Teil {
            id,
            art,
            werkstoff: werkstoff.into(),
            strang,
        });
        id
    }

    #[must_use]
    pub fn teil(&self, id: TeilId) -> Option<&Teil<A>> {
        self.teile.iter().find(|t| t.id == id)
    }

    #[must_use]
    pub fn masse(&self) -> Masse {
        self.teile.iter().map(Teil::masse).sum()
    }

    /// Entfernt ein Teil samt seinen Verbindungen.
    pub fn entfernen(&mut self, id: TeilId) -> Option<Teil<A>> {
        let i = self.teile.iter().position(|t| t.id == id)?;
        self.verbindungen.retain(|v| !v.teile.contains(&id));
        Some(self.teile.remove(i))
    }
}
