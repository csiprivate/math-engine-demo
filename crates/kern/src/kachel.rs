//! Kacheln bleibender Felder wie Sand oder Feuchte.
//!
//! Zellen führen Stoffmengen als Ganzzahl. Eine Umlagerung bucht denselben
//! Betrag ab und zu, die Bilanz geht deshalb immer exakt auf.

use std::sync::Arc;

use crate::bitstrom::{feld_dekodieren, feld_kodieren};
use crate::kennung::{ObjektId, StoffId};
use crate::kodierung::{Entpacker, Gelesen, Kodiert, Lesefehler, Packer};
use crate::pruefsumme::Pruefsumme;

/// Zellen je Kante.
pub const KANTE: usize = 32;
/// Zellen je Kachel.
pub const ZELLEN: usize = KANTE * KANTE;
/// Kantenlänge einer Zelle auf Stufe 0 in Metern, jede Stufe verdoppelt sie.
pub const ZELLMASS: f64 = 1e-3;
/// Höchste erlaubte Stufe, eine Kachel misst dort rund 2 km.
pub const STUFE_MAX: u8 = 16;

/// Eine Kachel hängt an ihrem Träger, etwa am Boden oder an einem
/// Schiffsdeck, und nie an einer Zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KachelId {
    pub traeger: ObjektId,
    pub stoff: StoffId,
    pub stufe: u8,
    pub koord: [i32; 3],
}

impl KachelId {
    /// Kantenlänge der ganzen Kachel in Metern.
    #[must_use]
    pub fn mass(&self) -> f64 {
        KANTE as f64 * ZELLMASS * f64::from(1u32 << self.stufe)
    }

    /// Ob sich die Rechenränder berühren. Verschiedene Stoffe am selben Ort
    /// gehören ebenfalls zusammen.
    #[must_use]
    pub fn benachbart(&self, b: &Self) -> bool {
        self.traeger == b.traeger
            && self.stufe == b.stufe
            && self
                .koord
                .iter()
                .zip(b.koord)
                .all(|(a, b)| a.abs_diff(b) <= 1)
    }
}

impl Kodiert for KachelId {
    fn schreiben(&self, p: &mut Packer) {
        self.traeger.schreiben(p);
        self.stoff.schreiben(p);
        p.u8(self.stufe);
        for k in self.koord {
            p.ganz(k.into());
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let (traeger, stoff, stufe) = (ObjektId::lesen(e)?, StoffId::lesen(e)?, e.u8()?);
        if stufe > STUFE_MAX {
            return Err(Lesefehler::Ungueltig("Kachelstufe"));
        }
        let mut koord = [0; 3];
        for k in &mut koord {
            *k = i32::try_from(e.ganz()?).map_err(|_| Lesefehler::Ungueltig("Kachelort"))?;
        }
        Ok(Self {
            traeger,
            stoff,
            stufe,
            koord,
        })
    }
}

/// Unveränderlicher Inhalt einer Kachel mit fertiger Prüf- und Mengensumme.
#[derive(Debug)]
pub struct Kachelinhalt {
    mengen: [u32; ZELLEN],
    summe: Pruefsumme,
    gesamt: u64,
}

impl PartialEq for Kachelinhalt {
    fn eq(&self, b: &Self) -> bool {
        self.mengen == b.mengen
    }
}

impl Kachelinhalt {
    /// Mengen in Mikrogramm, Zeile für Zeile.
    #[must_use]
    pub fn neu(mengen: [u32; ZELLEN]) -> Arc<Self> {
        let mut bytes = [0; ZELLEN * 4];
        for (b, m) in bytes.as_chunks_mut().0.iter_mut().zip(mengen) {
            *b = m.to_le_bytes();
        }
        Arc::new(Self {
            mengen,
            summe: Pruefsumme::von(0, &bytes),
            gesamt: mengen.iter().map(|m| u64::from(*m)).sum(),
        })
    }

