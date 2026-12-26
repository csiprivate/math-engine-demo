//! Wo die Haufenwolken stehen und wie gross sie sind.
//!
//! Jede Wolke wird aus ihrer Zelle der Weltlage gewürfelt, auf jedem Rechner gleich und
//! ohne Umlauf im Sichtbereich. Grössen folgen einem Potenzgesetz, wie es Zhao und Di
//! Girolamo (2007, J. Geophys. Res. 112, D10204) über dem tropischen Westatlantik gemessen
//! haben. Wo überhaupt Wolken stehen, sagt ein grobes Feld mit Bänken, Lücken von 10 bis
//! 30 km und Strassen entlang des Winds. Geprüft an Landsat-Aufnahmen um Barbados, siehe
//! `docs/recherche/wolken.md`.

use crate::haufenform::FORMEN;
use glam::{I64Vec2, Vec2};

/// Verhältnis von sichtbarem Durchmesser zur Kante einer Form, im Mittel.
const SICHTBAR: f32 = 0.586;
/// Kleinste Wolke in m Durchmesser.
const KLEINSTE: f32 = 100.0;
/// Ab hier besteht eine Wolke aus mehreren Körpern.
const VERBAND: f32 = 650.0;

/// Höchstens so viele Male die gewöhnliche Menge.
pub const MEHRFACH: f32 = 3.0;

/// Ordnung der Wolken an einem Tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ordnung {
    /// Wolken ab 100 m je km² mitten in einem dichten Feld.
    pub menge: f32,
    /// Wie viel Fläche frei bleibt, 0..1.
    pub luecken: f32,
    /// Wie stark sich alles in Strassen reiht, 0..1.
    pub strassen: f32,
    /// Durchmesser der grössten Verbände in m.
    pub groesste: f32,
    /// Exponent des Potenzgesetzes, im Passat 2,2 bis 2,7.
    pub steil: f32,
    /// Anderer Wert, anderer Himmel.
    pub saat: u32,
    /// Wo der Tag anfängt, in km. So gewählt, dass zu Beginn über dem Meer etwas steht.
    pub beginn: [i64; 2],
}

impl Ordnung {
    /// Viele kleine Haufen in langen Reihen.
    pub const STRASSEN: Self = Self {
        menge: 1.7,
        luecken: 0.40,
        strassen: 1.0,
        groesste: 1500.0,
        steil: 2.65,
        saat: 11,
        beginn: [-31, 5],
    };
    /// Lockere Felder mit einzelnen Bänken.
    pub const FELDER: Self = Self {
        menge: 1.5,
        luecken: 0.49,
        strassen: 0.65,
        groesste: 7000.0,
        steil: 2.62,
        saat: 12,
        beginn: [5, 59],
    };
    /// Wenige grosse Verbände, viel freier Himmel.
    pub const VERBAENDE: Self = Self {
        menge: 1.6,
        luecken: 0.51,
        strassen: 0.45,
        groesste: 9000.0,
        steil: 2.52,
        saat: 3,
        beginn: [-31, 86],
    };
}

impl std::str::FromStr for Ordnung {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "strassen" => Ok(Self::STRASSEN),
            "felder" => Ok(Self::FELDER),
            "verbaende" => Ok(Self::VERBAENDE),
            _ => Err(format!(
                "Wolkentag «{name}» gibt es nicht, möglich: strassen, felder, verbaende"
            )),
        }
    }
}

/// Ein Körper aus `haufenform`, Lage relativ zum Mittelpunkt der Abfrage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Koerper {
    pub ort: Vec2,
    /// Kante in m.
    pub kante: f32,
    pub form: u8,
    pub viertel: u8,
    /// Zufall 0..1, bestimmt das Alter.
    pub los: f32,
    /// Ab dieser Menge, als Vielfaches der gewöhnlichen, steht er am Himmel.
    pub rang: f32,
}

/// Zufall 0..1 aus ganzen Zahlen, nach SplitMix64.
fn los(teile: [i64; 5]) -> f32 {
    let mut x = 0x9e37_79b9_7f4a_7c15_u64;
    for t in teile {
        x = (x ^ t.cast_unsigned()).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 29;
        x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
    }
    #[expect(clippy::cast_precision_loss)]
    let eins = (x >> 40) as f32 / 16_777_216.0;
    eins
}

pub fn sanft(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ort in der Weltlage: ganze km und der Rest in m. So bleibt er auch nach Tagen Wind genau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lage {
    pub km: I64Vec2,
    pub rest: Vec2,
}

impl Lage {
    /// Aus Metern, wie sie das Wetter in `f64` führt.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn neu(x: f64, z: f64) -> Self {
        let km = [x, z].map(|w| (w / 1000.0).floor());
        Self {
            km: I64Vec2::new(km[0] as i64, km[1] as i64),
            rest: Vec2::new((x - km[0] * 1000.0) as f32, (z - km[1] * 1000.0) as f32),
        }
    }
    fn plus(self, m: Vec2) -> Self {
        let r = self.rest + m;
        let k = (r / 1000.0).floor();
        Self {
            km: self.km + k.as_i64vec2(),
            rest: r - k * 1000.0,
        }
    }
    /// Zelle und Lage darin bei `weite` km je Zelle.
    #[expect(clippy::cast_precision_loss)]
    pub(crate) fn zelle(self, weite: i64) -> (I64Vec2, Vec2) {
        let i = self.km.div_euclid(I64Vec2::splat(weite));
        let f = (self.km - i * weite).as_vec2() + self.rest / 1000.0;
        (i, f / weite as f32)
    }
}

