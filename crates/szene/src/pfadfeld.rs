//! Ausgetretene Pfade in Zellen von 25 cm rund um das Auge, im Raster des
//! [`crate::brandfeld`]. Das Spiel schreibt, Wiese und Boden lesen `pfad_bei` in
//! `pfadfeld.wgsl`.

use glam::Vec2;
use grafik::Geraet;

use crate::brandfeld::Weltraster;

pub struct Pfadfeld(pub(crate) Weltraster);

impl Pfadfeld {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        Self(Weltraster::neu(g, "Pfade"))
    }

    /// Setzt, wie sehr eine Zelle niedergetreten und kahl gerieben ist, je 0 bis 1, und die
    /// Gehrichtung, höchstens 1 lang.
    pub fn setzen(&mut self, zelle: [i32; 2], [platt, kahl]: [f32; 2], richtung: Vec2) {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let anteil = |w: f32| (w.clamp(0.0, 1.0) * 255.0).round() as u8;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let hin = |w: f32| (128.0 + 127.0 * w.clamp(-1.0, 1.0)).round() as u8;
        let werte = [
            anteil(platt),
            anteil(kahl),
            hin(richtung.x),
            hin(richtung.y),
        ];
        self.0.setzen(zelle, werte);
    }

    /// Vergisst alles, bevor das Feld an einem anderen Ort neu gefüllt wird.
    pub fn leeren(&mut self) {
        self.0.leeren();
    }

    /// Bringt Geändertes auf die Karte, einmal je Bild.
    pub fn hochladen(&mut self, g: &Geraet) {
        self.0.hochladen(g);
    }
}
