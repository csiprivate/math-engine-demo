//! Gemeinsame Simulationszeit in ganzen Schritten.

/// Physikschritte pro simulierter Sekunde.
pub const SCHRITTE_PRO_SEKUNDE: u64 = 120;

/// Ein Zeitpunkt der Simulation, gezählt in ganzen Schritten seit Weltbeginn.
///
/// Gezählt wird ganzzahlig, damit sich auch nach langer Spielzeit kein
/// Rundungsfehler ansammelt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Schritt(pub u64);

impl Schritt {
    /// Später nimmt niemand eine Angabe von aussen an. Das sind über
    /// siebzigtausend Jahre Spielzeit.
    pub const SPAETESTER: Self = Self(1 << 48);

    /// Der unmittelbar folgende Schritt.
    #[must_use]
    pub const fn naechster(self) -> Self {
        Self(self.0 + 1)
    }

    /// Der Schritt `n` später.
    #[must_use]
    pub const fn plus(self, n: u64) -> Self {
        Self(self.0 + n)
    }

    /// Schritte seit `frueher`, null wenn `frueher` später liegt.
    #[must_use]
    pub const fn seit(self, frueher: Self) -> u64 {
        self.0.saturating_sub(frueher.0)
    }

    /// Volle Sekunden seit Weltbeginn und die Schritte in der angebrochenen Sekunde.
    #[must_use]
    pub const fn sekunden_und_rest(self) -> (u64, u64) {
        (self.0 / SCHRITTE_PRO_SEKUNDE, self.0 % SCHRITTE_PRO_SEKUNDE)
    }
}

