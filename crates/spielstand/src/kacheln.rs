//! Stücke des Spielstands, die zu einer Weltkachel gehören, etwa Boden oder Wasser
//! ausserhalb des gerechneten Bereichs.
//!
//! Der Name der Kachel steht im Stück selbst. Seine Nummer im Stand ist nur eine laufende
//! Zahl, sie sagt nichts über den Ort. So reicht der Name über jede Entfernung und auf jedes
//! Blatt, siehe `docs/recherche/planetentauglich.md`, Regel 9.

use crate::Stueck;
use kern::{
    kennung::{BezugId, Kachelname},
    kodierung::{Entpacker, Gelesen, Lesefehler, Packer},
};
use std::{collections::BTreeMap, sync::Arc};

const FASSUNG: u8 = 1;

/// Ein Stück und was das Paket hineinlegte.
fn lesen(bytes: &[u8]) -> Gelesen<(Kachelname, &[u8])> {
    let mut e = Entpacker::neu(bytes);
    if e.u8()? != FASSUNG {
        return Err(Lesefehler::Ungueltig("Fassung einer Kachel"));
    }
    let blatt = BezugId(e.u32()?);
    let mut ganz = || {
        let w = i32::try_from(e.ganz()?);
        w.map_err(|_| Lesefehler::Ungueltig("Ort einer Kachel"))
    };
    let (z, x) = (ganz()?, ganz()?);
    Ok((Kachelname { blatt, z, x }, e.rest()))
}

/// Welche Kachel unter welcher Nummer im Stand liegt. Eine für jede Kennung.
#[derive(Default)]
pub struct Kachelstuecke {
    nummern: BTreeMap<Kachelname, u32>,
    naechste: u32,
}

impl Kachelstuecke {
    /// Das Stück für den nächsten Schnitt, ohne `daten` verschwindet es aus dem Stand. Nichts,
    /// wenn es dort nie stand.
    pub fn stueck(
        &mut self,
        kennung: u16,
        name: Kachelname,
        daten: Option<Arc<[u8]>>,
    ) -> Option<Stueck> {
        let Some(daten) = daten else {
            let nr = self.nummern.remove(&name)?;
            return Some(Stueck::weg(kennung, nr));
        };
        let nr = *self.nummern.entry(name).or_insert_with(|| {
            // Freie Nummern vergibt es nicht neu, im selben Schnitt stünde sonst eine doppelt.
            let nr = self.naechste;
            self.naechste += 1;
            nr
        });
        Some(Stueck::neu(kennung, nr, move || {
            let mut p = Packer::default();
            p.u8(FASSUNG);
            p.u32(name.blatt.0);
            p.ganz(name.z.into());
            p.ganz(name.x.into());
            p.0.extend_from_slice(&daten);
            p.0
        }))
    }

    /// Beginnt mit den Stücken eines geladenen Stands. Liefert deren Kacheln und die Zahl der
    /// unlesbaren.
    #[must_use]
    pub fn laden(stuecke: &[(u32, Vec<u8>)]) -> (Self, Vec<(Kachelname, Vec<u8>)>, usize) {
        let mut neu = Self::default();
        let mut kacheln = Vec::new();
        for (nr, bytes) in stuecke {
            neu.naechste = neu.naechste.max(nr + 1);
            if let Ok((name, daten)) = lesen(bytes) {
                neu.nummern.insert(name, *nr);
                kacheln.push((name, daten.to_vec()));
            }
        }
        let unlesbar = stuecke.len() - kacheln.len();
        (neu, kacheln, unlesbar)
    }
}
