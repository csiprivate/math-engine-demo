//! Wasser in einem Rumpf: Es dringt durch Öffnungen ein, läuft mit der Neigung zur
//! tiefen Seite, wiegt mit und lässt sich lenzen.
//!
//! Der Raum hat keine Schotten. Sein Spiegel ist eine Ebene, die der Schwere an Bord
//! mit kurzer Verzögerung folgt. Schwerpunkt und freie Oberfläche ergeben sich daraus,
//! ein halb voller Rumpf krängt deshalb weiter als ein leerer.

use bauteile::{mathe::einheit, netz::Netz};
use kern::raum::Vektor;

use crate::{
    auftrieb::{Druckecke, nasser_teil},
    koerper::Ladung,
    querschnitt::meerwasser,
    wasserfeld::SCHWERE,
};

/// Beiwert für den Durchfluss einer scharfkantigen Öffnung.
const DURCHFLUSS: f64 = 0.6;
/// So lange braucht das Wasser in s, bis es zur neuen tiefen Seite gelaufen ist.
const LAEUFT: f64 = 0.4;
/// Weniger in m³ zählt als trocken.
const TROCKEN: f64 = 1e-4;

/// Ein Loch, eine Fuge oder eine offene Luke, in den Achsen des Trägers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oeffnung {
    pub ort: Vektor,
    /// In m².
    pub flaeche: f64,
    /// So hoch steht das Wasser draussen darüber, in m. Null oder negativ kommt
    /// nichts herein.
    pub aussen: f64,
}

#[derive(Clone, Debug)]
pub struct Flutraum {
    innen: Netz,
    /// Rauminhalt in m³.
    pub fasst: f64,
    menge: f64,
    /// Senkrechte des Spiegels und sein Abstand vom Ursprung.
    hoch: Vektor,
    hoehe: f64,
    mitte: Vektor,
    /// Seit dem letzten Schritt kam von oben etwas dazu.
    gegossen: bool,
}

impl Flutraum {
    /// `innen` ist die dichte Innenform.
    #[must_use]
    pub fn neu(innen: Netz) -> Self {
        let ganz = innen.kenngroessen();
        let unten = innen.ecken.iter().map(|e| e.y).fold(f64::MAX, f64::min);
        Self {
            fasst: ganz.masse,
            mitte: ganz.schwerpunkt,
            innen,
            gegossen: false,
            menge: 0.0,
            hoch: Vektor::neu(0.0, 1.0, 0.0),
            hoehe: unten,
        }
    }

    /// Wasser im Raum in m³.
    #[must_use]
    pub const fn menge(&self) -> f64 {
        self.menge
    }

    /// Spiegel als Senkrechte und Abstand vom Ursprung, `None`, solange es trocken ist.
    /// Ein Ort `p` liegt unter Wasser, wenn `hoch.punkt(p) < abstand`.
    #[must_use]
    pub fn spiegel(&self) -> Option<(Vektor, f64)> {
        (self.menge > 0.0).then_some((self.hoch, self.hoehe))
    }

    /// Setzt die Menge, etwa aus einem Spielstand.
    pub fn setzen(&mut self, menge: f64) {
        self.menge = menge.clamp(0.0, self.fasst);
        self.einpegeln(60);
    }

    /// Giesst Wasser in m³ hinein, etwa Regen durch das Deck. Der Spiegel folgt im
    /// nächsten [`Self::schritt`].
    pub fn dazu(&mut self, menge: f64) {
        self.menge = (self.menge + menge.max(0.0)).min(self.fasst);
        self.gegossen |= menge > 0.0;
    }

    /// Steht ein Ort im Bereich des Raums unter dem Spiegel?
    #[must_use]
    pub fn unter_wasser(&self, ort: Vektor) -> bool {
        self.menge > TROCKEN && self.hoch.punkt(ort) < self.hoehe
    }

    /// Pumpt höchstens `menge` in m³ hinaus und gibt zurück, was es war.
    pub fn lenzen(&mut self, menge: f64) -> f64 {
        let weg = menge.clamp(0.0, self.menge);
        self.menge -= weg;
        weg
    }

