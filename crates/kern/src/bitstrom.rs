//! Verlustfreie Kodierung ganzzahliger Felder.
//!
//! Jeder Wert wird aus seinen Nachbarn vorhergesagt, der Rest geht durch einen
//! arithmetischen Kodierer mit lernenden Wahrscheinlichkeiten. Glatte
//! Änderungen kosten dadurch nur Bruchteile eines Bits je Zelle.

use crate::kodierung::{Gelesen, Lesefehler};

/// Wahrscheinlichkeit einer Null in 1/4096. Eine Kachel hat nur 1024 Zellen,
/// die ersten Beobachtungen zählen deshalb stärker.
#[derive(Clone, Copy)]
struct Neigung {
    null: u16,
    traegheit: u8,
}

const MITTE: Neigung = Neigung {
    null: 2048,
    traegheit: 1,
};
const TRAEGHEIT_MAX: u8 = 5;
/// Ab dieser Breite rückt der Kodierer ein Byte weiter.
const SCHMAL: u32 = 1 << 24;

impl Neigung {
    fn lernen(&mut self, bit: bool) {
        if bit {
            self.null -= self.null >> self.traegheit;
        } else {
            self.null += (4096 - self.null) >> self.traegheit;
        }
        // Beide Seiten müssen möglich bleiben.
        self.null = self.null.clamp(16, 4080);
        self.traegheit = (self.traegheit + 1).min(TRAEGHEIT_MAX);
    }
}

struct Kodierer {
    tief: u64,
    breite: u32,
    /// Letztes Byte und Anzahl folgender 0xff, die ein Übertrag noch ändert.
    vorrat: Option<u8>,
    offen: usize,
    aus: Vec<u8>,
}

impl Kodierer {
    #[expect(clippy::cast_possible_truncation)]
    fn schieben(&mut self) {
        let uebertrag = (self.tief >> 32) as u8;
        let byte = (self.tief >> 24) as u8;
        if byte != 0xff || uebertrag != 0 {
            if let Some(v) = self.vorrat {
                self.aus.push(v.wrapping_add(uebertrag));
            }
            let voll = 0xffu8.wrapping_add(uebertrag);
            self.aus.extend(std::iter::repeat_n(voll, self.offen));
            self.offen = 0;
            self.vorrat = Some(byte);
        } else {
            self.offen += 1;
        }
        self.tief = (self.tief & 0x00ff_ffff) << 8;
    }

    fn nachruecken(&mut self) {
        while self.breite < SCHMAL {
            self.breite <<= 8;
            self.schieben();
        }
    }

    fn bit(&mut self, n: &mut Neigung, bit: bool) {
        let grenze = (self.breite >> 12) * u32::from(n.null);
        if bit {
            self.tief += u64::from(grenze);
            self.breite -= grenze;
        } else {
            self.breite = grenze;
        }
        n.lernen(bit);
        self.nachruecken();
    }

    fn roh(&mut self, w: u64, bits: u32) {
        for i in (0..bits).rev() {
            self.breite >>= 1;
            if w >> i & 1 == 1 {
                self.tief += u64::from(self.breite);
            }
            self.nachruecken();
        }
    }

    fn ende(mut self) -> Vec<u8> {
        for _ in 0..5 {
            self.schieben();
        }
        // Fehlende Bytes liest der Dekodierer als null.
        while self.aus.last() == Some(&0) {
            self.aus.pop();
        }
        self.aus
    }
}

struct Dekodierer<'a> {
    wert: u32,
    breite: u32,
    rest: std::slice::Iter<'a, u8>,
}

impl Dekodierer<'_> {
    fn nachruecken(&mut self) {
        while self.breite < SCHMAL {
            self.breite <<= 8;
            self.wert = self.wert << 8 | u32::from(self.rest.next().copied().unwrap_or(0));
        }
    }

    fn bit(&mut self, n: &mut Neigung) -> bool {
        let grenze = (self.breite >> 12) * u32::from(n.null);
        let bit = self.wert >= grenze;
        if bit {
            self.wert -= grenze;
            self.breite -= grenze;
        } else {
            self.breite = grenze;
        }
        n.lernen(bit);
        self.nachruecken();
        bit
    }

    fn roh(&mut self, bits: u32) -> u64 {
        let mut w = 0;
        for _ in 0..bits {
            self.breite >>= 1;
            let bit = self.wert >= self.breite;
            if bit {
                self.wert -= self.breite;
            }
            w = w << 1 | u64::from(bit);
            self.nachruecken();
        }
        w
    }
}

/// Stellenzahl des grössten Restes. Differenzen zweier `u32` brauchen mit
/// Vorhersage und Vorzeichen höchstens 36 Bit.
const STELLEN: usize = 36;

/// Lernt die Stellenzahl eines Restes, getrennt nach Unruhe der Nachbarn.
struct Modell {
    null: [Neigung; 9],
    stellen: [[Neigung; STELLEN]; 5],
    oberstes: [Neigung; STELLEN + 1],
}

impl Modell {
    const fn neu() -> Self {
        Self {
            null: [MITTE; 9],
            stellen: [[MITTE; STELLEN]; 5],
            oberstes: [MITTE; STELLEN + 1],
        }
    }
}

/// Zeile für Zeile, mit Zugriff auf die Reste links und oben.
struct Nachbarn<const B: usize> {
    oben: [u8; B],
    links: u8,
}

