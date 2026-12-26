//! Geschlossene Dreiecksnetze und ihre Kenngrössen.

use std::collections::HashSet;

use kern::raum::Vektor;

use crate::mathe::Matrix3;

/// Dreiecke zeigen mit der rechten Hand nach aussen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Netz {
    pub ecken: Vec<Vektor>,
    pub dreiecke: Vec<[u32; 3]>,
}

/// Masse, Schwerpunkt und Trägheit um den Schwerpunkt. Bei Dichte 1 ist die
/// Masse das Volumen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Masse {
    pub masse: f64,
    pub schwerpunkt: Vektor,
    pub traegheit: Matrix3,
}

impl Masse {
    #[must_use]
    pub fn mal_dichte(&self, dichte: f64) -> Self {
        Self {
            masse: self.masse * dichte,
            traegheit: self.traegheit.mal_zahl(dichte),
            ..*self
        }
    }
}

impl std::iter::Sum for Masse {
    fn sum<I: Iterator<Item = Self>>(teile: I) -> Self {
        teile.fold(Self::default(), |a, b| {
            let masse = a.masse + b.masse;
            if masse == 0.0 {
                return a;
            }
            let schwerpunkt = (a.schwerpunkt * a.masse + b.schwerpunkt * b.masse) * (1.0 / masse);
            let um = |m: &Self| {
                m.traegheit
                    .plus(&Matrix3::steiner(m.schwerpunkt - schwerpunkt, m.masse))
            };
            Self {
                masse,
                schwerpunkt,
                traegheit: um(&a).plus(&um(&b)),
            }
        })
    }
}

impl Netz {
    #[must_use]
    pub fn dreieck(&self, d: [u32; 3]) -> [Vektor; 3] {
        d.map(|i| self.ecken[i as usize])
    }

    /// Jede Kante kommt genau einmal in jeder Richtung vor.
    #[must_use]
    pub fn geschlossen(&self) -> bool {
        let kanten: HashSet<(u32, u32)> = self
            .dreiecke
            .iter()
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
            .collect();
        kanten.len() == self.dreiecke.len() * 3
            && kanten.iter().all(|&(a, b)| kanten.contains(&(b, a)))
    }

    #[must_use]
    pub fn flaeche(&self) -> f64 {
        self.dreiecke
            .iter()
            .map(|d| {
                let [a, b, c] = self.dreieck(*d);
                (b - a).kreuz(c - a).laenge() / 2.0
            })
            .sum()
    }

    /// Volumen, Schwerpunkt und Trägheit bei Dichte 1, exakt über Tetraeder.
    #[must_use]
    pub fn kenngroessen(&self) -> Masse {
        let Some(&bezug) = self.ecken.first() else {
            return Masse::default();
        };
        let (mut volumen, mut erstes) = (0.0, Vektor::NULL);
        let mut zweites = [[0.0; 3]; 3];
        for d in &self.dreiecke {
            let p = self.dreieck(*d).map(|e| e - bezug);
            let det = p[0].punkt(p[1].kreuz(p[2]));
            let summe = p[0] + p[1] + p[2];
            volumen += det / 6.0;
            erstes += summe * (det / 24.0);
            let (s, p) = (summe.feld(), p.map(Vektor::feld));
            for (i, zeile) in zweites.iter_mut().enumerate() {
                for (j, w) in zeile.iter_mut().enumerate() {
                    let ecken: f64 = p.iter().map(|e| e[i] * e[j]).sum();
                    *w += det / 120.0 * (ecken + s[i] * s[j]);
                }
            }
        }
        let mitte = erstes * (1.0 / volumen);
        let m = mitte.feld();
        let um = |i: usize, j: usize| zweites[i][j] - volumen * m[i] * m[j];
        let spur = um(0, 0) + um(1, 1) + um(2, 2);
        Masse {
            masse: volumen,
            schwerpunkt: bezug + mitte,
            traegheit: Matrix3(std::array::from_fn(|i| {
                std::array::from_fn(|j| if i == j { spur - um(i, i) } else { -um(i, j) })
            })),
        }
    }

    /// Achsparalleler Quader um den Ursprung.
    #[must_use]
    pub fn quader(halb: Vektor) -> Self {
        let ecken = (0..8)
            .map(|i| {
                let z = |bit: u32, h: f64| if i >> bit & 1 == 1 { h } else { -h };
                Vektor::neu(z(0, halb.x), z(1, halb.y), z(2, halb.z))
            })
            .collect();
        let vierecke = [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ];
        Self {
            ecken,
            dreiecke: vierecke
                .iter()
                .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect(),
        }
    }

    /// Verbindet Ringe mit gleich vielen Ecken und schliesst beide Enden. Die
    /// Ringe laufen von hinten nach vorn, in Fahrtrichtung gesehen im
    /// Uhrzeigersinn.
    #[must_use]
    pub fn aus_ringen(ringe: &[Vec<Vektor>]) -> Self {
        let n = ringe.first().map_or(0, Vec::len);
        let nr = |ring: usize, i: usize| u32::try_from(ring * n + i % n).unwrap_or(u32::MAX);
        let mut dreiecke = Vec::with_capacity(ringe.len() * n * 2);
        for r in 1..ringe.len() {
            for i in 0..n {
                let (a, b) = (nr(r - 1, i), nr(r - 1, i + 1));
                let (c, d) = (nr(r, i + 1), nr(r, i));
                // Gespiegelte Diagonalen, sonst wäre ein spiegelgleicher Rumpf
                // rechts und links verschieden gross.
                if 2 * i + 1 < n {
                    dreiecke.extend([[a, b, c], [a, c, d]]);
                } else {
                    dreiecke.extend([[a, b, d], [b, c, d]]);
                }
            }
        }
        // Die Deckel laufen als Streifen zwischen gegenüberliegenden Ecken,
        // damit auch lange Querschnitte ohne spitze Fächer auskommen.
        let ende = ringe.len().saturating_sub(1);
        for (ring, vorn) in [(0, false), (ende, true)] {
            let (mut i, mut j) = (0, n - 1);
            while i + 1 < j {
                let mut neu = vec![[i, i + 1, j]];
                if i + 1 < j - 1 {
                    neu.push([i + 1, j - 1, j]);
                }
                for [a, b, c] in neu {
                    let d = [nr(ring, a), nr(ring, b), nr(ring, c)];
                    dreiecke.push(if vorn { d } else { [d[0], d[2], d[1]] });
                }
                i += 1;
                j -= 1;
            }
        }
        Self {
            ecken: ringe.concat(),
            dreiecke,
        }
    }
}
