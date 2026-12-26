//! Metalle, Fasern und Leder.

use super::{Gruppe, P};
use crate::{
    Beleg::{Belegt, Gerechnet},
    Naesse, Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Belag, Fasern, Koerner, Koerper as Eigenton},
        Muster,
    },
    wert::{Wert, ca, mit, ton, ton_mit},
};

const EISENDAEMPFUNG: Wert = mit(0.0004, 0.0002, 0.0006, Belegt(Quelle::Daempfung));

const fn faser(heizwert: f32, feuer: Feuer) -> Brand {
    Brand::mit(
        feuer,
        250.0,
        ca(heizwert, 0.8 * heizwert, 1.2 * heizwert),
        0.25,
    )
}

const fn knarren(von: f32, bis: f32) -> Klang {
    Klang::neu(Fasern, [von, bis], ca(0.2, 0.1, 0.4), 1.5)
}

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Schmiedeeisen,
        gruppe: Gruppe::Metall,
        name: "Schmiedeeisen, blank",
        recherche: "handwerk-waren E1",
        eigen: Angaben::neu()
            .muster(Muster::Eisen)
            // Andere Tabellen nennen 0,56 und 0,90.
            .farben(
                ton_mit(0.530, 0.513, 0.494, Belegt(Quelle::Pbr)),
                ton(0.13, 0.055, 0.022),
            )
            .rauheit(ca(0.25, 0.15, 0.5))
            .metallisch()
            .dichte(ca(7700.0, 7600.0, 7800.0))
            .stoffdichte(7870.0)
            .festigkeit(Festigkeit::neu(
                ca(200.0, 150.0, 250.0),
                ca(300.0, 200.0, 380.0),
                ca(190.0, 180.0, 205.0),
                1.0,
            ))
            .klang(Klang::neu(Eigenton, [250.0, 6000.0], EISENDAEMPFUNG, 1.5))
            .brand(Brand::ohne(Feuer::Schmilzt, 1500.0)),
    },
    Eintrag {
        id: StoffId::Zunder,
        gruppe: Gruppe::BelagDicht,
        name: "Schmiedezunder",
        recherche: "handwerk-waren E1",
        eigen: Angaben::neu()
            .muster(Muster::Eisen)
            .farben(ton(0.030, 0.032, 0.038), ton(0.13, 0.055, 0.022))
            .naesse(Naesse::Dicht)
            .rauheit(ca(0.55, 0.45, 0.65))
            .dichte(ca(5200.0, 4800.0, 5250.0))
            .stoffdichte(5250.0)
            .wasser(0.0)
            .klang(Klang::neu(
                Koerner,
                [3000.0, 9000.0],
                ca(0.02, 0.01, 0.05),
                1.5,
            )),
    },
    Eintrag {
        id: StoffId::Rost,
        gruppe: Gruppe::BelagSaugt,
        name: "Rost nach Monaten am Meer",
        recherche: "handwerk-waren E2",
        eigen: Angaben::neu()
            .muster(Muster::Rost)
            .farben(ton(0.25, 0.080, 0.025), ton(0.42, 0.13, 0.025))
            .naesse(Naesse::Faser(0.43))
            .rauheit(ca(0.9, 0.8, 0.95))
            .dichte(ca(2800.0, 2000.0, 3500.0))
            .stoffdichte(4200.0)
            .wasser(0.1)
            .klang(Klang::neu(
                Koerner,
                [2000.0, 8000.0],
                ca(0.1, 0.05, 0.2),
                2.0,
            )),
    },
    Eintrag {
        id: StoffId::Gusseisen,
        gruppe: Gruppe::Gusseisen,
        name: "Gusseisen mit Gusshaut",
        recherche: "handwerk-waren E3",
        eigen: Angaben::neu()
            .farben(ton(0.045, 0.042, 0.040), ton(0.13, 0.055, 0.022))
            .rauheit(ca(0.7, 0.35, 0.8))
            .dichte(ca(7150.0, 7000.0, 7300.0))
            .stoffdichte(7200.0)
            .festigkeit(Festigkeit::neu(
                ca(600.0, 400.0, 900.0),
                ca(200.0, 100.0, 300.0),
                ca(110.0, 80.0, 130.0),
                1.0,
            ))
            .klang(Klang::neu(
                Eigenton,
                [200.0, 4000.0],
                ca(0.01, 0.005, 0.02),
                1.3,
            ))
            .brand(Brand::ohne(Feuer::Schmilzt, 1200.0)),
    },
    Eintrag {
        id: StoffId::Kupfer,
        gruppe: Gruppe::Metall,
        name: "Kupfer, blank",
        recherche: "handwerk-waren E4",
        eigen: Angaben::neu()
            .muster(Muster::Kupfer)
            .farben(
                ton_mit(0.932, 0.623, 0.522, Belegt(Quelle::Pbr)),
                ton(0.090, 0.040, 0.025),
            )
            .rauheit(ca(0.25, 0.15, 0.35))
            .metallisch()
            .dichte(mit(8940.0, 8900.0, 8960.0, Belegt(Quelle::Pbr)))
            .stoffdichte(8940.0)
            .festigkeit(Festigkeit::neu(
                ca(70.0, 50.0, 250.0),
                ca(210.0, 180.0, 300.0),
                ca(120.0, 110.0, 130.0),
                1.0,
            ))
            .klang(Klang::neu(
                Eigenton,
                [150.0, 3000.0],
                mit(0.002, 0.001, 0.004, Belegt(Quelle::Daempfung)),
                1.3,
            ))
            .brand(Brand::ohne(Feuer::Schmilzt, 1085.0)),
    },
    Eintrag {
        id: StoffId::Bronze,
        gruppe: Gruppe::Metall,
        name: "Bronze, gegossen",
        recherche: "handwerk-waren E5",
        eigen: Angaben::neu()
            .muster(Muster::Bronze)
            .farben(ton(0.80, 0.58, 0.36), ton(0.075, 0.045, 0.025))
            .rauheit(ca(0.25, 0.15, 0.5))
            .metallisch()
            .dichte(ca(8800.0, 8700.0, 8900.0))
            .stoffdichte(8900.0)
            .festigkeit(Festigkeit::neu(
                ca(150.0, 100.0, 300.0),
                ca(250.0, 200.0, 350.0),
                ca(105.0, 95.0, 115.0),
                1.0,
            ))
            .klang(Klang::neu(
                Eigenton,
                [300.0, 5000.0],
                ca(0.0008, 0.0004, 0.002),
                1.3,
            ))
            .brand(Brand::ohne(Feuer::Schmilzt, 900.0)),
    },
    Eintrag {
        id: StoffId::Gruenspan,
        gruppe: Gruppe::BelagDicht,
        name: "Grünspan aus Atakamit",
        recherche: "handwerk-waren E4",
        eigen: Angaben::neu()
            .muster(Muster::Gruenspan)
            .farben(ton(0.20, 0.45, 0.34), ton(0.13, 0.36, 0.24))
            .naesse(Naesse::Faktor([0.4, 0.62, 0.5]))
            .rauheit(ca(0.85, 0.75, 0.95))
            .dichte(ca(3000.0, 2500.0, 3700.0))
            .stoffdichte(3800.0)
            .wasser(0.05)
            .klang(Klang::neu(Belag, [2000.0, 6000.0], ca(0.1, 0.05, 0.2), 1.5)),
    },
    Eintrag {
        id: StoffId::Hanfseil,
        gruppe: Gruppe::Faser,
        name: "Hanftauwerk, roh",
        recherche: "handwerk-waren E11",
        eigen: Angaben::neu()
            .muster(Muster::Tauwerk)
            .farben(ton(0.42, 0.33, 0.19), ton(0.30, 0.27, 0.22))
            .naesse(Naesse::Faser(0.55))
            .rauheit(ca(0.9, 0.85, 1.0))
            // Vollkreis des Seils, aus dem Gewicht je Länge.
            .dichte(mit(920.0, 850.0, 1000.0, Gerechnet(Quelle::Hanfseil)))
            .stoffdichte(1480.0)
            .wasser(0.4)
            .klang(knarren(100.0, 600.0))
            .brand(faser(17.0, Feuer::Schwelt)),
    },
    Eintrag {
        id: StoffId::HanfseilGeteert,
        gruppe: Gruppe::Faser,
        name: "Hanftauwerk, geteert",
        recherche: "handwerk-waren E11",
        eigen: Angaben::neu()
            .muster(Muster::Tauwerk)
            .farben(ton(0.055, 0.030, 0.014), ton(0.022, 0.016, 0.011))
            .naesse(Naesse::Faser(0.1))
            .rauheit(ca(0.55, 0.45, 0.65))
            .dichte(ca(1080.0, 1050.0, 1150.0))
            .stoffdichte(1400.0)
            .wasser(0.12)
            .klang(knarren(100.0, 600.0))
            .brand(faser(20.0, Feuer::Brennt)),
    },
    Eintrag {
        id: StoffId::Segeltuch,
        gruppe: Gruppe::Faser,
        name: "Segeltuch aus Flachs oder Hanf",
        recherche: "handwerk-waren E12",
        eigen: Angaben::neu()
            .muster(Muster::Segeltuch)
            .farben(ton(0.46, 0.40, 0.29), ton(0.60, 0.56, 0.47))
            .naesse(Naesse::Faser(0.6))
            .rauheit(ca(0.95, 0.9, 1.0))
            .durch(0.6, [0.16, 0.14, 0.10])
            .dichte(ca(780.0, 600.0, 900.0))
            .stoffdichte(1480.0)
            .wasser(0.55)
            .klang(Klang::neu(Fasern, [100.0, 4000.0], ca(0.4, 0.2, 0.7), 1.8))
            .brand(faser(17.0, Feuer::Brennt)),
    },
    Eintrag {
        id: StoffId::Leder,
        gruppe: Gruppe::Faser,
        name: "Leder, pflanzlich gegerbt",
        recherche: "handwerk-waren E14",
        eigen: Angaben::neu()
            .muster(Muster::Leder)
            .farben(ton(0.38, 0.20, 0.095), ton(0.13, 0.060, 0.028))
            .naesse(Naesse::Faser(0.7))
            .rauheit(ca(0.65, 0.25, 0.75))
            .dichte(ca(950.0, 850.0, 1050.0))
            .stoffdichte(1400.0)
            .wasser(0.32)
            .klang(knarren(200.0, 3000.0))
            .brand(faser(18.0, Feuer::Schwelt)),
    },
    Eintrag {
        id: StoffId::RostAlt,
        gruppe: Gruppe::BelagSaugt,
        name: "Rost nach Jahrzehnten",
        recherche: "handwerk-waren E2",
        eigen: Angaben::neu()
            .farben(ton(0.13, 0.055, 0.022), ton(0.030, 0.025, 0.022))
            .naesse(P)
            .rauheit(ca(0.8, 0.6, 0.9))
            .dichte(ca(3000.0, 2200.0, 3500.0))
            .stoffdichte(4200.0)
            .wasser(0.09)
            .klang(Klang::neu(
                Koerner,
                [2000.0, 8000.0],
                ca(0.1, 0.05, 0.2),
                2.0,
            )),
    },
];
