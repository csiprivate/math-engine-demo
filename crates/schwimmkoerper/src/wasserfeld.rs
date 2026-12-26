//! Was ein Schwimmkörper vom Wasser wissen muss.
//!
//! Der Körper fragt nie einzelne Punkte ab. Er holt sich je Zeitpunkt einen
//! [`Fleck`], ein kleines Raster um sich, und dazu die Strömung entlang seiner
//! Länge. Dieselben Daten kann später die Grafikkarte liefern.

use std::f64::consts::TAU;

use kern::{
    raum::{Ort, Vektor},
    zeit::Schritt,
};

/// Fallbeschleunigung in m/s².
pub const SCHWERE: f64 = 9.81;
/// Tiefen unter der Oberfläche, für die ein Feld die Druckhöhe angibt.
pub const TIEFEN: [f64; 3] = [0.0, 1.0, 2.2];

/// Geschwindigkeit des Wassers und ihre Änderung am festen Ort.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stroemung {
    pub v: Vektor,
    pub a: Vektor,
}

/// Raster waagrechter Orte, gemessen ab [`Wasserfeld::anker`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raster {
    pub ecke: [f64; 2],
    /// Schritt je Spalte und je Zeile, jeweils `[x, z]`.
    pub spalte: [f64; 2],
    pub zeile: [f64; 2],
    pub spalten: usize,
    pub zeilen: usize,
}

pub trait Wasserfeld {
    /// Bezugspunkt aller Koordinaten. Seine Höhe ist der Ruhewasserstand, `y`
    /// zeigt nach oben.
    fn anker(&self) -> Ort;

    /// Druckhöhe der Wellen in m, jeweils in den [`TIEFEN`] unter der
    /// Oberfläche. Der erste Wert ist die Auslenkung der Oberfläche.
    fn hoehen(&self, x: f64, z: f64, schritt: Schritt) -> [f64; 3];

    /// `y` ist negativ unter dem Ruhewasser.
    fn stroemung(&self, ort: Vektor, schritt: Schritt) -> Stroemung;

    /// Strömung an `zahl` Orten auf einer Geraden, von `ab` an alle `weiter`. Ein Feld
    /// darf das schneller können als Punkt für Punkt.
    fn stroemungen(
        &self,
        ab: Vektor,
        weiter: Vektor,
        zahl: u32,
        schritt: Schritt,
    ) -> Vec<Stroemung> {
        (0..zahl)
            .map(|i| self.stroemung(ab + weiter * f64::from(i), schritt))
            .collect()
    }

    /// Füllt ein Raster zeilenweise. Ein Feld darf das schneller können als
    /// Punkt für Punkt.
    #[expect(clippy::cast_precision_loss)]
    fn raster(&self, r: &Raster, schritt: Schritt) -> Vec<[f64; 3]> {
        (0..r.zeilen * r.spalten)
            .map(|i| {
                let (s, z) = ((i % r.spalten) as f64, (i / r.spalten) as f64);
                let ort = |a: usize| r.ecke[a] + r.spalte[a] * s + r.zeile[a] * z;
                self.hoehen(ort(0), ort(1), schritt)
            })
            .collect()
    }
}

/// Glattes Wasser, wahlweise mit gleichmässiger Strömung.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ruhewasser {
    pub anker: Ort,
    pub strom: Vektor,
}

impl Wasserfeld for Ruhewasser {
    fn anker(&self) -> Ort {
        self.anker
    }
    fn hoehen(&self, _: f64, _: f64, _: Schritt) -> [f64; 3] {
        [0.0; 3]
    }
    fn stroemung(&self, _: Vektor, _: Schritt) -> Stroemung {
        Stroemung {
            v: self.strom,
            a: Vektor::NULL,
        }
    }
}

/// Takte je Umlauf aller Wellen, wie `wasser::seegang::UMLAUF`.
pub const UMLAUF: u32 = 1 << 18;
/// Takte je Simulationsschritt, wie im Wasserlöser.
const TAKTE: u64 = 2;

/// Eine Einzelwelle, dieselben Grössen wie `wasser::seegang::Welle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Welle {
    /// Wellenzahl in 1/m, `[x, z]`.
    pub k: [f64; 2],
    pub amplitude: f64,
    /// Startphase in Umläufen.
    pub phase: f64,
    /// Umläufe je [`UMLAUF`] Takte.
    pub umlaeufe: u32,
}

