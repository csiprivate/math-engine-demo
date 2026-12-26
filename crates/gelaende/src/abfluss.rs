//! Abfluss über alle tieferen Nachbarn und Abtrag entlang der Bäche.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Reihenfolge der acht Nachbarn: erst die geraden, dann die schrägen.
pub const NACHBARN: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];
pub const LAENGE: [f32; 8] = [
    1.0,
    1.0,
    1.0,
    1.0,
    std::f32::consts::SQRT_2,
    std::f32::consts::SQRT_2,
    std::f32::consts::SQRT_2,
    std::f32::consts::SQRT_2,
];

/// Auch ohne Bach trägt Regen einen Hang ab, als käme Wasser von so vielen m².
/// Ohne diesen Anteil stünden alle Hänge genau im steilsten erlaubten Winkel.
const HANGWASSER: f32 = 120.0;

/// Versatz der Nachbarn im Feld. Land darf den Rand des Blatts nicht berühren.
pub fn versatz(n: usize) -> [isize; 8] {
    NACHBARN.map(|(x, y)| y as isize * n as isize + x as isize)
}

/// Schlüssel, der wie die Höhe sortiert. Bei gleicher Höhe zählt die Zelle,
/// damit die Reihenfolge feststeht. `tief` macht jede Höhe positiv.
fn schluessel(h: f32, tief: f32, k: usize) -> Reverse<u64> {
    Reverse(u64::from((h + tief).to_bits()) << 32 | k as u64)
}

/// Tiefer liegt auf dem Blatt nichts. Höhen unterscheidet die Ordnung damit auf 0,5 mm.
const MEERESGRUND: f32 = 4096.0;

/// Land und die Wasserzellen, die daran grenzen.
pub struct Landmaske {
    pub land: Vec<bool>,
    ufer: Vec<u32>,
    zahl: usize,
}

impl Landmaske {
    pub fn neu(land: Vec<bool>, n: usize) -> Self {
        let versatz = versatz(n);
        let innen = |k: &usize| (1..n - 1).contains(&(k % n));
        let ufer = (n..n * (n - 1))
            .filter(innen)
            .filter(|k| !land[*k] && versatz.iter().any(|v| land[k.wrapping_add_signed(*v)]))
            .map(|k| k as u32)
            .collect();
        let zahl = land.iter().filter(|l| **l).count();
        Self { land, ufer, zahl }
    }
}

/// Landzellen von unten nach oben und die Höhe, bei der kein Wasser stehen
/// bleibt.
pub struct Flut {
    n: usize,
    weite: f32,
    /// Jede Zelle hat einen tieferen Nachbarn, der vorher in der Liste steht
    /// oder kein Land ist.
    pub ordnung: Vec<u32>,
    pub gefuellt: Vec<f32>,
}

impl Flut {
    /// Steigt vom Meer aus auf. Von Zelle zu Zelle geht es mindestens um
    /// `gefaelle` hinauf, Senken laufen damit voll und bekommen eine Neigung.
    pub fn neu(
        h: &[f32],
        maske: &Landmaske,
        n: usize,
        weite: f32,
        gefaelle: impl Fn(usize) -> f32,
    ) -> Self {
        Self::ueber(h, MEERESGRUND, maske, n, weite, gefaelle)
    }

