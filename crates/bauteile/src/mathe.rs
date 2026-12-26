//! Kleine Matrizen für Trägheit und Bewegung in sechs Freiheitsgraden.

use kern::raum::Vektor;

/// Symmetrische oder allgemeine 3×3-Matrix, zeilenweise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix3(pub [[f64; 3]; 3]);

impl Matrix3 {
    #[must_use]
    pub fn mal(&self, v: Vektor) -> Vektor {
        let v = v.feld();
        self.0
            .map(|z| z[0] * v[0] + z[1] * v[1] + z[2] * v[2])
            .into()
    }

    #[must_use]
    pub fn plus(&self, b: &Self) -> Self {
        Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| self.0[i][j] + b.0[i][j])
        }))
    }

    #[must_use]
    pub fn mal_zahl(&self, f: f64) -> Self {
        Self(self.0.map(|z| z.map(|w| w * f)))
    }

    /// Trägheit einer Punktmasse im Abstand `r`.
    #[must_use]
    pub fn steiner(r: Vektor, masse: f64) -> Self {
        let (q, r) = (r.punkt(r), r.feld());
        Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| masse * (if i == j { q } else { 0.0 } - r[i] * r[j]))
        }))
    }
}

/// Vektor aus Verschiebung und Drehung: `[x, y, z, rx, ry, rz]`.
pub type Sechs = [f64; 6];

#[must_use]
pub fn sechs(v: Vektor, w: Vektor) -> Sechs {
    [v.x, v.y, v.z, w.x, w.y, w.z]
}

#[must_use]
pub fn zwei([a, b, c, d, e, f]: Sechs) -> (Vektor, Vektor) {
    (Vektor::neu(a, b, c), Vektor::neu(d, e, f))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix6(pub [[f64; 6]; 6]);

impl Matrix6 {
    #[must_use]
    pub fn mal(&self, v: &Sechs) -> Sechs {
        self.0.map(|z| z.iter().zip(v).map(|(a, b)| a * b).sum())
    }

    #[must_use]
    pub fn plus(&self, b: &Self) -> Self {
        Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| self.0[i][j] + b.0[i][j])
        }))
    }

    /// Zählt `f · a·bᵀ` dazu.
    pub fn dazu(&mut self, a: &Sechs, b: &Sechs, f: f64) {
        for (zeile, x) in self.0.iter_mut().zip(a) {
            for (wert, y) in zeile.iter_mut().zip(b) {
                *wert += f * x * y;
            }
        }
    }

    /// Starrer Körper um seinen Schwerpunkt.
    #[must_use]
    pub fn starr(masse: f64, traegheit: &Matrix3) -> Self {
        let mut m = Self::default();
        for i in 0..3 {
            m.0[i][i] = masse;
            m.0[i + 3][3..].copy_from_slice(&traegheit.0[i]);
        }
        m
    }

    /// Umkehrung mit Zeilentausch. `None` bei einer singulären Matrix.
    #[must_use]
    pub fn umgekehrt(&self) -> Option<Self> {
        let mut spalten = [[0.0; 6]; 6];
        for (i, spalte) in spalten.iter_mut().enumerate() {
            spalte[i] = 1.0;
        }
        let mut a: Vec<Vec<f64>> = self.0.iter().map(|z| z.to_vec()).collect();
        for (zeile, e) in a.iter_mut().zip(&spalten) {
            zeile.extend(e);
        }
        ausraeumen(&mut a)?;
        Some(Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| a[i][6 + j])
        })))
    }
}

/// Löst ein Gleichungssystem nach Gauss-Jordan. Jede Zeile enthält links die
/// quadratische Matrix und rechts beliebig viele Lösungsspalten.
#[must_use]
pub fn ausraeumen(a: &mut [Vec<f64>]) -> Option<()> {
    let n = a.len();
    for s in 0..n {
        let p = (s..n).max_by(|i, j| a[*i][s].abs().total_cmp(&a[*j][s].abs()))?;
        if a[p][s].abs() < 1e-30 {
            return None;
        }
        a.swap(s, p);
        let teiler = a[s][s];
        a[s].iter_mut().for_each(|w| *w /= teiler);
        let zeile = a[s].clone();
        for (i, z) in a.iter_mut().enumerate() {
            let f = z[s];
            if i != s && f != 0.0 {
                z.iter_mut().zip(&zeile).for_each(|(w, q)| *w -= f * q);
            }
        }
    }
    Some(())
}

/// Weicher Übergang von 0 bei `a` nach 1 bei `b`.
#[must_use]
pub fn stufe(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[must_use]
pub fn einheit(v: Vektor) -> Vektor {
    let l = v.laenge();
    if l > 0.0 { v * (1.0 / l) } else { v }
}