/// Lineare Wellen. Jede gilt über ihrer eigenen gleichmässigen Tiefe.
#[derive(Clone, Debug)]
pub struct Seegang {
    anker: Ort,
    /// So viel höher als [`Wasserfeld::anker`] steht das ruhige Wasser in m, etwa im Sturm.
    pub stand: f64,
    wellen: Vec<(Welle, Abnahme)>,
}

/// Beiwerte einer Welle, die sich nie ändern.
#[derive(Clone, Copy, Debug)]
struct Abnahme {
    omega: f64,
    betrag: f64,
    tiefe: f64,
    /// Anteil der Druckhöhe in den [`TIEFEN`].
    druck: [f64; 3],
}

/// Wellenzahl zur Kreisfrequenz über endlicher Tiefe.
#[must_use]
pub fn wellenzahl(omega: f64, tiefe: f64) -> f64 {
    let mut k = (omega * omega / SCHWERE).max(omega / (SCHWERE * tiefe).sqrt());
    for _ in 0..30 {
        let t = (k * tiefe).tanh();
        let fehler = SCHWERE * k * t - omega * omega;
        k -= fehler / (SCHWERE * (t + k * tiefe * (1.0 - t * t)));
    }
    k
}

/// `cosh(k (h + y)) / cosh(k h)` ohne Überlauf in tiefem Wasser.
fn abnahme(k: f64, h: f64, y: f64) -> f64 {
    ((k * y).exp() + (-k * (y + 2.0 * h)).exp()) / (1.0 + (-2.0 * k * h).exp())
}

impl Seegang {
    #[must_use]
    pub fn neu(anker: Ort, tiefe: f64, wellen: &[Welle]) -> Self {
        Self {
            anker,
            stand: 0.0,
            wellen: Vec::new(),
        }
        .dazu(tiefe, wellen)
    }

    /// Überlagert weitere Wellen, etwa kurze Windsee über einer Dünung.
    #[must_use]
    pub fn dazu(mut self, tiefe: f64, wellen: &[Welle]) -> Self {
        let sekunden = f64::from(UMLAUF) / (TAKTE as f64 * 120.0);
        self.wellen.extend(wellen.iter().map(|w| {
            let betrag = w.k[0].hypot(w.k[1]);
            let abnahme = Abnahme {
                omega: TAU * f64::from(w.umlaeufe) / sekunden,
                betrag,
                tiefe,
                druck: TIEFEN.map(|t| abnahme(betrag, tiefe, -t.min(tiefe))),
            };
            (*w, abnahme)
        }));
        self
    }

    /// Zahl der Einzelwellen, in der Reihenfolge ihrer Übergabe.
    #[must_use]
    pub fn zahl(&self) -> usize {
        self.wellen.len()
    }

    /// Setzt die Höhen der Wellen ab Platz `ab`, etwa wenn der Wind die See ändert.
    /// Länge, Phase und Umläufe bleiben, deshalb springt nichts. Wer ein Schiff
    /// rechnet, setzt sie höchstens einmal je Schritt, sonst sehen seine Teile
    /// verschiedene Wellen.
    ///
    /// # Panics
    /// Es dürfen nicht mehr Höhen als Wellen sein.
    pub fn hoehen_setzen(&mut self, ab: usize, amplituden: &[f64]) {
        for ((w, _), h) in self.wellen[ab..][..amplituden.len()]
            .iter_mut()
            .zip(amplituden)
        {
            w.amplitude = *h;
        }
    }

    /// Setzt die Startphasen der Wellen ab Platz `ab` in Umläufen. Eine Welle um `s`
    /// verschoben zu lesen, heisst `k · s / 2π` zu ihrer Phase zu zählen.
    ///
    /// # Panics
    /// Es dürfen nicht mehr Phasen als Wellen sein.
    pub fn phasen_setzen(&mut self, ab: usize, phasen: &[f64]) {
        for ((w, _), p) in self.wellen[ab..][..phasen.len()].iter_mut().zip(phasen) {
            w.phase = *p;
        }
    }

