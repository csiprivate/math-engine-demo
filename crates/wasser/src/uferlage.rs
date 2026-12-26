//! Wo das gerechnete Meer liegt: längs dem Ufer beim Spieler, quer dazu an der Uferlinie.
//!
//! Hinge es ganz am Bereich, verschwände die Brandung, sobald jemand vom Wasser weggeht. Der
//! Seerand liegt darum immer gleich weit vor dem Ufer, wo es ihn trägt.

use gelaende::Gelaende;
use glam::{DVec2, IVec2, Vec2};
use szene::{
    bereich::{MITTIG, UMZUG},
    felder::GEBIET,
};

/// So weit vor der mittleren Uferlinie liegt der Seerand, in m. In der Bucht, für die der
/// Löser geeicht ist, sind es rund 33.
const VOR: f32 = 33.3;
/// Orte entlang des Gebiets, an denen das Ufer gesucht wird.
const ORTE: u8 = 9;
/// Erst wenn die Uferlinie um so viele Umzugsschritte neben der Lage liegt, zieht das Meer quer
/// zum Ufer nach. Danach muss sie um die Hälfte zurück, bis es wieder geschieht.
const SPIEL: f32 = 0.75;

/// So genau muss die Uferlinie gefunden sein, in m. Weniger als [`SPIEL`] und Rundung zusammen,
/// sonst zöge das Meer hin und gleich wieder zurück.
const GENAU: f32 = 0.3;
/// Seichter trägt der Seerand keine Wellen, in m.
const SEICHT: f32 = 0.5;

/// Das Ufer auf der Breite des Gebiets.
#[derive(Clone, Copy, Debug)]
struct Uferstueck {
    /// Mittleres z der Uferlinie in m
    z: f32,
    /// Steigung dz/dx einer Geraden durch das Ufer
    steigung: f32,
    /// Grösster Abstand von dieser Geraden in m
    krumm: f32,
    /// Kleinster Anteil der Richtung zum Meer, der nach -z zeigt
    zur_see: f32,
    /// Mittlerer Seegang und grösster Anteil von Fels und Klippe
    kraft: f32,
    fels: f32,
}

/// Was der Löser an einem Ufer verträgt. Wellen laufen heute nur nach +z herein.
struct Grenze {
    steigung: f32,
    krumm: f32,
    zur_see: f32,
    kraft: f32,
    fels: f32,
    /// Mittlere Tiefe am Seerand in m
    tiefe: f32,
}
/// Damit er beginnt, und damit er bleibt. Dazwischen ändert sich nichts, sonst flackerte die
/// Brandung an der Grenze.
const BEGINNT: Grenze = Grenze {
    steigung: 0.62,
    krumm: 7.0,
    zur_see: 0.72,
    kraft: 0.10,
    fels: 0.35,
    tiefe: 1.1,
};
const BLEIBT: Grenze = Grenze {
    steigung: 0.72,
    krumm: 9.0,
    zur_see: 0.65,
    kraft: 0.05,
    fels: 0.5,
    tiefe: 0.9,
};

/// Mitte der Lage in m
pub fn mitte(ecke: IVec2) -> Vec2 {
    (ecke - MITTIG).as_vec2() * UMZUG
}

#[expect(clippy::cast_possible_truncation)]
fn suchen(form: &dyn Gelaende, x_mitte: f32, z_von: f32) -> Option<Uferstueck> {
    let n = f32::from(ORTE);
    let mut z = f64::from(z_von);
    let mut punkte = Vec::with_capacity(ORTE.into());
    let (mut kraft, mut fels, mut zur_see) = (0.0, 0.0_f32, 1.0_f32);
    // Von der Mitte nach aussen, jeder beginnt bei seinem Nachbarn.
    let mitten = ORTE / 2;
    let mut am = [z; ORTE as usize];
    for k in 0..ORTE {
        let schritt = k.div_ceil(2);
        let (i, davor) = if k == 0 {
            (mitten, mitten)
        } else if k % 2 == 1 {
            (mitten - schritt, mitten - schritt + 1)
        } else {
            (mitten + schritt, mitten + schritt - 1)
        };
        let x = f64::from(x_mitte + ((f32::from(i) + 0.5) / n - 0.5) * GEBIET);
        z = am[usize::from(davor)];
        let mut u = form.ufer(DVec2::new(x, z));
        for _ in 0..12 {
            if u.see.y > -0.35 {
                return None;
            }
            if u.abstand.abs() < GENAU {
                break;
            }
            // Der Abstand gilt senkrecht zum Ufer, gesucht ist der Schnitt auf dieser Linie.
            z += f64::from((u.abstand / u.see.y).clamp(-40.0, 40.0));
            u = form.ufer(DVec2::new(x, z));
        }
        if u.abstand.abs() > 2.0 * GENAU {
            return None;
        }
        am[usize::from(i)] = z;
        punkte.push(Vec2::new(x as f32 - x_mitte, z as f32));
        kraft += u.kraft / n;
        zur_see = zur_see.min(-u.see.y);
        fels = fels.max(form.kuestenart(DVec2::new(x, z)).iter().sum());
    }
    let mittel = punkte.iter().map(|p| p.y).sum::<f32>() / n;
    let steigung = punkte.iter().map(|p| p.x * p.y).sum::<f32>()
        / punkte.iter().map(|p| p.x * p.x).sum::<f32>();
    let krumm = punkte
        .iter()
        .map(|p| (p.y - mittel - steigung * p.x).abs())
        .fold(0.0, f32::max);
    Some(Uferstueck {
        z: mittel,
        steigung,
        krumm,
        zur_see,
        kraft,
        fels,
    })
}

