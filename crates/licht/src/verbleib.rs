//! Was aus den Feldern und Puffern des Lichts beim Beenden wird.

use grafik::verbleib::{Angabe, Verbleib::*};

pub const VERBLEIB: &[Angabe] = &[
    (
        &[
            "Ferne Haufenwolken",
            "Ferne Wolken",
            "Passat Teile",
            "Wolken",
            "Wolken im Bild",
            "Wolken rundum",
        ],
        Folgt("Wetter und Uhrzeit"),
    ),
    (
        &["Wolken A", "Wolken B", "Wolkenstrahlen"],
        Vergeht("das Wolkenbild füllt sich in den ersten Bildern"),
    ),
    (
        &["Belichtung", "Histogramm"],
        Vergeht("das Auge gewöhnt sich neu"),
    ),
    (
        &["Grundfarben", "Horizont", "Sonden", "Fällige Sonden"],
        Vergeht("die Sonden füllen sich in den ersten Bildern"),
    ),
    (
        &[
            "Durchlass",
            "Glanztabelle",
            "Haufenwolken",
            "Himmel oben",
            "Kugelfunktionen",
            "Licht auf dem Boden",
            "Mehrfachstreuung",
        ],
        Folgt("Wetter und Uhrzeit"),
    ),
    (
        &[
            "Berghöhen",
            "Grenze A",
            "Grenze B",
            "Himmelssicht",
            "Schattengrenze",
        ],
        Folgt("Form der Landschaft"),
    ),
];
