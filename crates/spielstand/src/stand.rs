//! Ein Spielstand im Speicher.

use std::collections::{BTreeMap, BTreeSet};

/// Kleinere Kennungen gehören zu Feldern auf der Karte, ab hier sind es Blöcke.
pub(crate) const BLOCK_AB: u16 = 1000;

/// Daten von der CPU mit fester Kennung, etwa die Lage des Spielers.
pub type Block = (u16, Vec<u8>);

type Bytes = Box<dyn FnOnce() -> Vec<u8> + Send>;

/// Ein Teil von vielem, das auf der CPU liegt und sich selten ändert, etwa eine Seite mit
/// Spuren. Wer es meldet, nennt nur, was sich seit dem letzten Mal geändert hat.
pub struct Stueck {
    pub kennung: u16,
    pub nr: u32,
    /// `None`, wenn es wegfällt.
    pub daten: Option<Bytes>,
}

impl Stueck {
    pub fn neu(kennung: u16, nr: u32, daten: impl FnOnce() -> Vec<u8> + Send + 'static) -> Self {
        Self {
            kennung,
            nr,
            daten: Some(Box::new(daten)),
        }
    }

    #[must_use]
    pub const fn weg(kennung: u16, nr: u32) -> Self {
        Self {
            kennung,
            nr,
            daten: None,
        }
    }
}

/// Ein geladener Stand, noch auf der CPU.
#[derive(Default)]
pub struct Geladen {
    pub schritt: kern::zeit::Schritt,
    pub bloecke: BTreeMap<u16, Vec<u8>>,
    pub stuecke: BTreeMap<(u16, u32), Vec<u8>>,
    pub felder: BTreeSet<u16>,
    /// Was dem Spieler zu sagen ist, etwa verlorene Teile.
    pub hinweise: Vec<String>,
    /// Namen der Teile, die neu beginnen.
    pub neu: Vec<String>,
}

impl Geladen {
    #[must_use]
    pub fn block(&self, kennung: u16) -> Option<Vec<u8>> {
        self.bloecke.get(&kennung).cloned()
    }

    #[must_use]
    pub fn stuecke(&self, kennung: u16) -> Vec<(u32, Vec<u8>)> {
        self.stuecke
            .range((kennung, 0)..=(kennung, u32::MAX))
            .map(|((_, nr), daten)| (*nr, daten.clone()))
            .collect()
    }

    /// Steht dieses Feld im Stand?
    #[must_use]
    pub fn hat_feld(&self, kennung: u16) -> bool {
        self.felder.contains(&kennung)
    }

    /// Lässt die Summe eines Felds ungeprüft, etwa weil heute andere Kacheln zählen.
    pub fn summe_vergessen(&mut self, kennung: u16) {
        self.felder.remove(&kennung);
    }
}
