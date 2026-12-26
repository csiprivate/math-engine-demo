//! Gesteine und Böden.

use super::{Gruppe, P, fels, korn};
use crate::{
    Beleg::{Belegt, Gerechnet, Vermutet},
    Griffart, Naesse, Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Belag, Fasern, Koerner},
        Muster,
    },
    wert::{ca, mit, ton, ton_mit},
};

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Basalt,
        gruppe: Gruppe::GesteinDicht,
        name: "Basalt, dicht",
        recherche: "gestein-boden 2.1",
        eigen: Angaben::neu()
            .muster(Muster::Basalt)
            .farben(ton(0.055, 0.055, 0.058), ton(0.12, 0.10, 0.08))
            .rauheit(ca(0.75, 0.45, 0.85))
            .dichte(mit(2850.0, 2800.0, 3200.0, Belegt(Quelle::Gesteinsdichte)))
            .stoffdichte(2950.0)
            .wasser(0.005)
            .festigkeit(Festigkeit::neu(
                mit(200.0, 100.0, 300.0, Belegt(Quelle::Geotechnik)),
                ca(20.0, 10.0, 30.0),
                ca(70.0, 40.0, 90.0),
                1.0,
            ))
            .klang(fels(2000.0, 6000.0, 0.009)),
    },
    Eintrag {
        id: StoffId::BasaltBlasig,
        gruppe: Gruppe::GesteinPoroes,
        name: "Basalt, blasig",
        recherche: "gestein-boden 2.1",
        eigen: Angaben::neu()
            .muster(Muster::Blasenstein)
            .farben(ton(0.055, 0.055, 0.058), ton(0.12, 0.10, 0.08))
            .rauheit(ca(0.85, 0.75, 0.9))
            .dichte(ca(2100.0, 1800.0, 2500.0))
            .stoffdichte(2950.0)
            .wasser(0.05)
            // 220 MPa · exp(-6 · Poren)
            .festigkeit(Festigkeit::grob(39.0, 6.0, 25.0))
            .klang(fels(1500.0, 5000.0, 0.015)),
    },
    Eintrag {
        id: StoffId::Stricklava,
        gruppe: Gruppe::GesteinPoroes,
        name: "Stricklava, Kruste",
        recherche: "gestein-boden 2.2",
        eigen: Angaben::neu()
            .muster(Muster::Stricklava)
            .farben(ton(0.03, 0.03, 0.035), ton(0.09, 0.085, 0.08))
            .rauheit(ca(0.35, 0.25, 0.8))
            .dichte(ca(1600.0, 1200.0, 2000.0))
            .stoffdichte(2900.0)
            .wasser(0.08)
            .festigkeit(Festigkeit::grob(20.0, 4.0, 20.0))
            .klang(fels(3000.0, 10000.0, 0.015)),
    },
    Eintrag {
        id: StoffId::Korallenkalk,
        gruppe: Gruppe::GesteinPoroes,
        name: "Korallenkalk mit Karst",
        recherche: "gestein-boden 2.7",
        eigen: Angaben::neu()
            .muster(Muster::Korallenkalk)
            .farben(ton(0.60, 0.55, 0.45), ton(0.16, 0.155, 0.14))
            .rauheit(ca(0.95, 0.85, 1.0))
            .durch(2.0, [0.0; 3])
            .dichte(ca(1900.0, 1500.0, 2400.0))
            .stoffdichte(2750.0)
            .wasser(0.12)
            .festigkeit(Festigkeit::neu(
                ca(15.0, 5.0, 30.0),
                ca(3.0, 1.0, 6.0),
                ca(20.0, 8.0, 35.0),
                1.0,
            ))
            .klang(fels(1500.0, 6000.0, 0.02))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Strandkalk,
        gruppe: Gruppe::GesteinPoroes,
        name: "Strandkalk",
        recherche: "gestein-boden 2.8",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.36, 0.26), ton(0.10, 0.095, 0.07))
            .rauheit(ca(0.9, 0.6, 0.95))
            .dichte(ca(2150.0, 1900.0, 2400.0))
            .stoffdichte(2750.0)
            .wasser(0.07)
            .festigkeit(Festigkeit::neu(
                ca(25.0, 1.0, 50.0),
                ca(4.0, 0.3, 8.0),
                ca(25.0, 5.0, 40.0),
                1.0,
            ))
            .klang(fels(1000.0, 4000.0, 0.02))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Granit,
        gruppe: Gruppe::GesteinDicht,
        name: "Granit der Seychellen",
        recherche: "gestein-boden 2.9",
        eigen: Angaben::neu()
            .muster(Muster::Granit)
            .farben(ton(0.22, 0.21, 0.19), ton(0.48, 0.28, 0.20))
            .rauheit(ca(0.85, 0.3, 0.9))
            .dichte(mit(2650.0, 2640.0, 2760.0, Belegt(Quelle::Gesteinsdichte)))
            .stoffdichte(2680.0)
            .wasser(0.003)
            .festigkeit(Festigkeit::neu(
                mit(150.0, 50.0, 250.0, Belegt(Quelle::Geotechnik)),
                ca(14.0, 7.0, 25.0),
                ca(55.0, 30.0, 70.0),
                1.0,
            ))
            .klang(fels(2000.0, 6000.0, 0.017)),
    },
    Eintrag {
        id: StoffId::Korallensand,
        gruppe: Gruppe::Erde,
        name: "Korallensand",
        recherche: "gestein-boden 2.11",
        eigen: Angaben::neu()
            .griff(Griffart::Sand)
            .muster(Muster::Korallensand)
            // Messwerte bei 650, 550 und 450 nm als RGB genommen. Ob die Probe
            // trocken oder unter Wasser lag, nennt die Quelle nicht.
            .farben(
                ton_mit(0.56, 0.46, 0.34, Gerechnet(Quelle::Korallensand)),
                ton(0.65, 0.60, 0.50),
            )
            .rauheit(ca(0.95, 0.9, 1.0))
            .durch(2.0, [0.0; 3])
            // Wie er am Strand liegt. Frisch geschüttet ist er leichter.
            .dichte(mit(1450.0, 1210.0, 1660.0, Belegt(Quelle::Korallenlager)))
            .stoffdichte(2800.0)
            // Füllt 42 % des Raums. Die Poren in den Körnern bleiben trocken.
            .wasser(0.29)
            .klang(korn(1000.0, 5000.0))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Vulkansand,
        gruppe: Gruppe::Erde,
        name: "Schwarzer Vulkansand",
        recherche: "gestein-boden 2.12",
        eigen: Angaben::neu()
            .griff(Griffart::Sand)
            .muster(Muster::Vulkansand)
            .farben(ton(0.06, 0.058, 0.055), ton(0.18, 0.22, 0.06))
            .rauheit(ca(0.9, 0.85, 0.95))
            .dichte(ca(1550.0, 1400.0, 1700.0))
            .stoffdichte(2900.0)
            .wasser(0.28)
            .klang(korn(2000.0, 6000.0)),
    },
    Eintrag {
        id: StoffId::Muschelgrus,
        gruppe: Gruppe::Erde,
        name: "Muschelgrus",
        recherche: "gestein-boden 2.13",
        eigen: Angaben::neu()
            .griff(Griffart::Sand)
            .muster(Muster::Muschelgrus)
            .farben(ton(0.52, 0.40, 0.28), ton(0.68, 0.64, 0.56))
            .rauheit(ca(0.7, 0.2, 0.85))
            .durch(2.5, [0.0; 3])
            .dichte(ca(950.0, 700.0, 1200.0))
            .stoffdichte(2750.0)
            .wasser(0.6)
            .klang(korn(3000.0, 10000.0))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Tropenboden,
        gruppe: Gruppe::Erde,
        name: "Roter Tropenboden",
        recherche: "gestein-boden 2.14",
        eigen: Angaben::neu()
            .muster(Muster::Tropenboden)
            .farben(ton(0.30, 0.11, 0.05), ton(0.42, 0.20, 0.08))
            .rauheit(ca(0.95, 0.85, 1.0))
            .dichte(ca(1300.0, 1100.0, 1500.0))
            .stoffdichte(2700.0)
            .wasser(0.35)
            .klang(Klang::neu(Koerner, [300.0, 2000.0], ca(0.3, 0.2, 0.5), 2.0)),
    },
    Eintrag {
        id: StoffId::Lateritkruste,
        gruppe: Gruppe::GesteinPoroes,
        name: "Lateritkruste",
        recherche: "gestein-boden 2.14",
        eigen: Angaben::neu()
            .farben(ton(0.14, 0.055, 0.035), ton(0.30, 0.11, 0.05))
            .rauheit(ca(0.5, 0.4, 0.9))
            .dichte(mit(2300.0, 1880.0, 3010.0, Belegt(Quelle::Lateritkruste)))
            .stoffdichte(3200.0)
            .wasser(0.08)
            .festigkeit(Festigkeit::neu(
                mit(6.0, 2.0, 14.0, Belegt(Quelle::Lateritblock)),
                ca(1.0, 0.3, 2.5),
                ca(5.0, 2.0, 10.0),
                1.0,
            ))
            .klang(fels(1000.0, 3000.0, 0.03)),
    },
    Eintrag {
        id: StoffId::Humus,
        gruppe: Gruppe::ErdeBrennbar,
        name: "Humus",
        recherche: "gestein-boden 2.15",
        eigen: Angaben::neu()
            .muster(Muster::Humus)
            .farben(ton(0.05, 0.035, 0.022), ton(0.08, 0.05, 0.03))
            .naesse(P)
            .rauheit(ca(0.95, 0.9, 1.0))
            .dichte(ca(550.0, 300.0, 800.0))
            .stoffdichte(1700.0)
            .wasser(1.1)
            .klang(Klang::neu(Belag, [100.0, 800.0], ca(0.5, 0.3, 0.8), 1.5))
            .brand(Brand::mit(Feuer::Schwelt, 250.0, ca(9.0, 4.0, 14.0), 0.6)),
    },
    Eintrag {
        id: StoffId::Laubstreu,
        gruppe: Gruppe::ErdeBrennbar,
        name: "Laubstreu",
        recherche: "gras-moos-boden 2.18",
        eigen: Angaben::neu()
            .muster(Muster::Laubstreu)
            .farben(ton(0.24, 0.14, 0.07), ton(0.38, 0.30, 0.20))
            .naesse(Naesse::Faktor([0.5, 0.5, 0.5]))
            .rauheit(ca(0.6, 0.35, 0.8))
            .durch(0.1, [0.06, 0.025, 0.008])
            .dichte(ca(40.0, 20.0, 60.0))
            .stoffdichte(1400.0)
            .wasser(2.0)
            .klang(Klang::neu(
                Fasern,
                [1000.0, 12000.0],
                ca(0.5, 0.3, 0.8),
                3.0,
            ))
            .brand(Brand::mit(Feuer::Brennt, 260.0, ca(18.0, 16.0, 21.0), 0.25)),
    },
    Eintrag {
        id: StoffId::Mangrovenschlick,
        gruppe: Gruppe::Erde,
        name: "Mangrovenschlick",
        recherche: "gestein-boden 2.16",
        eigen: Angaben::neu()
            // Abgetrocknet. Der Faktor führt auf die nasse Haut 0,16 0,125 0,085.
            .farben(ton(0.34, 0.29, 0.22), ton(0.11, 0.12, 0.05))
            .naesse(Naesse::Faktor([0.471, 0.431, 0.386]))
            .rauheit(ca(0.9, 0.08, 0.95))
            // Trockenmasse je Raum. Die Quelle dazu ist nicht eindeutig.
            .dichte(mit(880.0, 750.0, 1020.0, Vermutet))
            .stoffdichte(2600.0)
            .wasser(0.7)
            .klang(Klang::neu(Belag, [100.0, 600.0], ca(0.8, 0.5, 1.0), 1.0)),
    },
    Eintrag {
        id: StoffId::Jaspis,
        gruppe: Gruppe::GesteinDicht,
        name: "Jaspis",
        recherche: "../feuer.md",
        eigen: Angaben::neu()
            .muster(Muster::Kiesel)
            .farben(ton(0.155, 0.032, 0.018), ton(0.27, 0.15, 0.070))
            .naesse(Naesse::Poren(0.20))
            .rauheit(ca(0.45, 0.30, 0.55))
            .dichte(ca(2600.0, 2550.0, 2700.0))
            .stoffdichte(2650.0)
            .wasser(0.005)
            .festigkeit(Festigkeit::grob(250.0, 25.0, 75.0))
            .klang(fels(4000.0, 12000.0, 0.005)),
    },
    Eintrag {
        id: StoffId::Feuerstein,
        gruppe: Gruppe::GesteinDicht,
        name: "Feuerstein",
        recherche: "../feuer.md",
        eigen: Angaben::neu()
            .muster(Muster::Kiesel)
            .farben(ton(0.055, 0.055, 0.060), ton(0.58, 0.55, 0.48))
            .naesse(Naesse::Poren(0.20))
            .rauheit(ca(0.40, 0.25, 0.50))
            .dichte(ca(2600.0, 2550.0, 2650.0))
            .stoffdichte(2650.0)
            .wasser(0.005)
            .festigkeit(Festigkeit::grob(300.0, 30.0, 75.0))
            .klang(fels(4000.0, 12000.0, 0.005)),
    },
    // Unbrennbar als Stück. Der glühende Span beim Schlagen gehört zu `feuer`.
    Eintrag {
        id: StoffId::Pyrit,
        gruppe: Gruppe::GesteinDicht,
        name: "Pyrit",
        recherche: "../feuer.md",
        eigen: Angaben::neu()
            .muster(Muster::Pyrit)
            .farben(ton(0.52, 0.41, 0.23), ton(0.15, 0.080, 0.038))
            .naesse(Naesse::Dicht)
            .rauheit(ca(0.35, 0.20, 0.50))
            .metallisch()
            .dichte(ca(5000.0, 4800.0, 5020.0))
            .stoffdichte(5020.0)
            .wasser(0.0005)
            .festigkeit(Festigkeit::grob(150.0, 15.0, 290.0))
            .klang(fels(4000.0, 12000.0, 0.005)),
    },
    // Farben und Klang wie bisher in `fels` und `klang`, Festigkeit nach dem
    // Entwurf zum Zerbrechen. Schichten und Eisenbänder rechnet `fels`.
    Eintrag {
        id: StoffId::Sandstein,
        gruppe: Gruppe::GesteinPoroes,
        name: "Sandstein, geschichtet",
        recherche: "../fels.md",
        eigen: Angaben::neu()
            .farben(ton(0.51, 0.40, 0.27), ton(0.36, 0.185, 0.095))
            .rauheit(ca(0.88, 0.75, 0.95))
            .dichte(ca(2300.0, 2000.0, 2600.0))
            .stoffdichte(2650.0)
            .wasser(0.055)
            .festigkeit(Festigkeit::grob(60.0, 6.0, 16.0))
            .klang(fels(1000.0, 4000.0, 0.055)),
    },
    // Herkunft der Kiesel am Strand. Farben wie bisher im Bild von `fels`. Die
    // Festigkeit von Quarz ist die von Quarzit.
    Eintrag {
        id: StoffId::Quarz,
        gruppe: Gruppe::GesteinDicht,
        name: "Quarz und Quarzit",
        recherche: "../fels.md",
        eigen: Angaben::neu()
            .farben(ton(0.60, 0.57, 0.51), ton(0.42, 0.36, 0.28))
            .rauheit(ca(0.62, 0.40, 0.75))
            .durch(3.0, [0.0; 3])
            .dichte(mit(2650.0, 2640.0, 2730.0, Belegt(Quelle::Gesteinsdichte)))
            .stoffdichte(2660.0)
            .wasser(0.001)
            .festigkeit(Festigkeit::neu(
                mit(209.0, 150.0, 300.0, Belegt(Quelle::Gesteinsversuche)),
                ca(20.0, 10.0, 30.0),
                mit(58.0, 50.0, 90.0, Belegt(Quelle::Gesteinsversuche)),
                1.0,
            ))
            .klang(fels(3000.0, 10000.0, 0.008)),
    },
    Eintrag {
        id: StoffId::Schiefer,
        gruppe: Gruppe::GesteinDicht,
        name: "Schiefer",
        recherche: "../fels.md",
        eigen: Angaben::neu()
            .farben(ton(0.215, 0.22, 0.235), ton(0.105, 0.11, 0.12))
            .rauheit(ca(0.62, 0.45, 0.80))
            .dichte(mit(2750.0, 2700.0, 2950.0, Belegt(Quelle::Gesteinsdichte)))
            .stoffdichte(2780.0)
            .wasser(0.003)
            .festigkeit(Festigkeit::neu(
                ca(100.0, 40.0, 200.0),
                ca(15.0, 5.0, 40.0),
                ca(45.0, 20.0, 70.0),
                0.6,
            ))
            .klang(fels(1500.0, 6000.0, 0.022)),
    },
    // Für die Dichte fand sich keine Quelle.
    Eintrag {
        id: StoffId::Gruenstein,
        gruppe: Gruppe::GesteinDicht,
        name: "Grünstein",
        recherche: "../fels.md",
        eigen: Angaben::neu()
            .farben(ton(0.17, 0.195, 0.165), ton(0.105, 0.11, 0.10))
            .rauheit(ca(0.62, 0.45, 0.80))
            .dichte(ca(2900.0, 2750.0, 3100.0))
            .stoffdichte(2930.0)
            .wasser(0.003)
            .festigkeit(Festigkeit::neu(
                mit(105.0, 90.0, 280.0, Belegt(Quelle::Gesteinsversuche)),
                ca(12.0, 6.0, 25.0),
                mit(53.0, 44.0, 101.0, Belegt(Quelle::Gesteinsversuche)),
                1.0,
            ))
            .klang(fels(2000.0, 6000.0, 0.012)),
    },
    Eintrag {
        id: StoffId::Kalkstein,
        gruppe: Gruppe::GesteinDicht,
        name: "Kalkstein, dicht",
        recherche: "../fels.md",
        eigen: Angaben::neu()
            .farben(ton(0.60, 0.57, 0.51), ton(0.36, 0.30, 0.255))
            .rauheit(ca(0.62, 0.45, 0.85))
            .dichte(mit(2600.0, 2100.0, 2760.0, Belegt(Quelle::Gesteinsdichte)))
            .stoffdichte(2710.0)
            .wasser(0.012)
            .festigkeit(Festigkeit::neu(
                mit(107.0, 30.0, 250.0, Belegt(Quelle::Gesteinsversuche)),
                ca(12.0, 6.0, 20.0),
                mit(47.0, 15.0, 70.0, Belegt(Quelle::Gesteinsversuche)),
                1.0,
            ))
            .klang(fels(1500.0, 6000.0, 0.013))
            .brand(Brand::KALK),
    },
];
