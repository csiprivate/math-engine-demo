//! Quadratisches Gitter mit Werten in der Zellmitte.

use glam::{DVec2, Vec2, Vec4, vec4};

/// Zahl der Fäden für eine Karte. Das Ergebnis hängt nicht davon ab, jeder
/// Faden schreibt eigene Zeilen.
fn faeden() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().min(16))
}

/// Lage eines Gitters auf dem Kartenblatt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raster {
    /// Zellen je Kante.
    pub n: usize,
    /// Kantenlänge einer Zelle in m.
    pub weite: f64,
    /// Ecke mit dem kleinsten `x` und `z`.
    pub ecke: DVec2,
}

impl Raster {
    #[must_use]
    pub fn ort(&self, i: usize, j: usize) -> DVec2 {
        self.ecke + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * self.weite
    }

    #[must_use]
    pub fn ort_von(&self, k: usize) -> DVec2 {
        self.ort(k % self.n, k / self.n)
    }

    /// Lage in Zellen, 0 ist die Mitte der ersten Zelle.
    #[must_use]
    pub fn lage(&self, p: DVec2) -> DVec2 {
        (p - self.ecke) / self.weite - 0.5
    }

    /// Nächste Zelle, am Rand festgehalten.
    #[must_use]
    pub fn zelle(&self, p: DVec2) -> (usize, usize) {
        let q = self.lage(p).round();
        let r = (self.n - 1) as f64;
        (q.x.clamp(0.0, r) as usize, q.y.clamp(0.0, r) as usize)
    }

