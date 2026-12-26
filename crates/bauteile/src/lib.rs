//! Bauteile aus Form und Stoff, für Konstruktionen jeder Art.
//!
//! [`teil`] beschreibt Balken, Planken, Rohre und Platten als Stränge aus
//! Querschnitten samt ihren Verbindungen. [`netz`] liefert daraus Volumen,
//! Schwerpunkt und Trägheit, [`tragkraft`] die Grenzen bis zum Bruch,
//! [`abstand`] die Kollisionsform, [`weich`] freies Seil und Tuch. Das Paket braucht weder Fenster noch Grafikkarte.

pub mod abstand;
pub mod gewebe;
pub mod mathe;
pub mod netz;
pub mod teil;
pub mod tragkraft;
pub mod weich;
