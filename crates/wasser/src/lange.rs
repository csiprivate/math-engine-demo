//! Die langen Wellen, die ein starker Wind aufbaut: ein festes Bündel, bei dem nur die
//! Höhen dem Seewind folgen.
//!
//! Bild, Löser und Schiff rechnen mit denselben Einzelwellen. Jede behält Länge,
//! Richtung und Phase. Wird die See länger, wachsen die langen und schrumpfen die
//! kürzeren. So springt nichts, auch nicht unter einem Rumpf.

use std::f64::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use grafik::{Geraet, wgpu};
use kern::zeit::Schritt;
use szene::rauschen::zufall;

use crate::{
    loeser::FEIN,
    seegang::{TAKTE_PRO_SEKUNDE, UMLAUF},
    seewind::Seewind,
    wellen::N,
    windfolge::{STUFE, Seestand},
};

/// Kante der Kachel in m, entspricht `LANGE_KACHEL` in `wellen_lesen.wgsl`.
pub const KACHEL: f64 = 1024.0;
const FREQUENZEN: usize = 10;
const RICHTUNGEN: usize = 16;
/// Zahl der Wellen, entspricht `LANGE` in `seegang.wgsl`.
pub const ZAHL: usize = FREQUENZEN * RICHTUNGEN;
/// Bereich in Hz. Kürzere Wellen tragen die übrigen Kacheln.
const BEREICH: [f64; 2] = [0.055, 0.32];
/// Bis zum ersten Wind in m/s bleibt die See, wie sie bei der Vorgabe ist, ab dem
/// zweiten gilt die Formel ganz.
const EINSATZ: [f64; 2] = [5.0, 9.0];
/// Ab dieser kennzeichnenden Höhe in m rechnet der Löser mit halbem Zeitschritt. Steigt
/// die See rasch, prallen schon früh hohe Wellen aufeinander: Bei 5 m als Schwelle
/// stiess das Wasser in den ersten Sekunden eines Orkans an die Grenze des Schritts.
const FEIN_AB: f64 = 2.0;
/// So hoch in m steht das Wasser im Sturm vorerst höchstens über dem Ruhewasser.
/// Vorläufig: Landseitig endet das Wasser noch am Rand des Gebiets, höher liefe es dort
/// dauernd ab. Fällt weg, sobald es dahinter weitergeht (Entscheid 21).
pub const STAU_GRENZE: f64 = 1.2;
/// Plätze für die Höhen auf der Karte. Schritte eines Pakets lesen noch die vorige
/// Stufe, während die übernächste geschrieben wird.
const PLAETZE: usize = 4;

/// Wie weit und wie tief das Meer vor einer Küste ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meer {
    /// Strecke in m, auf der der Wind gleichmässig über die See weht. 200 km hat ein
    /// kräftiges Tief oder der Rand eines Wirbelsturms.
    pub windweg: f64,
    /// Ab diesem Wind in m/s wächst die See langsamer als nach der Formel. Gemessen
    /// ist, dass der Schub des Winds auf die See ab Orkanstärke kaum noch steigt
    /// (Powell u. a., Nature 422, 2003). Dazu wehen so starke Winde nur in einem
    /// schmalen Ring, der wirksame Windweg wird kürzer.
    pub flacher_ab: f64,
    /// Wie weit der wirksame Wind darüber noch höchstens steigt, in m/s. Geschätzt, damit
    /// die See bei 113 m/s nahe an das kommt, was unter dem Wirbelsturm Ivan gemessen
    /// wurde: 17,9 m, am Auge wohl über 21 m (Wang u. a., Science 309, 2005).
    pub rest: f64,
    /// Tiefe in m, mit der sich Länge und Tempo der Wellen rechnen.
    pub tiefe: f64,
    /// So weit steigt der Wasserstand am Ufer je Höhe, die den Wellen auf dem Weg dorthin
    /// verloren geht. 0 schaltet den Stau aus.
    pub stau: f64,
    /// Gefälle des Grunds vor dem Ufer.
    pub gefaelle: f64,
}

