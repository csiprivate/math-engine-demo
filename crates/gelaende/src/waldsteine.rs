//! Steine auf Waldboden: verwitterte Blöcke, darunter am Hang ihr Geröll, einzelne an
//! Wurzeln. Kleinere als [`KLEINSTER`] streut der Baustein Fels selbst.

use crate::{
    felsen::{self, FELSKACHEL, Felsplatz},
    zufall::Wuerfel,
};
use glam::{DVec2, DVec3, IVec2, Quat, Vec2, Vec3, Vec3Swizzles};
use std::{collections::HashMap, f32::consts::TAU, sync::Arc};

/// Halber mittlerer Durchmesser des kleinsten Steins in m.
const KLEINSTER: f32 = 0.07;
/// Ab hier gehört ein Block zum Gelände. Ein loser von dieser Grösse wiegt über
/// 300 kg, den bewegt niemand mehr.
const FEST_AB: f32 = 0.3;
const GROESSTER: f32 = 0.75;
/// Ein grosser Block auf so viele m².
const JE_BLOCK: f32 = 260.0;
/// So weit streut das Geröll eines Blocks hangabwärts, in m.
const HALDE: f32 = 3.2;

pub struct Vorgabe<'a> {
    pub saat: u64,
    /// Mitte und halbe Seiten der Fläche in m.
    pub mitte: DVec2,
    pub halb: Vec2,
    pub hoehe: &'a dyn Fn(DVec2) -> f64,
    /// Fuss und Halbmesser der Bäume. In ihnen liegt kein Stein.
    pub staemme: &'a [(DVec2, f32)],
    /// Enden und Halbmesser liegender Stämme. Auch in ihnen liegt keiner.
    pub liegt: &'a [(DVec2, DVec2, f32)],
    /// Wo jemand gehen soll, liegt kein grosser Block.
    pub frei: &'a dyn Fn(DVec2) -> bool,
    /// So viele lose Steine höchstens. Jeder belegt einen Platz der Physik.
    pub lose: usize,
}

struct Streuer<'a> {
    v: &'a Vorgabe<'a>,
    w: Wuerfel,
    /// Ort und Halbmesser von allem, was schon liegt.
    belegt: Vec<(DVec2, f32)>,
    steine: Vec<Felsplatz>,
    lose: usize,
}

impl Streuer<'_> {
    fn ort(&mut self) -> DVec2 {
        let halb = self.v.halb.as_dvec2();
        let wurf = |w: &mut Wuerfel| f64::from(w.zwischen(-1.0, 1.0));
        self.v.mitte + DVec2::new(wurf(&mut self.w), wurf(&mut self.w)) * halb
    }

    /// Legt einen Stein, wenn dort Platz ist. `tief` ist der Anteil seiner Höhe, der
    /// im Boden steckt.
    fn legen(&mut self, p: DVec2, r: f32, tief: f32) -> bool {
        let drin = (p - self.v.mitte).abs().cmple(self.v.halb.as_dvec2()).all();
        let fest = r >= FEST_AB;
        let passt = |(q, s): &(DVec2, f32)| q.distance(p) > f64::from(0.85 * (r + s));
        if !drin || !self.belegt.iter().all(passt) || (!fest && self.lose >= self.v.lose) {
            return false;
        }
        let w = &mut self.w;
        // Plattig bis gedrungen, wie Kluftkörper zerfallen.
        let groesse = r * Vec3::new(
            w.zwischen(0.9, 1.35),
            w.zwischen(0.5, 0.95),
            w.zwischen(0.7, 1.05),
        );
        let lage = Quat::from_rotation_y(w.wurf() * TAU)
            * Quat::from_rotation_x(w.zwischen(-0.35, 0.35))
            * Quat::from_rotation_z(w.zwischen(-0.25, 0.25));
        let sitz = groesse.y * (1.0 - 2.0 * tief);
        let nr = self.steine.len() as u64;
        self.steine.push(Felsplatz {
            id: nr,
            saat: (w.wurf().to_bits()) ^ (nr as u32).wrapping_mul(0x9e37_79b9),
            ort: DVec3::new(p.x, (self.v.hoehe)(p) + f64::from(sitz), p.y),
            lage,
            groesse,
            lose: !fest,
            wald: true,
        });
        self.belegt.push((p, r));
        self.lose += usize::from(!fest);
        true
    }

    /// Hangabwärts, auf ebenem Boden irgendwohin.
    fn abwaerts(&mut self, p: DVec2) -> DVec2 {
        let h = self.v.hoehe;
        let e = 1.0;
        let hang = DVec2::new(
            h(p - DVec2::X * e) - h(p + DVec2::X * e),
            h(p - DVec2::Y * e) - h(p + DVec2::Y * e),
        ) / (2.0 * e);
        let irgendwie = DVec2::from_angle(f64::from(self.w.wurf() * TAU));
        // Ab rund 5° entscheidet das Gefälle.
        (hang / 0.09 + 0.35 * irgendwie).normalize_or(irgendwie)
    }

    fn halde(&mut self, block: DVec2, r: f32) {
        let ab = self.abwaerts(block);
        let zahl = 3 + (self.w.wurf() * 10.0) as usize;
        for _ in 0..zahl {
            let weit = r + HALDE * self.w.wurf().powi(2);
            let quer = f64::from(self.w.zwischen(-0.8, 0.8) * (0.4 + weit));
            let p = block + ab * f64::from(weit) + ab.perp() * quer;
            // Viele kleine, wenige grosse. Grosse rollen weiter.
            let halb = KLEINSTER * (0.26 / KLEINSTER).powf(self.w.wurf().powi(2));
            let tief = self.w.zwischen(0.15, 0.5);
            self.legen(p, halb, tief);
        }
    }
}

