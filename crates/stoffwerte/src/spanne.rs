//! Höhenspanne der Muster: was darin Mulde ist und was Grat.
//!
//! `stoff_film` braucht sie, damit Wasser zuerst in den Mulden steht. Gemessen am
//! 23. Dezember 2026 mit `schau form=hoehe` auf 0,5 m, Alter 0,2 und 0,7: 5 und 95 %
//! aller Höhen. Wer ein Muster in der Höhe ändert, misst neu.

use crate::Muster;

impl Muster {
    /// Tiefe und hohe Lage in mm.
    #[must_use]
    pub const fn spanne_mm(self) -> [f32; 2] {
        match self {
            Self::Koernig => [-0.12, 0.33],
            Self::Eiche | Self::Kiefer | Self::Grauholz => [-0.03, 0.01],
            Self::Tropenholz | Self::Treibholz => [-0.08, 0.07],
            Self::Palmholz => [0.0, 0.48],
            Self::BorkeRippen => [-13.0, 6.5],
            Self::BorkePlatten => [-4.6, 7.0],
            Self::RindeGlatt => [-0.35, 0.42],
            Self::Palmstamm => [-2.4, 0.35],
            Self::Korallenkalk => [0.2, 13.7],
            Self::Stricklava => [0.4, 41.4],
            Self::Blasenstein => [-1.7, 0.5],
            Self::Putz => [-10.3, 0.1],
            Self::Moertel => [-0.44, 0.38],
            Self::Eisen => [0.11, 1.5],
            Self::Gusseisen => [-0.25, 0.90],
            Self::Kupfer => [0.06, 0.35],
            Self::Bronze => [-0.02, 0.26],
            Self::Rost => [0.07, 0.59],
            Self::Gruenspan => [0.11, 0.53],
            Self::Segeltuch => [-4.4, 4.1],
            Self::Leder => [-0.41, 0.29],
            Self::Palmdach => [-1.7, 1.9],
            Self::Ziegel => [-1.7, 0.61],
            Self::Ziegelmauer => [-8.2, 2.5],
            Self::Korallenmauer => [-8.6, 7.2],
            Self::Quadermauer => [-5.9, 2.7],
            Self::Granit => [-0.15, 0.53],
            Self::Basalt => [-0.2, 38.6],
            Self::Humus => [-4.3, 3.3],
            Self::Tropenboden => [-1.8, 8.4],
            Self::Laubstreu => [-6.4, 4.3],
            Self::Kiesel => [0.2, 3.2],
            Self::Pyrit => [-0.74, 0.91],
            // Sand hält sein Wasser in den Poren. Tauwerk hat keinen eigenen Boden.
            Self::Korallensand | Self::Vulkansand | Self::Muschelgrus | Self::Tauwerk => [0.0, 0.0],
        }
    }
}
