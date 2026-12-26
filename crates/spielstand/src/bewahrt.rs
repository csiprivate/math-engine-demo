//! Wie ein Paket seinen Zustand in den Spielstand gibt und zurückbekommt.
//!
//! Felder auf der Karte meldet es als [`Quelle`], Zustand auf der CPU als [`Block`]
//! über eine [`Blockart`]. Was es sonst auf der Karte hält, steht mit
//! [`grafik::verbleib::Verbleib`] in seiner Liste `VERBLEIB`.
//!
//! Damit auf der CPU nichts vergessen geht, zerlegt jedes `packen` seinen Typ ganz,
//! also `let Self { ort, bild: _ } = self;` ohne `..`. Ein neues Feld übersetzt dann
//! erst, wenn jemand darüber entschieden hat.
//!
//! | Kennungen | Felder | Blöcke |
//! |---|---|---|
//! | `sand` | 10 bis 29 | 1020 bis 1029 |
//! | `fels` samt Bruch | 30 bis 39 | 1030 bis 1039 |
//! | `physik` | 40 bis 49 | 1040 bis 1049 |
//! | `pflanzen`, `pflanzenbild` | 50 bis 69 | 1050 bis 1069: 1050 gepflückte Halme |
//! | `wasser` | keine | 1070 bis 1079 |
//! | Wetter, Feuer | keine | 1080 bis 1089, 1090 bis 1099 |
//! | `spiel` | keine | 1000 bis 1019: 1000 Spieler, 1001 Lage des Bereichs, 1002 Zähler der Kennungen, 1010 loses Holz |
//! | Zusätze eines Spiels | keine | 1200 bis 1299 mit fester Nummer je Zusatz, ihre Stücke 1300 bis 1399 |

use crate::{Block, Geladen, Stueck, quelle::Quelle};
use grafik::{Geraet, wgpu};
use kern::{
    kodierung::{Entpacker, Gelesen, Packer},
    zeit::Schritt,
};

/// Ein Baustein mit bleibendem Zustand. `U` ist, was er zum Herstellen braucht, im
/// Spiel die Szene. Ohne eigene Methoden gibt er nichts in den Spielstand.
pub trait Bewahrt<U: ?Sized> {
    /// Felder auf der Karte, immer dieselben in derselben Folge.
    fn quellen(&self) -> Vec<Quelle<'_>> {
        Vec::new()
    }

    /// Zustand der CPU nach dem letzten Schritt.
    fn bloecke(&self) -> Vec<Block> {
        Vec::new()
    }

    /// Stücke, die sich seit dem letzten Aufruf geändert haben oder weggefallen sind. Läuft
    /// einmal je Schnitt, gleich nach [`Self::bloecke`].
    fn stuecke(&mut self) -> Vec<Stueck> {
        Vec::new()
    }

    /// Alle Blöcke, die [`Self::bloecke`] liefern kann. Liest einer die Fassung in der
    /// Datei nicht mehr, beginnt er neu, und der alte Lauf bleibt als Kopie liegen.
    fn blockarten(&self) -> Vec<Blockart> {
        Vec::new()
    }

    /// Gleicht vor dem Schnitt offene Beträge ab, im Befehlspuffer nach Schritt `nr`.
    /// `false`, wenn die Felder gerade nicht zusammenpassen, dann fragt das nächste
    /// Bild wieder. Darf danach nichts mehr rechnen, was andere Pakete liest.
    fn abgleichen(
        &mut self,
        _g: &Geraet,
        _umgebung: &U,
        _befehle: &mut wgpu::CommandEncoder,
        _nr: Schritt,
    ) -> bool {
        true
    }

    /// In welcher Folge die Felder zurückkehren. Nach jeder Stufe kommt
    /// [`Self::geladen`]. Wer erst aus einem Feld etwas ableiten muss, bevor das
    /// nächste gilt, nennt mehrere.
    fn stufen(&self) -> Vec<Vec<u16>> {
        vec![self.quellen().iter().map(|q| q.kennung).collect()]
    }

    /// Die Felder dieser Stufe stehen auf der Karte. Hier entsteht, was daraus folgt,
    /// und in der letzten Stufe, was in [`Self::bloecke`] stand. Darf warten.
    ///
    /// # Errors
    /// Wenn die Karte versagt. Ein fehlender oder fremder Block ist kein Fehler.
    fn geladen(
        &mut self,
        _g: &Geraet,
        _umgebung: &U,
        _stufe: usize,
        _geladen: &mut Geladen,
    ) -> Result<(), String> {
        Ok(())
    }
}

