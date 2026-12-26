//! Holz, seine Zustände und Rinde. Dichte und Festigkeit bei rund 12 % Feuchte.

use super::Gruppe;
use crate::{
    Beleg::{Belegt, Gerechnet},
    Griffart, Modul, Naesse, Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Belag, Fasern, Koerner, Koerper as Eigenton},
        Muster,
    },
    wert::{Wert, ca, mit, ton, ton_mit},
};

pub(super) const fn holzklang(von: f32, bis: f32, verlust: f32) -> Klang {
    Klang::neu(
        Eigenton,
        [von, bis],
        ca(verlust, 0.6 * verlust, 2.0 * verlust),
        2.5,
    )
}

const fn weich(druck: f32) -> Festigkeit {
    Festigkeit::grob(druck, druck, 0.5)
}

const fn heizt(ab: f32, feuchte: f32) -> Brand {
    const WIE_HOLZ: Wert = ca(18.0, 15.0, 21.0);
    Brand::mit(Feuer::Brennt, ab, WIE_HOLZ, feuchte)
}

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Eiche,
        gruppe: Gruppe::Holz,
        name: "Eiche, frisch gehobelt",
        recherche: "hoelzer 4.1",
        eigen: Angaben::neu()
            .muster(Muster::Eiche)
            .farben(
                ton_mit(0.46, 0.31, 0.19, Gerechnet(Quelle::Holzfarbe)),
                ton(0.30, 0.19, 0.10),
            )
            .rauheit(ca(0.55, 0.45, 0.85))
            .dichte(mit(675.0, 600.0, 750.0, Belegt(Quelle::Stieleiche)))
            .wasser(0.8)
            .festigkeit(Festigkeit::neu(
                mit(46.3, 35.0, 55.0, Belegt(Quelle::Stieleiche)),
                mit(97.1, 70.0, 120.0, Belegt(Quelle::Stieleiche)),
                mit(10.6, 8.0, 13.0, Belegt(Quelle::Stieleiche)),
                0.1,
            ))
            .klang(Klang::neu(
                Eigenton,
                [200.0, 1500.0],
                mit(0.01, 0.006, 0.012, Belegt(Quelle::Daempfung)),
                2.5,
            )),
    },
    Eintrag {
        id: StoffId::Kiefer,
        gruppe: Gruppe::Holz,
        name: "Kiefer, Splint frisch",
        recherche: "hoelzer 4.2",
        eigen: Angaben::neu()
            .muster(Muster::Kiefer)
            .farben(
                ton_mit(0.75, 0.55, 0.34, Gerechnet(Quelle::Holzfarbe)),
                ton_mit(0.72, 0.43, 0.18, Gerechnet(Quelle::Holzfarbe)),
            )
            .naesse(Naesse::Faser(0.5))
            .rauheit(ca(0.5, 0.4, 0.85))
            .dichte(mit(550.0, 450.0, 620.0, Belegt(Quelle::Waldkiefer)))
            .wasser(1.1)
            .festigkeit(Festigkeit::neu(
                mit(41.5, 30.0, 50.0, Belegt(Quelle::Waldkiefer)),
                mit(83.3, 60.0, 100.0, Belegt(Quelle::Waldkiefer)),
                mit(10.08, 7.5, 12.5, Belegt(Quelle::Waldkiefer)),
                0.07,
            ))
            .klang(holzklang(250.0, 2000.0, 0.008)),
    },
    Eintrag {
        id: StoffId::Treibholz,
        gruppe: Gruppe::Holz,
        name: "Treibholz",
        recherche: "hoelzer 4.3",
        eigen: Angaben::neu()
            .muster(Muster::Treibholz)
            .farben(ton(0.34, 0.33, 0.30), ton(0.28, 0.21, 0.14))
            .naesse(Naesse::Faser(0.9))
            .rauheit(ca(0.8, 0.5, 0.9))
            .dichte(ca(500.0, 300.0, 1050.0))
            .wasser(1.2)
            .festigkeit(Festigkeit::neu(
                ca(25.0, 12.0, 40.0),
                ca(45.0, 25.0, 85.0),
                ca(7.0, 3.0, 10.0),
                0.08,
            ))
            .klang(holzklang(150.0, 1500.0, 0.012)),
    },
    Eintrag {
        id: StoffId::Palmholz,
        gruppe: Gruppe::Holz,
        name: "Palmholz der Kokospalme",
        recherche: "hoelzer 4.4",
        eigen: Angaben::neu()
            .muster(Muster::Palmholz)
            .farben(ton(0.50, 0.36, 0.21), ton(0.09, 0.045, 0.022))
            .rauheit(ca(0.7, 0.6, 0.8))
            // Mittel über den Stamm, innen 100 und aussen unten 900.
            .dichte(mit(500.0, 100.0, 900.0, Belegt(Quelle::Kokosstamm)))
            .wasser(1.2)
            .festigkeit(Festigkeit::neu(
                ca(20.0, 0.4, 40.0),
                ca(40.0, 2.0, 80.0),
                ca(5.0, 0.1, 8.6),
                0.06,
            ))
            .klang(holzklang(100.0, 300.0, 0.03)),
    },
    Eintrag {
        id: StoffId::Tropenholz,
        gruppe: Gruppe::Holz,
        name: "Tropenholz ohne klare Jahrringe",
        recherche: "wald-mangroven 2.0",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.27, 0.14), ton(0.30, 0.18, 0.09))
            .rauheit(ca(0.6, 0.45, 0.85))
            .dichte(ca(700.0, 400.0, 1050.0))
            .wasser(0.7)
            .festigkeit(Festigkeit::neu(
                ca(50.0, 25.0, 90.0),
                ca(90.0, 45.0, 150.0),
                ca(11.0, 6.0, 17.0),
                0.1,
            )),
    },
    Eintrag {
        id: StoffId::Totholz,
        gruppe: Gruppe::Holz,
        name: "Totholz, angefault",
        recherche: "wald-mangroven 2.14",
        eigen: Angaben::neu()
            .muster(Muster::Treibholz)
            .farben(ton(0.32, 0.31, 0.29), ton(0.16, 0.07, 0.035))
            .naesse(Naesse::Faktor([0.45, 0.45, 0.45]))
            .rauheit(ca(0.9, 0.8, 0.95))
            // Von fester Klasse 2 bis zur letzten Zerfallsklasse.
            .dichte(mit(450.0, 290.0, 720.0, Belegt(Quelle::Totholz)))
            .wasser(1.5)
            .festigkeit(Festigkeit::neu(
                ca(8.0, 0.5, 30.0),
                ca(12.0, 1.0, 50.0),
                ca(2.0, 0.1, 7.0),
                0.05,
            ))
            .klang(holzklang(80.0, 400.0, 0.06)),
    },
    Eintrag {
        id: StoffId::Grauholz,
        gruppe: Gruppe::Holz,
        name: "Vergrautes Nadelholz",
        recherche: "hoelzer 5.3",
        eigen: Angaben::neu()
            .muster(Muster::Grauholz)
            .farben(ton(0.34, 0.33, 0.31), ton(0.13, 0.125, 0.115))
            .rauheit(ca(0.9, 0.75, 0.95))
            .dichte(ca(520.0, 420.0, 620.0))
            .wasser(1.1)
            .festigkeit(Festigkeit::neu(
                ca(38.0, 25.0, 50.0),
                ca(70.0, 45.0, 100.0),
                ca(9.0, 6.0, 12.0),
                0.07,
            ))
            .klang(holzklang(250.0, 2000.0, 0.012)),
    },
    Eintrag {
        id: StoffId::Holzkohle,
        gruppe: Gruppe::Kohle,
        name: "Holzkohle",
        recherche: "hoelzer 5.7",
        eigen: Angaben::neu()
            .farben(ton(0.020, 0.019, 0.018), ton(0.11, 0.05, 0.022))
            .naesse(Naesse::Poren(0.3))
            .rauheit(ca(0.85, 0.35, 0.95))
            .dichte(ca(220.0, 150.0, 300.0))
            .stoffdichte(1500.0)
            .wasser(2.5)
            .festigkeit(Festigkeit::grob(3.0, 1.0, 1.5))
            .klang(Klang::neu(
                Koerner,
                [2000.0, 8000.0],
                ca(0.02, 0.01, 0.05),
                3.0,
            ))
            .brand(Brand::mit(Feuer::Schwelt, 350.0, ca(30.0, 26.0, 33.0), 0.3)),
    },
    Eintrag {
        id: StoffId::Asche,
        gruppe: Gruppe::Erde,
        name: "Holzasche",
        recherche: "hoelzer 5.7",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.54, 0.51), ton(0.35, 0.34, 0.32))
            .naesse(Naesse::Poren(0.47))
            .rauheit(ca(0.95, 0.9, 1.0))
            .dichte(ca(400.0, 200.0, 700.0))
            .stoffdichte(2500.0)
            .wasser(1.8)
            .klang(Klang::neu(Belag, [500.0, 3000.0], ca(0.8, 0.5, 1.0), 1.0)),
    },
    Eintrag {
        id: StoffId::Saegespaene,
        gruppe: Gruppe::ErdeBrennbar,
        name: "Sägespäne",
        recherche: "hoelzer 5.11",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.37, 0.23), ton(0.75, 0.55, 0.34))
            .naesse(Naesse::Faser(0.7))
            .rauheit(ca(0.95, 0.9, 1.0))
            .durch(0.5, [0.20, 0.12, 0.05])
            .dichte(ca(220.0, 150.0, 300.0))
            .stoffdichte(1500.0)
            .wasser(3.0)
            .klang(Klang::neu(Fasern, [1000.0, 5000.0], ca(0.6, 0.4, 0.9), 1.5))
            .brand(Brand::mit(
                Feuer::Brennt,
                260.0,
                mit(17.5, 15.0, 20.0, Belegt(Quelle::Holzbrand)),
                0.25,
            )),
    },
    Eintrag {
        id: StoffId::Eichenborke,
        gruppe: Gruppe::Rinde,
        name: "Eichenborke",
        recherche: "hoelzer 5.1",
        eigen: Angaben::neu()
            .muster(Muster::BorkeRippen)
            .farben(ton(0.14, 0.125, 0.105), ton(0.22, 0.11, 0.06))
            .rauheit(ca(0.9, 0.85, 0.95))
            .dichte(ca(500.0, 300.0, 600.0))
            .festigkeit(weich(3.0))
            .brand(heizt(300.0, 0.3)),
    },
    Eintrag {
        id: StoffId::Kiefernborke,
        gruppe: Gruppe::Rinde,
        name: "Kiefernborke",
        recherche: "hoelzer 5.1",
        eigen: Angaben::neu()
            .muster(Muster::BorkePlatten)
            .farben(ton(0.17, 0.13, 0.10), ton(0.38, 0.17, 0.07))
            .rauheit(ca(0.9, 0.85, 0.95))
            .dichte(ca(400.0, 300.0, 600.0))
            .festigkeit(weich(2.0))
            .brand(heizt(290.0, 0.3)),
    },
    Eintrag {
        id: StoffId::Tropenrinde,
        gruppe: Gruppe::Rinde,
        name: "Glatte Tropenrinde",
        recherche: "wald-mangroven 2.7",
        eigen: Angaben::neu()
            .farben(ton(0.26, 0.23, 0.18), ton(0.16, 0.12, 0.08))
            .rauheit(ca(0.75, 0.6, 0.9))
            .dichte(ca(550.0, 300.0, 700.0))
            .festigkeit(weich(4.0))
            .brand(heizt(300.0, 0.3)),
    },
    Eintrag {
        id: StoffId::Palmstamm,
        gruppe: Gruppe::Rinde,
        name: "Kokosstamm, Aussenhaut",
        recherche: "palmen-strandbaeume 2.1",
        eigen: Angaben::neu()
            // Trägt wie Holz und spaltet sich wie Holz.
            .module(&[Modul::SpaltetLaengs])
            .griff(Griffart::Holz)
            .muster(Muster::Palmstamm)
            .farben(ton(0.28, 0.25, 0.21), ton(0.17, 0.14, 0.11))
            .naesse(Naesse::Faktor([0.46, 0.44, 0.43]))
            .rauheit(ca(0.85, 0.75, 0.9))
            .dichte(ca(700.0, 600.0, 900.0))
            .wasser(0.5)
            .festigkeit(Festigkeit::neu(
                ca(30.0, 20.0, 40.0),
                ca(60.0, 35.0, 85.0),
                ca(7.0, 5.0, 8.6),
                0.06,
            ))
            .klang(holzklang(100.0, 300.0, 0.03))
            .brand(heizt(300.0, 0.25)),
    },
    // Holz der Waldbäume. Dichten aus der Rohdichte: trockene Masse je frischem
    // Volumen mal 1,12. Farben geschätzt. Frische Werte rechnet `feuchte`.
    Eintrag {
        id: StoffId::Galba,
        gruppe: Gruppe::Holz,
        name: "Galba, Santa-Maria-Holz",
        recherche: "wald-mangroven 2.0",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.24, 0.14), ton(0.30, 0.15, 0.08))
            .rauheit(ca(0.6, 0.45, 0.85))
            .dichte(mit(627.0, 560.0, 700.0, Gerechnet(Quelle::Galbaholz)))
            .wasser(0.8)
            .festigkeit(Festigkeit::neu(
                mit(44.8, 36.0, 53.0, Belegt(Quelle::Galbaholz)),
                mit(87.4, 77.0, 97.0, Belegt(Quelle::Galbaholz)),
                mit(10.5, 9.3, 11.7, Belegt(Quelle::Galbaholz)),
                0.1,
            )),
    },
    Eintrag {
        id: StoffId::Weissgummi,
        gruppe: Gruppe::Holz,
        name: "Holz des Weissgummibaums",
        recherche: "wald-mangroven 2.0",
        eigen: Angaben::neu()
            .farben(ton(0.62, 0.52, 0.37), ton(0.48, 0.38, 0.25))
            .rauheit(ca(0.6, 0.45, 0.85))
            .dichte(mit(381.0, 304.0, 481.0, Gerechnet(Quelle::Weissgummiholz)))
            .wasser(1.7)
            .festigkeit(Festigkeit::neu(
                mit(21.2, 17.0, 26.0, Belegt(Quelle::Weissgummiholz)),
                mit(33.1, 26.0, 40.0, Belegt(Quelle::Weissgummiholz)),
                mit(5.1, 4.0, 7.5, Belegt(Quelle::Weissgummiholz)),
                0.1,
            ))
            .klang(holzklang(80.0, 1000.0, 0.015)),
    },
    // Versuche fehlen. Die frische Festigkeit folgt aus der Dichte, der trockene Wert
    // hier ist sie mal der mittleren Zunahme in `feuchte`.
    Eintrag {
        id: StoffId::Drachenblut,
        gruppe: Gruppe::Holz,
        name: "Holz des Drachenblutbaums",
        recherche: "wald-mangroven 2.0",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.44, 0.29), ton(0.42, 0.31, 0.19))
            .rauheit(ca(0.6, 0.45, 0.85))
            .dichte(mit(588.0, 504.0, 672.0, Gerechnet(Quelle::Drachenblutholz)))
            .wasser(1.0)
            .festigkeit(Festigkeit::neu(
                ca(58.0, 40.0, 75.0),
                mit(95.0, 70.0, 120.0, Gerechnet(Quelle::Frischholz)),
                mit(11.8, 9.0, 14.0, Gerechnet(Quelle::Frischholz)),
                0.1,
            )),
    },
    Eintrag {
        id: StoffId::Farnholz,
        gruppe: Gruppe::Holz,
        name: "Stamm des Baumfarns",
        recherche: "wald-mangroven 2.21",
        // Mittel über den Querschnitt. Aussen harte schwarze Faserstränge, innen weiches
        // Mark, das kaum etwas trägt. Die Festigkeit ist geschätzt: Ein ausgewachsener Stamm
        // soll nach zwei bis vier Axthieben fallen.
        eigen: Angaben::neu()
            .muster(Muster::Palmholz)
            .farben(ton(0.44, 0.32, 0.19), ton(0.055, 0.035, 0.022))
            .rauheit(ca(0.8, 0.7, 0.9))
            .dichte(ca(300.0, 200.0, 400.0))
            .wasser(1.5)
            .festigkeit(Festigkeit::neu(
                ca(12.0, 5.0, 22.0),
                ca(45.0, 20.0, 70.0),
                ca(4.0, 1.5, 7.0),
                0.05,
            ))
            .klang(holzklang(80.0, 250.0, 0.05)),
    },
    Eintrag {
        id: StoffId::Laerche,
        gruppe: Gruppe::Holz,
        name: "Lärche",
        recherche: "hoelzer 4.9",
        eigen: Angaben::neu()
            .muster(Muster::Kiefer)
            .farben(ton(0.68, 0.50, 0.32), ton(0.55, 0.32, 0.15))
            .rauheit(ca(0.5, 0.4, 0.85))
            .dichte(mit(575.0, 500.0, 650.0, Belegt(Quelle::Laerche)))
            .wasser(1.0)
            .festigkeit(Festigkeit::neu(
                mit(52.0, 38.0, 62.0, Belegt(Quelle::Laerche)),
                mit(90.0, 65.0, 110.0, Belegt(Quelle::Laerche)),
                mit(11.8, 9.0, 14.0, Belegt(Quelle::Laerche)),
                0.07,
            ))
            .klang(holzklang(250.0, 2000.0, 0.008)),
    },
];
