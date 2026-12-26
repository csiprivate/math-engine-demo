//! Schmale Schicht über der Grafikschnittstelle.
//!
//! Vorläufig steckt wgpu mit Vulkan dahinter (Renderingplan § 40). Die
//! Bausteine der Engine erzeugen Geräte, Texturen, Durchläufe und Messungen
//! über dieses Paket und nicht direkt.

#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "Prüfung"))]

pub mod abbild;
pub mod abgabe;
pub mod ankunft;
pub mod ausfall;
pub mod bild;
pub mod bindung;
pub mod budget;
pub mod durchlauf;
pub mod geraet;
pub mod gleichlauf;
pub mod kartenweg;
mod ladeband;
pub mod lager;
pub mod messung;
pub mod spaeter;
pub mod sperre;
pub mod start;
pub mod teile;
pub mod textur;
pub mod verbleib;
pub mod vorrat;
pub mod zaehler;
pub mod zurueck;

pub use bindung::Art;
pub use durchlauf::{Rechnung, Vollbild};
pub use geraet::Geraet;
pub use messung::GpuMessung;
pub use spaeter::{Rechenpipeline, Zeichenpipeline};
pub use wgpu;
pub use zaehler::{Zaehlart, Zaehlung};
pub use zurueck::Rueckleser;
