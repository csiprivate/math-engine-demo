//! Was ein Baustein für einen Spielstand hergeben und zurücknehmen kann.
//!
//! Nur die Schnittstelle. Das Schreiben auf den Datenträger gehört zum Spiel und liegt
//! nicht in diesem Projekt.

#![allow(dead_code, reason = "die Gegenseite, das Speichern, fehlt hier")]

pub mod bewahrt;
pub mod kacheln;
mod quelle;
mod stand;

pub use bewahrt::{Bewahrt, Blockart};
pub use kacheln::Kachelstuecke;
pub use quelle::{Maske, Quelle};
pub use stand::{Block, Geladen, Stueck};
