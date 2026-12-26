//! Was aus den Feldern der Szene beim Beenden wird.

use grafik::verbleib::{Angabe, Verbleib::*};

pub const VERBLEIB: &[Angabe] = &[
    (
        &["Dünen", "Ferne", "Grund", "Bachstrom"],
        Folgt("Form der Landschaft"),
    ),
    (&["Sand", "Feuchte"], Folgt("grobes Feld in sand")),
    (
        &["Nahfeld Höhe", "Nahfeld Feuchte"],
        Folgt("Nahfeld in sand"),
    ),
    (
        &[
            "Hindernis",
            "Sohle",
            "Bachsohle",
            "Steinhöhe",
            "Bachsteinhöhe",
        ],
        Folgt("Lage der Steine"),
    ),
    (
        &["Körper"],
        Offen("physik: Kennung je Platz, der Rest folgt aus den Steinen"),
    ),
    (&["Geführte Körper"], Folgt("Spieler und Zusätze")),
    (
        &["Auflage", "Rückkraft", "Rückkraft Kiesel"],
        Vergeht("gilt nur für einen Schritt"),
    ),
    (
        &[
            "Wasser",
            "Wasser fern",
            "Schaum",
            "Schaum fern",
            "Trübung",
            "Bachwasser",
            "Bachschaum",
            "Bachneigung",
            "Meerwasser",
            "Bach gemerkt",
            "Bach gemerkt Bett",
            "Bachkacheln",
            "Bachkacheln Auftrag",
        ],
        Vergeht("Entscheid 8, bewegtes Wasser entsteht neu"),
    ),
    (&["Himmel", "Wolkenschatten"], Folgt("Wetter und Uhrzeit")),
    (&["Lampen"], Folgt("Flammen und Laternen, jedes Bild neu")),
    (&["Lichträume"], Folgt("Schiffe und Häuser, jedes Bild neu")),
];
