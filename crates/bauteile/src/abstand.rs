//! Abstand und Normale zu Formen aus geschlossenen Netzen.
//!
//! Der nächste Punkt kommt genau aus den Dreiecken, nicht aus einem Raster.
//! Dünne Wände und Leitersprossen gehen deshalb nicht verloren. Innen und
//! aussen trennt die Normale der getroffenen Fläche, Kante oder Ecke, gewichtet
//! nach den Winkeln (Bærentzen und Aanæs, 2005).

use std::collections::HashMap;

use kern::raum::Vektor;

use crate::{mathe::einheit, netz::Netz};

/// So viele Dreiecke liegen höchstens in einem Blatt des Suchbaums.
const BLATT: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Kasten {
    min: [f64; 3],
    max: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
struct Knoten {
    kasten: Kasten,
    /// Bei einem Blatt erstes Dreieck und Anzahl, sonst rechtes Kind und 0.
    /// Das linke Kind folgt unmittelbar.
    ab: u32,
    zahl: u32,
}

#[derive(Clone, Copy, Debug)]
struct Dreieck {
    ecken: [Vektor; 3],
    flaeche: Vektor,
    /// Normalen der Kanten `ab`, `bc`, `ca` und der Ecken.
    kanten: [Vektor; 3],
    spitzen: [Vektor; 3],
}

/// Nächster Punkt einer Form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Treffer {
    /// In m, negativ im Innern.
    pub abstand: f64,
    /// Einheitsvektor von der Form weg.
    pub normale: Vektor,
    pub punkt: Vektor,
}

/// Vereinigung geschlossener Netze mit schneller Abstandssuche.
#[derive(Clone, Debug, Default)]
pub struct Abstandsform {
    knoten: Vec<Knoten>,
    dreiecke: Vec<Dreieck>,
}

impl Kasten {
    fn um(dreiecke: &[Dreieck]) -> Self {
        let mut k = Self {
            min: [f64::MAX; 3],
            max: [f64::MIN; 3],
        };
        for e in dreiecke.iter().flat_map(|d| d.ecken) {
            for (i, w) in e.feld().into_iter().enumerate() {
                k.min[i] = k.min[i].min(w);
                k.max[i] = k.max[i].max(w);
            }
        }
        k
    }

    fn quadrat_abstand(&self, p: Vektor) -> f64 {
        p.feld()
            .into_iter()
            .enumerate()
            .map(|(i, w)| (self.min[i] - w).max(w - self.max[i]).max(0.0).powi(2))
            .sum()
    }
}

/// Lage des nächsten Punkts auf einem Dreieck.
enum Stelle {
    Flaeche,
    Kante(usize),
    Spitze(usize),
}

/// Nächster Punkt eines Dreiecks nach den Bereichen von Ericson.
fn naechster([a, b, c]: [Vektor; 3], p: Vektor) -> (Vektor, Stelle) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.punkt(ap), ac.punkt(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, Stelle::Spitze(0));
    }
    let bp = p - b;
    let (d3, d4) = (ab.punkt(bp), ac.punkt(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, Stelle::Spitze(1));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (a + ab * (d1 / (d1 - d3)), Stelle::Kante(0));
    }
    let cp = p - c;
    let (d5, d6) = (ab.punkt(cp), ac.punkt(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, Stelle::Spitze(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (a + ac * (d2 / (d2 - d6)), Stelle::Kante(2));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * t, Stelle::Kante(1));
    }
    let n = 1.0 / (va + vb + vc);
    (a + ab * (vb * n) + ac * (vc * n), Stelle::Flaeche)
}

fn aufbereiten(netz: &Netz) -> Vec<Dreieck> {
    let mut spitzen = vec![Vektor::NULL; netz.ecken.len()];
    let mut kanten: HashMap<(u32, u32), Vektor> = HashMap::new();
    let ordnen = |a: u32, b: u32| (a.min(b), a.max(b));
    let gueltig: Vec<([u32; 3], [Vektor; 3], Vektor)> = netz
        .dreiecke
        .iter()
        .map(|d| (*d, netz.dreieck(*d)))
        .map(|(d, e)| (d, e, (e[1] - e[0]).kreuz(e[2] - e[0])))
        .filter(|(_, _, n)| n.laenge() > 1e-14)
        .map(|(d, e, n)| (d, e, einheit(n)))
        .collect();
    for (d, e, n) in &gueltig {
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let (u, v) = (einheit(e[j] - e[i]), einheit(e[k] - e[i]));
            spitzen[d[i] as usize] += *n * u.punkt(v).clamp(-1.0, 1.0).acos();
            *kanten.entry(ordnen(d[i], d[j])).or_default() += *n;
        }
    }
    gueltig
        .iter()
        .map(|(d, e, n)| Dreieck {
            ecken: *e,
            flaeche: *n,
            kanten: [0, 1, 2].map(|i| kanten[&ordnen(d[i], d[(i + 1) % 3])]),
            spitzen: d.map(|i| spitzen[i as usize]),
        })
        .collect()
}

