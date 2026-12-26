//! Wo auf den Dünen Büschel stehen und wie sich Sand an ihnen sammelt.
//!
//! Die Hügel gehören zur Höhe der Bucht. Boden, Tritt, Schatten und Halme sehen
//! darum dieselbe Form. Was auf den Büscheln wächst, weiss `pflanzenbild`.

use crate::{
    rauschen::{lagen, zufall},
    wind,
};
use glam::Vec2;

/// Bewachsenes Gebiet in m, `x` beidseits und `z` von bis.
pub const WEITE: f32 = 88.0;
pub const TIEFE: [f32; 2] = [23.0, 96.0];
/// Fläche in m², auf der höchstens ein Büschel keimt
const JE_BUESCHEL: f32 = 4.4;
/// So viele Radien weit reicht der Windschatten.
const LEE: f32 = 5.0;
/// Kante einer Zelle der [`Huegelkarte`] in m.
const ZELLE: f32 = 4.0;

/// Ein Büschel mit dem Sand, der sich darin fängt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bueschel {
    pub mitte: Vec2,
    /// Halbe Achsen in m, die erste zeigt nach `drehung`.
    pub halb: Vec2,
    pub drehung: f32,
    /// Wie gut es hier wächst, 0..1
    pub dichte: f32,
    /// Höhe des Hügels in m
    pub huegel: f32,
    pub kennung: i32,
}

impl Bueschel {
    fn radius(&self) -> f32 {
        (self.halb.x * self.halb.y).sqrt()
    }

    /// Vorn steigt der Hügel kurz an, im Windschatten läuft er lang aus.
    fn hoehe(&self, p: Vec2) -> f32 {
        let d = p - self.mitte;
        let w = windrichtung();
        let (mit, quer) = (d.dot(w), d.dot(w.perp()));
        let r = self.radius();
        let lang = if mit < 0.0 { 1.5 } else { 3.4 } * r;
        let breit = 1.4 * r * (1.0 - 0.45 * (mit / lang).clamp(0.0, 1.0));
        let q = (mit / lang).powi(2) + (quer / breit).powi(2);
        self.huegel * (1.0 - q).max(0.0).powi(2)
    }

    /// Wie ruhig der Wind hinter dem Büschel ist und wie stark er davor Sand holt, je
    /// 0..1. `rand` verschiebt die Grenzen, sonst sähe man die reine Form.
    fn wind(&self, p: Vec2, rand: f32) -> [f32; 2] {
        let d = (p - self.mitte) / self.radius();
        let w = windrichtung();
        let (mit, quer) = (d.dot(w), d.dot(w.perp()));
        let lauf = mit / LEE;
        let breit = 1.2 - 0.6 * lauf.clamp(0.0, 1.0) + 0.35 * rand;
        let ruhig = (1.0 - weich(0.45, 1.05, quer.abs() / breit))
            * (1.0 - weich(0.35, 1.0, lauf + 0.15 * rand))
            * weich(-1.1, 0.0, mit);
        let weit = d.length();
        let vorn = 0.5 - 0.5 * mit / weit.max(1e-3);
        let holt = (-((weit - 1.5 - 0.5 * rand) / 0.75).powi(2)).exp() * weich(0.25, 0.8, vorn);
        [ruhig, holt]
    }
}

#[expect(clippy::cast_possible_truncation)]
/// Wohin der Wind meist weht.
#[must_use]
pub fn windrichtung() -> Vec2 {
    let w = wind::RICHTUNG as f32;
    Vec2::new(w.sin(), w.cos())
}

fn weich(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Wie gut es hier wächst, 0..1. `boden` ist die Höhe ohne Hügel.
fn dichte(boden: &impl Fn(Vec2) -> f32, p: Vec2, saat: u32) -> f32 {
    const WEG: f32 = 3.0;
    let hier = boden(p);
    let [o, w, n, s] = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|r| boden(p + r * WEG));
    // Auf Kämmen und an der Windseite kommt frischer Sand an, dort gedeiht er.
    let kuppe = hier - 0.25 * (o + w + n + s);
    let steigung = Vec2::new(o - w, n - s) / (2.0 * WEG);
    let lage = (0.7 + 2.6 * kuppe + 1.6 * steigung.dot(windrichtung())).clamp(0.2, 1.1);
    let hoch = hier
        + 1.1 * lagen(p.x / 21.0, p.y / 15.0, 2, saat)
        + 0.6 * lagen(p.x / 5.5, p.y / 5.0, 2, saat ^ 0x33);
    // Die Landzungen sind Fels.
    let sand = 1.0 - weich(84.0, 96.0, p.x.abs());
    // Vorn steht nur, was als Erstes im angewehten Sand Fuss fasst.
    (0.36 * weich(1.25, 1.6, hoch) + 0.64 * weich(1.6, 3.0, hoch)) * sand * lage
}