/// Ein Block mit Namen für Hinweise. Die Fassung steigt, sobald sich ändert, was die
/// Bytes bedeuten, ältere Blöcke fallen dann mit einem Hinweis weg.
#[derive(Clone, Copy, Debug)]
pub struct Blockart {
    pub kennung: u16,
    pub fassung: u16,
    /// Älteste Fassung, die der Block noch liest, siehe [`Self::lesen_ab`]. Gleich
    /// `fassung`, wenn er mit älteren neu beginnt. [`Self::OHNE_VERLUST`], wenn er in einem
    /// älteren Stand fehlen darf.
    pub liest_ab: u16,
    /// Im Nominativ mit Artikel, etwa «Das Wetter».
    pub name: &'static str,
}

impl Blockart {
    /// Für [`Self::liest_ab`]: Fehlt der Block in einem älteren Stand, geht dem Spieler nichts
    /// verloren, und er erfährt nichts davon. Unlesbar steht er weiter in
    /// [`Geladen::neu`]. So ein Block liest alle seine Fassungen.
    pub const OHNE_VERLUST: u16 = 0;

    pub fn packen(&self, inhalt: impl FnOnce(&mut Packer)) -> Block {
        let mut p = Packer::default();
        p.zahl(self.fassung.into());
        inhalt(&mut p);
        (self.kennung, p.0)
    }

    /// Fassung in einem gepackten Block, `None` ohne lesbare Zahl.
    pub(crate) fn fassung_in(daten: &[u8]) -> Option<u64> {
        Entpacker::neu(daten).zahl().ok()
    }

    /// Ob der Spieler erfahren muss, dass dieser Block neu beginnt.
    pub(crate) fn beginnt_neu(&self, daten: Option<&[u8]>) -> bool {
        daten.map_or(self.liest_ab != Self::OHNE_VERLUST, |d| !self.liest(d))
    }

    pub(crate) fn liest(&self, daten: &[u8]) -> bool {
        let lesbar = u64::from(self.liest_ab)..=u64::from(self.fassung);
        Self::fassung_in(daten).is_some_and(|f| lesbar.contains(&f))
    }

    /// Wie [`Self::lesen_ab`] für einen Block, der nur seine heutige Fassung liest.
    pub fn lesen<T>(
        &self,
        geladen: &mut Geladen,
        inhalt: impl FnOnce(&mut Entpacker<'_>) -> Gelesen<T>,
    ) -> Option<T> {
        let einzige = self.liest_ab == Self::OHNE_VERLUST && self.fassung == 1;
        assert!(
            einzige || self.liest_ab == self.fassung,
            "{}: lesen_ab nehmen",
            self.name
        );
        self.lesen_ab(geladen, |e, _| inhalt(e))
    }

    /// Liest den Block ab der Fassung `liest_ab`, `inhalt` bekommt die der Datei dazu.
    /// `None`, wenn der Block fehlt, eine andere Fassung hat oder nicht aufgeht. Die
    /// ersten beiden Fälle stehen seit dem Öffnen in [`Geladen::neu`], der dritte kommt
    /// hier dazu.
    pub fn lesen_ab<T>(
        &self,
        geladen: &mut Geladen,
        inhalt: impl FnOnce(&mut Entpacker<'_>, u16) -> Gelesen<T>,
    ) -> Option<T> {
        let daten = geladen.block(self.kennung)?;
        let wert = self.entpacken(&daten, inhalt)?;
        wert.map_err(|grund| {
            println!("Block {} im Spielstand ist unlesbar: {grund}", self.kennung);
            geladen.neu.push(self.name.to_owned());
        })
        .ok()
    }

    /// `None` bei einer Fassung, die der Block nicht liest.
    fn entpacken<T>(
        &self,
        daten: &[u8],
        inhalt: impl FnOnce(&mut Entpacker<'_>, u16) -> Gelesen<T>,
    ) -> Option<Gelesen<T>> {
        if !self.liest(daten) {
            return None;
        }
        let mut e = Entpacker::neu(daten);
        Some(e.zahl().and_then(|fassung| {
            let fassung = u16::try_from(fassung).unwrap_or(self.fassung);
            let wert = inhalt(&mut e, fassung)?;
            e.fertig()?;
            Ok(wert)
        }))
    }
}
