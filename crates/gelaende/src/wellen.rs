//! Wie die Dünung um die Insel läuft: Umweg und Höhe je Wellengruppe.
//!
//! Draussen sind Wellen eben. Über flachem Grund werden sie langsamer, darum
//! biegen sie zum Ufer ein und laufen um Landspitzen herum. Die Karte löst
//! dafür `|grad Phase| = k(Tiefe)` vom offenen Rand her.
//!
//! # Anwendung
//!
//! Gespeichert ist nicht die Zeit selbst, sondern der Umweg in m gegenüber der
//! ebenen Welle. Eine Einzelwelle mit Wellenvektor `k` aus der Gruppe `g` hat
//! am Ort `p` die Phase `k · p + |k| * umweg(g, p)` und die Höhe mal
//! `faktor(g, p)`. Weit draussen ist der Umweg 0 und der Faktor 1, dort bleibt
//! die See genau wie ohne Karte. Einzelwellen einer Gruppe dürfen sich also in
//! Länge und Richtung etwas unterscheiden, ohne dass eine Naht entsteht.

use crate::Gelaende;
use crate::gitter::{Gitter, Raster};
use crate::zufall::weich;
use glam::{DVec2, Vec2, vec2};
use kern::pruefsumme::Pruefsumme;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Kante einer Zelle in m. Der kürzeste Zug der Dünung ist 18 m lang, der
/// gespeicherte Umweg ändert sich viel langsamer.
const WEITE: f64 = 8.0;
/// Flacher rechnet die Karte nicht, dort übernimmt der Löser die Brandung.
const FLACHSTE: f32 = 0.6;
/// Mittelung der Höhen in m.
const GLATT: f64 = 16.0;

/// Züge ähnlicher Länge und Richtung, die gemeinsam eine Karte nutzen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wellengruppe {
    /// Periode in s.
    pub periode: f32,
    /// Winkel der Laufrichtung zu `+z` in rad, positiv nach `+x`, wie in
    /// `wasser::seegang`.
    pub richtung: f32,
}

impl Wellengruppe {
    /// Zwölf Gruppen für die Dünung aus `wasser/src/seegang.rs`: drei Perioden
    /// um 6,2 s in je drei Richtungen, dazu die zwei schrägen kurzen Züge. Der
    /// linke davon steht für zwei Perioden.
    #[must_use]
    pub fn duenung() -> Vec<Self> {
        let g = |periode, richtung| Self { periode, richtung };
        let mut alle = Vec::new();
        for periode in [7.4, 6.2, 5.0] {
            for quer in [-0.42, -0.07, 0.28] {
                alle.push(g(periode, quer));
            }
        }
        alle.extend([g(3.8, 0.72), g(3.4, -0.62), g(4.4, -0.62)]);
        alle
    }

    fn laufrichtung(&self) -> Vec2 {
        vec2(self.richtung.sin(), self.richtung.cos())
    }
}

/// Umweg und Höhenfaktor für alle Gruppen, siehe Beschreibung des Moduls.
pub struct Ankunftskarte {
    gruppen: Vec<Wellengruppe>,
    /// Wellenzahl draussen in 1/m je Gruppe.
    offen: Vec<f32>,
    /// `[Umweg in m, Höhenfaktor]` in den Zellmitten.
    felder: Vec<Gitter<[f32; 2]>>,
}

