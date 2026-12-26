//! Zufallszahlen mit fester Folge je Saat.

/// Kleiner Zähler mit nachgeschalteter Mischung. Nicht für Geheimnisse.
#[derive(Clone, Debug)]
pub struct Zufall(u64);

impl Zufall {
    #[must_use]
    pub const fn neu(saat: u64) -> Self {
        Self(saat)
    }

    pub fn zahl(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        crate::pruefsumme::Pruefsumme::von(self.0, &[]).kurz()
    }

    /// Gleichverteilt in `0..n`.
    pub fn unter(&mut self, n: u64) -> u64 {
        ((u128::from(self.zahl()) * u128::from(n)) >> 64) as u64
    }

    /// Gleichverteilt in `[0, 1)`.
    #[expect(clippy::cast_precision_loss)]
    pub fn anteil(&mut self) -> f64 {
        (self.zahl() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Gleichverteilt in `[a, b)`.
    pub fn zwischen(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.anteil()
    }
}
