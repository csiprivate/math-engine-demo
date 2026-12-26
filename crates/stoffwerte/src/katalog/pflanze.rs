//! Blätter, Halme und Bewuchs. Artwerte einzelner Pflanzen gehören ins Spiel.

use super::{Gruppe, P};
use crate::{
    Beleg::Belegt,
    Naesse, Quelle, StoffId,
    eintrag::{Angaben, Eintrag},
    stoff::{
        Brand, Festigkeit, Feuer, Klang,
        Klangart::{Belag, Fasern},
        Muster,
    },
    wert::{Wert, ca, mit, ton},
};

const fn rascheln(von: f32, bis: f32, nass: f32) -> Klang {
    Klang::neu(Fasern, [von, bis], ca(0.4, 0.2, 0.7), nass)
}

pub(super) const fn belag() -> Klang {
    Klang::neu(Belag, [150.0, 1000.0], ca(0.7, 0.4, 1.0), 1.2)
}

/// Frisches Grün brennt erst, wenn fremde Wärme es getrocknet hat.
const fn gruen(feuchte: f32) -> Brand {
    const WIE_HOLZ: Wert = ca(18.0, 15.0, 21.0);
    Brand::mit(Feuer::Brennt, 280.0, WIE_HOLZ, feuchte)
}

pub(super) const STOFFE: &[Eintrag] = &[
    Eintrag {
        id: StoffId::Laubblatt,
        gruppe: Gruppe::Blatt,
        name: "Laubblatt, Oberseite in der Sonne",
        recherche: "wald-mangroven 2.8",
        eigen: Angaben::neu()
            .farben(ton(0.035, 0.075, 0.025), ton(0.070, 0.115, 0.055))
            .rauheit(ca(0.4, 0.3, 0.5))
            .durch(0.2, [0.030, 0.095, 0.012])
            .dichte(ca(800.0, 600.0, 1000.0))
            .wasser(0.05)
            .klang(rascheln(1000.0, 4000.0, 1.3))
            .brand(gruen(0.25)),
    },
    Eintrag {
        id: StoffId::Palmwedel,
        gruppe: Gruppe::Blatt,
        name: "Palmwedel, Oberseite frisch",
        recherche: "palmen-strandbaeume 2.1",
        eigen: Angaben::neu()
            .farben(ton(0.06, 0.13, 0.025), ton(0.10, 0.16, 0.06))
            .naesse(Naesse::Faktor([0.83, 0.85, 0.8]))
            .rauheit(ca(0.35, 0.3, 0.55))
            .durch(0.25, [0.10, 0.20, 0.02])
            .dichte(ca(800.0, 600.0, 1000.0))
            .wasser(0.05)
            .klang(rascheln(2000.0, 8000.0, 1.3))
            .brand(gruen(0.25)),
    },
    Eintrag {
        id: StoffId::Palmstroh,
        gruppe: Gruppe::Blatt,
        name: "Palmstroh, Deckung nach Wochen",
        recherche: "bauwerke 2.7",
        eigen: Angaben::neu()
            .muster(Muster::Palmdach)
            .farben(ton(0.45, 0.33, 0.15), ton(0.20, 0.17, 0.13))
            .naesse(P)
            .rauheit(ca(0.6, 0.45, 0.9))
            .durch(0.2, [0.18, 0.12, 0.05])
            .dichte(ca(400.0, 300.0, 600.0))
            .wasser(1.5)
            .klang(rascheln(2000.0, 8000.0, 3.0))
            .brand(gruen(0.25)),
    },
    Eintrag {
        id: StoffId::Strandhafer,
        gruppe: Gruppe::Blatt,
        name: "Strandhafer, grünes Blatt",
        recherche: "gras-moos-boden 2.1",
        eigen: Angaben::neu()
            .farben(ton(0.09, 0.13, 0.06), ton(0.42, 0.33, 0.19))
            .rauheit(ca(0.35, 0.3, 0.75))
            .dichte(ca(700.0, 350.0, 800.0))
            .festigkeit(Festigkeit::neu(
                ca(5.0, 2.0, 10.0),
                ca(15.0, 5.0, 30.0),
                mit(1.2, 0.7, 1.8, Belegt(Quelle::Strandhafer)),
                0.1,
            ))
            .klang(rascheln(2000.0, 8000.0, 1.5))
            .brand(gruen(0.24)),
    },
    Eintrag {
        id: StoffId::Savannengras,
        gruppe: Gruppe::Blatt,
        name: "Savannengras, Trockenzeit",
        recherche: "gras-moos-boden 2.4",
        eigen: Angaben::neu()
            .farben(ton(0.45, 0.33, 0.16), ton(0.10, 0.17, 0.05))
            .naesse(Naesse::Faktor([0.6, 0.6, 0.55]))
            .rauheit(ca(0.6, 0.45, 0.75))
            .durch(0.15, [0.12, 0.08, 0.03])
            .dichte(ca(350.0, 250.0, 500.0))
            .wasser(1.0)
            .festigkeit(Festigkeit::neu(
                ca(5.0, 2.0, 10.0),
                ca(20.0, 8.0, 40.0),
                ca(3.5, 2.0, 5.0),
                0.1,
            ))
            .klang(rascheln(1000.0, 6000.0, 2.5))
            .brand(gruen(0.24)),
    },
    Eintrag {
        id: StoffId::Farnwedel,
        gruppe: Gruppe::Blatt,
        name: "Farnwedel, frisch",
        recherche: "gras-moos-boden 2.8",
        eigen: Angaben::neu()
            .farben(ton(0.08, 0.16, 0.03), ton(0.18, 0.26, 0.05))
            .rauheit(ca(0.45, 0.35, 0.6))
            .durch(0.15, [0.09, 0.20, 0.03])
            .dichte(ca(700.0, 500.0, 900.0))
            .klang(rascheln(1000.0, 5000.0, 1.5))
            .brand(gruen(0.25)),
    },
    Eintrag {
        id: StoffId::Moos,
        gruppe: Gruppe::BelagWaechst,
        name: "Laubmoos, Teppich",
        recherche: "gras-moos-boden 2.10",
        eigen: Angaben::neu()
            // Nass grüner statt nur dunkler: 0,06 0,13 0,02.
            .farben(ton(0.16, 0.17, 0.06), ton(0.45, 0.50, 0.36))
            .naesse(Naesse::Faktor([0.375, 0.765, 0.333]))
            .rauheit(ca(0.9, 0.8, 1.0))
            .durch(1.0, [0.05, 0.12, 0.02])
            // Belegt sind 300 bis 700 % Wasser je Trockenmasse.
            .dichte(ca(40.0, 20.0, 60.0))
            .wasser(5.0)
            .brand(Brand::mit(Feuer::Schwelt, 250.0, ca(17.0, 13.0, 20.0), 0.3)),
    },
    Eintrag {
        id: StoffId::FlechteHell,
        gruppe: Gruppe::BelagWaechst,
        name: "Krustenflechte, grau",
        recherche: "gras-moos-boden 2.12",
        eigen: Angaben::neu()
            .farben(ton(0.42, 0.43, 0.38), ton(0.30, 0.36, 0.26))
            .naesse(Naesse::Faktor([0.50, 0.58, 0.50]))
            .rauheit(ca(0.85, 0.75, 0.95))
            .dichte(ca(800.0, 500.0, 1200.0)),
    },
    Eintrag {
        id: StoffId::FlechteOrange,
        gruppe: Gruppe::BelagWaechst,
        name: "Krustenflechte, orange",
        recherche: "gras-moos-boden 2.12",
        eigen: Angaben::neu()
            .farben(ton(0.55, 0.18, 0.02), ton(0.45, 0.18, 0.03))
            .naesse(Naesse::Faktor([0.55, 0.6, 0.5]))
            .rauheit(ca(0.85, 0.75, 0.95))
            .dichte(ca(800.0, 500.0, 1200.0)),
    },
    Eintrag {
        id: StoffId::SchwarzeKruste,
        gruppe: Gruppe::BelagSaugt,
        name: "Schwarze Kruste aus Blaualgen",
        recherche: "bauwerke 2.17",
        eigen: Angaben::neu()
            .farben(ton(0.06, 0.06, 0.05), ton(0.02, 0.02, 0.02))
            .naesse(P)
            .rauheit(ca(0.9, 0.8, 0.95))
            .dichte(ca(900.0, 600.0, 1200.0))
            .stoffdichte(1500.0)
            .wasser(0.4)
            .klang(belag()),
    },
];