impl Ankunftskarte {
    /// Rechnet alle Gruppen nebeneinander, 0,5 bis 1,5 s je nach Last. Gehört in
    /// einen Nebenfaden.
    ///
    /// # Panics
    ///
    /// Ohne Höhenraster im Gelände.
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "Laden: Wellen am Ufer der Welt")]
    pub fn neu(land: &dyn Gelaende, gruppen: &[Wellengruppe]) -> Self {
        let hoehen = land.hoehenraster().expect("Gelände mit Höhenraster");
        let schwere = land.umwelt().schwere as f32;
        let r = hoehen.raster;
        let raster = r.mit_weite(WEITE);
        let je = r.n / raster.n;
        let meer = land.umwelt().meereshoehe as f32;
        // Mittlere Tiefe je Zelle. Ein einzelner Fels macht noch kein Land.
        let tiefe = Gitter::aus(raster, |i, j| {
            let mut summe = 0.0;
            for b in 0..je {
                for a in 0..je {
                    summe += meer - hoehen.bei(i * je + a, j * je + b);
                }
            }
            summe / (je * je) as f32
        });
        let rechnen = |g: &Wellengruppe| einzeln(&tiefe, g, schwere);
        let (offen, felder) = std::thread::scope(|s| {
            let faeden: Vec<_> = gruppen
                .iter()
                .map(|g| s.spawn(move || rechnen(g)))
                .collect();
            faeden
                .into_iter()
                .map(|f| f.join().expect("Gruppe rechnet durch"))
                .unzip()
        });
        Self {
            gruppen: gruppen.to_vec(),
            offen,
            felder,
        }
    }

    #[must_use]
    pub fn gruppen(&self) -> &[Wellengruppe] {
        &self.gruppen
    }

    /// `[Umweg in m, Höhenfaktor]` je Zelle, zum Hochladen.
    #[must_use]
    pub fn felder(&self) -> &[Gitter<[f32; 2]>] {
        &self.felder
    }

    /// `[Umweg in m, Höhenfaktor]` an einem Ort.
    #[must_use]
    pub fn bei(&self, gruppe: usize, p: DVec2) -> [f32; 2] {
        let f = &self.felder[gruppe];
        let (k, g) = f.raster.vier(p);
        let mut summe = [0.0; 2];
        for (k, g) in k.iter().zip(g.to_array()) {
            let w = f.werte[*k];
            summe[0] += w[0] * g;
            summe[1] += w[1] * g;
        }
        summe
    }

    /// Phase in rad für die mittlere Welle der Gruppe zur Zeit 0.
    #[must_use]
    pub fn phase(&self, gruppe: usize, p: DVec2) -> f64 {
        let r = self.gruppen[gruppe].laufrichtung().as_dvec2();
        f64::from(self.offen[gruppe]) * (r.dot(p) + f64::from(self.bei(gruppe, p)[0]))
    }

    /// Ankunftszeit eines Kamms in s, der zur Zeit 0 durch den Nullpunkt der
    /// ebenen Welle ging.
    #[must_use]
    pub fn zeit(&self, gruppe: usize, p: DVec2) -> f64 {
        self.phase(gruppe, p) * f64::from(self.gruppen[gruppe].periode) / std::f64::consts::TAU
    }

    /// Laufrichtung an einem Ort, Länge 1.
    #[must_use]
    pub fn richtung(&self, gruppe: usize, p: DVec2) -> Vec2 {
        let e = self.felder[gruppe].raster.weite * 0.75;
        let h = |x: f64, z: f64| self.phase(gruppe, p + DVec2::new(x, z));
        DVec2::new(h(e, 0.0) - h(-e, 0.0), h(0.0, e) - h(0.0, -e))
            .normalize_or_zero()
            .as_vec2()
    }

    #[must_use]
    pub fn kennung(&self) -> Pruefsumme {
        let bytes: Vec<u8> = self
            .felder
            .iter()
            .flat_map(|f| f.werte.as_flattened())
            .flat_map(|w| w.to_le_bytes())
            .collect();
        Pruefsumme::von(self.felder.len() as u64, &bytes)
    }
}

/// Wellenzahl über einer Tiefe und Gruppengeschwindigkeit geteilt durch die
/// Kreisfrequenz.
fn wellenzahl(omega: f32, tiefe: f32, schwere: f32) -> (f32, f32) {
    let tief = omega * omega / schwere;
    let mut k = tief.max(omega / (schwere * tiefe).sqrt());
    for _ in 0..12 {
        let t = (k * tiefe).tanh();
        let f = schwere * k * t - omega * omega;
        let df = schwere * (t + k * tiefe * (1.0 - t * t));
        k -= f / df;
    }
    let x = (2.0 * k * tiefe).min(60.0);
    (k, 0.5 / k * (1.0 + x / x.sinh()))
}

/// Eine Zelle im Haufen, die kleinste Phase zuerst, bei Gleichstand die
/// kleinere Nummer.
#[derive(PartialEq)]
struct Front(f32, usize);
impl Eq for Front {}
impl PartialOrd for Front {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Front {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0).then(self.1.cmp(&o.1))
    }
}

