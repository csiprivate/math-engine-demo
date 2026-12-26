//! Was an einem Ort zu einer Zeit gilt: Schwere, Luft, Strömung, Meer und Sonnen.
//!
//! Hier stehen nur die Werte und die Frage danach. Woher sie kommen, weiss das Blatt: eine
//! Insel, ein Schiff oder eine Station füllt sie auf ihre Art. Ein Rechengebiet fragt einmal
//! je Schritt für seine Mitte und reicht die Werte weiter, auch an die Karte.
//!
//! Luft und Meer stehen getrennt. Ob etwas unter Wasser liegt, entscheidet die Welle an
//! diesem Ort und nicht der Ruhespiegel.

use crate::feldort::Feldort;
use crate::raum::Vektor;
use crate::zeit::Schritt;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Umgebung {
    /// Fallbeschleunigung im Blatt in m/s². Null heisst schwerelos.
    pub schwere: Vektor,
    pub luft: Luft,
    /// Tempo der Luft gegenüber dem Blatt in m/s.
    pub stroemung: Vektor,
    /// Höhe des ruhenden Meers im Blatt in m. `None`, wo es keines gibt.
    pub meer: Option<f64>,
    /// Kann leer sein.
    pub sonnen: Arc<[Sonne]>,
}

/// Dichte 0 ist das Vakuum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Luft {
    /// kg/m³
    pub dichte: f64,
    /// Pa
    pub druck: f64,
    /// °C
    pub temperatur: f64,
    /// Relative Feuchte, 0 bis 1.
    pub feuchte: f64,
    /// Anteil am Volumen, 0 bis 1.
    pub sauerstoff: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sonne {
    /// Zeigt zur Sonne, Länge 1.
    pub richtung: Vektor,
    /// Linear in Rot, Grün und Blau, Weiss ist 1.
    pub farbe: [f32; 3],
    /// Beleuchtungsstärke quer zum Strahl in lx, ohne Luft dazwischen.
    pub staerke: f32,
}

impl Umgebung {
    /// Betrag der Schwere in m/s². Steht sie genau auf einer Achse, ist er bitgleich mit
    /// deren Wert.
    #[must_use]
    pub fn fallbeschleunigung(&self) -> f64 {
        self.schwere.laenge()
    }

    /// Richtung, in die etwas fällt, Länge 1. `None` ohne Schwere.
    #[must_use]
    pub fn unten(&self) -> Option<Vektor> {
        let g = self.fallbeschleunigung();
        (g > 0.0).then(|| self.schwere * g.recip())
    }
}

/// Beantwortet die Frage nach der Umgebung für ein Blatt.
pub trait Umfeld {
    /// `ort` liegt im Blatt, es gilt der Schritt `nr`.
    fn bei(&self, ort: &Feldort, nr: Schritt) -> Umgebung;
}