    /// Wie [`Self::neu`], wenn keine Höhe unter -`tief` liegt. Je kleiner `tief`, desto
    /// feinere Unterschiede zählen.
    pub fn ueber(
        h: &[f32],
        tief: f32,
        maske: &Landmaske,
        n: usize,
        weite: f32,
        gefaelle: impl Fn(usize) -> f32,
    ) -> Self {
        let versatz = versatz(n);
        let land = &maske.land;
        let mut gefuellt = h.to_vec();
        let mut fertig: Vec<bool> = land.iter().map(|l| !l).collect();
        let mut ordnung = Vec::with_capacity(maske.zahl);
        let ufer = maske.ufer.iter().map(|k| *k as usize);
        let mut offen: BinaryHeap<_> = ufer.map(|k| schluessel(h[k], tief, k)).collect();
        while let Some(Reverse(s)) = offen.pop() {
            let k = (s & 0xffff_ffff) as usize;
            if land[k] {
                ordnung.push(k as u32);
            }
            for (v, l) in versatz.iter().zip(LAENGE) {
                let m = k.wrapping_add_signed(*v);
                if !fertig[m] {
                    fertig[m] = true;
                    gefuellt[m] = h[m].max(gefuellt[k] + gefaelle(m) * l * weite);
                    offen.push(schluessel(gefuellt[m], tief, m));
                }
            }
        }
        Self {
            n,
            weite,
            ordnung,
            gefuellt,
        }
    }

    /// Summiert `quelle` hangabwärts. Je steiler ein Nachbar liegt, desto mehr
    /// bekommt er. Ab der Menge `bach` bleibt das Wasser in einem Lauf.
    pub fn sammeln(&self, bach: f32, quelle: impl Fn(usize) -> f32) -> Vec<f32> {
        let versatz = versatz(self.n);
        let f = &self.gefuellt;
        let mut q = vec![0.0_f32; f.len()];
        for k in self.ordnung.iter().rev() {
            let k = *k as usize;
            let menge = q[k] + quelle(k);
            q[k] = menge;
            let mut anteil = [0.0_f32; 8];
            let mut summe = 0.0;
            let mut steilster = (0.0_f32, k);
            for ((v, l), a) in versatz.iter().zip(LAENGE).zip(&mut anteil) {
                let s = (f[k] - f[k.wrapping_add_signed(*v)]) / l;
                if s > 0.0 {
                    *a = s * s;
                    summe += *a;
                    if s > steilster.0 {
                        steilster = (s, k.wrapping_add_signed(*v));
                    }
                }
            }
            if menge > bach {
                q[steilster.1] += menge;
            } else if summe > 0.0 {
                for (v, a) in versatz.iter().zip(anteil) {
                    q[k.wrapping_add_signed(*v)] += menge * a / summe;
                }
            }
        }
        q
    }

    /// Ein Zeitschritt Abtrag: Einschneiden mit der Wurzel des Abflusses,
    /// danach rutscht nach, was steiler steht als erlaubt.
    ///
    /// Gerechnet wird von unten nach oben mit den neuen Höhen der Nachbarn.
    /// Dadurch bleibt jeder Schritt stabil, egal wie gross er ist.
    pub fn abtragen(
        &self,
        h: &mut [f32],
        q: &[f32],
        staerke: impl Fn(usize) -> f32,
        steilstens: impl Fn(usize, f32) -> f32,
    ) {
        let versatz = versatz(self.n);
        let f = &self.gefuellt;
        for k in &self.ordnung {
            let k = *k as usize;
            let c = staerke(k) * (q[k] + HANGWASSER).sqrt() / self.weite;
            let (mut oben, mut unten, mut summe) = (0.0, 0.0, 0.0);
            let mut nachbar = [(0.0_f32, 0.0_f32); 8];
            let mut zahl = 0;
            for (v, l) in versatz.iter().zip(LAENGE) {
                let m = k.wrapping_add_signed(*v);
                let s = (f[k] - f[m]) / l;
                if s > 0.0 {
                    let a = s * s;
                    summe += a;
                    oben += a / l * h[m];
                    unten += a / l;
                    nachbar[zahl] = (h[m], l * self.weite);
                    zahl += 1;
                }
            }
            if zahl == 0 {
                continue;
            }
            let teil = c / summe;
            let mut neu = (f[k] + teil * oben) / (1.0 + teil * unten);
            let steil = steilstens(k, neu);
            for (hoehe, l) in &nachbar[..zahl] {
                neu = neu.min(hoehe + steil * l);
            }
            h[k] = neu;
        }
    }
}