    /// Lässt Wasser durch die Öffnungen ein und aus und den Spiegel nachlaufen.
    /// `schwere` gilt an Bord. Zurück kommt, was je Öffnung hereinlief, in m³.
    pub fn schritt(&mut self, schwere: Vektor, oeffnungen: &[Oeffnung], dt: f64) -> Vec<f64> {
        let kam = oeffnungen
            .iter()
            .map(|o| {
                let innen = if self.menge > 0.0 {
                    (self.hoehe - self.hoch.punkt(o.ort)).max(0.0)
                } else {
                    0.0
                };
                let gefaelle = o.aussen.max(0.0) - innen;
                let q = DURCHFLUSS * o.flaeche * (2.0 * SCHWERE * gefaelle.abs()).sqrt() * dt;
                let q = q.copysign(gefaelle);
                let neu = (self.menge + q).clamp(0.0, self.fasst);
                neu - std::mem::replace(&mut self.menge, neu)
            })
            .collect();
        if self.menge < TROCKEN {
            // Der Spiegel steht dann schon richtig, wenn wieder etwas kommt.
            self.hoch = Vektor::neu(0.0, 1.0, 0.0);
            // Ein letzter Rest trocknet, tropfender Regen sammelt sich.
            if !std::mem::take(&mut self.gegossen) && oeffnungen.iter().all(|o| o.aussen <= 0.0) {
                self.menge = 0.0;
            }
        }
        if self.menge > 0.0 {
            if schwere.laenge() > 0.05 * SCHWERE {
                let soll = einheit(-schwere);
                self.hoch = einheit(self.hoch + (soll - self.hoch) * (dt / LAEUFT).min(1.0));
            }
            // Der Spiegel steht schon fast richtig, ein Durchgang je Schritt führt ihn nach.
            self.einpegeln(1);
        }
        kam
    }

    /// Das Wasser als mitbewegte Masse, `None`, solange es trocken ist.
    #[must_use]
    pub fn ladung(&self) -> Option<Ladung> {
        (self.menge > 0.0).then_some(Ladung {
            masse: self.menge * meerwasser(),
            ort: self.mitte,
        })
    }

    /// Volumen unter dem Spiegel in der Höhe `h` und erstes Moment.
    fn unter(&self, h: f64) -> (f64, Vektor) {
        // Der Bezugspunkt liegt im Spiegel, der Deckel trägt dann nichts bei.
        let bezug = self.hoch * h;
        let (mut volumen, mut moment) = (0.0, Vektor::NULL);
        for d in &self.innen.dreiecke {
            let e = self.innen.dreieck(*d).map(|ort| Druckecke {
                ort,
                druck: h - self.hoch.punkt(ort),
            });
            nasser_teil(e, |t| {
                let [a, b, c] = t.map(|p| p.ort - bezug);
                let det = a.punkt(b.kreuz(c));
                volumen += det / 6.0;
                moment += (a + b + c) * (det / 24.0);
            });
        }
        (volumen, moment)
    }

    /// Sucht die Höhe des Spiegels zur Menge. Von Schritt zu Schritt ändert sie sich
    /// kaum, dann genügen wenige Durchgänge.
    fn einpegeln(&mut self, durchgaenge: usize) {
        let hoehen = self.innen.ecken.iter().map(|e| self.hoch.punkt(*e));
        let (mut unten, mut oben) =
            hoehen.fold((f64::MAX, f64::MIN), |(u, o), h| (u.min(h), o.max(h)));
        let mut h = self.hoehe.clamp(unten, oben);
        for _ in 0..durchgaenge {
            let (v, _) = self.unter(h);
            if v > self.menge {
                oben = h;
            } else {
                unten = h;
            }
            // Fläche des Spiegels aus einem zweiten Schnitt knapp daneben.
            let flaeche = (self.unter(h + 0.01).0 - v) / 0.01;
            let naechste = h + (self.menge - v) / flaeche;
            h = if naechste > unten && naechste < oben {
                naechste
            } else {
                f64::midpoint(unten, oben)
            };
        }
        self.hoehe = h;
        let (v, moment) = self.unter(h);
        if v > 1e-9 {
            self.mitte = self.hoch * h + moment * (1.0 / v);
        }
    }
}
