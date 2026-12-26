//! Riff, Seegras, Tang und Schalen. Lebendes steht mit der Farbe an der Luft,
//! unter weissem Licht. Das Wasser filtert das Rot erst beim Zeichnen.

use super::{Gruppe, P, fels, korn};
use crate::{
    Beleg::Belegt,
    Naesse, Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Belag, Fasern},
        Muster,
    },
    wert::{ca, mit, ton},
};

const fn skelett(druck: f32) -> Festigkeit {
    Festigkeit::neu(
        mit(druck, 2.0, 12.0, Belegt(Quelle::Korallenfestigkeit)),
        ca(2.0, 0.5, 5.0),
        ca(15.0, 5.0, 30.0),
        1.0,
    )
}

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Riffgestein,
        gruppe: Gruppe::GesteinPoroes,
        name: "Riffgestein",
        recherche: "riff-meer 2.1",
        eigen: Angaben::neu()
            .muster(Muster::Korallenkalk)
            .farben(ton(0.62, 0.56, 0.45), ton(0.19, 0.17, 0.10))
            .rauheit(ca(0.9, 0.85, 1.0))
            .dichte(ca(1950.0, 1600.0, 2300.0))
            .stoffdichte(2750.0)
            .wasser(0.13)
            .festigkeit(skelett(8.0))
            .klang(fels(200.0, 1500.0, 0.03))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Korallenskelett,
        gruppe: Gruppe::Kalkskelett,
        name: "Totes Korallenskelett",
        recherche: "riff-meer 2.2",
        eigen: Angaben::neu()
            .farben(ton(0.75, 0.70, 0.60), ton(0.70, 0.66, 0.57))
            .naesse(P)
            .rauheit(ca(0.85, 0.7, 0.95))
            .durch(3.0, [0.0; 3])
            .dichte(mit(1300.0, 860.0, 1680.0, Belegt(Quelle::Korallendichte)))
            .wasser(0.3)
            .festigkeit(skelett(7.0))
            .klang(fels(1000.0, 4000.0, 0.012)),
    },
    Eintrag {
        id: StoffId::Korallenbruch,
        gruppe: Gruppe::GrobesLoses,
        name: "Korallenbruch, geschüttet",
        recherche: "riff-meer 2.9",
        eigen: Angaben::neu()
            .farben(ton(0.70, 0.66, 0.57), ton(0.75, 0.70, 0.60))
            .rauheit(ca(0.85, 0.7, 0.95))
            .durch(3.0, [0.0; 3])
            .dichte(ca(600.0, 400.0, 850.0))
            .stoffdichte(2800.0)
            .wasser(0.9)
            .klang(korn(2000.0, 7000.0))
            .brand(Brand::KALK),
    },
    Eintrag {
        id: StoffId::Elchgeweihkoralle,
        gruppe: Gruppe::Kalkskelett,
        name: "Elchgeweihkoralle, lebend",
        recherche: "riff-meer 2.2",
        eigen: Angaben::neu()
            .farben(ton(0.30, 0.19, 0.07), ton(0.65, 0.58, 0.45))
            .rauheit(ca(0.25, 0.15, 0.4))
            .durch(3.0, [0.0; 3])
            .dichte(mit(1300.0, 860.0, 1680.0, Belegt(Quelle::Korallendichte)))
            .wasser(0.3)
            .festigkeit(skelett(7.0))
            .klang(fels(800.0, 3000.0, 0.04)),
    },
    Eintrag {
        id: StoffId::Hirnkoralle,
        gruppe: Gruppe::Kalkskelett,
        name: "Hirnkoralle, lebend",
        recherche: "riff-meer 2.3",
        eigen: Angaben::neu()
            .farben(ton(0.34, 0.24, 0.09), ton(0.16, 0.11, 0.04))
            .rauheit(ca(0.3, 0.2, 0.45))
            .durch(1.5, [0.0; 3])
            .dichte(ca(1450.0, 1200.0, 1700.0))
            .wasser(0.25)
            .festigkeit(skelett(8.0))
            .klang(fels(300.0, 1200.0, 0.04)),
    },
    Eintrag {
        id: StoffId::Sternkoralle,
        gruppe: Gruppe::Kalkskelett,
        name: "Sternkoralle, lebend",
        recherche: "riff-meer 2.4",
        eigen: Angaben::neu()
            .farben(ton(0.20, 0.14, 0.06), ton(0.14, 0.16, 0.06))
            .rauheit(ca(0.3, 0.2, 0.45))
            .durch(1.5, [0.0; 3])
            .dichte(ca(1600.0, 1300.0, 1900.0))
            .wasser(0.2)
            .festigkeit(skelett(9.0))
            .klang(fels(200.0, 800.0, 0.04)),
    },
    Eintrag {
        id: StoffId::Hornkoralle,
        gruppe: Gruppe::Blatt,
        name: "Hornkoralle, trockene Achse mit Rinde",
        recherche: "riff-meer 2.7",
        eigen: Angaben::neu()
            .farben(ton(0.20, 0.10, 0.24), ton(0.46, 0.36, 0.07))
            .naesse(Naesse::Faser(0.3))
            .rauheit(ca(0.8, 0.3, 0.9))
            .durch(1.0, [0.0; 3])
            .dichte(ca(1200.0, 1100.0, 1300.0))
            .stoffdichte(1400.0)
            .festigkeit(Festigkeit::grob(30.0, 60.0, 3.0))
            .klang(Klang::neu(
                Fasern,
                [2000.0, 6000.0],
                ca(0.05, 0.03, 0.1),
                5.0,
            ))
            .brand(Brand::mit(Feuer::Schwelt, 280.0, ca(15.0, 10.0, 22.0), 0.2)),
    },
    Eintrag {
        id: StoffId::Kalkrotalge,
        gruppe: Gruppe::Kalkskelett,
        name: "Krustige Kalkrotalge",
        recherche: "riff-meer 2.8",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.20, 0.24), ton(0.58, 0.40, 0.42))
            .rauheit(ca(0.6, 0.25, 0.75))
            .dichte(ca(1750.0, 1500.0, 2000.0))
            .stoffdichte(2700.0)
            .wasser(0.15)
            .festigkeit(Festigkeit::grob(15.0, 3.0, 20.0))
            .klang(Klang::neu(
                Belag,
                [1000.0, 4000.0],
                ca(0.03, 0.02, 0.06),
                2.0,
            )),
    },
    Eintrag {
        id: StoffId::Seegras,
        gruppe: Gruppe::Blatt,
        name: "Seegras, frisch",
        recherche: "riff-meer 2.11",
        eigen: Angaben::neu()
            .farben(ton(0.07, 0.16, 0.03), ton(0.10, 0.11, 0.04))
            .rauheit(ca(0.6, 0.15, 0.7))
            .durch(0.3, [0.05, 0.12, 0.02])
            .dichte(ca(850.0, 750.0, 950.0))
            .klang(Klang::neu(Fasern, [200.0, 2000.0], ca(0.5, 0.3, 0.8), 1.5))
            .brand(Brand::mit(Feuer::Schwelt, 300.0, ca(12.0, 8.0, 16.0), 0.2)),
    },
    Eintrag {
        id: StoffId::Rasenalge,
        gruppe: Gruppe::BelagSaugt,
        name: "Rasenalgen und Algenfilm",
        recherche: "riff-meer 2.12",
        eigen: Angaben::neu()
            .farben(ton(0.20, 0.20, 0.12), ton(0.13, 0.10, 0.04))
            .naesse(Naesse::Faktor([0.45, 0.45, 0.33]))
            .rauheit(ca(0.85, 0.08, 0.9))
            .dichte(ca(200.0, 100.0, 350.0))
            .stoffdichte(1400.0)
            .wasser(3.0)
            .klang(Klang::neu(Belag, [100.0, 1500.0], ca(0.7, 0.4, 1.0), 1.0)),
    },
    Eintrag {
        id: StoffId::Golftang,
        gruppe: Gruppe::Blatt,
        name: "Golftang, frisch",
        recherche: "riff-meer 2.15",
        eigen: Angaben::neu()
            .farben(ton(0.36, 0.21, 0.03), ton(0.48, 0.33, 0.08))
            .rauheit(ca(0.4, 0.12, 0.55))
            .durch(0.4, [0.20, 0.09, 0.01])
            // Gewebe ohne Schwimmblasen.
            .dichte(ca(1080.0, 1040.0, 1120.0))
            .klang(Klang::neu(Fasern, [2000.0, 6000.0], ca(0.5, 0.3, 0.8), 2.0))
            .brand(Brand::mit(Feuer::Schwelt, 300.0, ca(11.0, 7.0, 14.0), 0.2)),
    },
    Eintrag {
        id: StoffId::Muschelschale,
        gruppe: Gruppe::Kalkskelett,
        name: "Muschelschale",
        recherche: "riff-meer 2.17",
        eigen: Angaben::neu()
            .farben(ton(0.68, 0.60, 0.48), ton(0.30, 0.17, 0.09))
            .naesse(Naesse::Poren(0.12))
            .rauheit(ca(0.5, 0.2, 0.6))
            .durch(2.0, [0.0; 3])
            .dichte(ca(2750.0, 2600.0, 2850.0))
            .stoffdichte(2850.0)
            .wasser(0.01)
            .festigkeit(Festigkeit::grob(150.0, 60.0, 50.0))
            .klang(fels(3000.0, 9000.0, 0.008)),
    },
    Eintrag {
        id: StoffId::Seepocke,
        gruppe: Gruppe::Kalkskelett,
        name: "Seepocken",
        recherche: "riff-meer 2.21",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.52, 0.46), ton(0.20, 0.20, 0.13))
            .naesse(Naesse::Poren(0.3))
            .rauheit(ca(0.85, 0.7, 0.95))
            .dichte(ca(2450.0, 2300.0, 2600.0))
            .stoffdichte(2750.0)
            .wasser(0.04)
            .festigkeit(Festigkeit::grob(40.0, 10.0, 30.0))
            .klang(korn(2000.0, 8000.0)),
    },
];
