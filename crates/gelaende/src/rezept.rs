//! Was ein Spiel angibt, um ein Gelände zu bekommen.

use crate::boden::{self, Bodenart};
use crate::gitter::Raster;
use crate::{Ader, Umwelt, zufall::Wuerfel};
use glam::{DVec2, Vec2, Vec3};

/// Quadratisches Kartenblatt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blatt {
    pub mitte: DVec2,
    /// Kantenlänge in m.
    pub kante: f64,
    /// Zellen je Kante, durch 8 teilbar.
    pub zellen: usize,
}

impl Blatt {
    /// Das Raster des Blatts. Die Ecke liegt auf ganzen Zellen.
    #[must_use]
    pub fn raster(&self) -> Raster {
        let weite = self.kante / self.zellen as f64;
        let ecke = ((self.mitte - 0.5 * self.kante) / weite).round() * weite;
        Raster {
            n: self.zellen,
            weite,
            ecke,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kueste {
    /// Sand mit flachem Hinterland.
    Strand,
    /// Flacher Fels und Blöcke.
    Fels,
    /// Steilwand. Wie hoch sie wird, folgt aus dem Berg dahinter.
    Klippe,
    /// Böschung aus grossen Blöcken bis ins Wasser.
    Halde,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Uferpunkt {
    pub ort: Vec2,
    pub art: Kueste,
}

/// Geschlossene Uferlinie durch Stützpunkte im Abstand von 30 bis 100 m.
#[derive(Clone, Debug, PartialEq)]
pub struct Umriss {
    pub punkte: Vec<Uferpunkt>,
    /// Zacken an Fels und Klippe in m. Strände bleiben glatt.
    pub rauheit: f32,
    /// Der Umfang wird auf ein Vielfaches dieser Länge gestreckt, damit ein
    /// Wellenbild mit dieser Wiederholung an der Naht aufgeht.
    pub wiederholung: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gipfel {
    pub ort: Vec2,
    pub hoehe: f32,
    /// Halbmesser in m, in dem der Berg auf ein gutes Drittel abfällt.
    pub radius: f32,
}

/// Zähe Lava, die als Klotz stehen blieb, während ringsum alles abtrug.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felsdom {
    pub ort: Vec2,
    /// Höhe des Scheitels über dem Fuss in m.
    pub hoehe: f32,
    /// Halbmesser des Kopfs in m. Schulter und Schutt reichen weiter.
    pub radius: f32,
    /// Richtung zur tieferen Schulter.
    pub schulter: Vec2,
}

/// Höhenrücken als Linie, `y` ist die Höhe.
#[derive(Clone, Debug, PartialEq)]
pub struct Grat {
    pub punkte: Vec<Vec3>,
    /// Breite der Flanke in m.
    pub breite: f32,
}

/// Ein Hügel oder Berg mit runden Schultern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kuppe {
    pub ort: Vec2,
    pub hoehe: f32,
    /// Halbmesser längs und quer in m, in dem sie auf ein gutes Drittel abfällt.
    pub halb: Vec2,
    /// Drehung der langen Achse von `+x` nach `+z`.
    pub drehung: f32,
    /// Länge des Rückens in Anteilen von `halb.x`, 0 ist eine runde Kuppe.
    pub ruecken: f32,
    /// Tiefe des Sattels auf dem Rücken, Anteil der Höhe.
    pub sattel: f32,
    /// Abgerutschte Flanke: Richtung der Rutschung, Länge ist die Tiefe als Anteil
    /// der Höhe. Null heisst keine.
    pub rutschung: Vec2,
}

impl Kuppe {
    /// Runde Kuppe ohne Besonderheiten.
    #[must_use]
    pub fn rund(ort: Vec2, hoehe: f32, halb: Vec2, drehung: f32) -> Self {
        Self {
            ort,
            hoehe,
            halb,
            drehung,
            ruecken: 0.0,
            sattel: 0.0,
            rutschung: Vec2::ZERO,
        }
    }

    #[must_use]
    pub fn mit_ruecken(self, ruecken: f32, sattel: f32) -> Self {
        Self {
            ruecken,
            sattel,
            ..self
        }
    }

    #[must_use]
    pub fn gerutscht(self, rutschung: Vec2) -> Self {
        Self { rutschung, ..self }
    }
}

/// Flacher Talboden von der Mündung aufwärts.
#[derive(Clone, Debug, PartialEq)]
pub struct Talboden {
    /// Ort in `x` und `z`, in `y` die halbe Breite des Bodens in m.
    pub punkte: Vec<Vec3>,
    pub gefaelle: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hochflaeche {
    pub ort: Vec2,
    pub halb: Vec2,
    pub drehung: f32,
    pub hoehe: f32,
}

/// Rohform aus runden Kuppen, Talböden und Hochflächen. Sie ersetzt Gipfel und
/// Grate und bekommt nur einen milden Abtrag.
#[derive(Clone, Debug, PartialEq)]
pub struct Huegelland {
    pub kuppen: Vec<Kuppe>,
    pub taeler: Vec<Talboden>,
    pub flaechen: Vec<Hochflaeche>,
    /// So weit hinter einem Strand stehen die Hänge voll, in m.
    pub ebene: f32,
    /// Kleinste und grösste Höhe der Klippenkante in m.
    pub klippen: Vec2,
}

/// Lagune, die im Rezept steht. Der Bach, der sie füllt, findet sie selbst.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lagune {
    pub ort: Vec2,
    /// Richtung der langen Achse.
    pub achse: Vec2,
    pub halb: Vec2,
    /// Wasserspiegel über dem Meer in m.
    pub spiegel: f32,
}

/// Felsen im Meer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeresfels {
    pub ort: Vec2,
    /// Halbe Ausdehnung im Grundriss in m.
    pub halb: Vec2,
    /// Höhe über Wasser in m, negativ für Untiefen.
    pub hoehe: f32,
    /// Drehung von `+x` nach `+z`.
    pub drehung: f32,
}

/// Lavabank mit senkrechter Kante, an der ein Schiff liegen kann.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Naturkai {
    /// Mitte der Kante zum Wasser.
    pub ort: Vec2,
    /// Richtung zum Wasser.
    pub see: Vec2,
    pub laenge: f32,
    /// Breite der begehbaren Bank in m.
    pub breite: f32,
    /// Oberkante über dem Ruhewasser in m.
    pub oberkante: f32,
    /// Wassertiefe vor der Kante in m und wie weit sie reicht.
    pub tiefe: f32,
    pub vorfeld: f32,
}

/// Stellt den Regen am Berg ein. 1 heisst: so viel wie die Regel ergibt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Klimaregler {
    /// Zusätzlicher Regen am Hang im Wind.
    pub hangregen: f32,
    /// Wie stark der Regen im Lee nachlässt, 0 bis 1.
    pub leetrocken: f32,
    /// Weg in m, um den der Wind den Regen versetzt.
    pub versatz: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abtrag {
    /// Schritte bei vierfacher, doppelter und einfacher Rasterweite.
    pub schritte: [u32; 3],
    /// Wie stark ein Schritt einschneidet.
    pub staerke: f32,
    /// Anteil der Rohform, der schon zu Beginn steht. Der Rest hebt sich.
    pub anfang: f32,
    /// Steilster Hang aus Boden und aus Fels in Grad.
    pub hang: [f32; 2],
    /// So tief unter dem heutigen Meer lagen die Talmündungen in m.
    pub tiefstand: f32,
    /// Gefälle des Schwemmlands an einem grossen Bach.
    pub talgefaelle: f32,
    /// Ab diesem Einzugsgebiet in m² bei 1500 mm Regen fliesst ein Bach.
    pub bach_ab: f32,
}

/// Alles, woraus [`crate::erzeugen`] eine Karte macht.
#[derive(Clone, Debug, PartialEq)]
pub struct Rezept {
    pub saat: u64,
    pub blatt: Blatt,
    pub umriss: Umriss,
    /// Ist es angegeben, bleiben `gipfel` und `grate` leer.
    pub huegel: Option<Huegelland>,
    /// Der erste Gipfel ist der höchste und wird genau so hoch wie angegeben.
    pub gipfel: Vec<Gipfel>,
    pub grate: Vec<Grat>,
    pub dome: Vec<Felsdom>,
    pub meeresfelsen: Vec<Meeresfels>,
    pub lagunen: Vec<Lagune>,
    /// Baumlose Wege und Wiesen: Ort in `x` und `z`, in `y` die halbe Breite in m.
    /// Aufeinanderfolgende Punkte eines Zugs sind verbunden.
    pub lichtungen: Vec<Vec<Vec3>>,
    /// Wo Jaspis und Pyrit offen liegen.
    pub adern: Vec<Ader>,
    pub kai: Option<Naturkai>,
    pub klima: Klimaregler,
    pub abtrag: Abtrag,
    /// Tabelle nach den Plätzen in [`crate::boden`].
    pub boeden: Vec<Bodenart>,
    pub umwelt: Umwelt,
}

/// Runde Insel mit 200 m Halbmesser zum Prüfen von Wellen und Ufer.
///
/// Fast ringsum Sand, im Norden ein Stück Fels und eine kleine Klippe.
#[must_use]
pub fn testinsel(saat: u64) -> Rezept {
    let mut w = Wuerfel::neu(0, 0, saat ^ 0x7e57);
    let punkte = (0..24)
        .map(|i| {
            let r = 200.0 + w.zwischen(-3.0, 3.0);
            let art = match i {
                11 | 14 => Kueste::Fels,
                12 | 13 => Kueste::Klippe,
                _ => Kueste::Strand,
            };
            let ort = Vec2::from_angle(i as f32 / 24.0 * std::f32::consts::TAU) * r;
            Uferpunkt { ort, art }
        })
        .collect();
    Rezept {
        saat,
        blatt: Blatt {
            mitte: DVec2::ZERO,
            kante: 1024.0,
            zellen: 512,
        },
        umriss: Umriss {
            punkte,
            rauheit: 3.0,
            wiederholung: 131.072,
        },
        huegel: None,
        gipfel: vec![Gipfel {
            ort: Vec2::new(-35.0, 15.0),
            hoehe: 38.0,
            radius: 85.0,
        }],
        grate: vec![],
        dome: vec![],
        meeresfelsen: vec![Meeresfels {
            ort: Vec2::new(-245.0, 40.0),
            halb: Vec2::new(7.0, 5.0),
            hoehe: 3.0,
            drehung: 0.4,
        }],
        lagunen: vec![],
        lichtungen: vec![],
        adern: vec![],
        kai: None,
        klima: Klimaregler {
            hangregen: 1.0,
            leetrocken: 0.5,
            versatz: 40.0,
        },
        abtrag: Abtrag {
            schritte: [12, 8, 4],
            tiefstand: 4.0,
            bach_ab: 25_000.0,
            ..Abtrag::reif()
        },
        boeden: boden::vulkaninsel(),
        umwelt: Umwelt::erde(),
    }
}

impl Abtrag {
    /// Reife Vulkaninsel: tiefe Täler, scharfe Grate, Reste der alten Hänge.
    #[must_use]
    pub fn reif() -> Self {
        Self {
            schritte: [40, 14, 9],
            staerke: 0.045,
            anfang: 0.85,
            hang: [31.0, 68.0],
            tiefstand: 18.0,
            talgefaelle: 0.020,
            bach_ab: 32_000.0,
        }
    }
}

impl Umwelt {
    #[must_use]
    pub fn erde() -> Self {
        Self {
            schwere: 9.81,
            luftdichte: 1.17,
            meereshoehe: 0.0,
            tide: 0.2,
            sand: crate::Sandart::KORALLE,
        }
    }
}