impl<const B: usize> Nachbarn<B> {
    /// Klassen für «ist null» und für die Stellenzahl.
    fn klassen(&self, x: usize) -> (usize, usize) {
        let (l, o) = (self.links, self.oben[x]);
        let grob = |s: u8| usize::from(s.min(4).div_ceil(2));
        let unruhe = usize::from(l + o).div_ceil(2);
        (
            grob(l) * 3 + grob(o),
            [0, 1, 2, 2, 3, 3, 3][unruhe.min(6)] + usize::from(unruhe > 9),
        )
    }

    fn merken(&mut self, x: usize, stellen: u8) {
        self.oben[x] = stellen;
        self.links = if x + 1 == B { 0 } else { stellen };
    }
}

/// Wie eine Zelle aus links, oben und schräg oben vorhergesagt wird.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Vorhersage {
    /// Setzt die Neigung fort, gut für glatte Mulden und Haufen.
    Ebene,
    /// Folgt an Kanten dem passenden Nachbarn, gut für Rauschen und Ränder.
    Kante,
}

impl Vorhersage {
    fn wert(self, links: i64, oben: i64, schraeg: i64) -> i64 {
        let (k, g) = (links.min(oben), links.max(oben));
        match self {
            Self::Kante if schraeg >= g => k,
            Self::Kante if schraeg <= k => g,
            _ => links + oben - schraeg,
        }
    }
}

fn umgebung<const B: usize>(art: Vorhersage, w: &[i64], i: usize) -> i64 {
    // Am Rand fehlt ein Nachbar, dort läuft die Neigung geradeaus weiter.
    let gerade = |schritt: usize, da: usize| match da {
        0 => 0,
        1 => w[i - schritt],
        _ => 2 * w[i - schritt] - w[i - 2 * schritt],
    };
    match (i % B, i / B) {
        (x, 0) => gerade(1, x),
        (0, y) => gerade(B, y),
        _ => art.wert(w[i - 1], w[i - B], w[i - B - 1]),
    }
}

/// Kodiert ein Raster der Breite `B`. Beträge müssen unter 2³³ liegen.
#[expect(clippy::cast_possible_truncation)]
pub(crate) fn feld_kodieren<const B: usize>(werte: &[i64]) -> Vec<u8> {
    let stellenzahl = |art| -> u32 {
        let reste = (0..werte.len()).map(|i| werte[i] - umgebung::<B>(art, werte, i));
        reste.map(|r| 64 - r.unsigned_abs().leading_zeros()).sum()
    };
    let art = if stellenzahl(Vorhersage::Ebene) < stellenzahl(Vorhersage::Kante) {
        Vorhersage::Ebene
    } else {
        Vorhersage::Kante
    };
    let mut k = Kodierer {
        tief: 0,
        breite: u32::MAX,
        vorrat: None,
        offen: 0,
        aus: Vec::new(),
    };
    k.roh(u64::from(art == Vorhersage::Ebene), 1);
    let mut m = Modell::neu();
    let mut n = Nachbarn::<B> {
        oben: [0; B],
        links: 0,
    };
    for (i, w) in werte.iter().enumerate() {
        let rest = w - umgebung::<B>(art, werte, i);
        let betrag = rest.unsigned_abs();
        let stellen = 64 - betrag.leading_zeros();
        let (a, b) = n.klassen(i % B);
        k.bit(&mut m.null[a], stellen > 0);
        if stellen > 0 {
            for s in 1..stellen {
                k.bit(&mut m.stellen[b][s as usize], true);
            }
            k.bit(&mut m.stellen[b][stellen as usize], false);
            if stellen > 1 {
                let zweites = betrag >> (stellen - 2) & 1 == 1;
                k.bit(&mut m.oberstes[stellen as usize], zweites);
                k.roh(betrag, stellen - 2);
            }
            k.roh(u64::from(rest < 0), 1);
        }
        n.merken(i % B, stellen as u8);
    }
    k.ende()
}

/// Umkehrung von [`feld_kodieren`]. Beliebige Eingaben enden immer nach
/// `anzahl` Werten.
#[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn feld_dekodieren<const B: usize>(daten: &[u8], anzahl: usize) -> Gelesen<Vec<i64>> {
    let mut k = Dekodierer {
        wert: 0,
        breite: u32::MAX,
        rest: daten.iter(),
    };
    for _ in 0..4 {
        k.wert = k.wert << 8 | u32::from(k.rest.next().copied().unwrap_or(0));
    }
    let art = if k.roh(1) == 1 {
        Vorhersage::Ebene
    } else {
        Vorhersage::Kante
    };
    let mut m = Modell::neu();
    let mut n = Nachbarn::<B> {
        oben: [0; B],
        links: 0,
    };
    let mut werte = Vec::with_capacity(anzahl);
    for i in 0..anzahl {
        let (a, b) = n.klassen(i % B);
        let mut stellen = 0;
        let mut rest = 0;
        if k.bit(&mut m.null[a]) {
            stellen = 1;
            while k.bit(
                m.stellen[b]
                    .get_mut(stellen)
                    .ok_or(Lesefehler::Ungueltig("Feldwert"))?,
            ) {
                stellen += 1;
            }
            let mut betrag = 1;
            if stellen > 1 {
                betrag = betrag << 1 | u64::from(k.bit(&mut m.oberstes[stellen]));
                let rest = stellen as u32 - 2;
                betrag = betrag << rest | k.roh(rest);
            }
            rest = betrag as i64;
            if k.roh(1) == 1 {
                rest = -rest;
            }
        }
        werte.push(0);
        let w = umgebung::<B>(art, &werte, i) + rest;
        if w.unsigned_abs() >= 1 << 33 {
            return Err(Lesefehler::Ungueltig("Feldwert"));
        }
        werte[i] = w;
        n.merken(i % B, stellen as u8);
    }
    Ok(werte)
}