/// Phase und Energiefluss, von der offenen See her Zelle um Zelle bestimmt.
struct Lauf<'a> {
    raster: Raster,
    /// Wellenzahl je Zelle in 1/m.
    k: &'a [f32],
    phase: Vec<f32>,
    /// Energiefluss je Breite, draussen 1.
    fluss: Vec<f32>,
    /// Laufrichtung, Länge 1.
    richtung: Vec<Vec2>,
    fertig: Vec<bool>,
}

impl Lauf<'_> {
    /// Kleinere fertige Phase der beiden Nachbarn einer Achse.
    fn luv(&self, z: usize, schritt: usize, lage: usize) -> Option<usize> {
        let n = self.raster.n;
        let nachbarn = [
            (lage > 0).then(|| z - schritt),
            (lage + 1 < n).then(|| z + schritt),
        ];
        nachbarn
            .into_iter()
            .flatten()
            .filter(|m| self.fertig[*m])
            .min_by(|a, b| self.phase[*a].total_cmp(&self.phase[*b]))
    }

    /// Neue Phase, Laufrichtung und Fluss aus den Nachbarn.
    ///
    /// Was in die Zelle hineinläuft, läuft auch hinaus. Wo Strahlen
    /// auseinandergehen, etwa hinter einer Landspitze, sinkt der Fluss darum
    /// von selbst. Nach oben ist er begrenzt, sonst entstünden Brennlinien.
    fn anstroemen(&self, z: usize) -> (f32, Vec2, f32) {
        let n = self.raster.n;
        let s = self.k[z] * self.raster.weite as f32;
        let x = self.luv(z, 1, z % n);
        let y = self.luv(z, n, z / n);
        let hin = |m: usize| if m < z { 1.0 } else { -1.0 };
        let seitlich = |m: usize| {
            let r = Vec2::X * hin(m);
            (
                self.phase[m] + s,
                r,
                self.fluss[m] * self.richtung[m].dot(r).max(0.0),
            )
        };
        let laengs = |m: usize| {
            let r = Vec2::Y * hin(m);
            (
                self.phase[m] + s,
                r,
                self.fluss[m] * self.richtung[m].dot(r).max(0.0),
            )
        };
        let (a, b) = match (x, y) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => return seitlich(a),
            (None, Some(b)) => return laengs(b),
            (None, None) => return (f32::MAX, Vec2::ZERO, 0.0),
        };
        let (pa, pb) = (self.phase[a], self.phase[b]);
        if (pa - pb).abs() >= s {
            return if pa < pb { seitlich(a) } else { laengs(b) };
        }
        let neu = 0.5 * (pa + pb + (2.0 * s * s - (pa - pb).powi(2)).sqrt());
        let r = vec2((neu - pa) * hin(a), (neu - pb) * hin(b)).normalize_or_zero();
        let herein = seitlich(a).2 + laengs(b).2;
        (neu, r, (herein / (r.x.abs() + r.y.abs())).min(1.8))
    }

    /// Läuft vom Bekannten aus über alle Zellen, für die `frei` gilt.
    fn laufen(&mut self, frei: impl Fn(usize) -> bool) {
        let n = self.raster.n;
        let nachbarn = |z: usize| {
            [
                (!z.is_multiple_of(n)).then(|| z - 1),
                (z % n + 1 < n).then_some(z + 1),
                (z >= n).then(|| z - n),
                (z + n < n * n).then_some(z + n),
            ]
            .into_iter()
            .flatten()
        };
        let mut haufen: BinaryHeap<Reverse<Front>> = (0..n * n)
            .filter(|z| self.phase[*z] < f32::MAX)
            .map(|z| Reverse(Front(self.phase[z], z)))
            .collect();
        self.fertig.fill(false);
        while let Some(Reverse(Front(phase, z))) = haufen.pop() {
            if self.fertig[z] || phase > self.phase[z] {
                continue;
            }
            self.fertig[z] = true;
            for m in nachbarn(z) {
                if self.fertig[m] || !frei(m) {
                    continue;
                }
                let (neu, richtung, fluss) = self.anstroemen(m);
                if neu < self.phase[m] {
                    self.phase[m] = neu;
                    self.fluss[m] = fluss;
                    self.richtung[m] = richtung;
                    haufen.push(Reverse(Front(neu, m)));
                }
            }
        }
    }
}