/// Woraus der Wasserstand im Sturm folgt. Entspricht `Stau` in `seegang.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Stau {
    /// Anstieg in m, wo alle Wellen gebrochen sind.
    pub wellen: f32,
    /// Anstieg in m durch den Schub des Winds, je e-fach geringerer Tiefe. Negativ bei
    /// Wind vom Land.
    pub wind: f32,
    /// Tiefe in m, ab der der Schub des Winds zählt.
    pub ab_tiefe: f32,
    /// Höchster Anstieg in m, 0 ohne Stau.
    pub grenze: f32,
}

impl Stau {
    fn mischen(a: Self, b: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self {
            wellen: m(a.wellen, b.wellen),
            wind: m(a.wind, b.wind),
            ab_tiefe: a.ab_tiefe.max(b.ab_tiefe),
            grenze: a.grenze.max(b.grenze),
        }
    }

    /// Anstieg in m, wo das Ruhewasser `tiefe` m tief ist und von den langen Wellen noch
    /// der Anteil `da` ankommt. Entspricht `stau_hoehe` in `seegang.wgsl`.
    #[must_use]
    pub fn hoehe(&self, da: f32, tiefe: f32) -> f32 {
        if self.grenze <= 0.0 {
            return 0.0;
        }
        let s =
            self.wellen * (1.0 - da) + self.wind * (self.ab_tiefe / tiefe.max(0.5)).max(1.0).ln();
        s * (1.0 + (s / self.grenze).powi(4)).powf(-0.25)
    }
}

impl Meer {
    /// Vor der Bucht fällt der Grund nur 1,2 m je 100 m.
    pub const BUCHT: Self = Self {
        windweg: 200e3,
        flacher_ab: 40.0,
        rest: 120.0,
        tiefe: 8.0,
        // Gemessen am Strand sind 0,17 der Wellenhöhe draussen (Guza und Thornton,
        // J. Geophys. Res. 86, 1981). Verteilt nach der verlorenen Höhe: geschätzt.
        stau: 0.17,
        gefaelle: 0.012,
    };
    pub const INSEL: Self = Self {
        tiefe: 40.0,
        // Erst wenn der Löser den Schutz ihrer Buchten kennt, sonst stünde an seinem Rand
        // eine Stufe.
        stau: 0.0,
        ..Self::BUCHT
    };

    /// Das Meer vor dieser Küste.
    #[must_use]
    pub fn vor(bucht: &szene::Bucht) -> Self {
        if bucht.gelaende().hoehenraster().is_some() {
            Self::INSEL
        } else {
            Self::BUCHT
        }
    }

    /// Kennzeichnende Höhe in m und Spitzenperiode in s vor der Küste, nach der
    /// Messreihe JONSWAP für begrenzten Windweg.
    #[must_use]
    pub fn hoehe_und_periode(&self, see: &Seewind) -> [f64; 2] {
        let u = see.staerke().max(0.5);
        let mehr = (u - self.flacher_ab).max(0.0);
        let u = u.min(self.flacher_ab) + mehr / (1.0 + mehr / self.rest);
        let t = ((u - EINSATZ[0]) / (EINSATZ[1] - EINSATZ[0])).clamp(0.0, 1.0);
        let da = t * t * (3.0 - 2.0 * t);
        [
            da * 0.0016 * u * (self.windweg / 9.81).sqrt(),
            0.286 * (9.81 * self.windweg * u).cbrt() / 9.81,
        ]
    }
}

