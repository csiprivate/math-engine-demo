//! Eine Nässefunktion für alle Stoffe. `stoff_nass` in `grund.wgsl` rechnet
//! dasselbe.
//!
//! `saettigung` meint die Poren der obersten Schicht, 0 bis 1. Der freie
//! Wasserfilm mit seinem Glanz steht getrennt davon im Bildpuffer.

/// Wie eine Oberfläche durch Wasser in den Poren dunkler wird.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Naesse {
    /// Glas, Metall, Glasur, Pech: Farbe bleibt, nur der Film glänzt.
    Dicht,
    /// Stein, Sand, Putz: Licht läuft im nassen Korn mehrfach um. Der Wert ist
    /// der Anteil, der an der Grenze zurückgeworfen wird. Mit 0,47 wie `nassfarbe`
    /// im Sand.
    Poren(f32),
    /// Holz, Tuch, Leder, Rost: Potenz `1 + wert · saettigung` je Kanal. Dunkles
    /// und Blaues verliert am meisten.
    Faser(f32),
    /// Moos und Blätter: fester Faktor je Kanal bei voller Nässe.
    Faktor([f32; 3]),
}

impl Naesse {
    #[must_use]
    pub fn farbe(self, trocken: [f32; 3], saettigung: f32) -> [f32; 3] {
        let s = saettigung.clamp(0.0, 1.0);
        match self {
            Self::Dicht => trocken,
            Self::Poren(p) => {
                trocken.map(|a| (1.0 - 0.02 * s) * (1.0 - p * s) * a / (1.0 - p * s * a))
            }
            Self::Faser(k) => trocken.map(|a| a.powf(1.0 + k * s)),
            Self::Faktor(f) => std::array::from_fn(|i| trocken[i] * (1.0 + (f[i] - 1.0) * s)),
        }
    }

    /// xyz Werte, w Nummer der Art wie in `grund.wgsl`.
    pub(crate) const fn daten(self) -> [f32; 4] {
        match self {
            Self::Dicht => [0.0; 4],
            Self::Poren(p) => [p, 0.0, 0.0, 1.0],
            Self::Faser(k) => [k, 0.0, 0.0, 2.0],
            Self::Faktor([r, g, b]) => [r, g, b, 3.0],
        }
    }
}