    #[must_use]
    pub const fn mengen(&self) -> &[u32; ZELLEN] {
        &self.mengen
    }

    #[must_use]
    pub const fn pruefsumme(&self) -> Pruefsumme {
        self.summe
    }

    /// Stoffmenge der ganzen Kachel in Mikrogramm.
    #[must_use]
    pub const fn gesamt(&self) -> u64 {
        self.gesamt
    }

    /// Umgelagerte Menge gegenüber `alt`: was irgendwo dazugekommen ist.
    #[must_use]
    pub fn zugang(&self, alt: &Self) -> u64 {
        self.mengen
            .iter()
            .zip(alt.mengen)
            .map(|(n, a)| u64::from(n.saturating_sub(a)))
            .sum()
    }

    /// Schreibt nur den Unterschied zu `alt`, der Leser muss `alt` kennen.
    pub fn schreiben_gegen(&self, alt: Option<&Self>, p: &mut Packer) {
        let werte: Vec<i64> = match alt {
            Some(a) => self
                .mengen
                .iter()
                .zip(a.mengen)
                .map(|(n, a)| i64::from(*n) - i64::from(a))
                .collect(),
            None => self.mengen.iter().map(|n| i64::from(*n)).collect(),
        };
        p.bytes(&feld_kodieren::<KANTE>(&werte));
    }

    pub fn lesen_gegen(alt: Option<&Self>, e: &mut Entpacker) -> Gelesen<Arc<Self>> {
        let werte = feld_dekodieren::<KANTE>(e.bytes()?, ZELLEN)?;
        let mut mengen = alt.map_or([0; ZELLEN], |a| a.mengen);
        for (m, w) in mengen.iter_mut().zip(werte) {
            *m = u32::try_from(i64::from(*m) + w)
                .map_err(|_| Lesefehler::Ungueltig("Stoffmenge"))?;
        }
        Ok(Self::neu(mengen))
    }
}

/// Stufe der Bodenkacheln: 32 × 32 Zellen zu rund 3,2 cm, die Kachel misst 1,024 m.
pub const BODENSTUFE: u8 = 5;

/// Dicke des losen Bodens je Zelle in Nanometern, wie `sand` sie rechnet. Reicht bis
/// 4,29 m. Ein eigener Typ, damit niemand Dicken als Mengen in Mikrogramm bucht: Dafür
/// fehlt noch die Dichte.
#[derive(Clone, Debug, PartialEq)]
pub struct Bodenkachel(Arc<Kachelinhalt>);

impl Bodenkachel {
    /// Dicken Zeile für Zeile, `z` läuft aussen.
    #[must_use]
    pub fn neu(dicken: [u32; ZELLEN]) -> Self {
        Self(Kachelinhalt::neu(dicken))
    }

    #[must_use]
    pub fn dicken(&self) -> &[u32; ZELLEN] {
        self.0.mengen()
    }

    #[must_use]
    pub fn pruefsumme(&self) -> Pruefsumme {
        self.0.pruefsumme()
    }

    /// Summe aller Dicken, für die Bilanz auf das Nanometer.
    #[must_use]
    pub fn gesamt(&self) -> u64 {
        self.0.gesamt()
    }

    /// Schreibt nur den Unterschied zum erzeugten Boden, der Leser muss ihn kennen.
    pub fn schreiben_gegen(&self, erzeugt: Option<&Self>, p: &mut Packer) {
        self.0.schreiben_gegen(erzeugt.map(|e| &*e.0), p);
    }

    /// # Errors
    ///
    /// Bei beschädigten Bytes, oder wenn `erzeugt` nicht zu ihnen passt.
    pub fn lesen_gegen(erzeugt: Option<&Self>, e: &mut Entpacker) -> Gelesen<Self> {
        Kachelinhalt::lesen_gegen(erzeugt.map(|e| &*e.0), e).map(Self)
    }
}
