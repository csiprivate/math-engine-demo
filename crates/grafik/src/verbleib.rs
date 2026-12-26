//! Was aus einem Puffer oder Feld wird, wenn das Spiel endet.
//!
//! Jedes Paket führt eine Liste [`Angabe`]n über alles, was es auf der Karte anlegt.
//! [`Merkliste::ohne_angabe`] nennt, was darin fehlt, und die Prüfung `ohne_karte`
//! in `spiel` scheitert daran. So kann niemand Bleibendes anlegen und das Speichern
//! vergessen.

use crate::abbild::Merkliste;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verbleib {
    /// Steht im Spielstand, unter dieser Kennung.
    Bleibt(u16),
    /// Entsteht nach dem Laden neu, mit Angabe woraus.
    Folgt(&'static str),
    /// Darf verloren gehen, mit Grund.
    Vergeht(&'static str),
    /// Müsste bleiben und ist noch nicht angeschlossen. Nennt, wer das übernimmt.
    Offen(&'static str),
}

/// Namen wie bei [`crate::Geraet::speicher`] und [`crate::textur::Textur::feld`].
pub type Angabe = (&'static [&'static str], Verbleib);

/// Der Name aus «Bereich/Name/Nummer».
fn name(stueck: &str) -> &str {
    let ohne_bereich = stueck.split_once('/').map_or(stueck, |t| t.1);
    ohne_bereich.rsplit_once('/').map_or(ohne_bereich, |t| t.0)
}

impl Merkliste {
    /// Alle Stücke, zu denen keine Liste etwas sagt.
    #[must_use]
    pub fn ohne_angabe(&self, listen: &[&[Angabe]]) -> Vec<String> {
        self.namen()
            .filter(|n| self::verbleib(n, listen).is_none())
            .map(str::to_owned)
            .collect()
    }
}

/// Was die Listen über ein Stück der [`Merkliste`] sagen.
#[must_use]
pub fn verbleib(stueck: &str, listen: &[&[Angabe]]) -> Option<Verbleib> {
    let gesucht = name(stueck);
    listen
        .iter()
        .flat_map(|l| l.iter())
        .find(|(namen, _)| namen.contains(&gesucht))
        .map(|a| a.1)
}
