//! Form der Küstenbucht und Plätze der Steine, aus einer Saat erzeugt.
//!
//! Die Höhe kommt aus einer einzigen Funktion. Nahfeld, Fernfeld und Prüfungen
//! tasten dieselbe Form ab.

use crate::bewuchs::{self, Bueschel, Huegelkarte};
use crate::rauschen::{lagen, zufall};
use gelaende::boden::{FELS, KORALLENSAND};
use gelaende::{Boden, FELSKACHEL, Felsplatz, Gelaende, Standort, Ufer, Umwelt};
use glam::{DVec2, IVec2, Quat, Vec2, Vec3, Vec3Swizzles};
use kern::pruefsumme::Pruefsumme;
use std::sync::Arc;

/// Ein Stein mit seinem Ausgangsplatz. Die Form erzeugt der Baustein Fels aus
/// `saat` und `groesse`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steinplatz {
    pub id: u32,
    pub saat: u32,
    /// Mittelpunkt in Metern.
    pub ort: Vec3,
    pub lage: Quat,
    /// Halbe Ausdehnung entlang der eigenen Achsen in Metern.
    pub groesse: Vec3,
    /// Lose Steine kann der Spieler bewegen, feste sind Teil der Küste.
    pub lose: bool,
    /// Auf Waldboden verwittert statt vom Meer geschliffen: kantig und mit Moos.
    pub wald: bool,
}

/// Form der alten Bucht. Was darauf liegt und wächst, steht in
/// [`crate::Landschaft`].
#[derive(Debug)]
pub(crate) struct Buchtform {
    saat: u32,
    huegel: Huegelkarte,
    umwelt: Umwelt,
}