/// Alle Steine ab [`KLEINSTER`]. Gleiche Vorgabe ergibt dieselben Steine.
#[must_use]
pub fn waldsteine(v: &Vorgabe) -> Vec<Felsplatz> {
    // Ein liegender Stamm zählt als Kette von Kreisen.
    let kette = v.liegt.iter().flat_map(|(a, b, r)| {
        let zahl = (a.distance(*b) / f64::from(r.max(0.1))).ceil().max(1.0);
        (0..=zahl as u32).map(move |k| (a.lerp(*b, f64::from(k) / zahl), *r))
    });
    let mut s = Streuer {
        v,
        w: Wuerfel::neu(0, 0, v.saat ^ 0x3a1d),
        belegt: v.staemme.iter().copied().chain(kette).collect(),
        steine: Vec::new(),
        lose: 0,
    };
    let flaeche = 4.0 * v.halb.x * v.halb.y;
    let bloecke = (flaeche / JE_BLOCK).ceil() as usize;
    let mut da = Vec::new();
    // Neben Stämmen und Pfad ist nicht überall Platz.
    for _ in 0..20 * bloecke {
        if da.len() == bloecke {
            break;
        }
        let p = s.ort();
        // Der erste ist der grösste, sonst fehlte er in kleinen Wäldern.
        let anteil = if da.is_empty() {
            1.0
        } else {
            s.w.wurf().powi(2)
        };
        let r = FEST_AB * (GROESSTER / FEST_AB).powf(anteil);
        let tief = s.w.zwischen(0.28, 0.5);
        if (v.frei)(p) && s.legen(p, r, tief) {
            da.push((p, r));
        }
    }
    // Reihum, damit nicht die ersten Blöcke alle losen Plätze bekommen.
    for (p, r) in da {
        s.halde(p, r);
    }
    for (fuss, r) in v.staemme {
        if s.w.wurf() > 0.18 {
            continue;
        }
        let halb = s.w.zwischen(KLEINSTER, 0.14);
        let weg = DVec2::from_angle(f64::from(s.w.wurf() * TAU));
        let weit = r + halb + s.w.zwischen(0.0, 0.35);
        s.legen(*fuss + weg * f64::from(weit), halb, 0.4);
    }
    for _ in 0..bloecke * 4 {
        let p = s.ort();
        let halb = KLEINSTER * (0.2 / KLEINSTER).powf(s.w.wurf().powi(2));
        let tief = s.w.zwischen(0.2, 0.7);
        s.legen(p, halb, tief);
    }
    s.steine
}

/// Verteilt die Steine auf ihre Kacheln, für [`crate::Gelaende::felsen`]. Ihre Nummern
/// gelten danach für die ganze Insel und kommen auch bei deren Felsen nicht vor.
///
/// # Panics
///
/// Wenn in einer Kachel mehr Steine liegen, als Namen Platz haben.
#[must_use]
pub fn je_kachel(steine: &[Felsplatz]) -> HashMap<IVec2, Arc<[Felsplatz]>> {
    let mut kacheln: HashMap<IVec2, Vec<Felsplatz>> = HashMap::new();
    for s in steine {
        let kachel = (s.ort.xz() / FELSKACHEL).floor().as_ivec2();
        let hier = kacheln.entry(kachel).or_default();
        let id = felsen::kennung(kachel, felsen::PLAETZE + hier.len() as u64);
        hier.push(Felsplatz { id, ..*s });
    }
    let kacheln = kacheln.into_iter();
    kacheln.map(|(k, s)| (k, s.into())).collect()
}
