//! Putz, Mörtel, Ziegel, Lehm, Keramik und Glas.

use super::{Gruppe, fels};
use crate::{
    Beleg::Belegt,
    Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Koerner, Koerper as Eigenton},
        Muster,
    },
    wert::{ca, mit, ton, ton_mit},
};

const KALKFEST: Festigkeit = Festigkeit::neu(
    mit(0.7, 0.5, 0.9, Belegt(Quelle::Kalkbau)),
    ca(0.3, 0.1, 0.5),
    ca(3.0, 1.0, 6.0),
    1.0,
);
const fn scherben(von: f32, bis: f32, verlust: f32) -> Klang {
    Klang::neu(
        Eigenton,
        [von, bis],
        ca(verlust, 0.5 * verlust, 2.0 * verlust),
        1.5,
    )
}

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Kalkmoertel,
        gruppe: Gruppe::Moertel,
        name: "Kalkmörtel",
        recherche: "bauwerke 2.3",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.50, 0.41), ton(0.75, 0.72, 0.66))
            .rauheit(ca(0.9, 0.85, 0.95))
            .dichte(ca(1650.0, 1500.0, 1750.0))
            .stoffdichte(2650.0)
            .wasser(0.15)
            .festigkeit(KALKFEST)
            .klang(Klang::neu(
                Koerner,
                [500.0, 3000.0],
                ca(0.04, 0.02, 0.08),
                1.5,
            )),
    },
    Eintrag {
        id: StoffId::Kalkputz,
        gruppe: Gruppe::Moertel,
        name: "Kalkputz mit Tünche",
        recherche: "bauwerke 2.3",
        eigen: Angaben::neu()
            .muster(Muster::Putz)
            .farben(ton(0.60, 0.55, 0.45), ton(0.55, 0.50, 0.41))
            .rauheit(ca(0.85, 0.75, 0.95))
            .dichte(ca(1650.0, 1500.0, 1750.0))
            .stoffdichte(2650.0)
            .wasser(0.15)
            .festigkeit(KALKFEST)
            .klang(Klang::neu(
                Eigenton,
                [150.0, 500.0],
                ca(0.04, 0.02, 0.08),
                1.5,
            )),
    },
    Eintrag {
        id: StoffId::Tuenche,
        gruppe: Gruppe::Moertel,
        name: "Kalktünche, frisch",
        recherche: "bauwerke 2.3",
        eigen: Angaben::neu()
            .muster(Muster::Putz)
            .farben(ton(0.80, 0.78, 0.72), ton(0.75, 0.73, 0.68))
            .rauheit(ca(0.75, 0.7, 0.9))
            .durch(0.3, [0.0; 3])
            .dichte(ca(1400.0, 1200.0, 1700.0))
            .stoffdichte(2700.0)
            .wasser(0.25)
            .festigkeit(KALKFEST)
            .klang(Klang::neu(
                Koerner,
                [2000.0, 6000.0],
                ca(0.05, 0.03, 0.1),
                1.5,
            )),
    },
    Eintrag {
        id: StoffId::Ziegel,
        gruppe: Gruppe::GebranntPoroes,
        name: "Handziegel",
        recherche: "bauwerke 2.4",
        eigen: Angaben::neu()
            .muster(Muster::Ziegel)
            .farben(ton(0.35, 0.12, 0.06), ton(0.48, 0.22, 0.11))
            .rauheit(ca(0.85, 0.3, 0.95))
            .dichte(ca(1700.0, 1550.0, 1850.0))
            .wasser(0.15)
            .festigkeit(Festigkeit::neu(
                ca(12.0, 5.0, 20.0),
                ca(2.5, 1.0, 5.0),
                ca(8.0, 3.0, 14.0),
                1.0,
            ))
            .klang(scherben(1500.0, 4000.0, 0.015)),
    },
    Eintrag {
        id: StoffId::Ziegelmauer,
        gruppe: Gruppe::GebranntPoroes,
        name: "Ziegelmauer mit Kalkmörtel",
        recherche: "bauwerke 2.4",
        eigen: Angaben::neu()
            .muster(Muster::Ziegelmauer)
            .farben(ton(0.35, 0.12, 0.06), ton(0.48, 0.22, 0.11))
            .rauheit(ca(0.85, 0.3, 0.95))
            .dichte(ca(1700.0, 1550.0, 1850.0))
            .stoffdichte(2700.0)
            .festigkeit(Festigkeit::grob(4.0, 0.3, 3.0))
            .klang(fels(150.0, 1500.0, 0.05)),
    },
    Eintrag {
        id: StoffId::Korallenmauer,
        gruppe: Gruppe::Moertel,
        name: "Mauer aus Korallenstein",
        recherche: "bauwerke 2.1",
        eigen: Angaben::neu()
            .muster(Muster::Korallenmauer)
            .farben(ton(0.68, 0.62, 0.50), ton(0.38, 0.35, 0.29))
            .rauheit(ca(0.92, 0.85, 0.95))
            .dichte(ca(1500.0, 1120.0, 1810.0))
            .stoffdichte(2700.0)
            .wasser(0.12)
            .festigkeit(Festigkeit::grob(2.0, 0.2, 2.0))
            .klang(fels(100.0, 900.0, 0.08)),
    },
    Eintrag {
        id: StoffId::Kalksteinmauer,
        gruppe: Gruppe::Moertel,
        name: "Quadermauer aus Kalkstein",
        recherche: "bauwerke 2.1",
        eigen: Angaben::neu()
            .muster(Muster::Quadermauer)
            .farben(ton(0.58, 0.52, 0.41), ton(0.30, 0.28, 0.23))
            .rauheit(ca(0.9, 0.8, 0.95))
            .dichte(ca(2100.0, 1800.0, 2400.0))
            .stoffdichte(2700.0)
            .wasser(0.08)
            .festigkeit(Festigkeit::grob(8.0, 0.8, 12.0))
            .klang(fels(150.0, 1500.0, 0.04)),
    },
    Eintrag {
        id: StoffId::Lehmbewurf,
        gruppe: Gruppe::Moertel,
        name: "Lehmbewurf mit Stroh",
        recherche: "bauwerke 2.6",
        eigen: Angaben::neu()
            .farben(ton(0.38, 0.24, 0.13), ton(0.50, 0.38, 0.18))
            .rauheit(ca(0.95, 0.25, 1.0))
            .dichte(ca(1450.0, 1200.0, 1700.0))
            .stoffdichte(2650.0)
            .wasser(0.25)
            .festigkeit(Festigkeit::neu(
                ca(1.0, 0.5, 2.0),
                ca(0.3, 0.1, 0.6),
                ca(1.0, 0.3, 2.0),
                1.0,
            ))
            .klang(Klang::neu(Koerner, [80.0, 200.0], ca(0.15, 0.08, 0.3), 2.0))
            .brand(Brand::NIE),
    },
    Eintrag {
        id: StoffId::Flaschenglas,
        gruppe: Gruppe::GebranntDicht,
        name: "Waldglas, Flaschenwand 4 mm",
        recherche: "handwerk-waren E15",
        eigen: Angaben::neu()
            // Rückstreuung fast null, die Farbe steckt im Durchlicht.
            .farben(ton(0.010, 0.012, 0.006), ton(0.010, 0.012, 0.006))
            .rauheit(ca(0.04, 0.02, 0.05))
            .durch(3.0, [0.25, 0.35, 0.05])
            .dichte(mit(2500.0, 2450.0, 2600.0, Belegt(Quelle::Pbr)))
            .stoffdichte(2500.0)
            .wasser(0.0)
            .festigkeit(Festigkeit::neu(
                ca(700.0, 400.0, 1000.0),
                ca(40.0, 20.0, 80.0),
                ca(70.0, 65.0, 75.0),
                1.0,
            ))
            .klang(Klang::neu(
                Eigenton,
                [1000.0, 3000.0],
                mit(0.0012, 0.0006, 0.002, Belegt(Quelle::Daempfung)),
                2.0,
            ))
            .brand(Brand::ohne(Feuer::Schmilzt, 600.0)),
    },
    Eintrag {
        id: StoffId::Irdenware,
        gruppe: Gruppe::GebranntPoroes,
        name: "Irdenware, rot",
        recherche: "handwerk-waren E16",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.17, 0.085), ton(0.48, 0.33, 0.21))
            .rauheit(ca(0.9, 0.8, 0.95))
            .dichte(ca(1900.0, 1800.0, 2000.0))
            .festigkeit(Festigkeit::neu(
                ca(20.0, 10.0, 40.0),
                ca(8.0, 4.0, 15.0),
                ca(20.0, 15.0, 25.0),
                1.0,
            ))
            .klang(scherben(400.0, 1200.0, 0.015)),
    },
    Eintrag {
        id: StoffId::Steinzeug,
        gruppe: Gruppe::GebranntDicht,
        name: "Steinzeug mit Salzglasur",
        recherche: "handwerk-waren E16",
        eigen: Angaben::neu()
            .farben(ton(0.24, 0.21, 0.17), ton(0.16, 0.09, 0.05))
            .rauheit(ca(0.3, 0.25, 0.4))
            .dichte(ca(2300.0, 2200.0, 2400.0))
            .stoffdichte(2550.0)
            .wasser(0.01)
            .festigkeit(Festigkeit::neu(
                ca(150.0, 80.0, 300.0),
                ca(40.0, 20.0, 60.0),
                ca(60.0, 45.0, 70.0),
                1.0,
            ))
            .klang(scherben(1000.0, 4000.0, 0.004)),
    },
    Eintrag {
        id: StoffId::Fayence,
        gruppe: Gruppe::GebranntDicht,
        name: "Fayence, weiss glasiert",
        recherche: "handwerk-waren E16",
        eigen: Angaben::neu()
            .farben(ton(0.70, 0.69, 0.64), ton(0.52, 0.40, 0.26))
            .rauheit(ca(0.12, 0.05, 0.2))
            .dichte(ca(1800.0, 1700.0, 1900.0))
            .stoffdichte(2650.0)
            .wasser(0.14)
            .festigkeit(Festigkeit::grob(20.0, 10.0, 20.0))
            .klang(scherben(500.0, 1500.0, 0.012)),
    },
    Eintrag {
        id: StoffId::Porzellan,
        gruppe: Gruppe::GebranntDicht,
        name: "Porzellan",
        recherche: "handwerk-waren E16",
        eigen: Angaben::neu()
            .farben(
                ton_mit(0.75, 0.75, 0.72, Belegt(Quelle::Pbr)),
                ton(0.75, 0.75, 0.72),
            )
            .rauheit(ca(0.08, 0.05, 0.2))
            .durch(2.0, [0.05, 0.045, 0.035])
            .dichte(mit(2400.0, 2300.0, 2500.0, Belegt(Quelle::Pbr)))
            .stoffdichte(2450.0)
            .wasser(0.003)
            .festigkeit(Festigkeit::grob(400.0, 70.0, 70.0))
            .klang(scherben(1000.0, 4000.0, 0.002)),
    },
    Eintrag {
        id: StoffId::Pech,
        gruppe: Gruppe::Teer,
        name: "Schiffspech, frisch",
        recherche: "handwerk-waren E13",
        eigen: Angaben::neu()
            .farben(ton(0.010, 0.007, 0.005), ton(0.012, 0.011, 0.010))
            .rauheit(ca(0.15, 0.05, 0.8))
            .dichte(ca(1180.0, 1100.0, 1250.0))
            .stoffdichte(1180.0)
            .festigkeit(Festigkeit::grob(8.0, 3.0, 1.0))
            .klang(fels(1000.0, 5000.0, 0.1))
            // Weich schon ab 40 bis 80 °C.
            .brand(Brand::mit(Feuer::Brennt, 250.0, ca(37.0, 33.0, 40.0), 1.0)),
    },
    Eintrag {
        id: StoffId::Holzteer,
        gruppe: Gruppe::Teer,
        name: "Kiefernteer, dicke Lage",
        recherche: "handwerk-waren E13",
        eigen: Angaben::neu()
            .farben(ton(0.020, 0.012, 0.008), ton(0.055, 0.030, 0.014))
            .rauheit(ca(0.25, 0.15, 0.4))
            .durch(0.4, [0.0; 3])
            .dichte(mit(1070.0, 1060.0, 1080.0, Belegt(Quelle::Holzteer)))
            .stoffdichte(1070.0)
            .klang(Klang::neu(Koerner, [100.0, 1000.0], ca(1.0, 0.7, 1.0), 1.0))
            // Der Flammpunkt liegt nach dem Datenblatt bei 90 bis 98 °C, für das
            // Entzünden ohne Funken steht hier ein Schätzwert.
            .brand(Brand::mit(Feuer::Brennt, 250.0, ca(33.0, 28.0, 38.0), 1.0)),
    },
];