    /// Eine Welle mit Frequenz in Hz, Laufrichtung als Winkel von `+x` nach
    /// `+z`, Amplitude in m und Startphase in Umläufen.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn welle(frequenz: f64, richtung: f64, amplitude: f64, phase: f64, tiefe: f64) -> Welle {
        let sekunden = f64::from(UMLAUF) / 240.0;
        let umlaeufe = (frequenz * sekunden).round().max(1.0) as u32;
        let k = wellenzahl(TAU * f64::from(umlaeufe) / sekunden, tiefe);
        Welle {
            k: [richtung.cos() * k, richtung.sin() * k],
            amplitude,
            phase,
            umlaeufe,
        }
    }

    /// Windsee nach JONSWAP mit gleicher Energie je Einzelwelle.
    #[must_use]
    pub fn windsee(anker: Ort, tiefe: f64, see: &Windsee) -> Self {
        let mut zufall = kern::zufall::Zufall::neu(see.saat);
        let spitze = 1.0 / see.periode;
        let dichte = |f: f64| {
            let r = f / spitze;
            let breite = if r > 1.0 { 0.09 } else { 0.07 };
            let hoecker = (-(r - 1.0).powi(2) / (2.0 * breite * breite)).exp();
            r.powi(-5) * (-1.25 * r.powi(-4)).exp() * 3.3_f64.powf(hoecker)
        };
        let f = |i: u32| spitze * (0.55 + 2.45 * (f64::from(i) + 0.5) / 4096.0);
        let summe: Vec<f64> = (0..4096)
            .scan(0.0, |s, i| {
                *s += dichte(f(i));
                Some(*s)
            })
            .collect();
        let ganz = summe[4095];
        let amplitude = see.hoehe / 4.0 * (2.0 / f64::from(see.wellen)).sqrt();
        let mut belegt = std::collections::BTreeSet::new();
        let wellen: Vec<Welle> = (0..see.wellen)
            .map(|i| {
                let ziel = (f64::from(i) + zufall.anteil()) / f64::from(see.wellen) * ganz;
                let stelle = summe.partition_point(|s| *s < ziel);
                let streuung = zufall.anteil() + zufall.anteil() + zufall.anteil() - 1.5;
                let frequenz = f(u32::try_from(stelle).unwrap_or(0));
                let richtung = see.richtung + streuung * 1.2;
                // Zwei Wellen gleicher Frequenz stünden fest zueinander und
                // machten die See an manchen Orten dauernd höher.
                let mut hertz = frequenz;
                loop {
                    let w = Self::welle(hertz, richtung, amplitude, zufall.anteil(), tiefe);
                    if belegt.insert(w.umlaeufe) {
                        break w;
                    }
                    hertz += 240.0 / f64::from(UMLAUF);
                }
            })
            .collect();
        Self::neu(anker, tiefe, &wellen)
    }

    /// Sinus und Kosinus der Phase am Ort.
    fn phase(w: &Welle, x: f64, z: f64, schritt: Schritt) -> (f64, f64) {
        let takt = schritt.0 % u64::from(UMLAUF) * TAKTE;
        let lauf = takt * u64::from(w.umlaeufe) % u64::from(UMLAUF);
        #[expect(clippy::cast_precision_loss)]
        let umlauf = w.phase - lauf as f64 / f64::from(UMLAUF);
        (w.k[0] * x + w.k[1] * z + TAU * umlauf).sin_cos()
    }
}

/// Angaben zu einer Windsee.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Windsee {
    /// Kennzeichnende Wellenhöhe in m und Spitzenperiode in s.
    pub hoehe: f64,
    pub periode: f64,
    /// Mittlere Laufrichtung als Winkel von `+x` nach `+z`.
    pub richtung: f64,
    pub wellen: u32,
    pub saat: u64,
}

impl Wasserfeld for Seegang {
    fn anker(&self) -> Ort {
        self.anker
    }

    fn hoehen(&self, x: f64, z: f64, schritt: Schritt) -> [f64; 3] {
        let mut summe = [self.stand; 3];
        for (w, b) in &self.wellen {
            if w.amplitude == 0.0 {
                continue;
            }
            let h = w.amplitude * Self::phase(w, x, z, schritt).1;
            summe.iter_mut().zip(b.druck).for_each(|(s, d)| *s += h * d);
        }
        summe
    }

