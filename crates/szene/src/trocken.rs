//! Wie trocken Pflanzen und totes Holz sind, von nass bis Dürre.
//!
//! Ein Wert für die ganze Gegend, er steht für die Wochen davor. Was der Regen gerade
//! auf die Oberfläche bringt, kommt aus [`crate::regen`] dazu. Wer Schritte rechnet,
//! fragt `szene.regen.trockenheit(nr)`, Shader lesen `bild.boden.x`.

/// Was trocknen kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pflanzenstoff {
    /// Abgestorbene Halme, noch am Horst oder lose.
    Halme,
    /// Laub und Nadeln am Boden, die oberste Lage.
    Streu,
    /// Tote Zweige bis rund 1 cm.
    Reisig,
    /// Totes Holz ab Armdicke, trocknet am langsamsten.
    Totholz,
    /// Blätter an lebenden Pflanzen.
    Laub,
}

/// 0 nach Wochen im Regen, [`Self::GEWOEHNLICH`] im üblichen Passatwetter, 1 Dürre.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Trockenheit(pub f64);

impl Default for Trockenheit {
    fn default() -> Self {
        Self::GEWOEHNLICH
    }
}

impl Trockenheit {
    pub const GEWOEHNLICH: Self = Self(0.5);

    /// Wasser je trockener Masse. `nass` sagt, wie viel vom freien Wasser an der
    /// Oberfläche der Stoff aufgesogen hat, von 0 bis 1.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn feuchte(self, stoff: Pflanzenstoff, nass: f32) -> f32 {
        // Nass, gewöhnlich, Dürre und vollgesogen. Halme und Reisig gewöhnlich wie im
        // Feuer bisher, der Rest geschätzt nach docs/recherche/feuer-ausbreitung.md.
        let [feucht, sonst, duerr, voll] = match stoff {
            Pflanzenstoff::Halme => [0.35, 0.08, 0.04, 0.68],
            Pflanzenstoff::Streu => [0.90, 0.20, 0.06, 1.80],
            Pflanzenstoff::Reisig => [0.30, 0.08, 0.04, 0.70],
            Pflanzenstoff::Totholz => [0.45, 0.20, 0.08, 0.80],
            // Lebendes Laub regelt sein Wasser selbst.
            Pflanzenstoff::Laub => [1.80, 1.30, 0.65, 1.80],
        };
        let t = self.0.clamp(0.0, 1.0) as f32;
        let ruhe = if t < 0.5 {
            sonst + (feucht - sonst) * (1.0 - 2.0 * t)
        } else {
            sonst + (duerr - sonst) * (2.0 * t - 1.0)
        };
        if stoff == Pflanzenstoff::Laub {
            return ruhe;
        }
        ruhe + (voll - ruhe) * nass.clamp(0.0, 1.0)
    }
}