/// Glattes Rauschen 0..1 aus vier Ecken.
fn ecken(i: I64Vec2, f: Vec2, saat: i64) -> f32 {
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let e = |x, y| los([i.x + x, i.y + y, saat, 0, 0]);
    let oben = e(0, 0) * (1.0 - w.x) + e(1, 0) * w.x;
    let unten = e(0, 1) * (1.0 - w.x) + e(1, 1) * w.x;
    oben * (1.0 - w.y) + unten * w.y
}

/// Rauschen in Welt-km mit ganzen km je Zelle.
fn rausch(l: Lage, weite: i64, saat: i64) -> f32 {
    let (i, f) = l.zelle(weite);
    ecken(i, f, saat)
}

/// Rauschen entlang und quer zum Wind. Dafür dreht sich das Netz mit.
#[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn laengs(l: Lage, wind: Vec2, weite: Vec2, versatz: f32, saat: i64) -> f32 {
    // In f64, der Ort kann nach Tagen Hunderte von km entfernt sein.
    let ort = [
        l.km.x as f64 * 1000.0 + f64::from(l.rest.x),
        l.km.y as f64 * 1000.0 + f64::from(l.rest.y),
    ];
    let (wx, wz) = (f64::from(wind.x), f64::from(wind.y));
    let u = (ort[0] * wx + ort[1] * wz) / f64::from(weite.x);
    let v = (ort[1] * wx - ort[0] * wz + f64::from(versatz)) / f64::from(weite.y);
    let i = I64Vec2::new(u.floor() as i64, v.floor() as i64);
    let f = Vec2::new((u - u.floor()) as f32, (v - v.floor()) as f32);
    ecken(i, f, saat)
}

impl Ordnung {
    /// Dichte an einem Ort, 1 im Mittel eines dichten Felds, und wie tief im Feld er liegt.
    fn dichte(&self, l: Lage, wind: Vec2) -> (f32, f32) {
        let s = i64::from(self.saat) * 100;
        let biegen = Vec2::new(rausch(l, 14, s + 1), rausch(l, 14, s + 2)) - 0.5;
        let g = l.plus(biegen * 9000.0);
        let n = 0.62 * rausch(g, 21, s + 3) + 0.38 * rausch(g, 8, s + 4);
        let feld = sanft(self.luecken - 0.1, self.luecken + 0.1, n);
        if feld <= 0.0 {
            return (0.0, 0.0);
        }
        let quer = (rausch(l, 9, s + 5) - 0.5) * 4200.0;
        let breit = 2100.0 + 1600.0 * (1.0 - self.strassen);
        let reihe = 0.72 * laengs(l, wind, Vec2::new(11_000.0, breit), quer, s + 6)
            + 0.28 * laengs(l, wind, Vec2::new(2600.0, breit / 1.7), quer, s + 7);
        // Schmale, dichte Reihen. Dazwischen bleibt nur ein Rest, kein gleichmässiger Staub.
        let reihe = sanft(0.44, 0.70, reihe).powf(1.4) * 3.2;
        (
            feld * (1.0 - self.strassen + self.strassen * reihe).max(0.0),
            feld,
        )
    }

