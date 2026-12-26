//! Nässe, die der Regen überall gleich verteilt.
//!
//! Regen trifft das ganze Gebiet. Stünde seine Nässe in den Feldern, wären alle
//! Kacheln wach und jede davon wäre im Spielstand geändert. Sie steht darum je
//! Klasse von Stoffen als gemeinsamer Wert da. Jeder Leser nimmt den grösseren
//! Wert aus diesem und der örtlichen Nässe.
//!
//! Shader lesen `regen_nass(klasse, normale)` aus `regen.wgsl`. Wer Schritte
//! rechnet, fragt [`Verlauf::bei`] mit der Nummer des Schritts.

use crate::trocken::Trockenheit;
use glam::Vec4;
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};

/// Klassen von Stoffen nach ihrem Umgang mit Wasser. Die Nummern stehen auch in
/// `regen.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Klasse {
    Sand,
    Erde,
    /// Waldboden und Moos
    Humus,
    /// Dichter Stein
    Fels,
    /// Blasige Lava, Kalk, Sandstein
    Poroes,
    Holz,
    /// Segel, Tauwerk, Leder
    Tuch,
    Laub,
    /// Metall, Glas, Teer: nur der Film
    Dicht,
}

pub const KLASSEN: usize = 9;

/// Je Klasse x Sättigung der obersten Schicht, y Deckkraft des freien Films,
/// beide 0 bis 1, z Anteil unter Pfützen, w deren Tiefe in m.
pub type Naesse = [Vec4; KLASSEN];

/// Was der Regen in einer Sekunde ausmacht.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sekunde {
    /// Nässe am Ende der vorigen Sekunde. Von dort gleitet sie in dieser zu `nass`, sonst
    /// spränge jede nasse Fläche im Sekundentakt.
    pub davor: Naesse,
    pub nass: Naesse,
    /// [`Trockenheit`] zu denselben beiden Zeiten.
    pub trocken: [f64; 2],
    /// Regen seit Beginn und Wasser im obersten Millimeter, beides in mm, ebenso.
    pub oben: [[f64; 2]; 2],
    /// So weit glättet der Regen losen Sand in dieser Sekunde, in m².
    pub glaettung: f64,
}

/// Nässe für kommende Schritte. Sie entsteht einmal je Sekunde und hängt nur an der Nummer
/// des Schritts, nicht daran, wie viele in einem Paket stehen.
#[derive(Clone, Debug, Default)]
pub struct Verlauf {
    /// Sekunde des ersten Eintrags.
    ab: u64,
    werte: Vec<Sekunde>,
}

impl Verlauf {
    /// Ersetzt den Verlauf, `werte[0]` gilt in der Sekunde `ab`.
    pub fn setzen(&mut self, ab: u64, werte: Vec<Sekunde>) {
        (self.ab, self.werte) = (ab, werte);
    }

    #[must_use]
    pub fn leer(&self) -> bool {
        self.werte.is_empty()
    }

    /// Nässe im Schritt `nr`. Ausserhalb gilt der nächste bekannte Wert, ohne
    /// Wetter ist alles trocken.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn bei(&self, nr: Schritt) -> Naesse {
        let Sekunde { davor, nass, .. } = self.sekunde(nr);
        let teil = self.teil(nr);
        if teil >= 1.0 {
            return nass;
        }
        std::array::from_fn(|k| davor[k].lerp(nass[k], teil as f32))
    }

    /// Wie weit die Sekunde vergangen ist. Nach der letzten bekannten 1.
    #[expect(clippy::cast_precision_loss)]
    fn teil(&self, nr: Schritt) -> f64 {
        let (sekunde, rest) = nr.sekunden_und_rest();
        if sekunde >= self.ab + self.werte.len() as u64 {
            return 1.0;
        }
        rest as f64 / SCHRITTE_PRO_SEKUNDE as f64
    }

    /// Regen seit Beginn und Wasser im obersten Millimeter in mm, für einzelne Tropfen
    /// im Bild.
    #[must_use]
    pub fn oben(&self, nr: Schritt) -> [f64; 2] {
        let [a, b] = self.sekunde(nr).oben;
        let teil = self.teil(nr);
        [0, 1].map(|k| a[k] + (b[k] - a[k]) * teil)
    }

    /// Trockenheit von Pflanzen und Holz im Schritt `nr`, ohne Wetter die gewöhnliche.
    #[must_use]
    pub fn trockenheit(&self, nr: Schritt) -> Trockenheit {
        if self.leer() {
            return Trockenheit::GEWOEHNLICH;
        }
        let [a, b] = self.sekunde(nr).trocken;
        Trockenheit(a + (b - a) * self.teil(nr))
    }

    /// Glättung losen Sands im Schritt `nr` in m², ohne Regen genau 0.
    #[must_use]
    pub fn glaettung(&self, nr: Schritt) -> f64 {
        self.sekunde(nr).glaettung / SCHRITTE_PRO_SEKUNDE as f64
    }

    fn sekunde(&self, nr: Schritt) -> Sekunde {
        let i = nr.sekunden_und_rest().0.saturating_sub(self.ab) as usize;
        let letzter = self.werte.len().saturating_sub(1);
        self.werte.get(i.min(letzter)).copied().unwrap_or_default()
    }
}