    /// Die vier Zellen um einen Ort und ihre linearen Gewichte, zusammen 1.
    /// Reihenfolge: links oben, rechts oben, links unten, rechts unten.
    #[must_use]
    pub fn vier(&self, p: DVec2) -> ([usize; 4], Vec4) {
        let q = self.lage(p);
        let r = self.n - 1;
        let (x, y) = (q.x.clamp(0.0, r as f64), q.y.clamp(0.0, r as f64));
        let (i, j) = ((x as usize).min(r - 1), (y as usize).min(r - 1));
        let (u, v) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let k = j * self.n + i;
        (
            [k, k + 1, k + self.n, k + self.n + 1],
            vec4((1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v),
        )
    }

    /// Dasselbe Blatt mit Zellen von ungefähr `weite` m, höchstens halb oder
    /// doppelt so gross. Geteilt wird durch eine Zweierpotenz.
    #[must_use]
    pub fn mit_weite(&self, weite: f64) -> Self {
        let stufen = (weite / self.weite).max(1.0).log2().round() as u32;
        self.groeber(1 << stufen.min(self.n.trailing_zeros()))
    }

    /// Dasselbe Blatt mit gröberen Zellen.
    #[must_use]
    pub fn groeber(&self, teiler: usize) -> Self {
        Self {
            n: self.n / teiler,
            weite: self.weite * teiler as f64,
            ecke: self.ecke,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Gitter<T> {
    pub raster: Raster,
    pub werte: Vec<T>,
}

impl<T: Copy + Send + Sync + Default> Gitter<T> {
    /// Rechnet jede Zelle für sich, Zeilen verteilt auf mehrere Fäden.
    pub fn aus(raster: Raster, f: impl Fn(usize, usize) -> T + Sync) -> Self {
        let mut werte = vec![T::default(); raster.n * raster.n];
        zeilenweise(&mut werte, raster.n, |j, zeile| {
            for (i, w) in zeile.iter_mut().enumerate() {
                *w = f(i, j);
            }
        });
        Self { raster, werte }
    }

    #[must_use]
    pub fn bei(&self, i: usize, j: usize) -> T {
        self.werte[j * self.raster.n + i]
    }

    /// Wert der nächsten Zelle.
    #[must_use]
    pub fn naechster(&self, p: DVec2) -> T {
        let (i, j) = self.raster.zelle(p);
        self.bei(i, j)
    }
}

/// Teilt ein Feld in Zeilen und gibt sie blockweise an Fäden.
pub fn zeilenweise<T: Send>(werte: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    zeilenweise_mit(faeden(), werte, n, f);
}

/// Wie [`zeilenweise`] mit höchstens so vielen Fäden. Für Arbeit neben dem Spiel, die
/// dem Bild keine Kerne nehmen soll.
#[expect(
    clippy::disallowed_methods,
    reason = "Altbestand, Schritt 6: Ringe und Karten rechnen über `kern::aufgaben`"
)]
pub fn zeilenweise_mit<T: Send>(
    faeden: usize,
    werte: &mut [T],
    n: usize,
    f: impl Fn(usize, &mut [T]) + Sync,
) {
    let zeilen = werte.len() / n;
    let block = zeilen.div_ceil(faeden * 2).max(1);
    let naechster = std::sync::Mutex::new(werte.chunks_mut(block * n).enumerate());
    std::thread::scope(|s| {
        for _ in 0..faeden {
            s.spawn(|| {
                loop {
                    let stueck = naechster.lock().expect("kein Faden bricht ab").next();
                    let Some((b, stueck)) = stueck else { break };
                    for (z, zeile) in stueck.chunks_mut(n).enumerate() {
                        f(b * block + z, zeile);
                    }
                }
            });
        }
    });
}

impl Gitter<f32> {
    /// Linear zwischen den Zellmitten, ausserhalb der Randwert.
    #[must_use]
    pub fn linear(&self, p: DVec2) -> f32 {
        let q = self.raster.lage(p);
        let r = self.raster.n - 1;
        let (x, y) = (q.x.clamp(0.0, r as f64), q.y.clamp(0.0, r as f64));
        let (i, j) = ((x as usize).min(r - 1), (y as usize).min(r - 1));
        let (u, v) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let k = j * self.raster.n + i;
        let w = &self.werte;
        let n = self.raster.n;
        (w[k] * (1.0 - u) + w[k + 1] * u) * (1.0 - v)
            + (w[k + n] * (1.0 - u) + w[k + n + 1] * u) * v
    }

    /// Glatte Fläche mit stetiger Neigung durch alle Zellmitten.
    #[must_use]
    pub fn kubisch(&self, p: DVec2) -> f64 {
        let q = self.raster.lage(p);
        let r = self.raster.n as i64 - 1;
        let (x, y) = (q.x.clamp(0.0, r as f64), q.y.clamp(0.0, r as f64));
        let (i, j) = (x.floor(), y.floor());
        let gewichte = |t: f64| {
            [
                ((2.0 - t) * t - 1.0) * t * 0.5,
                ((3.0 * t - 5.0) * t * t + 2.0) * 0.5,
                (((4.0 - 3.0 * t) * t) + 1.0) * t * 0.5,
                (t - 1.0) * t * t * 0.5,
            ]
        };
        let (gx, gy) = (gewichte(x - i), gewichte(y - j));
        let (i, j) = (i as i64, j as i64);
        let mut summe = 0.0;
        for (b, wy) in (-1..).zip(gy) {
            let zeile = (j + b).clamp(0, r) as usize * self.raster.n;
            for (a, wx) in (-1..).zip(gx) {
                let w = self.werte[zeile + (i + a).clamp(0, r) as usize];
                summe += wx * wy * f64::from(w);
            }
        }
        summe
    }

    /// Dasselbe Feld in einem anderen Raster.
    #[must_use]
    pub fn umgerastert(&self, ziel: Raster) -> Self {
        Self::aus(ziel, |i, j| self.kubisch(ziel.ort(i, j)) as f32)
    }

    /// Mittel über ein Quadrat, dreimal angewandt fast eine Glocke mit der
    /// Streuung `streuung` in m.
    pub fn glaetten(&mut self, streuung: f64) {
        let r = (streuung / self.raster.weite).round() as usize;
        if r == 0 {
            return;
        }
        let n = self.raster.n;
        for _ in 0..3 {
            for _ in 0..2 {
                let quelle = std::mem::take(&mut self.werte);
                self.werte = vec![0.0; n * n];
                // Eine Zeile mitteln und gekippt ablegen, zweimal ergibt beide
                // Richtungen.
                zeilenweise(&mut self.werte, n, |i, aus| {
                    let von = |j: usize| quelle[j * n + i];
                    let mut summe = von(0) * r as f32;
                    for j in 0..=r {
                        summe += von(j.min(n - 1));
                    }
                    let teil = 1.0 / (2 * r + 1) as f32;
                    for (j, w) in aus.iter_mut().enumerate() {
                        *w = summe * teil;
                        summe += von((j + r + 1).min(n - 1)) - von(j.saturating_sub(r));
                    }
                });
            }
        }
    }

    /// Gefälle an einem Ort, linear zwischen den Gefällen der vier Zellen.
    #[must_use]
    pub fn gefaelle_bei(&self, p: DVec2) -> Vec2 {
        let (k, g) = self.raster.vier(p);
        let n = self.raster.n;
        k.iter()
            .zip(g.to_array())
            .map(|(k, g)| self.gefaelle(k % n, k / n) * g)
            .sum()
    }

    /// Gefälle in `x` und `z` aus den Nachbarzellen.
    #[must_use]
    pub fn gefaelle(&self, i: usize, j: usize) -> Vec2 {
        let r = self.raster.n - 1;
        let (l, o) = (i.saturating_sub(1), j.saturating_sub(1));
        let (e, u) = ((i + 1).min(r), (j + 1).min(r));
        let d = self.raster.weite as f32;
        Vec2::new(
            (self.bei(e, j) - self.bei(l, j)) / ((e - l) as f32 * d),
            (self.bei(i, u) - self.bei(i, o)) / ((u - o) as f32 * d),
        )
    }
}
