//! Platzhalter für die Warteschlange der Entwicklungsrechner. Hier darf jedes Programm die
//! Grafikkarte sofort öffnen.

pub(crate) fn angelaufen() {}

pub(crate) fn ergebnis() {}

pub(crate) struct Platz;

impl Platz {
    #[expect(clippy::unnecessary_wraps)]
    pub(crate) fn nehmen() -> Result<Option<Self>, String> {
        Ok(None)
    }
}
