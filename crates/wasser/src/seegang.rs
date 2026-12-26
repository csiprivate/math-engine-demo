//! Ankommende Dünung als Summe einzelner Wellen.
//!
//! Dieselben Wellen treiben den Rand des Lösers und formen die offene See,
//! deshalb gibt es zwischen beiden keine Naht. Jede Frequenz ist ein ganzes
//! Vielfaches von 1 / [`UMLAUF`]. Die Phase lässt sich so ganzzahlig zählen und
//! bleibt auch nach langer Spielzeit genau. Nach rund 18 Minuten beginnt die
//! Folge von vorn.

use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use grafik::{Geraet, wgpu};
use std::f32::consts::{PI, TAU};
use szene::{Bucht, felder::GEBIET, rauschen::zufall};

/// Takte je Umlauf, ein Takt ist ein Teilschritt des Lösers.
pub const UMLAUF: u32 = 1 << 18;
pub const TAKTE_PRO_SEKUNDE: u32 = 240;
/// Zahl der Einzelwellen, entspricht `WELLEN` in `seegang.wgsl`.
pub const WELLEN: usize = 40;
/// Davon Dünung, der Rest sind kreuzende Züge.
const HAUPT: usize = 32;

pub use szene::SEEGANG_WGSL;

/// Entspricht `Welle` in `seegang.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Welle {
    /// Wellenzahl in 1/m.
    pub k: Vec2,
    pub amplitude: f32,
    /// Startphase in Umläufen, 0..1.
    pub phase: f32,
    /// Umläufe je [`UMLAUF`] Takte.
    pub umlaeufe: u32,
    /// Tiefengemittelte Strömung je Meter Auslenkung in 1/s.
    pub tempo: f32,
    /// Waagrechte Auslenkung der Teilchen je Meter Höhe.
    pub schub: f32,
    pub frei: f32,
}

pub struct Seegang {
    pub wellen: Vec<Welle>,
    /// Wassertiefe in m, über der die Wellenzahlen gelten.
    pub tiefe: f32,
    /// Wassertiefe am Seegangsrand in m, 0 wenn er an Land liegt.
    pub rand: f32,
    pub puffer: wgpu::Buffer,
    /// Lange Wellen starker Winde, siehe [`crate::lange`]. Ohne sie bleibt er null.
    pub lange: wgpu::Buffer,
}

/// Ist das Wasser am Rand im Mittel seichter, in m, trägt es keine Dünung herein.
const SEICHT: f32 = 0.3;

/// Wellenzahl zur Kreisfrequenz über endlicher Tiefe.
pub fn wellenzahl(omega: f32, tiefe: f32) -> f32 {
    let tief = omega * omega / 9.81;
    let mut k = tief.max(omega / (9.81 * tiefe).sqrt());
    for _ in 0..20 {
        let t = (k * tiefe).tanh();
        let f = 9.81 * k * t - omega * omega;
        let df = 9.81 * (t + k * tiefe * (1.0 - t * t));
        k -= f / df;
    }
    k
}

/// Der hohe Höcker einer ausgereiften Dünung (7 statt 3,3) macht das Spektrum
/// schmal. Dadurch kommen die Wellen in Gruppen mit ruhigen Pausen.
fn jonswap(f: f32, spitze: f32) -> f32 {
    let r = f / spitze;
    let breite = if r > 1.0 { 0.09 } else { 0.07 };
    let hoecker = (-(r - 1.0).powi(2) / (2.0 * breite * breite)).exp();
    r.powi(-5) * (-1.25 * r.powi(-4)).exp() * 7.0_f32.powf(hoecker)
}

impl Seegang {
    /// Kennzeichnende Wellenhöhe am Rand in m und Spitzenperiode in s.
    pub const HOEHE: f32 = szene::uferfeld::DUENUNG;
    pub const PERIODE: f32 = 6.2;

