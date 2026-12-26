//! Module: Verhalten, die ein Stoff sich anhängt.
//!
//! Ein Modul rechnet nichts selbst. Es sagt dem Paket, das das Verhalten rechnet,
//! ob der Stoff mitmacht. Die Zahlen dazu stehen im [`Stoff`](crate::Stoff). Was ein
//! Modul an Zahlen braucht, prüft `Eintrag::fertig` schon beim Übersetzen.
//!
//! Liste und Zuordnung: `docs/recherche/stoffsystem.md`, Entscheid 48.

/// Ein Verhalten. Die ersten vier sagen, wie sich die übliche Form bewegt, davon hat
/// ein Stoff höchstens eines. Beläge haben keines, sie bewegen sich mit dem, worauf
/// sie sitzen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Modul {
    Fest,
    Rieselt,
    Fliesst,
    Biegsam,
    BrichtSproede,
    /// Fest längs der Faser, leicht zu spalten. Nur Holz.
    SpaltetLaengs,
    Reisst,
    SaugtWasser,
    KlebtNass,
    Loescht,
    /// Mit Flamme oder schwelend.
    Brennt,
    Schmilzt,
    GefriertVerdampft,
}

/// Menge von Modulen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Module(u32);

impl Module {
    pub const KEINE: Self = Self(0);

    pub(crate) const fn aus(liste: &[Modul]) -> Self {
        let mut menge = 0;
        let mut i = 0;
        while i < liste.len() {
            menge |= 1 << liste[i] as u32;
            i += 1;
        }
        Self(menge)
    }

    #[must_use]
    pub const fn hat(self, modul: Modul) -> bool {
        self.0 & (1 << modul as u32) != 0
    }

    pub(crate) const fn mit(self, dazu: Self) -> Self {
        Self(self.0 | dazu.0)
    }

    pub(crate) const fn ohne(self, weg: Self) -> Self {
        Self(self.0 & !weg.0)
    }
}