    fn stroemung(&self, ort: Vektor, schritt: Schritt) -> Stroemung {
        let mut s = Stroemung::default();
        for (w, b) in &self.wellen {
            if w.amplitude == 0.0 {
                continue;
            }
            let (sinus, kosinus) = Self::phase(w, ort.x, ort.z, schritt);
            let k = b.betrag;
            let y = (ort.y - self.stand).clamp(-b.tiefe, 0.0);
            // Auf und ab mit sinh, waagrecht mit cosh, beide durch sinh(k h).
            let nenner = 1.0 - (-2.0 * k * b.tiefe).exp();
            let (hin, her) = ((k * y).exp(), (-k * (y + 2.0 * b.tiefe)).exp());
            let schnelle = w.amplitude * b.omega / nenner;
            let (waag, senk) = (schnelle * (hin + her), schnelle * (hin - her));
            let r = [w.k[0] / k, w.k[1] / k];
            s.v += Vektor::neu(r[0] * waag * kosinus, senk * sinus, r[1] * waag * kosinus);
            s.a += Vektor::neu(r[0] * waag * sinus, -senk * kosinus, r[1] * waag * sinus) * b.omega;
        }
        s
    }

    /// Dreht jede Welle von Ort zu Ort weiter. Auch die Abnahme mit der Tiefe wächst auf
    /// einer Geraden je Ort um denselben Faktor.
    fn stroemungen(
        &self,
        ab: Vektor,
        weiter: Vektor,
        zahl: u32,
        schritt: Schritt,
    ) -> Vec<Stroemung> {
        let mut alle = vec![Stroemung::default(); zahl as usize];
        for (w, b) in &self.wellen {
            if w.amplitude == 0.0 {
                continue;
            }
            let k = b.betrag;
            let (mut sinus, mut kosinus) = Self::phase(w, ab.x, ab.z, schritt);
            let (ds, dc) = (w.k[0] * weiter.x + w.k[1] * weiter.z).sin_cos();
            // Wie in `stroemung`: an der Oberfläche und am Grund ist Schluss.
            let grund = (-k * b.tiefe).exp();
            let doppelt = grund * grund;
            let (mut frei, dy) = ((k * (ab.y - self.stand)).exp(), (k * weiter.y).exp());
            let schnelle = w.amplitude * b.omega / (1.0 - doppelt);
            let r = [w.k[0] / k * schnelle, w.k[1] / k * schnelle];
            for s in &mut alle {
                let hin = frei.clamp(grund, 1.0);
                let her = if doppelt > 0.0 { doppelt / hin } else { 0.0 };
                let (waag, senk) = (hin + her, schnelle * (hin - her));
                let [x, z] = r.map(|r| r * waag);
                s.v += Vektor::neu(x * kosinus, senk * sinus, z * kosinus);
                s.a += Vektor::neu(x * sinus, -senk * kosinus, z * sinus) * b.omega;
                (sinus, kosinus) = (sinus * dc + kosinus * ds, kosinus * dc - sinus * ds);
                frei *= dy;
            }
        }
        alle
    }

    /// Dreht die Phase von Punkt zu Punkt weiter, statt für jeden Punkt neu
    /// Sinus und Kosinus zu bilden. Immer [`BREIT`] Wellen laufen nebeneinander,
    /// damit der Übersetzer Vektorbefehle einsetzen kann.
    fn raster(&self, r: &Raster, schritt: Schritt) -> Vec<[f64; 3]> {
        let mut werte = vec![[self.stand; 3]; r.spalten * r.zeilen];
        let drehen = |[s, c]: [f64; 2], [ds, dc]: [f64; 2]| [s * dc + c * ds, c * dc - s * ds];
        for wellen in self.wellen.chunks(BREIT) {
            // Bei anderem Wind zählen diese Wellen, jetzt nicht.
            if wellen.iter().all(|(w, _)| w.amplitude == 0.0) {
                continue;
            }
            let mut spalte = [[0.0, 1.0]; BREIT];
            let mut zeile = spalte;
            // Leere Plätze am Ende haben die Höhe null.
            let mut anfang = [[0.0; 2]; BREIT];
            let mut druck = [[0.0; BREIT]; 3];
            for (i, (w, b)) in wellen.iter().enumerate() {
                let je = |s: [f64; 2]| <[f64; 2]>::from((w.k[0] * s[0] + w.k[1] * s[1]).sin_cos());
                (spalte[i], zeile[i]) = (je(r.spalte), je(r.zeile));
                let (s, c) = Self::phase(w, r.ecke[0], r.ecke[1], schritt);
                anfang[i] = [s * w.amplitude, c * w.amplitude];
                for (d, wert) in druck.iter_mut().zip(b.druck) {
                    d[i] = wert;
                }
            }
            for reihe in werte.chunks_exact_mut(r.spalten) {
                let mut lauf = anfang;
                for wert in reihe {
                    for (summe, d) in wert.iter_mut().zip(&druck) {
                        *summe += lauf.iter().zip(d).map(|(l, d)| l[1] * d).sum::<f64>();
                    }
                    for (l, d) in lauf.iter_mut().zip(&spalte) {
                        *l = drehen(*l, *d);
                    }
                }
                for (l, d) in anfang.iter_mut().zip(&zeile) {
                    *l = drehen(*l, *d);
                }
            }
        }
        werte
    }
}

