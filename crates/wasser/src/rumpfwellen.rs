//! Die kurzen Wellen, die ein Rumpf spürt: eine feste Auswahl, nur die Höhen folgen
//! dem Wind.
//!
//! Alle Wellen einer Kachel zu rechnen, wäre auf dem Prozessor zu teuer. Nähme der
//! Rumpf je Wind die stärksten, spränge er bei jedem Wechsel der Auswahl.

use std::f64::consts::{FRAC_PI_4, TAU};

use kern::zeit::Schritt;

use crate::{
    seewind::Seewind,
    wellen::{hoehen_bei, spektrum},
    windfolge::Seestand,
};

/// So weit muss der Seewind von der Vorgabe abweichen, bis die zusätzlichen Wellen
/// voll zählen, in m/s. Bei der Vorgabe zählen sie genau null.
const EINBLENDEN: f64 = 2.0;

pub struct Rumpfwellen {
    /// Plätze in [`spektrum`] der Kachel 0. Zuerst die stärksten bei der Vorgabe in
    /// absteigender Höhe, dann die zusätzlichen.
    pub plaetze: Vec<usize>,
    /// So viele davon gehören zur Vorgabe.
    pub vorgabe: usize,
    saat: u32,
    /// Höhen zu den zwei Seewinden, zwischen denen geblendet wird. Nur gemerkt, sie
    /// folgen allein aus dem Seestand.
    gemerkt: [(Seewind, Vec<f64>); 2],
}

impl Rumpfwellen {
    /// Die `vorgabe` stärksten Wellen beim Wind der Vorgabe ab `kuerzeste` m Länge und
    /// `dazu` weitere, die bei anderem Wind am höchsten werden.
    #[must_use]
    pub fn waehlen(saat: u32, kuerzeste: f64, vorgabe: usize, dazu: usize) -> Self {
        let see = Seewind::default();
        let mut lang: Vec<(usize, f64)> = spektrum(0, saat)
            .iter()
            .enumerate()
            .filter_map(|(platz, e)| {
                let betrag = f64::from(e.k.x).hypot(f64::from(e.k.y));
                let hoehe = 2.0 * f64::from(e.hin.length());
                (hoehe > 0.0 && betrag <= TAU / kuerzeste).then_some((platz, hoehe))
            })
            .collect();
        lang.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut plaetze: Vec<usize> = lang.iter().map(|w| w.0).collect();
        let mut rest = plaetze.split_off(vorgabe.min(plaetze.len()));
        let vorgabe = plaetze.len();
        // Reihum aus jeder Windrichtung die höchste, die noch fehlt.
        let hoehen: Vec<Vec<f64>> = (0..8)
            .map(|r| {
                let (s, c) = (f64::from(r) * FRAC_PI_4).sin_cos();
                let sturm = Seewind {
                    mittel: [20.0 * s, 20.0 * c],
                };
                let alle: Vec<usize> = lang.iter().map(|w| w.0).collect();
                let h = hoehen_bei(0, saat, &sturm, &alle);
                let mut nach_platz = vec![0.0; alle.iter().max().map_or(0, |m| m + 1)];
                for (p, h) in alle.iter().zip(h) {
                    nach_platz[*p] = h;
                }
                nach_platz
            })
            .collect();
        for i in 0..dazu.min(rest.len()) {
            let h = &hoehen[i % 8];
            let (stelle, _) = rest
                .iter()
                .enumerate()
                .max_by(|a, b| h[*a.1].total_cmp(&h[*b.1]))
                .expect("Es sind noch Wellen übrig");
            plaetze.push(rest.remove(stelle));
        }
        let ruhe = hoehen_bei(0, saat, &see, &plaetze);
        let mut s = Self {
            plaetze,
            vorgabe,
            saat,
            gemerkt: [(see, ruhe.clone()), (see, ruhe)],
        };
        let vorgabe = s.rechnen(&see);
        s.gemerkt = [(see, vorgabe.clone()), (see, vorgabe)];
        s
    }

    fn rechnen(&self, see: &Seewind) -> Vec<f64> {
        let ruhe = Seewind::default().mittel;
        let ab = (see.mittel[0] - ruhe[0]).hypot(see.mittel[1] - ruhe[1]);
        let zusatz = (ab / EINBLENDEN).min(1.0);
        let mut h = hoehen_bei(0, self.saat, see, &self.plaetze);
        for h in &mut h[self.vorgabe..] {
            *h *= zusatz;
        }
        h
    }

    /// Höhen in m zu diesem Schritt, in der Reihenfolge von [`Self::plaetze`]. Dieselbe
    /// Überblendung wie im Bild.
    pub fn hoehen(&mut self, stand: &Seestand, nr: Schritt, ziel: &mut Vec<f64>) {
        for (i, see) in [stand.alt, stand.neu].into_iter().enumerate() {
            if self.gemerkt[i].0 != see {
                // Beim Stufenwechsel wird das neue zum alten.
                let h = if self.gemerkt[1].0 == see {
                    self.gemerkt[1].1.clone()
                } else {
                    self.rechnen(&see)
                };
                self.gemerkt[i] = (see, h);
            }
        }
        let t = f64::from(stand.anteil(nr));
        ziel.clear();
        let [alt, neu] = &self.gemerkt;
        ziel.extend(alt.1.iter().zip(&neu.1).map(
            |(a, b)| {
                if t == 0.0 { *a } else { a + (b - a) * t }
            },
        ));
    }

    /// Anteil der Energie aller Wellen ab `kuerzeste` m, den die Auswahl bei diesem
    /// Seewind trägt.
    #[must_use]
    pub fn energieanteil(&self, see: &Seewind, kuerzeste: f64) -> f64 {
        let energie = |h: &[f64]| h.iter().map(|h| h * h).sum::<f64>();
        let alle: Vec<usize> = spektrum(0, self.saat)
            .iter()
            .enumerate()
            .filter(|(_, e)| f64::from(e.k.x).hypot(f64::from(e.k.y)) <= TAU / kuerzeste)
            .map(|(p, _)| p)
            .collect();
        energie(&self.rechnen(see)) / energie(&hoehen_bei(0, self.saat, see, &alle))
    }
}