/// Stellt die Büschel auf. Gleiche Saat, gleiche Dünen.
#[expect(clippy::cast_possible_truncation)]
pub(crate) fn wachsen(boden: impl Fn(Vec2) -> f32, saat: u32) -> Vec<Bueschel> {
    let saat = saat ^ 0x6861;
    let [von, bis] = TIEFE;
    // Frei gestreut. Ein Raster sähe man auch mit viel Versatz als Zeilen.
    let anzahl = (2.0 * WEITE * (bis - von) / JE_BUESCHEL) as i32;
    let mut alle = Vec::new();
    for kennung in 0..anzahl {
        let z = |n: i32| zufall(kennung, n, saat);
        let mitte = Vec2::new((2.0 * z(1) - 1.0) * WEITE, von + z(2) * (bis - von));
        let dichte = dichte(&boden, mitte, saat);
        if dichte < 0.02 || z(3) > 0.1 + 0.8 * dichte {
            continue;
        }
        // Viele kleine, wenige grosse
        // Auch vorn im lichten Bewuchs stehen einzelne alte, breite.
        let breit = 0.25 + 0.75 * dichte;
        let radius = (0.15 + breit * (1.75 * z(4).powi(3) + 0.3 * z(5))).min(1.7);
        let streckung = 1.0 + 1.7 * z(7) * z(7);
        alle.push(Bueschel {
            mitte,
            halb: Vec2::new(radius * streckung.sqrt(), radius / streckung.sqrt()),
            // Eher längs zum Wind als quer
            drehung: windrichtung().to_angle() + 1.4 * (z(8) - 0.5),
            dichte,
            huegel: (0.015 + 0.25 * radius * (0.6 + 0.8 * z(9))).min(0.42),
            kennung,
        });
    }
    alle
}

/// Findet zu einem Ort die Büschel, deren Hügel oder Windschatten bis dorthin reichen.
#[derive(Clone, Debug, Default)]
pub(crate) struct Huegelkarte {
    zellen: Vec<Vec<Bueschel>>,
}

const ZELLEN: [usize; 2] = [48, 24];
const ECKE: Vec2 = Vec2::new(-96.0, 14.0);

impl Huegelkarte {
    pub fn neu(alle: &[Bueschel]) -> Self {
        let [nx, nz] = ZELLEN;
        let mut zellen = vec![Vec::new(); nx * nz];
        for b in alle {
            let weit = Vec2::splat((LEE + 0.8) * b.radius());
            let platz = |p: Vec2| {
                let q = ((p - ECKE) / ZELLE).max(Vec2::ZERO).as_uvec2();
                [(q.x as usize).min(nx - 1), (q.y as usize).min(nz - 1)]
            };
            let ([a, c], [e, d]) = (platz(b.mitte - weit), platz(b.mitte + weit));
            for (x, z) in (c..=d).flat_map(|z| (a..=e).map(move |x| (x, z))) {
                zellen[z * nx + x].push(*b);
            }
        }
        Self { zellen }
    }

    fn bei(&self, p: Vec2) -> &[Bueschel] {
        let q = ((p - ECKE) / ZELLE).floor();
        let [nx, nz] = ZELLEN;
        if q.min_element() < 0.0 || self.zellen.is_empty() {
            return &[];
        }
        let [x, z] = q.as_uvec2().to_array().map(|w| w as usize);
        if x >= nx || z >= nz {
            return &[];
        }
        &self.zellen[z * nx + x]
    }

    pub fn hoehe(&self, p: Vec2) -> f32 {
        let summe: f32 = self.bei(p).iter().map(|b| b.hoehe(p)).sum();
        // Wo viele nebeneinander stehen, wächst der Hügel nicht beliebig.
        summe / (1.0 + summe / 0.6)
    }

    /// -1 im Windschatten, 1 wo der Wind vor den Büscheln den Sand ausbläst.
    pub fn wind(&self, p: Vec2) -> f32 {
        let nahe = self.bei(p);
        if nahe.is_empty() {
            return 0.0;
        }
        let rand = lagen(p.x / 0.9, p.y / 0.9, 2, 0x77);
        let (mut offen, mut holt) = (1.0, 0.0_f32);
        for b in nahe {
            let [r, h] = b.wind(p, rand);
            offen *= 1.0 - r;
            holt = holt.max(h);
        }
        holt * offen - (1.0 - offen)
    }
}
