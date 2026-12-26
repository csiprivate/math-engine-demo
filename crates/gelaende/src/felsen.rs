//! Einzelne Steine und Blöcke, je Kachel aus der Saat.

use crate::Gelaende;
use crate::boden::{BLOCKWERK, FELS, KIES, KORALLENSAND};
use crate::karte::Karte;
use crate::zufall::{Wuerfel, rauschen, weich};
use glam::{DVec2, DVec3, IVec2, Quat, Vec3};
use std::sync::Arc;

/// Kantenlänge einer Kachel mit Steinen in m.
pub const FELSKACHEL: f64 = 32.0;

/// Ein Stein an seinem Ausgangsplatz. Die Form erzeugt der Baustein Fels aus
/// `saat` und `groesse`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felsplatz {
    /// Fest für immer: Kachel und Nummer darin.
    pub id: u64,
    pub saat: u32,
    pub ort: DVec3,
    pub lage: Quat,
    /// Halbe Ausdehnung entlang der eigenen Achsen in m.
    pub groesse: Vec3,
    /// Lose Steine kann der Spieler bewegen.
    pub lose: bool,
    /// Auf Waldboden verwittert statt vom Meer geschliffen: kantig und mit Moos.
    pub wald: bool,
}

/// Wo eine Ader mit Jaspis und Pyrit bis an die Oberfläche reicht. Beide sind zäher als
/// das Gestein ringsum und bleiben als Geröll liegen, wenn es verwittert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ader {
    /// Streifen am Boden, auf dem das Geröll offen liegt, von Ende zu Ende.
    pub von: DVec2,
    pub nach: DVec2,
    /// So weit streut es zu beiden Seiten, in m.
    pub breit: f64,
    /// Handgrosse Stücke von jedem der beiden Gesteine.
    pub stuecke: u32,
}

/// Ein möglicher Platz je Quadrat dieser Kante in m.
const PLATZ: i64 = 4;
const JE_SEITE: i64 = FELSKACHEL as i64 / PLATZ;
/// So viele Felsen nennt [`in_kachel`] höchstens. Was sonst noch in einer Kachel liegt,
/// bekommt Nummern ab hier.
pub(crate) const PLAETZE: u64 = (JE_SEITE * JE_SEITE) as u64;

/// [`Felsplatz::id`]. Der Name des Steins hat für `nr` 8 Bit, siehe [`crate::namen::felsen`].
pub(crate) fn kennung(kachel: IVec2, nr: u64) -> u64 {
    assert!(nr < 256, "zu viele Felsen in der Kachel {kachel}");
    u64::from(kachel.x.cast_unsigned()) << 38 ^ u64::from(kachel.y.cast_unsigned()) << 8 ^ nr
}

pub fn in_kachel(karte: &Karte, kachel: IVec2, saat: u64) -> Arc<[Felsplatz]> {
    let je = JE_SEITE;
    let mut steine = Vec::new();
    for nr in 0..je * je {
        let zelle = (
            i64::from(kachel.x) * je + nr % je,
            i64::from(kachel.y) * je + nr / je,
        );
        let mut w = Wuerfel::neu(zelle.0, zelle.1, saat ^ 0xfe15);
        let p = crate::erzeugen::streuort(zelle, PLATZ as f64, glam::vec2(w.wurf(), w.wurf()));
        let (dichte, groesster) = angebot(karte, p, saat);
        if w.wurf() >= dichte {
            continue;
        }
        // Viele kleine, wenige grosse Blöcke.
        let r = 0.16 * (groesster / 0.16).powf(w.wurf().powf(1.7));
        let groesse = Vec3::new(
            r * w.zwischen(0.85, 1.3),
            r * w.zwischen(0.5, 0.9),
            r * w.zwischen(0.8, 1.1),
        );
        let lose = r < 0.28;
        let sitz = if lose { 0.7 } else { 0.3 };
        let kippen = w.zwischen(-0.3, 0.3);
        steine.push(Felsplatz {
            id: kennung(kachel, nr as u64),
            saat: crate::zufall::mischen(zelle.0, zelle.1, saat ^ 0x5a) as u32,
            ort: DVec3::new(p.x, karte.form(p) + f64::from(groesse.y * sitz), p.y),
            lage: Quat::from_rotation_y(w.wurf() * std::f32::consts::TAU)
                * Quat::from_rotation_x(kippen),
            groesse,
            lose,
            wald: false,
        });
    }
    steine.into()
}

/// Wahrscheinlichkeit für einen Stein und Halbmesser des grössten in m.
fn angebot(karte: &Karte, p: DVec2, saat: u64) -> (f32, f32) {
    let zelle = karte.boden(p);
    let anteil = |id: crate::BodenartId| {
        let m = zelle.mischung;
        f32::from(zelle.art[0] == id) * (1.0 - m) + f32::from(zelle.art[1] == id) * m
    };
    let d = karte.uferabstand(p);
    // Steine liegen in Gruppen, nicht gleichmässig verstreut.
    let gruppe = weich(-0.25, 0.5, rauschen(p, 23.0, saat ^ 0x91));
    if d < -45.0 {
        return (0.0, 1.0);
    }
    let kueste = weich(60.0, 5.0, d.abs());
    let block = anteil(BLOCKWERK) * 0.75 + anteil(FELS) * (0.10 + 0.55 * kueste);
    let kies = anteil(KIES) * 0.4;
    let strand = anteil(KORALLENSAND) * 0.012 * weich(20.0, 0.0, d);
    let dichte = (block * (0.25 + 0.75 * gruppe) + kies)
        .max(strand)
        .max(0.004 * gruppe);
    let gross = 0.5 + 1.9 * (block * gruppe) + 0.4 * kueste;
    (dichte, gross)
}
