//! Kennwerte der Wellenfronten für den Klang, ohne auf die Grafikkarte zu
//! warten.

use crate::rechner::Rechner;
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use grafik::{Art, Geraet, Rueckleser, textur::Textur, wgpu};
use szene::felder::MASSE_WGSL;

/// Uferstücke von 8 m Breite.
pub const UFERSTUECKE: usize = 8;
/// Wellen, die je Uferstück gleichzeitig einen Platz haben.
const WELLEN: usize = 4;
/// Zahl der Abschnitte: je Uferstück vier Wellenfronten.
pub const ABSCHNITTE: usize = UFERSTUECKE * WELLEN;
/// Messplätze auf der Grafikkarte: 8 Fronten je Uferstück, dann die Rückläufe.
const MESSWERTE: usize = 9 * UFERSTUECKE;

/// So weit in m darf eine Welle zwischen zwei Messungen von der erwarteten Lage
/// abweichen.
const BINDUNG: f32 = 1.2;
/// So viele Messungen lang behält eine verlorene Welle ihren Platz.
const GEDULD: u32 = 8;

/// Ein Stück einer Wellenfront. Platz `4 * uferstück + n` gehört derselben
/// Welle, bis sie ausläuft. Ohne Welle ist alles 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Abschnittswerte {
    /// Schwerpunkt auf halber Wellenhöhe in m.
    pub ort: Vec3,
    /// Länge entlang des Kamms in m.
    pub breite: f32,
    /// Mittlere Energie ρ g H² / 8 in J/m².
    pub energie: f32,
    /// Schaumanteil der Front 0..1.
    pub schaum: f32,
    /// Strömung an der Front in m/s, positiv zum Land.
    pub strom: f32,
    /// Energie, die die Front beim Brechen verliert, in W je m Kamm.
    pub verlust: f32,
    /// Länge des Kamms, der gerade überschlägt, in m.
    pub bruch: f32,
}

/// Wasser, das an einem Uferstück zurückfliesst.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ruecklauf {
    /// Mitte der Wasserlinie in m. Ohne Wasser am Uferstück 0.
    pub ort: Vec3,
    /// Länge des Ufers in m, an dem Wasser zurückfliesst.
    pub breite: f32,
    /// Tempo zur See in m/s auf den letzten 1,5 m vor der Linie, dort wo es
    /// zurückfliesst.
    pub tempo: f32,
    /// Schaumanteil dort 0..1.
    pub schaum: f32,
}

/// Entspricht `Abschnitt` in `abschnitte.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Messwert {
    ort: Vec3,
    breite: f32,
    energie: f32,
    schaum: f32,
    strom: f32,
    verlust: f32,
    bruch: f32,
    frei: [f32; 3],
}

impl Messwert {
    fn werte(&self) -> Abschnittswerte {
        Abschnittswerte {
            ort: self.ort,
            breite: self.breite,
            energie: self.energie,
            schaum: self.schaum,
            strom: self.strom,
            verlust: self.verlust,
            bruch: self.bruch,
        }
    }

    /// Fasst zwei Teile derselben Welle zusammen.
    fn mit(&self, b: &Self) -> Self {
        let s = self.breite + b.breite;
        let t = b.breite / s.max(1.0e-3);
        let m = |x: f32, y: f32| x + (y - x) * t;
        Self {
            ort: self.ort.lerp(b.ort, t),
            // Kurz führen zwei Plätze dieselben Spalten.
            breite: s.min(8.0),
            energie: m(self.energie, b.energie),
            schaum: m(self.schaum, b.schaum),
            strom: m(self.strom, b.strom),
            verlust: m(self.verlust, b.verlust),
            bruch: (self.bruch + b.bruch).min(8.0),
            frei: [0.0; 3],
        }
    }
}

/// Hält jede Welle auf ihrem Platz.
#[derive(Default)]
struct Zuordnung {
    werte: [Abschnittswerte; ABSCHNITTE],
    /// Tempo zum Land in m je Messung.
    tempo: [f32; ABSCHNITTE],
    fehlt: [u32; ABSCHNITTE],
}

impl Zuordnung {
    fn leer() -> Self {
        Self {
            fehlt: [u32::MAX; ABSCHNITTE],
            ..Self::default()
        }
    }