/// Mittlere Ruhetiefe am Seerand in m. 0, wenn mehr als ein Viertel davon zu seicht ist, etwa
/// auf einer Landzunge.
fn randtiefe(form: &dyn Gelaende, ecke: IVec2) -> f32 {
    let von = mitte(ecke) - 0.5 * GEBIET;
    let tiefen = [0_u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map(|i| {
        let x = von.x + (f32::from(i) + 0.5) / 16.0 * GEBIET;
        -form.sandhoehe(Vec2::new(x, von.y)).min(0.0)
    });
    if tiefen.iter().filter(|t| **t < SEICHT).count() > 4 {
        return 0.0;
    }
    tiefen.iter().sum::<f32>() / 16.0
}

/// Gewünschte Ecke in Umzugsschritten, wenn der Bereich bei `bereich` liegt und das Meer
/// zuletzt bei `jetzt`. `None`, wo das Ufer nichts für den Löser ist.
pub fn wuenschen(form: &dyn Gelaende, bereich: IVec2, jetzt: Option<IVec2>) -> Option<IVec2> {
    // Wer schon am Ufer rechnet, sucht dort weiter. Vom Bereich aus fände er im Inland oder an
    // einer Bucht ein anderes.
    let bereich_m = mitte(bereich);
    let von = jetzt.map_or(bereich_m.y, |e| mitte(e).y - 0.5 * GEBIET + VOR);
    let u = suchen(form, bereich_m.x, von)?;
    let grenze = if jetzt.is_some() { BLEIBT } else { BEGINNT };
    let taugt = u.steigung.abs() < grenze.steigung
        && u.krumm < grenze.krumm
        && u.zur_see > grenze.zur_see
        && u.kraft > grenze.kraft
        && u.fels < grenze.fels;
    if !taugt {
        return None;
    }
    let genau = (u.z - VOR) / UMZUG;
    #[expect(clippy::cast_possible_truncation)]
    let z = match jetzt {
        #[expect(clippy::cast_precision_loss)]
        Some(e) if (genau - e.y as f32).abs() < SPIEL => e.y,
        _ => genau.round() as i32,
    };
    let ecke = IVec2::new(bereich.x, z);
    (randtiefe(form, ecke) > grenze.tiefe).then_some(ecke)
}

/// Was das Bild vom gerechneten Meer zeigt, und wann es umziehen darf.
///
/// Der sichtbare Ausschnitt gleitet. Zuerst rückt sein Rand von dem Streifen weg, der
/// wegfällt, dann zieht das Meer um, danach rückt er in den neuen vor. Im Augenblick des Umzugs
/// ändert sich im Bild darum nichts.
#[derive(Clone, Copy, Debug)]
pub struct Ausschnitt {
    /// Kleinstes x und z, grösstes x und z in m
    pub rand: [f32; 4],
}

/// Tempo des Rands in m/s, solange ein Umzug ansteht. Stehen mehrere an, ist er so viel
/// schneller, damit er mit einem Rennenden mitkommt.
const TEMPO: f32 = 5.0;

fn quadrat(ecke: IVec2) -> [f32; 4] {
    let m = mitte(ecke);
    let [von, bis] = [m - 0.5 * GEBIET, m + 0.5 * GEBIET];
    [von.x, von.y, bis.x, bis.y]
}

impl Ausschnitt {
    pub fn ganz(ecke: IVec2) -> Self {
        Self {
            rand: quadrat(ecke),
        }
    }

    /// Einmal je Schritt. Das Meer liegt bei `ecke` und soll nach `ziel`. Nennt den Schritt zur
    /// nächsten Ecke, sobald niemand mehr sieht, was dabei wegfällt.
    #[expect(clippy::cast_precision_loss)]
    pub fn fuehren(&mut self, ecke: IVec2, ziel: IVec2, dt: f32) -> IVec2 {
        let schritt = (ziel - ecke).signum();
        let rueckstand = (ziel - ecke).abs().max_element().max(1) as f32;
        let (hier, dann) = (quadrat(ecke), quadrat(ecke + schritt));
        let weit = TEMPO * rueckstand * dt;
        let mut frei = true;
        for i in 0..4 {
            // Sichtbar ist höchstens, was vor und nach dem Umzug gerechnet wird.
            let soll = if i < 2 {
                hier[i].max(dann[i])
            } else {
                hier[i].min(dann[i])
            };
            self.rand[i] += (soll - self.rand[i]).clamp(-weit, weit);
            let drin = if i < 2 {
                self.rand[i] >= dann[i]
            } else {
                self.rand[i] <= dann[i]
            };
            frei &= drin;
        }
        if frei { schritt } else { IVec2::ZERO }
    }
}