    /// Wassertiefe am seeseitigen Rand des Gebiets in m und die, über der die Dünung
    /// läuft. Auf einer Insel kann der Rand an Land liegen. Dann läuft dort nichts herein,
    /// und die Wellen draussen haben die Länge, die sie im Meer vor der Küste hätten.
    #[must_use]
    #[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn tiefen(bucht: &Bucht) -> [f32; 2] {
        let rand = -GEBIET / 2.0;
        let tiefe = -(0..64)
            .map(|i| bucht.sandhoehe(Vec2::new(rand + (i as f32 + 0.5) / 64.0 * GEBIET, rand)))
            .sum::<f32>()
            / 64.0;
        if tiefe < SEICHT {
            [0.0, crate::lange::Meer::vor(bucht).tiefe as f32]
        } else {
            [tiefe; 2]
        }
    }

    /// Ruhetiefe am Seerand, für die der Löser die Dünung in voller Höhe hereinlässt, in m.
    pub(crate) fn geeicht(&self) -> f32 {
        // Liegt am Nullpunkt kein Ufer, gilt die Tiefe, für die er eingestellt wurde.
        const BUCHT: f32 = 1.9;
        if self.rand > 0.0 { self.rand } else { BUCHT }
    }

    #[must_use]
    pub fn neu(g: &Geraet, bucht: &Bucht, saat: u32) -> Self {
        let [rand, tiefe] = Self::tiefen(bucht);
        Self {
            rand,
            ..Self::aus_wellen(g, Self::mischen(tiefe, saat), tiefe)
        }
    }

    #[must_use]
    pub fn aus_wellen(g: &Geraet, wellen: Vec<Welle>, tiefe: f32) -> Self {
        let mut alle = [Welle::default(); WELLEN];
        alle[..wellen.len()].copy_from_slice(&wellen);
        let puffer = g.speicher("Seegang", size_of_val(&alle) as u64);
        g.schreiben(&puffer, &alle);
        Self {
            wellen,
            tiefe,
            rand: tiefe,
            puffer,
            lange: g.speicher("Lange Wellen", crate::lange::BYTES),
        }
    }

    /// Eine einzelne Welle. `richtung` ist der Winkel zur Uferachse +z.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn welle(frequenz: f32, richtung: f32, amplitude: f32, phase: f32, tiefe: f32) -> Welle {
        let umlaeufe = (frequenz * UMLAUF as f32 / TAKTE_PRO_SEKUNDE as f32).round() as u32;
        let omega = TAU * umlaeufe as f32 * TAKTE_PRO_SEKUNDE as f32 / UMLAUF as f32;
        let k = wellenzahl(omega, tiefe);
        Welle {
            k: Vec2::new(richtung.sin(), richtung.cos()) * k,
            amplitude,
            phase,
            umlaeufe,
            tempo: omega / (k * tiefe),
            schub: 1.0 / (k * tiefe).tanh(),
            frei: 0.0,
        }
    }

    /// Zerlegt das Spektrum in Bänder gleicher Energie. Gleich hohe Wellen mit
    /// zufälligen Frequenzen im Band ergeben unregelmässige Gruppen.
    #[expect(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
    pub(crate) fn mischen(tiefe: f32, saat: u32) -> Vec<Welle> {
        let spitze = 1.0 / Self::PERIODE;
        let (von, bis) = (spitze * 0.62, spitze * 1.75);
        let n = 4096;
        let f = |i: f32| von + (bis - von) * i / n as f32;
        let mut summe = Vec::with_capacity(n);
        let mut s = 0.0;
        for i in 0..n {
            s += jonswap(f(i as f32 + 0.5), spitze);
            summe.push(s);
        }
        let amplitude = Self::HOEHE / 4.0 * (2.0 / HAUPT as f32).sqrt();
        (0..WELLEN)
            .map(|i| {
                let z = |m: i32| zufall(i as i32, m, saat ^ 0x5ee);
                // Der Mittelwert dreier Zufallszahlen liegt nahe an einer
                // Glockenkurve mit Streuung 0,5.
                let glocke = z(1) + z(2) + z(3) - 1.5;
                if i >= HAUPT {
                    // Zwei schwächere Züge laufen schräg herein. Wo sie
                    // die Dünung kreuzen, bricht der Kamm zuerst.
                    let seite = if i % 2 == 0 { 0.72 } else { -0.62 };
                    // 5 bis 7,7 s: Eine Dünung von 3 bis 5 s passte weder zum
                    // schwachen Wind noch zur kurzen Windsee daneben.
                    let f = 0.13 + 0.068 * z(0);
                    let hoehe = 0.050 * (0.5 + z(5));
                    return Self::welle(f, seite + 0.24 * glocke, hoehe, z(4), tiefe);
                }
                let ziel = (i as f32 + z(0)) / HAUPT as f32 * s;
                let stelle = summe.partition_point(|x| *x < ziel);
                // Zwei Züge von rund 7,0 und 5,5 s tragen gut die halbe Energie. Sie
                // schweben gegeneinander, das gibt Gruppen und Pausen. Lägen sie
                // näher beisammen, käme alle sechs Sekunden fast dieselbe Welle.
                let frequenz = match i % 7 {
                    0 | 2 => spitze * (0.89 + 0.03 * (z(0) - 0.5)),
                    3 | 5 => spitze * (1.12 + 0.03 * (z(0) - 0.5)),
                    _ => f(stelle as f32),
                };
                // Rund 20 Grad Streuung geben Kämme von 15 bis 30 m Länge.
                let streuung = (glocke * 2.0 * 20.0 * PI / 180.0).clamp(-0.8, 0.8);
                // Ungleiche Höhen bei gleicher mittlerer Energie.
                let hoehe = amplitude * (0.35 + 1.3 * z(5)).sqrt();
                Self::welle(frequenz, -0.07 + streuung, hoehe, z(4), tiefe)
            })
            .collect()
    }

    /// Auslenkung in m am Ort `p` zum Zeitpunkt `takt`.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn auslenkung(&self, p: Vec2, takt: u32) -> f32 {
        self.wellen
            .iter()
            .map(|w| {
                let lauf = w.umlaeufe.wrapping_mul(takt) % UMLAUF;
                let phase = w.phase - lauf as f32 / UMLAUF as f32;
                w.amplitude * (w.k.dot(p) + TAU * phase).cos()
            })
            .sum()
    }
}