impl Abstandsform {
    /// Jedes Netz muss für sich geschlossen sein, sie dürfen sich überschneiden.
    #[must_use]
    pub fn neu(netze: &[Netz]) -> Self {
        let mut form = Self {
            knoten: Vec::new(),
            dreiecke: netze.iter().flat_map(aufbereiten).collect(),
        };
        if !form.dreiecke.is_empty() {
            form.teilen(0, form.dreiecke.len());
        }
        form
    }

    fn teilen(&mut self, von: usize, bis: usize) {
        let teil = &mut self.dreiecke[von..bis];
        let kasten = Kasten::um(teil);
        let platz = self.knoten.len();
        let zahl = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        self.knoten.push(Knoten {
            kasten,
            ab: zahl(von),
            zahl: zahl(bis - von),
        });
        if teil.len() <= BLATT {
            return;
        }
        let achse = (0..3)
            .max_by(|a, b| {
                let weit = |i: usize| kasten.max[i] - kasten.min[i];
                weit(*a).total_cmp(&weit(*b))
            })
            .unwrap_or(0);
        let mitte = |d: &Dreieck| d.ecken.iter().map(|e| e.feld()[achse]).sum::<f64>();
        let halb = teil.len() / 2;
        teil.select_nth_unstable_by(halb, |a, b| mitte(a).total_cmp(&mitte(b)));
        self.teilen(von, von + halb);
        let rechts = zahl(self.knoten.len());
        self.teilen(von + halb, bis);
        self.knoten[platz].ab = rechts;
        self.knoten[platz].zahl = 0;
    }

    /// Nächster Punkt innerhalb von `weit`.
    #[must_use]
    pub fn suchen(&self, p: Vektor, weit: f64) -> Option<Treffer> {
        if self.knoten.is_empty() {
            return None;
        }
        let mut grenze = weit * weit;
        let mut fund: Option<(Vektor, Vektor, Vektor)> = None;
        let mut offen = [0_u32; 64];
        let mut tiefe = 1;
        while tiefe > 0 {
            tiefe -= 1;
            let i = offen[tiefe];
            let k = &self.knoten[i as usize];
            if k.kasten.quadrat_abstand(p) > grenze {
                continue;
            }
            if k.zahl == 0 {
                let kinder = [i + 1, k.ab];
                let fern = |j: u32| self.knoten[j as usize].kasten.quadrat_abstand(p);
                // Das nähere Kind kommt zuerst dran.
                let nah = usize::from(fern(kinder[1]) < fern(kinder[0]));
                offen[tiefe] = kinder[1 - nah];
                offen[tiefe + 1] = kinder[nah];
                tiefe += 2;
                continue;
            }
            for d in &self.dreiecke[k.ab as usize..(k.ab + k.zahl) as usize] {
                let (q, stelle) = naechster(d.ecken, p);
                let weg = p - q;
                let quadrat = weg.punkt(weg);
                if quadrat <= grenze {
                    let n = match stelle {
                        Stelle::Flaeche => d.flaeche,
                        Stelle::Kante(i) => d.kanten[i],
                        Stelle::Spitze(i) => d.spitzen[i],
                    };
                    grenze = quadrat;
                    fund = Some((q, n, d.flaeche));
                }
            }
        }
        fund.map(|(punkt, n, flaeche)| {
            let weg = p - punkt;
            let betrag = weg.laenge();
            let innen = weg.punkt(n) < 0.0;
            Treffer {
                abstand: if innen { -betrag } else { betrag },
                // Auf der Fläche selbst gibt es keine Richtung zum Punkt.
                normale: if betrag < 1e-9 {
                    flaeche
                } else {
                    weg * (if innen { -1.0 } else { 1.0 } / betrag)
                },
                punkt,
            }
        })
    }

    /// Abstand in m, negativ im Innern, höchstens `weit`.
    #[must_use]
    pub fn abstand(&self, p: Vektor, weit: f64) -> f64 {
        self.suchen(p, weit).map_or(weit, |t| t.abstand)
    }

    #[must_use]
    pub fn dreiecke(&self) -> usize {
        self.dreiecke.len()
    }
}
