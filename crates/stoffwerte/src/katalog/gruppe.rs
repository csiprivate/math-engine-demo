//! Gruppen: fertige Pakete aus Modulen und Startwerten.
//!
//! Eine Gruppe nennt nur, was mehr als die Hälfte ihrer Stoffe teilt, dazu ein
//! gewöhnliches Muster und bei Holz einen gewöhnlichen Klang. Alles andere muss jeder
//! Stoff selbst nennen, sonst übersetzt der Katalog nicht.

use super::P;
use crate::{
    Beleg::Belegt,
    Griffart,
    Modul::{
        Biegsam, Brennt, BrichtSproede, Fest, Fliesst, KlebtNass, Reisst, Rieselt, SaugtWasser,
        Schmilzt, SpaltetLaengs,
    },
    Naesse, Quelle,
    eintrag::Angaben,
    stoff::{Brand, Feuer, Klang, Klangart::Belag, Muster},
    wert::{ca, mit},
};

/// Zuordnung nach `docs/recherche/stoffsystem.md`. Neun Einträge fallen dort später als
/// eigene Stoffe weg. Bis dahin stehen sie bei der Gruppe, die am besten passt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gruppe {
    GesteinDicht,
    GesteinPoroes,
    /// Koralle, Schalen und Kalkkrusten.
    Kalkskelett,
    Erde,
    /// Humus und Streu.
    ErdeBrennbar,
    /// Ab einigen Millimetern Korn, das nass nicht mehr klebt.
    GrobesLoses,
    Holz,
    Rinde,
    Kohle,
    Blatt,
    /// Seil, Tuch und Leder.
    Faser,
    Metall,
    Gusseisen,
    /// Glas und dicht gebrannte Keramik.
    GebranntDicht,
    GebranntPoroes,
    /// Mörtel, Putz und Lehm, vorläufig auch Mauern aus Naturstein.
    Moertel,
    Teer,
    /// Beläge sind Schichten auf einem anderen Stoff.
    BelagWaechst,
    BelagSaugt,
    BelagDicht,
}

impl Gruppe {
    pub(crate) const fn vorlage(self) -> Angaben {
        let a = Angaben::neu();
        match self {
            Self::GesteinDicht => a
                .module(&[Fest, BrichtSproede])
                .muster(Muster::Koernig)
                .naesse(P)
                .brand(Brand::NIE)
                .griff(Griffart::Stein),
            Self::GesteinPoroes => a
                .module(&[Fest, BrichtSproede, SaugtWasser])
                .muster(Muster::Koernig)
                .naesse(P)
                .brand(Brand::NIE)
                .griff(Griffart::Stein),
            // Lebendes Gewebe ist schon nass, seine Farbe bleibt.
            Self::Kalkskelett => a
                .module(&[Fest, BrichtSproede])
                .muster(Muster::Koernig)
                .naesse(Naesse::Dicht)
                .stoffdichte(2930.0)
                .brand(Brand::KALK),
            Self::Erde => a
                .module(&[Rieselt, KlebtNass, SaugtWasser])
                .muster(Muster::Koernig)
                .naesse(P)
                .brand(Brand::NIE),
            Self::ErdeBrennbar => a
                .module(&[Rieselt, KlebtNass, SaugtWasser, Brennt])
                .muster(Muster::Koernig),
            Self::GrobesLoses => a.module(&[Rieselt]).muster(Muster::Koernig).naesse(P),
            Self::Holz => a
                .module(&[Fest, SpaltetLaengs, SaugtWasser, Brennt])
                .muster(Muster::Tropenholz)
                // Volle Tränkung nach der Messung an Eiche.
                .naesse(Naesse::Faser(0.7))
                .stoffdichte(1500.0)
                .klang(super::holz::holzklang(80.0, 1500.0, 0.01))
                .brand(Brand::mit(
                    Feuer::Brennt,
                    300.0,
                    mit(17.5, 15.0, 20.0, Belegt(Quelle::Holzbrand)),
                    0.25,
                ))
                .griff(Griffart::Holz),
            Self::Rinde => a
                .module(&[Fest, BrichtSproede, SaugtWasser, Brennt])
                .muster(Muster::RindeGlatt)
                .naesse(Naesse::Faktor([0.52, 0.52, 0.52]))
                .stoffdichte(1500.0)
                .wasser(0.8)
                .klang(Klang::neu(
                    Belag,
                    [1000.0, 5000.0],
                    ca(0.08, 0.05, 0.15),
                    1.5,
                )),
            Self::Kohle => a
                .module(&[Fest, BrichtSproede, SaugtWasser, Brennt])
                .muster(Muster::Koernig),
            Self::Blatt => a
                .module(&[Biegsam, Reisst, SaugtWasser, Brennt])
                .muster(Muster::Koernig)
                .naesse(Naesse::Dicht)
                .stoffdichte(1500.0)
                .wasser(0.1),
            Self::Faser => a.module(&[Biegsam, Reisst, SaugtWasser, Brennt]),
            Self::Metall => a
                .module(&[Fest, Schmilzt])
                .naesse(Naesse::Dicht)
                .wasser(0.0),
            Self::Gusseisen => a
                .module(&[Fest, BrichtSproede, Schmilzt])
                .muster(Muster::Gusseisen)
                .naesse(Naesse::Dicht)
                .wasser(0.0),
            Self::GebranntDicht => a
                .module(&[Fest, BrichtSproede, Schmilzt])
                .muster(Muster::Koernig)
                .naesse(Naesse::Dicht)
                .brand(GEBRANNT),
            Self::GebranntPoroes => a
                .module(&[Fest, BrichtSproede, SaugtWasser, Schmilzt])
                .muster(Muster::Koernig)
                .naesse(P)
                .stoffdichte(2650.0)
                .wasser(0.12)
                .brand(GEBRANNT),
            Self::Moertel => a
                .module(&[Fest, BrichtSproede, SaugtWasser])
                .muster(Muster::Moertel)
                .naesse(P)
                .brand(Brand::KALK),
            Self::Teer => a
                .module(&[Fliesst, Schmilzt, Brennt])
                .muster(Muster::Koernig)
                .naesse(Naesse::Dicht)
                .wasser(0.0),
            Self::BelagWaechst => a
                .module(&[SaugtWasser, Brennt])
                .muster(Muster::Koernig)
                .stoffdichte(1500.0)
                .wasser(0.4)
                .klang(super::pflanze::belag())
                .brand(Brand::mit(Feuer::Schwelt, 280.0, ca(14.0, 8.0, 18.0), 0.2)),
            Self::BelagSaugt => a
                .module(&[SaugtWasser])
                .muster(Muster::Koernig)
                .brand(Brand::NIE),
            Self::BelagDicht => a.brand(Brand::NIE),
        }
    }
}

/// Gebrannter Ton verträgt Glut, wird erst weit darüber weich.
const GEBRANNT: Brand = Brand::ohne(Feuer::Schmilzt, 1100.0);
