//! Lichter, die mit dem Bild kommen und gehen: Flammen, Glut, Laternen.

use glam::Vec3;

/// Eine Quelle zum Zeitpunkt des Bilds. Flackern steckt schon in Ort und Stärke.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lichtquelle {
    /// Bleibt über die Bilder gleich, solange es dieselbe Quelle ist.
    pub kennung: u64,
    /// Schwerpunkt der leuchtenden Fläche in m.
    pub ort: Vec3,
    /// Lichtstärke je Farbkanal in cd, nach allen Seiten gleich.
    pub staerke: Vec3,
    /// Halbmesser der leuchtenden Fläche in m, für Halbschatten und Glanz.
    pub halbmesser: f32,
}

impl Lichtquelle {
    /// Hell gesehene Lichtstärke in cd.
    #[must_use]
    pub fn candela(&self) -> f32 {
        self.staerke.dot(Vec3::new(0.2126, 0.7152, 0.0722))
    }

    /// Ab dieser Entfernung in m gibt sie weniger als `lux`.
    #[must_use]
    pub fn reichweite(&self, lux: f32) -> f32 {
        (self.candela() / lux.max(1e-6)).max(0.0).sqrt()
    }
}