impl Meer {
    /// Was der Seewind am Wasserstand bewirkt. Landwärts zeigt `z`.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn stau_bei(&self, see: &Seewind) -> Stau {
        let [hoehe, _] = self.hoehe_und_periode(see);
        if self.stau <= 0.0 || hoehe <= 0.0 {
            return Stau::default();
        }
        let u = see.staerke();
        let ans_land = see.mittel[1] / u;
        // Beiwert nach Garratt (1977), der ab Orkanstärke nicht weiter steigt (Powell
        // u. a., Nature 422, 2003). 1,22 kg/m³ ist die Luft.
        let schub = 1.22 * (0.75e-3 + 0.067e-3 * u).min(2.5e-3) * u * u;
        let wasser = f64::from(stoffwerte::meerwasser().dichte.start);
        // Beginnt mit den langen Wellen, damit die See bei der Vorgabe bleibt.
        let da = ((u - EINSATZ[0]) / (EINSATZ[1] - EINSATZ[0])).clamp(0.0, 1.0);
        Stau {
            wellen: (self.stau * hoehe * ans_land.max(0.0)) as f32,
            wind: (da * schub * ans_land / (wasser * 9.81 * self.gefaelle)) as f32,
            ab_tiefe: self.tiefe as f32,
            grenze: STAU_GRENZE as f32,
        }
    }
}

/// Entspricht `LangeWelle` in `seegang.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Welle {
    /// Wellenzahl in 1/m. Auslenkung `a * cos(k * ort + TAU * (phase - lauf))`.
    pub k: Vec2,
    /// Startphase in Umläufen.
    pub phase: f32,
    /// Umläufe je [`UMLAUF`] Takte.
    pub umlaeufe: u32,
}

#[derive(Clone, Debug)]
pub struct Lange {
    pub meer: Meer,
    pub wellen: Vec<Welle>,
    /// Platz im Spektrum der Kachel.
    plaetze: Vec<[i32; 2]>,
    /// Je Welle Frequenz in Hz, Richtung und Gewicht.
    lage: Vec<[f64; 3]>,
}

fn jonswap(f: f64, spitze: f64) -> f64 {
    let r = f / spitze;
    let breite = if r > 1.0 { 0.09 } else { 0.07 };
    let hoecker = (-((r - 1.0) / breite).powi(2) / 2.0).exp();
    r.powi(-5) * (-1.25 * r.powi(-4)).exp() * 3.3_f64.powf(hoecker)
}

impl Lange {
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    pub fn neu(saat: u32, meer: Meer) -> Self {
        let dk = TAU / KACHEL;
        let mut s = Self {
            meer,
            wellen: Vec::with_capacity(ZAHL),
            plaetze: Vec::with_capacity(ZAHL),
            lage: Vec::with_capacity(ZAHL),
        };
        for i in 0..ZAHL {
            let (band, richtung) = (i / RICHTUNGEN, i % RICHTUNGEN);
            // Jede Welle braucht einen eigenen Platz auf dem Raster der Kachel.
            for versuch in 0.. {
                let z = |m: i32| f64::from(zufall(i as i32, 8 * versuch + m, saat ^ 0x1a46));
                let t = (band as f64 + z(0)) / FREQUENZEN as f64;
                let omega = TAU * BEREICH[0] * (BEREICH[1] / BEREICH[0]).powf(t);
                let winkel = TAU * (richtung as f64 + z(1)) / RICHTUNGEN as f64;
                let k = f64::from(crate::seegang::wellenzahl(omega as f32, meer.tiefe as f32));
                let platz = [winkel.sin(), winkel.cos()].map(|r| (k * r / dk).round() as i32);
                if platz == [0, 0] || s.plaetze.contains(&platz) {
                    continue;
                }
                let k = platz.map(|p| f64::from(p) * dk);
                let betrag = k[0].hypot(k[1]);
                let omega = (9.81 * betrag * (betrag * meer.tiefe).tanh()).sqrt();
                let umlaeufe =
                    (omega / TAU * f64::from(UMLAUF) / f64::from(TAKTE_PRO_SEKUNDE)).round();
                s.wellen.push(Welle {
                    k: Vec2::new(k[0] as f32, k[1] as f32),
                    phase: z(2) as f32,
                    umlaeufe: umlaeufe as u32,
                });
                s.plaetze.push(platz);
                s.lage
                    .push([omega / TAU, k[0].atan2(k[1]), 0.4 + 1.2 * z(3)]);
                break;
            }
        }
        s
    }