    /// `seit` zählt die Bilder seit der letzten Messung, meist 1.
    fn melden(&mut self, neu: &[Messwert], seit: u32) {
        #[expect(clippy::cast_precision_loss)]
        let bilder = seit.min(60) as f32;
        for stueck in 0..UFERSTUECKE {
            // Die Grafikkarte führt eine Welle bisweilen auf zwei Plätzen.
            let mut da: Vec<Messwert> = Vec::with_capacity(8);
            for m in neu.iter().skip(stueck).step_by(UFERSTUECKE).take(8) {
                if m.breite < 0.5 {
                    continue;
                }
                match da.iter_mut().find(|d| (d.ort.z - m.ort.z).abs() < 0.9) {
                    Some(d) => *d = d.mit(m),
                    None => da.push(*m),
                }
            }
            let plaetze = stueck * WELLEN..(stueck + 1) * WELLEN;
            for p in plaetze.clone() {
                self.fehlt[p] = self.fehlt[p].saturating_add(seit);
            }
            // Die nächsten Paare zuerst.
            loop {
                let mut beste = (BINDUNG, 0, 0);
                for p in plaetze.clone() {
                    if self.werte[p].breite <= 0.0 || self.fehlt[p] == 0 {
                        continue;
                    }
                    for (i, m) in da.iter().enumerate() {
                        let d = (m.ort.z - self.werte[p].ort.z - self.tempo[p] * bilder).abs();
                        if d < beste.0 {
                            beste = (d, p, i);
                        }
                    }
                }
                let (d, p, i) = beste;
                if d >= BINDUNG {
                    break;
                }
                let m = da.swap_remove(i);
                let weg = ((m.ort.z - self.werte[p].ort.z) / bilder).clamp(-0.05, 0.15);
                self.tempo[p] += 0.1 * (weg - self.tempo[p]);
                self.werte[p] = m.werte();
                self.fehlt[p] = 0;
            }
            for p in plaetze.clone() {
                if self.fehlt[p] > GEDULD {
                    self.werte[p] = Abschnittswerte::default();
                } else if self.fehlt[p] > 0 {
                    self.werte[p].ort.z += self.tempo[p] * bilder;
                }
            }
            // Neue Wellen, die stärksten zuerst. Ein Platz bleibt zwischen zwei
            // Wellen so lange leer, dass der Klang den Wechsel bemerkt.
            da.sort_by(|a, b| (b.energie * b.breite).total_cmp(&(a.energie * a.breite)));
            for m in &da {
                let frei = plaetze
                    .clone()
                    .find(|p| self.werte[*p].breite <= 0.0 && self.fehlt[*p] > 2 * GEDULD);
                if let Some(p) = frei {
                    self.werte[p] = m.werte();
                    self.tempo[p] = 0.0;
                    self.fehlt[p] = 0;
                }
            }
        }
    }
}

pub struct Abschnitte {
    messen: Rechner,
    gruppen: [wgpu::BindGroup; 2],
    werte: wgpu::Buffer,
    leser: Rueckleser,
    wellen: Zuordnung,
    ruecklauf: [Ruecklauf; UFERSTUECKE],
}

impl Abschnitte {
    #[must_use]
    pub fn neu(g: &Geraet, stand: &[Textur; 2], wasser: &Textur, schaum: &Textur) -> Self {
        let l = g.layout(
            "Abschnitte",
            &[Art::Textur, Art::Textur, Art::Textur, Art::Schreiben],
        );
        let m = g.shader("Abschnitte", &[MASSE_WGSL, include_str!("abschnitte.wgsl")]);
        let bytes = (MESSWERTE * size_of::<Messwert>()) as u64;
        let werte = g.speicher("Abschnitte", bytes);
        Self {
            messen: Rechner::neu(g, &m, "abschnitte_messen", &[&l]),
            gruppen: stand.each_ref().map(|s| {
                g.gruppe(
                    "Abschnitte",
                    &l,
                    &[
                        s.into(),
                        wasser.into(),
                        schaum.into(),
                        werte.as_entire_binding(),
                    ],
                )
            }),
            werte,
            leser: Rueckleser::neu(g, "Abschnitte lesbar", bytes),
            wellen: Zuordnung::leer(),
            ruecklauf: [Ruecklauf::default(); UFERSTUECKE],
        }
    }

    #[must_use]
    pub fn werte(&self) -> [Abschnittswerte; ABSCHNITTE] {
        self.wellen.werte
    }

    #[must_use]
    pub fn ruecklauf(&self) -> [Ruecklauf; UFERSTUECKE] {
        self.ruecklauf
    }

    /// Das Meer hält an, seine Wellen klingen nicht mehr.
    pub fn vergessen(&mut self) {
        // Was schon bestellt ist, käme sonst beim Weiterlaufen als Erstes.
        self.leser.abholen(|_: &[Messwert], _| {});
        self.wellen = Zuordnung::leer();
        self.ruecklauf = [Ruecklauf::default(); UFERSTUECKE];
    }

    /// Holt fertige Werte ab und bestellt die nächsten. `aktuell` nennt den
    /// jüngsten Stand der Fronten, `mitte` die des Wassers in m.
    pub fn bestellen(&mut self, befehle: &mut wgpu::CommandEncoder, aktuell: usize, mitte: Vec2) {
        let (wellen, ruecklauf) = (&mut self.wellen, &mut self.ruecklauf);
        self.leser.abholen(|w: &[Messwert], seit| {
            wellen.melden(&w[..8 * UFERSTUECKE], seit);
            for (r, m) in ruecklauf.iter_mut().zip(&w[8 * UFERSTUECKE..]) {
                *r = Ruecklauf {
                    ort: m.ort,
                    breite: m.breite,
                    tempo: m.strom,
                    schaum: m.schaum,
                };
            }
        });
        self.messen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&self.gruppen[aktuell]],
            [mitte.x.to_bits(), mitte.y.to_bits(), 0, 0],
            [u32::try_from(MESSWERTE).unwrap_or(0), 1, 1],
        );
        self.leser.bestellen(befehle, &self.werte);
    }
}
