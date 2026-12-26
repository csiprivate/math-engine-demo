//! Alle Stoffe, auf Dateien verteilt. Jeder Eintrag nennt seine [`Gruppe`] und was
//! er anders macht. Beim Übersetzen wird daraus je Stoff eine fertige Zeile.

mod bau;
mod gestein;
mod gruppe;
mod handwerk;
mod holz;
mod pflanze;
mod riff;

pub use gruppe::Gruppe;

use crate::{
    Naesse, Stoff,
    eintrag::Eintrag,
    stoff::{
        Klang,
        Klangart::{Koerner, Koerper},
    },
    wert::ca,
};

/// Mineralische Poren wie im Sand.
const P: Naesse = Naesse::Poren(0.47);

const fn fels(von: f32, bis: f32, verlust: f32) -> Klang {
    Klang::neu(
        Koerper,
        [von, bis],
        ca(verlust, 0.5 * verlust, 2.0 * verlust),
        1.3,
    )
}

const fn korn(von: f32, bis: f32) -> Klang {
    Klang::neu(Koerner, [von, bis], ca(0.3, 0.2, 0.5), 2.0)
}

const DATEIEN: [&[Eintrag]; 6] = [
    gestein::STOFFE,
    riff::STOFFE,
    holz::STOFFE,
    pflanze::STOFFE,
    bau::STOFFE,
    handwerk::STOFFE,
];

macro_rules! kennungen {
    ($($name:ident = $nr:literal),+ $(,)?) => {
        /// Feste Nummer eines Stoffs für Spielstand, Netz und Grafikkarte.
        /// Nummern bleiben für immer. Neue Stoffe kommen hinten dazu.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u16)]
        pub enum StoffId { $($name = $nr),+ }

        impl StoffId {
            pub const ALLE: &[Self] = &[$(Self::$name),+];

            #[must_use]
            pub const fn aus_nummer(nr: u16) -> Option<Self> {
                match nr {
                    $($nr => Some(Self::$name),)+
                    _ => None,
                }
            }
        }
    };
}

kennungen! {
    Basalt = 0,
    BasaltBlasig = 1,
    Stricklava = 2,
    Korallenkalk = 3,
    Strandkalk = 4,
    Granit = 5,
    Korallensand = 6,
    Vulkansand = 7,
    Muschelgrus = 8,
    Tropenboden = 9,
    Lateritkruste = 10,
    Humus = 11,
    Laubstreu = 12,
    Mangrovenschlick = 13,
    Riffgestein = 14,
    Korallenskelett = 15,
    Korallenbruch = 16,
    Elchgeweihkoralle = 17,
    Hirnkoralle = 18,
    Sternkoralle = 19,
    Hornkoralle = 20,
    Kalkrotalge = 21,
    Seegras = 22,
    Rasenalge = 23,
    Golftang = 24,
    Muschelschale = 25,
    Seepocke = 26,
    Eiche = 27,
    Kiefer = 28,
    Treibholz = 29,
    Palmholz = 30,
    Tropenholz = 31,
    Totholz = 32,
    Grauholz = 33,
    Holzkohle = 34,
    Asche = 35,
    Saegespaene = 36,
    Eichenborke = 37,
    Kiefernborke = 38,
    Tropenrinde = 39,
    Palmstamm = 40,
    Laubblatt = 41,
    Palmwedel = 42,
    Palmstroh = 43,
    Strandhafer = 44,
    Savannengras = 45,
    Farnwedel = 46,
    Moos = 47,
    FlechteHell = 48,
    FlechteOrange = 49,
    SchwarzeKruste = 50,
    Kalkmoertel = 51,
    Kalkputz = 52,
    Tuenche = 53,
    Ziegel = 54,
    Lehmbewurf = 55,
    Schmiedeeisen = 56,
    Zunder = 57,
    Rost = 58,
    Gusseisen = 59,
    Kupfer = 60,
    Gruenspan = 61,
    Hanfseil = 62,
    HanfseilGeteert = 63,
    Segeltuch = 64,
    Holzteer = 65,
    Pech = 66,
    Leder = 67,
    Flaschenglas = 68,
    Irdenware = 69,
    Steinzeug = 70,
    Fayence = 71,
    Porzellan = 72,
    RostAlt = 73,
    Bronze = 74,
    Ziegelmauer = 75,
    Korallenmauer = 76,
    Kalksteinmauer = 77,
    Jaspis = 78,
    Feuerstein = 79,
    Pyrit = 80,
    Sandstein = 81,
    Quarz = 82,
    Schiefer = 83,
    Gruenstein = 84,
    Kalkstein = 85,
    Galba = 86,
    Weissgummi = 87,
    Drachenblut = 88,
    Laerche = 89,
    Farnholz = 90,
}

const ANZAHL: usize = StoffId::ALLE.len();

/// Je Stoff eine Zeile, der Platz ist die Nummer.
static TABELLE: [Stoff; ANZAHL] = aufloesen();

/// Läuft beim Übersetzen. Eine Lücke im Katalog hält den Bau an.
const fn aufloesen() -> [Stoff; ANZAHL] {
    let mut plaetze: [Option<Stoff>; ANZAHL] = [None; ANZAHL];
    let mut datei = 0;
    while datei < DATEIEN.len() {
        let mut i = 0;
        while i < DATEIEN[datei].len() {
            let eintrag = &DATEIEN[datei][i];
            let platz = &mut plaetze[eintrag.id as usize];
            assert!(platz.is_none(), "Kennung mit zwei Einträgen");
            match eintrag.fertig() {
                Ok(stoff) => *platz = Some(stoff),
                Err(was) => panic!("{}", was),
            }
            i += 1;
        }
        datei += 1;
    }
    let mut tabelle = [plaetze[0].expect("Kennung ohne Eintrag"); ANZAHL];
    let mut nr = 0;
    while nr < ANZAHL {
        tabelle[nr] = plaetze[nr].expect("Kennung ohne Eintrag");
        nr += 1;
    }
    tabelle
}

/// Alle Stoffe nach Nummer.
pub fn alle() -> impl Iterator<Item = &'static Stoff> {
    TABELLE.iter()
}

#[must_use]
pub const fn stoff(id: StoffId) -> &'static Stoff {
    &TABELLE[id as usize]
}