fn weich(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Buchtform {
    /// Die Form und die Büschel, an denen sich ihr Sand fängt.
    pub fn neu(saat: u32) -> (Self, Vec<Bueschel>) {
        let mut form = Self {
            saat,
            huegel: Huegelkarte::default(),
            umwelt: Umwelt {
                schwere: 9.81,
                luftdichte: 1.2,
                meereshoehe: 0.0,
                tide: 0.0,
                sand: gelaende::Sandart::QUARZ,
            },
        };
        let bueschel = bewuchs::wachsen(|p| form.ohne_huegel(p), saat);
        form.huegel = Huegelkarte::neu(&bueschel);
        (form, bueschel)
    }

    /// Sand, der sich hier an Büscheln gefangen hat, als Höhe in m.
    fn huegel_bei(&self, p: Vec2) -> f32 {
        self.huegel.hoehe(p)
    }

    /// Das Ufer schwingt leicht und zieht sich zu den Landzungen hin vor.
    fn uferlinie(&self, x: f32) -> f32 {
        2.2 * lagen(x / 46.0, 0.3, 2, self.saat) - (x / 150.0).powi(2) * 26.0
    }

    /// Strand und Dünen ohne den Sand, der sich an Büscheln fängt.
    fn ohne_huegel(&self, p: Vec2) -> f32 {
        let s = self.saat;
        let z = p.y - self.uferlinie(p.x);
        // Strandhörner: flache Bögen im Spülsaum, alle rund 11 m.
        let hoerner =
            0.10 * (p.x / 11.0 * std::f32::consts::TAU).sin() * (-((z - 3.0) / 5.0).powi(2)).exp();
        let profil = if z > 0.0 {
            // Spülsaum mit rund 1:11, danach flacher Rücken und Dünen.
            let strand = 1.75 * (1.0 - (-z / 19.0).exp());
            let duenen = weich(26.0, 60.0, z)
                * (3.2 + 3.4 * lagen(p.x / 34.0, p.y / 24.0, 4, s ^ 0x51)).max(0.4);
            strand + duenen
        } else {
            // Unter Wasser flacher werdend, mit einer Sandbank für den Brecher.
            let grund = -2.1 * (1.0 - (z / 26.0).exp()) + z * 0.012;
            grund + 0.38 * (-((z + 17.0) / 4.5).powi(2)).exp()
        };
        let wellen = 0.05 * lagen(p.x / 7.0, p.y / 5.0, 3, s ^ 0x77);
        profil + hoerner + wellen
    }

    pub fn steine(&self) -> Vec<Steinplatz> {
        let mut steine = Vec::new();
        // Gruppen mit einem grossen Block, Begleitern und losem Geröll.
        let gruppen = [
            (Vec2::new(-7.5, -1.5), 1.25_f32, 9_u32),
            (Vec2::new(8.5, 0.5), 1.0, 8),
            (Vec2::new(3.0, -9.0), 1.5, 6),
            (Vec2::new(-17.0, -6.0), 1.9, 7),
            (Vec2::new(19.0, -4.0), 1.6, 9),
        ];
        let mut id = 0;
        for (nr, (mitte, mass, begleiter)) in (0_i32..).zip(gruppen) {
            for i in 0..=begleiter {
                let k = i.cast_signed();
                let z = |n: i32| zufall(nr * 64 + k, n, self.saat);
                let r = if i == 0 {
                    mass
                } else {
                    mass * (0.12 + 0.5 * z(1).powi(3))
                };
                let abstand = if i == 0 {
                    0.0
                } else {
                    mass * (1.0 + 1.6 * z(2))
                };
                let winkel = z(3) * std::f32::consts::TAU;
                let xz = mitte + Vec2::from_angle(winkel) * abstand;
                steine.push(self.stein(id, xz, r, z(4), nr * 64 + k, i > 0 && r < 0.28));
                id += 1;
            }
        }
        // Kiesel im Spülsaum, mit der Hand greifbar.
        for i in 0..90_i32 {
            let z = |n: i32| zufall(1000 + i, n, self.saat);
            let xz = Vec2::new((z(1) - 0.5) * 34.0, -2.0 + 7.0 * z(2));
            let r = 0.03 + 0.09 * z(3).powi(2);
            steine.push(self.stein(id, xz, r, z(4), 1000 + i, true));
            id += 1;
        }
        // Ein loser Stein im Innern eines Blocks liesse sich nie greifen.
        let bloecke: Vec<_> = steine.iter().filter(|s| !s.lose).copied().collect();
        steine.retain(|s| {
            let frei = |b: &Steinplatz| {
                let weit = (s.ort - b.ort).with_y(0.0).length();
                weit >= b.groesse.max_element() + s.groesse.max_element()
            };
            !s.lose || bloecke.iter().all(frei)
        });
        for (nr, s) in (0..).zip(&mut steine) {
            s.id = nr;
        }
        steine
    }

    fn stein(
        &self,
        id: u32,
        xz: Vec2,
        r: f32,
        dreh: f32,
        schluessel: i32,
        lose: bool,
    ) -> Steinplatz {
        let z = |n: i32| zufall(schluessel, n, self.saat ^ 0xa5a5);
        let groesse = Vec3::new(r * (0.85 + 0.4 * z(1)), r * (0.5 + 0.35 * z(2)), r);
        // Feste Blöcke stecken tiefer im Sand als loses Geröll.
        let sitz = if lose { 0.75 } else { 0.35 };
        Steinplatz {
            id,
            saat: self.saat ^ id.wrapping_mul(0x9e37_79b9),
            ort: Vec3::new(xz.x, self.sandhoehe(xz) + groesse.y * sitz, xz.y),
            lage: Quat::from_rotation_y(dreh * std::f32::consts::TAU)
                * Quat::from_rotation_x((z(3) - 0.5) * 0.5),
            groesse,
            lose,
            wald: false,
        }
    }
}

fn kennung(saat: u32, rechenwerk: &[u8]) -> Pruefsumme {
    let quellen: [&[u8]; 5] = [
        include_bytes!("bucht.rs"),
        include_bytes!("bewuchs.rs"),
        include_bytes!("wind.rs"),
        include_bytes!("rauschen.rs"),
        rechenwerk,
    ];
    Pruefsumme::von(saat.into(), &quellen.concat())
}

impl Gelaende for Buchtform {
    /// Aus Saat und Quelltexten, beides zusammen bestimmt die Form.
    fn kennung(&self) -> Pruefsumme {
        kennung(self.saat, gelaende::rechenwerk())
    }

    /// Oberste feste Fläche. An den Landzungen ragt der Fels über den Sand.
    fn hoehe(&self, p: DVec2) -> f64 {
        let p = p.as_vec2();
        self.sandhoehe(p).max(self.grundhoehe(p)).into()
    }

    fn fest(&self, p: DVec2) -> f64 {
        self.grundhoehe(p.as_vec2()).into()
    }

    /// Höhe der Sandoberfläche zu Beginn, überall auf der Welt abfragbar.
    fn sandhoehe(&self, p: Vec2) -> f32 {
        self.ohne_huegel(p) + self.huegel_bei(p)
    }

    /// Höhe des festen Untergrunds unter dem Sand.
    fn grundhoehe(&self, p: Vec2) -> f32 {
        let zunge = weich(95.0, 150.0, p.x.abs());
        let klippe = zunge
            * (9.0 + 11.0 * lagen(p.x / 40.0, p.y / 40.0, 5, self.saat ^ 0x99)).max(1.0)
            * weich(-60.0, 10.0, p.y);
        self.ohne_huegel(p) - 1.4 + 2.4 * klippe
    }

    fn boden(&self, p: DVec2) -> Boden {
        let locker = (self.hoehe(p) - self.fest(p)) as f32;
        let art = if locker > 0.0 { KORALLENSAND } else { FELS };
        Boden {
            art: [art; 2],
            mischung: 0.0,
            locker,
        }
    }

    /// Ohne Klima bleibt fast alles auf der Vorgabe. Feucht wird der Strand nur
    /// vom Grundwasser.
    fn standort(&self, p: DVec2) -> Standort {
        let hoch = self.hoehe(p) as f32;
        let e = 1.0;
        let h = |x, z| self.hoehe(p + DVec2::new(x, z)) as f32;
        let hang = Vec2::new(h(e, 0.0) - h(-e, 0.0), h(0.0, e) - h(0.0, -e)) * 0.5;
        Standort {
            feuchte: 1.0,
            salz: weich(120.0, 0.0, self.ufer(p).abstand),
            tiefe: self.boden(p).locker,
            grundwasser: hoch.max(0.0),
            flut: if hoch < 0.0 { 1.0 } else { 0.0 },
            sonne: 1.0,
            neigung: hang.length().atan().to_degrees(),
            temperatur: 27.0,
            ..Standort::default()
        }
    }

    /// Das Ufer läuft entlang `x` und schliesst sich nicht. Die Strecke zählt
    /// darum ab dem Nullpunkt und wird auch negativ.
    fn ufer(&self, p: DVec2) -> Ufer {
        let p = p.as_vec2();
        Ufer {
            strecke: p.x,
            abstand: p.y - self.uferlinie(p.x),
            see: Vec2::NEG_Y,
            kraft: 1.0,
        }
    }

    fn spiegel(&self, p: DVec2) -> Option<f64> {
        (self.hoehe(p) < 0.0).then_some(0.0)
    }

    fn felsen(&self, kachel: IVec2) -> Arc<[Felsplatz]> {
        let hier = |s: &Steinplatz| (s.ort.xz() / FELSKACHEL as f32).floor().as_ivec2() == kachel;
        let platz = |s: Steinplatz| Felsplatz {
            id: s.id.into(),
            saat: s.saat,
            ort: s.ort.as_dvec3(),
            lage: s.lage,
            groesse: s.groesse,
            lose: s.lose,
            wald: s.wald,
        };
        self.steine().into_iter().filter(hier).map(platz).collect()
    }

    fn umwelt(&self) -> &Umwelt {
        &self.umwelt
    }
}
