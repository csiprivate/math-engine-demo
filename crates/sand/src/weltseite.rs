//! Nummern der Spurseiten nach Weltort.

use crate::spurpack::{aus_halb, zu_halb};

/// Seiten je Kante des Bereichs, so viele Plätze hat die Tafel in jeder Richtung.
const KANTE: i32 = 256;
/// Punkte einer feinen und einer groben Seite je Kante.
const FEIN: usize = 128;
const GROB: usize = 32;

/// Eine Seite zu 0,256 m, gezählt ab -32,768 m wie [`szene::bereich::Bereich::zelle`]. Die
/// Ordnung geht Zeile für Zeile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Weltseite {
    pub z: i32,
    pub x: i32,
}

impl Weltseite {
    pub const fn neu(x: i32, z: i32) -> Self {
        Self { z, x }
    }

    /// Stelle in der Tafel und im groben Bild.
    pub const fn stelle(self) -> u32 {
        ((self.z & (KANTE - 1)) * KANTE + (self.x & (KANTE - 1))).cast_unsigned()
    }

    /// Die Seite, die an dieser Stelle liegt, wenn der Bereich mit `erste` beginnt.
    pub const fn an_der_stelle(stelle: u32, erste: Self) -> Self {
        let stelle = stelle.cast_signed();
        let (x, z) = (stelle & (KANTE - 1), stelle >> 8 & (KANTE - 1));
        Self {
            x: erste.x + ((x - erste.x) & (KANTE - 1)),
            z: erste.z + ((z - erste.z) & (KANTE - 1)),
        }
    }

    pub const fn im_bereich(self, erste: Self) -> bool {
        let (x, z) = (self.x - erste.x, self.z - erste.z);
        x >= 0 && x < KANTE && z >= 0 && z < KANTE
    }

    /// Nummer im Spielstand: unten die Stelle, darüber das Gebiet, in dem die Seite liegt.
    /// Um den Nullpunkt ist das die Nummer, die Stände bis zum 24. Dezember 2026 hatten. Sie
    /// reicht 8,4 km weit, darüber hinaus gibt es keine.
    pub fn nummer(self) -> Option<u32> {
        let gebiet = |k: i32| {
            i8::try_from(k >> 8)
                .ok()
                .map(|k| u32::from(k.cast_unsigned()))
        };
        Some(gebiet(self.z)? << 24 | gebiet(self.x)? << 16 | self.stelle())
    }

    pub const fn von_nummer(nr: u32) -> Self {
        Self {
            z: gebiet_ab(nr >> 24) + (nr >> 8 & 255).cast_signed(),
            x: gebiet_ab(nr >> 16) + (nr & 255).cast_signed(),
        }
    }
}

#[expect(clippy::cast_possible_truncation)]
const fn gebiet_ab(k: u32) -> i32 {
    (k as u8).cast_signed() as i32 * KANTE
}

/// Stück des groben Bilds aus einer feinen Seite, gerechnet wie `mitteln` in `spurgrob.wgsl`.
/// Was auf Steinen liegt, zählt nicht mit.
pub fn vergroebern(form: &[u16], dicke: Option<&[u16]>) -> Box<[u16]> {
    let je = FEIN / GROB;
    (0..GROB * GROB)
        .map(|k| {
            let (x, y) = (k % GROB * je, k / GROB * je);
            let punkte = (0..je * je).map(|i| (y + i / je) * FEIN + x + i % je);
            let offen = punkte.filter(|p| dicke.is_none_or(|d| aus_halb(d[*p]) <= 0.0));
            let (summe, zahl) =
                offen.fold((0.0, 0.0_f32), |(s, n), p| (s + aus_halb(form[p]), n + 1.0));
            zu_halb(summe / zahl.max(1.0))
        })
        .collect()
}
