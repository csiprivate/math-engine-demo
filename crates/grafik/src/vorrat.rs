//! Wie viel Speicher der Karte noch zu haben ist, und was geschieht, wenn er nicht reicht.
//!
//! wgpu meldet einen Puffer oder eine Textur ohne Platz als «Out of Memory», die Karte lebt
//! danach weiter. Ohne Abnehmer bräche es das Programm mit einem Text ab, den kein Spieler
//! versteht. Hier wird daraus ein Grund, den das Spiel nennen kann.

use crate::ausfall;

/// Setzt eine Grenze in Prozent des Budgets, ab der die Karte nichts mehr hergibt. Nur für
/// Prüfungen: So fehlt Speicher, ohne dass ihn jemand füllt.
const PROBE: &str = "KARTE_BUDGET_PROZENT";

/// Stand des grössten Speichers der Karte in Bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Was dieses Programm belegt.
    pub belegt: u64,
    /// Was es nach Windows belegen soll. Brauchen andere mehr, sinkt es.
    pub erlaubt: u64,
}

impl Budget {
    /// Fragt den Treiber nach dem zuletzt geöffneten Gerät. `None`, wenn er es nicht weiss.
    #[must_use]
    pub fn fragen() -> Option<Self> {
        let [belegt, erlaubt] = wgpu::hal::vulkan::memory_budget()?;
        Some(Self { belegt, erlaubt })
    }
}

impl std::fmt::Display for Budget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} von {} MiB", self.belegt >> 20, self.erlaubt >> 20)
    }
}

fn prozent(text: Option<&str>) -> Option<u8> {
    text?.parse().ok().filter(|p| *p <= 100)
}

/// Für jede Instanz von wgpu, siehe [`PROBE`]. Im Spiel ohne Grenze.
#[must_use]
pub fn grenzen() -> wgpu::MemoryBudgetThresholds {
    wgpu::MemoryBudgetThresholds {
        for_resource_creation: prozent(std::env::var(PROBE).ok().as_deref()),
        for_device_loss: None,
    }
}

/// Nimmt Fehler von wgpu entgegen, die sonst niemand abholt. Jeder bricht ab, denn was fehlt,
/// braucht der nächste Schritt. Bei vollem Speicher steht der Grund vorher in [`ausfall`].
pub(crate) fn abnehmer(fehler: &wgpu::Error) {
    if matches!(fehler, wgpu::Error::OutOfMemory { .. }) {
        let budget = Budget::fragen().map_or("unbekannt".into(), |b| b.to_string());
        ausfall::speicher_voll(&format!("belegt sind {budget}, {fehler}"));
    }
    // Ein zweiter Abbruch beim Aufräumen nach dem ersten beendete das Programm sofort, ohne
    // Sicherung und Meldung.
    if std::thread::panicking() {
        return;
    }
    panic!("wgpu: {fehler}");
}