    /// Höhe jeder Welle in m vor der Küste, in der Reihenfolge von [`Self::wellen`]. Bei
    /// der Vorgabe des Winds sind alle genau null.
    #[must_use]
    pub fn hoehen(&self, see: &Seewind) -> Vec<f64> {
        let [hoehe, periode] = self.meer.hoehe_und_periode(see);
        if hoehe <= 0.0 || *see == Seewind::default() {
            return vec![0.0; ZAHL];
        }
        let wind = see.richtung();
        // Gegen den Wind läuft nichts. Mit ihm gehen die meisten, quer wenige.
        let energie: Vec<f64> = self
            .lage
            .iter()
            .map(|[f, r, g]| g * f * jonswap(*f, 1.0 / periode) * (r - wind).cos().max(0.0).powi(4))
            .collect();
        let summe: f64 = energie.iter().sum();
        let mass = hoehe * hoehe / 8.0 / summe;
        energie.iter().map(|e| (e * mass).sqrt()).collect()
    }

    /// Wie [`Self::hoehen`], überblendet wie im Bild. `stand` gilt nach Schritt `nr`.
    #[must_use]
    pub fn hoehen_im(&self, stand: &Seestand, nr: Schritt) -> Vec<f64> {
        let t = f64::from(stand.anteil(nr));
        let alt = self.hoehen(&stand.alt);
        if t == 0.0 {
            return alt;
        }
        let neu = self.hoehen(&stand.neu);
        alt.iter().zip(neu).map(|(a, b)| a + (b - a) * t).collect()
    }

    /// Kennzeichnende Höhe vor der Küste in m, wie das Bild sie überblendet. Der Anteil
    /// an einem Ort ist [`tiefengrenze`] dieser Höhe bei der Wassertiefe dort.
    #[must_use]
    pub fn kennzeichnend(&self, stand: &Seestand, nr: Schritt) -> f64 {
        let [a, b] = [&stand.alt, &stand.neu].map(|s| self.meer.hoehe_und_periode(s)[0]);
        a + (b - a) * f64::from(stand.anteil(nr))
    }

    /// Wasserstand im Sturm, wie ihn Bild und Löser überblenden. `stand` gilt nach
    /// Schritt `nr`. Für einen Rumpf ist `da` [`tiefengrenze`] zu [`Self::kennzeichnend`].
    #[must_use]
    pub fn stau(&self, stand: &Seestand, nr: Schritt) -> Stau {
        self.stau_mit(stand, stand.anteil(nr))
    }

    pub(crate) fn stau_mit(&self, stand: &Seestand, anteil: f32) -> Stau {
        let [a, b] = [&stand.alt, &stand.neu].map(|s| self.meer.stau_bei(s));
        Stau::mischen(a, b, anteil)
    }

