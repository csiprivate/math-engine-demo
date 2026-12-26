//! Ausgetretener Wildwechsel: Eine flache, unregelmässige Vertiefung längs eines
//! Linienzugs. Sie gehört in die Höhe selbst, damit Bild, Körper, Sand und Wasser
//! dieselbe Form sehen.

use crate::zufall::lagen;
use glam::{DVec2, Vec2};

/// Halbe Breite der Trittfläche und so weit läuft sie aus, in m.
const BREIT: [f64; 2] = [0.10, 0.62];
/// So stark schwankt die Breite, in m.
const FRANST: f64 = 0.22;
/// Übliche Tiefe in m [V], dazu ihr Auf und Ab längs des Wegs.
const TIEFE: f64 = 0.040;
const SCHWANKT: f64 = 0.050;
/// So viel tiefer sind einzelne zertretene Stellen, in m [V].
const LOCH: f64 = 0.050;
/// An den Enden läuft der Weg auf dieser Strecke aus, in m.
const ENDE: f64 = 3.0;
/// Weiter reicht nichts, in m.
const REICHT: f64 = BREIT[1] + 0.5 * FRANST;
/// Kante einer Kachel für die Suche in m.
const KACHEL: f64 = 2.0;

pub struct Wildwechsel {
    saat: u64,
    /// Anfang und Ende jeder Strecke, dazu der Weg bis zum Anfang in m
    strecken: Vec<(DVec2, DVec2, f64)>,
    lang: f64,
    ecke: DVec2,
    zahl: [usize; 2],
    /// Strecken je Kachel, zeilenweise
    kacheln: Vec<Vec<u32>>,
}

impl Wildwechsel {
    #[must_use]
    pub fn neu(saat: u64, linie: &[Vec2]) -> Self {
        let mut lang = 0.0;
        let mut strecken = Vec::new();
        for w in linie.windows(2) {
            let (a, b) = (w[0].as_dvec2(), w[1].as_dvec2());
            if a != b {
                strecken.push((a, b, lang));
                lang += a.distance(b);
            }
        }
        let punkte = || strecken.iter().flat_map(|(a, b, _)| [*a, *b]);
        let ecke = punkte().reduce(DVec2::min).unwrap_or_default() - REICHT;
        let bis = punkte().reduce(DVec2::max).unwrap_or_default() + REICHT;
        let feld = |p: DVec2| ((p - ecke) / KACHEL).floor().as_usizevec2().to_array();
        let zahl = feld(bis).map(|k| k + 1);
        let mut kacheln = vec![Vec::new(); zahl[0] * zahl[1]];
        for (nr, (a, b, _)) in (0..).zip(&strecken) {
            let (von, bis) = (feld(a.min(*b) - REICHT), feld(a.max(*b) + REICHT));
            for y in von[1]..=bis[1].min(zahl[1] - 1) {
                for x in von[0]..=bis[0].min(zahl[0] - 1) {
                    kacheln[y * zahl[0] + x].push(nr);
                }
            }
        }
        Self {
            saat,
            strecken,
            lang,
            ecke,
            zahl,
            kacheln,
        }
    }

    /// So viel tiefer liegt der Ort, in m. Neben dem Weg genau 0.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn vertiefung(&self, p: DVec2) -> f64 {
        let k = ((p - self.ecke) / KACHEL).floor();
        if k.min_element() < 0.0 || k.x as usize >= self.zahl[0] || k.y as usize >= self.zahl[1] {
            return 0.0;
        }
        let mut naechste = (REICHT, DVec2::ZERO, 0.0);
        for &nr in &self.kacheln[k.y as usize * self.zahl[0] + k.x as usize] {
            let (a, b, vorher) = self.strecken[nr as usize];
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let q = a + t * ab;
            let d = p.distance(q);
            if d < naechste.0 {
                naechste = (d, q, vorher + t * ab.length());
            }
        }
        let (d, q, weg) = naechste;
        if d >= REICHT {
            return 0.0;
        }
        let wert = |p, weite, anzahl, nr| f64::from(lagen(p, weite, anzahl, self.saat ^ nr));
        // Tiere treten nicht überall gleich, die Tiefe wechselt längs des Wegs.
        let loch = weich(0.12, 0.30, wert(q, 4.3, 1, 0x72));
        let tief = (TIEFE + SCHWANKT * wert(q, 2.1, 2, 0x71)).max(0.012) + LOCH * loch;
        let rand = d + FRANST * wert(p, 0.9, 1, 0x73).clamp(-0.5, 0.5);
        let ende = weich(0.0, ENDE, weg.min(self.lang - weg));
        tief * (1.0 - weich(BREIT[0], BREIT[1], rand)) * ende
    }
}

fn weich(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
