//! Beschreibung der gemeinsamen Bindungen ohne ihren Inhalt.
//!
//! Ein Shader braucht zum Übersetzen nur, was an welchem Platz liegt. Mit dem [`Aufbau`]
//! entstehen Pipelines schon, während die Felder der Szene noch rechnen.

use grafik::{Geraet, wgpu::BindGroupLayout};

/// Die Gruppen, die sich alle Shader teilen. Zu [`crate::Szene`] passen sie auch dann,
/// wenn sie vor ihr entstanden sind: Gleich beschriebene Layouts gelten als dasselbe.
#[derive(Clone)]
pub struct Aufbau {
    /// Gruppe 0, siehe [`crate::Szene::bild_layout`].
    pub bild: BindGroupLayout,
    /// Meist Gruppe 1, siehe [`crate::Felder::layout`].
    pub felder: BindGroupLayout,
    /// Siehe [`crate::LichtBindung::layout`].
    pub licht: BindGroupLayout,
}

impl Aufbau {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        Self {
            bild: crate::bild_layout(g),
            felder: crate::felder::layout(g),
            licht: crate::licht::layout(g),
        }
    }
}
