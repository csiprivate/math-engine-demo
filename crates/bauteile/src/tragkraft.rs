//! Was ein Strang trägt, bevor er knickt oder bricht.
//!
//! Die Werkstoffwerte kommen von aussen, bei Katalogstoffen aus
//! `stoffe::Stoff::festigkeit_im(&zustand)?.pascal()`. Fäulnis, Bohrwurm und
//! Kohle stecken dann schon darin.

use std::f64::consts::PI;

use crate::teil::{Querschnitt, Strang};

/// Druckfestigkeit, Biegefestigkeit und Steifigkeit in Pa, alle längs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Werkstoff {
    pub druck: f64,
    pub biegung: f64,
    pub steif: f64,
}

impl From<[f64; 3]> for Werkstoff {
    fn from([druck, biegung, steif]: [f64; 3]) -> Self {
        Self {
            druck,
            biegung,
            steif,
        }
    }
}

/// Grenzen eines Strangs an seinem schwächsten Querschnitt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tragkraft {
    /// Druck längs in N. Lange, dünne Teile knicken vorher aus, gerechnet mit
    /// beiden Enden gelenkig.
    pub druck: f64,
    /// Biegemoment in Nm, zuerst Biegung in Richtung der Breite, dann der Höhe.
    pub moment: [f64; 2],
}

impl Tragkraft {
    /// Anteil der Grenze, den Druckkraft und Momente zusammen brauchen. Ab 1
    /// bricht der Strang.
    #[must_use]
    pub fn auslastung(&self, druck: f64, moment: [f64; 2]) -> f64 {
        druck.max(0.0) / self.druck
            + moment[0].abs() / self.moment[0]
            + moment[1].abs() / self.moment[1]
    }
}

/// Fläche und Widerstandsmomente in Richtung der Breite und der Höhe.
fn kennwerte(q: &Querschnitt, rund: bool) -> (f64, [f64; 2]) {
    let (b, h) = (2.0 * q.breite.laenge(), 2.0 * q.hoehe.laenge());
    let (flaeche, w) = if rund {
        (PI / 4.0, PI / 32.0)
    } else {
        (1.0, 1.0 / 6.0)
    };
    (flaeche * b * h, [w * h * b * b, w * b * h * h])
}

impl Strang {
    /// `None` ohne mindestens zwei Querschnitte.
    #[must_use]
    pub fn tragkraft(&self, stoff: &Werkstoff) -> Option<Tragkraft> {
        if self.schnitte.len() < 2 {
            return None;
        }
        let laenge: f64 = self
            .schnitte
            .windows(2)
            .map(|p| (p[1].mitte - p[0].mitte).laenge())
            .sum();
        let mut t = Tragkraft {
            druck: f64::INFINITY,
            moment: [f64::INFINITY; 2],
        };
        for q in &self.schnitte {
            let (flaeche, w) = kennwerte(q, self.rund);
            let halb = [q.breite.laenge(), q.hoehe.laenge()];
            t.druck = t.druck.min(stoff.druck * flaeche);
            for i in 0..2 {
                t.moment[i] = t.moment[i].min(stoff.biegung * w[i]);
                // Euler: Das Flächenmoment ist Widerstand mal Randabstand.
                let knick = PI * PI * stoff.steif * w[i] * halb[i] / (laenge * laenge);
                t.druck = t.druck.min(knick);
            }
        }
        Some(t)
    }
}