/// Wellen, die [`Seegang`] im Raster zugleich rechnet.
const BREIT: usize = 4;

/// Wasserstand rund um einen Körper zu einem Zeitpunkt.
#[derive(Clone, Debug)]
pub struct Fleck {
    raster: Raster,
    werte: Vec<[f64; 3]>,
    /// Umkehrung der Rasterschritte.
    nach_raster: [[f64; 2]; 2],
}

impl Fleck {
    /// Rechteck um `mitte`, die lange Seite entlang `voraus` (Einheitsvektor).
    /// `halb` sind die halben Seiten, `weite` der grösste Punktabstand.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn neu(
        feld: &dyn Wasserfeld,
        schritt: Schritt,
        mitte: [f64; 2],
        voraus: [f64; 2],
        halb: [f64; 2],
        weite: f64,
    ) -> Self {
        let quer = [-voraus[1], voraus[0]];
        let zahl = halb.map(|h| (2.0 * h / weite).ceil().max(1.0) as usize);
        let schritte = [0, 1].map(|i| 2.0 * halb[i] / zahl[i] as f64);
        let raster = Raster {
            ecke: [0, 1].map(|a| mitte[a] - voraus[a] * halb[0] - quer[a] * halb[1]),
            spalte: voraus.map(|v| v * schritte[0]),
            zeile: quer.map(|v| v * schritte[1]),
            spalten: zahl[0] + 1,
            zeilen: zahl[1] + 1,
        };
        Self {
            werte: feld.raster(&raster, schritt),
            nach_raster: [
                voraus.map(|v| v / schritte[0]),
                quer.map(|v| v / schritte[1]),
            ],
            raster,
        }
    }

    /// Werte am Ort, zwischen den Rasterpunkten linear, am Rand gehalten.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    #[must_use]
    pub fn hoehen(&self, x: f64, z: f64) -> [f64; 3] {
        let d = [x - self.raster.ecke[0], z - self.raster.ecke[1]];
        let lage = |a: usize, n: usize| {
            let u = (d[0] * self.nach_raster[a][0] + d[1] * self.nach_raster[a][1])
                .clamp(0.0, (n - 1) as f64);
            let i = (u as usize).min(n - 2);
            (i, u - i as f64)
        };
        let (s, fs) = lage(0, self.raster.spalten);
        let (r, fr) = lage(1, self.raster.zeilen);
        let i = r * self.raster.spalten + s;
        let [a, b] = [&self.werte[i], &self.werte[i + 1]];
        let j = i + self.raster.spalten;
        let [c, e] = [&self.werte[j], &self.werte[j + 1]];
        std::array::from_fn(|t| {
            let vorn = a[t] + (b[t] - a[t]) * fs;
            let hinten = c[t] + (e[t] - c[t]) * fs;
            vorn + (hinten - vorn) * fr
        })
    }
}

/// Druckhöhe in der Höhe `y` über dem Ruhewasser. Null liegt genau auf der
/// Oberfläche.
///
/// Der Wellendruck nimmt mit dem Abstand zur augenblicklichen Oberfläche ab
/// (Streckung nach Wheeler). Eine Rechnung nur mit der Wasserhöhe würde kurze
/// Wellen an der Unterseite zu stark ansetzen.
#[must_use]
pub fn druckhoehe([oben, mitte, unten]: [f64; 3], y: f64) -> f64 {
    let tiefe = oben - y;
    let welle = if tiefe <= 0.0 {
        oben
    } else if tiefe < TIEFEN[1] {
        oben + (mitte - oben) * (tiefe / TIEFEN[1])
    } else if tiefe < TIEFEN[2] {
        mitte + (unten - mitte) * ((tiefe - TIEFEN[1]) / (TIEFEN[2] - TIEFEN[1]))
    } else {
        unten
    };
    welle - y
}