/// Wellenzahl draussen und das Feld einer Gruppe.
fn einzeln(tiefe: &Gitter<f32>, g: &Wellengruppe, schwere: f32) -> (f32, Gitter<[f32; 2]>) {
    let raster = tiefe.raster;
    let n = raster.n;
    let omega = std::f32::consts::TAU / g.periode;
    let r = g.laufrichtung();
    // Als offen gilt die grösste Tiefe am Rand des Blatts.
    let rand = |z: usize| z.is_multiple_of(n) || z % n == n - 1 || z < n || z >= n * n - n;
    let draussen = (0..n * n)
        .filter(|z| rand(*z))
        .map(|z| tiefe.werte[z])
        .fold(FLACHSTE, f32::max);
    let (k0, c0) = wellenzahl(omega, draussen, schwere);
    let (k, c): (Vec<_>, Vec<_>) = tiefe
        .werte
        .iter()
        .map(|t| wellenzahl(omega, t.clamp(FLACHSTE, draussen), schwere))
        .unzip();
    let eben = |z: usize| k0 * r.dot(raster.ort_von(z).as_vec2());

    // Herein kommt die Welle über die Ränder, an denen sie ins Blatt läuft.
    let mut lauf = Lauf {
        raster,
        k: &k,
        phase: vec![f32::MAX; n * n],
        fluss: vec![0.0; n * n],
        richtung: vec![Vec2::ZERO; n * n],
        fertig: vec![false; n * n],
    };
    let schraeg = 0.02;
    for z in 0..n * n {
        let (i, j) = (z % n, z / n);
        let luv = i == 0 && r.x > schraeg
            || i == n - 1 && r.x < -schraeg
            || j == 0 && r.y > schraeg
            || j == n - 1 && r.y < -schraeg;
        if luv {
            lauf.phase[z] = eben(z);
            lauf.fluss[z] = 1.0;
            lauf.richtung[z] = r;
        }
    }
    lauf.laufen(|z| tiefe.werte[z] > 0.0);
    let hoehe = hoehen(&lauf, &c, c0, tiefe);
    // Auf dem Trockenen läuft das Feld weiter, damit am Ufer nichts springt.
    lauf.laufen(|_| true);
    let werte = (0..n * n)
        .map(|z| [(lauf.phase[z] - eben(z)) / k0, hoehe.werte[z]])
        .collect();
    (k0, Gitter { raster, werte })
}

/// Höhe im Verhältnis zur offenen See aus Fluss, Tiefe und Bündelung.
fn hoehen(lauf: &Lauf, c: &[f32], c0: f32, tiefe: &Gitter<f32>) -> Gitter<f32> {
    let raster = lauf.raster;
    let nass = |z: usize| tiefe.werte[z] > 0.0 && lauf.phase[z] < f32::MAX;
    // Mittel über das Wasser ringsum, reicht zwei Zellen auf das Land.
    let glatt = |f: &(dyn Fn(usize) -> f32 + Sync)| {
        let mut g = Gitter::aus(raster, |i, j| {
            let z = j * raster.n + i;
            if nass(z) { f(z) } else { 0.0 }
        });
        g.glaetten(GLATT);
        g.werte
    };
    let wasser = glatt(&|_| 1.0);
    let fluss = glatt(&|z| lauf.fluss[z]);
    let (sx, sz) = (
        glatt(&|z| lauf.richtung[z].x),
        glatt(&|z| lauf.richtung[z].y),
    );
    Gitter::aus(raster, |i, j| {
        let z = j * raster.n + i;
        let da = wasser[z];
        if da < 1e-3 {
            return 0.0;
        }
        // Treffen sich hinter der Insel zwei Züge, heben sich die gemittelten
        // Richtungen auf. Dort knickt der Kamm. Die Dämpfung nimmt der Stelle
        // die sichtbare Kante.
        let einig = vec2(sx[z], sz[z]).length() / da;
        let ruhe = weich(0.5, 0.93, einig);
        // Im Flachen wird der Zug langsamer und darum höher.
        let auflaufen = (c0 / c[z]).sqrt().min(1.8);
        (fluss[z] / da).max(0.0).sqrt() * auflaufen * ruhe
    })
}