    /// Welche Höhen nach Schritt `nr` gelten, 0 ohne lange Wellen: Bit 0 gesetzt, ab Bit 1
    /// der Platz, ab Bit 3 acht Bit für die Schritte seit Beginn der Stufe, dazu [`FEIN`]
    /// für den Löser. Shader zerlegen es mit `langstand` in `seegang.wgsl`.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn wort(&self, stand: &Seestand, nr: Schritt) -> u32 {
        let stufe = nr.0 / STUFE;
        let hoehe = |s: &Seewind| self.meer.hoehe_und_periode(s)[0];
        let hoechste = hoehe(&stand.alt).max(hoehe(&stand.neu));
        if hoechste <= 0.0 {
            return 0;
        }
        let fein = if hoechste > FEIN_AB { FEIN } else { 0 };
        let lauf = if stand.alt == stand.neu {
            0
        } else {
            nr.0 % STUFE
        };
        fein | (1 | (stufe % PLAETZE as u64) << 1 | lauf << 3) as u32
    }

    /// Zeiger je Platz des Spektrums, zeilenweise wie [`crate::wellen::spektrum`].
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn spektrum(&self, see: &Seewind) -> Vec<Vec2> {
        let mut s = vec![Vec2::ZERO; (N * N) as usize];
        for ((platz, w), a) in self.plaetze.iter().zip(&self.wellen).zip(self.hoehen(see)) {
            let [i, j] = platz.map(|p| p.rem_euclid(N.cast_signed()) as usize);
            s[j * N as usize + i] =
                Vec2::from_angle(w.phase * std::f32::consts::TAU) * (0.5 * a) as f32;
        }
        s
    }

    /// Umläufe an einem Platz des Spektrums, falls dort eine Welle liegt.
    pub(crate) fn umlaeufe(&self) -> impl Iterator<Item = ([i32; 2], u32)> {
        self.plaetze
            .iter()
            .zip(&self.wellen)
            .map(|(p, w)| (*p, w.umlaeufe))
    }
}

/// So viel einer kennzeichnenden Höhe bleibt, wo das Wasser `tiefe` m tief ist. Der
/// Rest ist weiter draussen gebrochen. Entspricht `tiefengrenze` in `seegang.wgsl`.
#[must_use]
pub fn tiefengrenze(hoehe: f64, tiefe: f64) -> f64 {
    let r = hoehe / (0.7 * tiefe.max(0.01));
    (1.0 + r * r * r).powf(-1.0 / 3.0) * (tiefe / 0.5).clamp(0.0, 1.0)
}

/// Die Wellen samt Höhen für den Löser.
pub struct Randwellen {
    pub puffer: wgpu::Buffer,
    lange: Lange,
    /// Seewind je Platz.
    liegt: [Option<Seewind>; PLAETZE],
}

const KOPF: u64 = (ZAHL * size_of::<Welle>()) as u64;

/// Grösse des Puffers, für Löser ohne lange Wellen.
pub const BYTES: u64 = STAUPLATZ + (PLAETZE * size_of::<Stau>()) as u64;
const STAUPLATZ: u64 = KOPF + (ZAHL * PLAETZE * 4) as u64;

impl Randwellen {
    #[must_use]
    pub fn neu(g: &Geraet, puffer: &wgpu::Buffer, lange: Lange) -> Self {
        g.schreiben(puffer, &lange.wellen);
        Self {
            puffer: puffer.clone(),
            lange,
            liegt: [None; PLAETZE],
        }
    }

    /// Hält die Höhen auf der Karte beim Stand nach Schritt `nr`. Zurück kommt, was der
    /// Löser je Schritt braucht: 0 ohne lange Wellen, sonst Platz und Überblendung.
    #[expect(clippy::cast_possible_truncation)]
    pub fn folgen(&mut self, g: &Geraet, stand: &Seestand, nr: Schritt) -> u32 {
        let stufe = nr.0 / STUFE;
        for (i, see) in (0..).zip([stand.alt, stand.neu, stand.kommt]) {
            let platz = ((stufe + i) % PLAETZE as u64) as usize;
            if self.liegt[platz] == Some(see) {
                continue;
            }
            self.liegt[platz] = Some(see);
            let hoehen: Vec<f32> = self.lange.hoehen(&see).iter().map(|h| *h as f32).collect();
            g.schreiben_ab(&self.puffer, KOPF + (platz * ZAHL * 4) as u64, &hoehen);
            g.schreiben_ab(
                &self.puffer,
                STAUPLATZ + (platz * size_of::<Stau>()) as u64,
                &[self.lange.meer.stau_bei(&see)],
            );
        }
        self.lange.wort(stand, nr)
    }
}