    /// Alle Körper im Umkreis `weite` m um `mitte`. `wind` ist die Richtung der Luft,
    /// `menge` ein Vielfaches der gewöhnlichen bis [`MEHRFACH`]. Bei mehr Menge kommen
    /// Wolken dazu, die übrigen bleiben stehen.
    #[must_use]
    pub fn koerper(&self, mitte: Lage, weite: f32, wind: Vec2, menge: f32) -> Vec<Koerper> {
        let mitte = Lage {
            km: mitte.km + I64Vec2::from(self.beginn),
            ..mitte
        };
        let mut alle = Vec::new();
        let e = self.steil - 1.0;
        let mut klasse = 0;
        let mut von = KLEINSTE;
        while von < self.groesste {
            // Grössere Klassen stehen in weiteren Zellen, die Zahl je Zelle bleibt klein.
            #[expect(clippy::cast_possible_truncation)]
            let zelle = ((von * 2.5 / 1000.0).ceil() as i64).max(1);
            #[expect(clippy::cast_precision_loss)]
            let kante = zelle as f32;
            let (a, b) = (von.powf(-e), (von * 2.0).powf(-e));
            let erwartet = self.menge * KLEINSTE.powf(e) * (a - b) * kante * kante;
            // So viele Lose je Zelle, dass auch im dichtesten Feld keines über 1 trifft.
            #[expect(clippy::cast_possible_truncation)]
            let lose = (erwartet * 3.0 * MEHRFACH).ceil().max(1.0) as i64 * 2;
            #[expect(clippy::cast_precision_loss)]
            let treffer = erwartet / lose as f32;
            // Grosse gibt es nur im Kern der Felder.
            let kern =
                (von / 400.0).log2().max(0.0) * if self.groesste > 3000.0 { 2.5 } else { 0.4 };
            #[expect(clippy::cast_possible_truncation)]
            let rand = ((weite + 1.5 * von) / 1000.0 / kante).ceil() as i64 + 1;
            let (hier, _) = mitte.zelle(zelle);
            for i in -rand..=rand {
                for j in -rand..=rand {
                    let z = hier + I64Vec2::new(i, j);
                    for nr in 0..lose {
                        let w = |k| los([z.x, z.y, klasse * 1000 + k, nr, i64::from(self.saat)]);
                        if w(2) >= treffer * menge * 3.3 {
                            continue;
                        }
                        let lage = Lage {
                            km: z * zelle,
                            rest: Vec2::ZERO,
                        }
                        .plus(Vec2::new(w(0), w(1)) * kante * 1000.0);
                        let ort = (lage.km - mitte.km).as_vec2() * 1000.0 + lage.rest - mitte.rest;
                        if ort.length() > weite + von {
                            continue;
                        }
                        let (dichte, feld) = self.dichte(lage, wind);
                        let rang = w(2) / (treffer * dichte * feld.powf(kern)).max(1e-9);
                        if rang >= menge {
                            continue;
                        }
                        let durch = (a - w(3) * (a - b)).powf(-1.0 / e);
                        if durch < self.groesste {
                            let ab = alle.len();
                            wolke(&mut alle, ort, durch, wind, |k| w(10 + k));
                            for k in &mut alle[ab..] {
                                k.rang = rang;
                            }
                        }
                    }
                }
            }
            von *= 2.0;
            klasse += 1;
        }
        alle
    }
}

/// Zerlegt eine Wolke in ihre Körper.
fn wolke(alle: &mut Vec<Koerper>, ort: Vec2, durch: f32, wind: Vec2, w: impl Fn(i64) -> f32) {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let nummer = |x: f32, zahl: usize| (x * zahl as f32) as u8;
    if durch < VERBAND {
        alle.push(Koerper {
            ort,
            kante: durch / SICHTBAR,
            form: nummer(w(0), FORMEN),
            viertel: nummer(w(1), 4),
            los: w(2),
            rang: 0.0,
        });
        return;
    }
    // Ein Verband liegt länglich am Wind, leicht gebogen. In der Mitte stehen die grossen.
    #[expect(clippy::cast_possible_truncation)]
    let zahl = 3 + (durch / 620.0).powf(1.75) as i64;
    let lang = (1.2 + 1.2 * w(3)).sqrt();
    let achse = Vec2::from_angle((w(4) + w(5) - 1.0) * 0.9).rotate(wind);
    let bogen = (w(6) + w(7) - 1.0) * 0.7;
    for i in 0..zahl {
        let w = |k| w(20 + i * 10 + k);
        // Im Luv steht die Front mit den grossen, zum Lee läuft der Verband in immer
        // kleinere, lockere Stücke aus.
        let t = w(0).powf(1.25) * 2.3 - 1.0;
        let lee = sanft(-0.3, 1.3, t);
        let quer = (w(1) + w(2) + w(3) - 1.5)
            * 0.84
            * (1.0 + 0.25 * lee)
            * (1.0 - 0.6 * (1.0 - lee) * t * t).max(0.1).sqrt();
        let u = t * 0.5 * lang;
        let v = (quer / lang + bogen * (t * t - 0.4)) * 0.62;
        let mass = durch * (0.18 + 0.40 * w(4)) * (1.0 - 0.72 * lee) * (1.0 - 0.3 * quer.abs());
        alle.push(Koerper {
            ort: ort + (achse * u + achse.perp() * v) * durch,
            kante: mass.clamp(110.0, 950.0) / SICHTBAR,
            form: nummer(w(5), FORMEN),
            viertel: nummer(w(6), 4),
            los: w(7),
            rang: 0.0,
        });
    }
    // Ein Saum kleiner Wolken, am dichtesten hinter dem Lee.
    #[expect(clippy::cast_possible_truncation)]
    let saum = 4 + (durch / 350.0).powf(1.3) as i64;
    for i in 0..saum {
        let w = |k| w(100_000 + i * 10 + k);
        let winkel = (w(0) + w(1) - 1.0) * std::f32::consts::PI * 0.9;
        let weit = 0.55 + 0.45 * w(2) * w(3) + 0.25 * winkel.cos().max(0.0);
        let richtung = Vec2::from_angle(winkel);
        let (u, v) = (richtung.x * weit * lang, richtung.y * weit / lang);
        alle.push(Koerper {
            ort: ort + (achse * u + achse.perp() * v) * durch,
            kante: 100.0 * (1.0 - 0.93 * w(4)).powf(-0.62) / SICHTBAR,
            form: nummer(w(5), FORMEN),
            viertel: nummer(w(6), 4),
            los: w(7),
            rang: 0.0,
        });
    }
}
