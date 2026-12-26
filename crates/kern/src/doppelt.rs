//! Gleitkommazahl aus zwei `f64` mit rund 106 Bit Genauigkeit.
//!
//! Eine Drehung über 100 AE verliert in einfachem `f64` mehrere Millimeter.
//! Mit doppelter Breite bleibt der Fehler weit unter der Auflösung des
//! Zellversatzes. Benutzt werden nur Grundrechenarten, damit alle Rechner
//! dieselben Bits erhalten; `sin` aus der Systembibliothek garantiert das nicht.

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Doppelt {
    pub hoch: f64,
    pub tief: f64,
}

pub(crate) const NULL: Doppelt = Doppelt {
    hoch: 0.0,
    tief: 0.0,
};
pub(crate) const EINS: Doppelt = Doppelt {
    hoch: 1.0,
    tief: 0.0,
};
/// Viertelumdrehung.
const HALB_PI: Doppelt = Doppelt {
    hoch: std::f64::consts::FRAC_PI_2,
    tief: 6.123_233_995_736_766e-17,
};

fn summe(a: f64, b: f64) -> Doppelt {
    let s = a + b;
    let t = s - a;
    Doppelt {
        hoch: s,
        tief: (a - (s - t)) + (b - t),
    }
}

/// Wie [`summe`], setzt `|a| >= |b|` voraus.
fn summe_geordnet(a: f64, b: f64) -> Doppelt {
    let s = a + b;
    Doppelt {
        hoch: s,
        tief: b - (s - a),
    }
}

/// Zerlegt in zwei Hälften zu 26 Bit. `mul_add` wäre ohne FMA-Befehlssatz ein
/// langsamer Bibliotheksaufruf.
fn halbiert(a: f64) -> (f64, f64) {
    let t = 134_217_729.0 * a;
    let h = t - (t - a);
    (h, a - h)
}

fn produkt(a: f64, b: f64) -> Doppelt {
    let p = a * b;
    let (ah, at) = halbiert(a);
    let (bh, bt) = halbiert(b);
    Doppelt {
        hoch: p,
        tief: ((ah * bh - p) + ah * bt + at * bh) + at * bt,
    }
}

impl From<f64> for Doppelt {
    fn from(w: f64) -> Self {
        Self { hoch: w, tief: 0.0 }
    }
}

impl From<i64> for Doppelt {
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn from(w: i64) -> Self {
        // Zwei Hälften zu 32 Bit sind je exakt darstellbar.
        let oben = (w >> 32) as f64 * 4_294_967_296.0;
        summe(oben, f64::from(w as u32))
    }
}

impl From<Doppelt> for f64 {
    fn from(w: Doppelt) -> Self {
        w.hoch + w.tief
    }
}

impl Add for Doppelt {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        let s = summe(self.hoch, b.hoch);
        let t = summe(self.tief, b.tief);
        let s = summe_geordnet(s.hoch, s.tief + t.hoch);
        summe_geordnet(s.hoch, s.tief + t.tief)
    }
}

impl Neg for Doppelt {
    type Output = Self;
    fn neg(self) -> Self {
        Self {
            hoch: -self.hoch,
            tief: -self.tief,
        }
    }
}

impl Sub for Doppelt {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        self + -b
    }
}

impl Mul for Doppelt {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        let p = produkt(self.hoch, b.hoch);
        summe_geordnet(p.hoch, p.tief + (self.hoch * b.tief + self.tief * b.hoch))
    }
}

impl Div for Doppelt {
    type Output = Self;
    fn div(self, b: Self) -> Self {
        let q1 = self.hoch / b.hoch;
        let r = self - b * q1.into();
        let q2 = r.hoch / b.hoch;
        let r = r - b * q2.into();
        let q = summe_geordnet(q1, q2);
        q + (r.hoch / b.hoch).into()
    }
}

impl Doppelt {
    /// Sinus und Kosinus über Reihen auf einem Achtel des Kreises.
    #[expect(clippy::cast_possible_truncation)]
    pub fn sinus_kosinus(self) -> (Self, Self) {
        let viertel = (self.hoch / HALB_PI.hoch).round();
        let r = self - HALB_PI * viertel.into();
        let q = r * r;
        let (mut s, mut c) = (NULL, NULL);
        // Horner-Schema von hinten, die Glieder danach liegen unter 1e-33.
        for n in (1..=14).rev() {
            let n = f64::from(n);
            s = EINS - q * s / ((2.0 * n) * (2.0 * n + 1.0)).into();
            c = EINS - q * c / ((2.0 * n - 1.0) * (2.0 * n)).into();
        }
        let s = s * r;
        match (viertel as i64).rem_euclid(4) {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        }
    }
}
