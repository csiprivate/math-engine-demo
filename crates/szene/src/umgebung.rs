//! Umgebung am Ort auf einem Blatt mit Gelände, siehe [`kern::umgebung`].

use crate::Landschaft;
use crate::wind::Wind;
use gelaende::Umwelt;
use glam::{DVec2, Vec4};
use kern::{
    feldort::Feldort,
    raum::Vektor,
    umgebung::{Luft, Sonne, Umfeld, Umgebung},
    zeit::Schritt,
};
use std::sync::Arc;

/// Mittlerer Luftdruck auf Meereshöhe in Pa. Ein eigener Wert je Planet folgt mit
/// Entscheid 85, bis dahin gilt er überall. Dasselbe gilt für [`SAUERSTOFF`].
const DRUCK: f64 = 101_325.0;
/// Anteil Sauerstoff in trockener Luft.
const SAUERSTOFF: f64 = 0.209_5;

/// Gelände, Wind und Wetter eines Blatts in einem Schritt. Wer es anlegt, hat Wind und
/// Wetter dieses Schritts schon herausgesucht.
pub struct Landumfeld<'a> {
    pub land: &'a Landschaft,
    pub wind: Wind,
    /// °C
    pub temperatur: f64,
    /// Relative Feuchte, 0 bis 1.
    pub feuchte: f64,
    pub sonnen: Arc<[Sonne]>,
}

impl Umfeld for Landumfeld<'_> {
    /// Der Schritt steckt schon in Wind und Wetter. Schwere, Dichte und Druck sind auf dem
    /// ganzen Blatt gleich.
    fn bei(&self, ort: &Feldort, _: Schritt) -> Umgebung {
        let form = self.land.gelaende();
        let welt = form.umwelt();
        let o = ort.meter();
        let ueber = (o.y - form.hoehe(DVec2::new(o.x, o.z))).max(0.0);
        let [x, z] = self.land.wind_bei(&self.wind, [o.x, o.z], ueber);
        Umgebung {
            schwere: schwere(welt),
            luft: Luft {
                dichte: welt.luftdichte,
                druck: DRUCK,
                temperatur: self.temperatur,
                feuchte: self.feuchte,
                sauerstoff: SAUERSTOFF,
            },
            stroemung: Vektor::neu(x, 0.0, z),
            meer: Some(welt.meereshoehe),
            sonnen: self.sonnen.clone(),
        }
    }
}

impl Landschaft {
    /// Fallbeschleunigung in m/s², überall auf dem Blatt gleich. Als `f32` hat ihr Betrag
    /// dieselben Bits wie die feste Zahl, die früher an vielen Stellen stand.
    #[must_use]
    pub fn schwere(&self) -> Vektor {
        schwere(self.gelaende().umwelt())
    }
}

fn schwere(welt: &Umwelt) -> Vektor {
    Vektor::neu(0.0, -welt.schwere, 0.0)
}

/// Schwere, Luftdichte und Meer für die Karte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kartenwerte {
    /// `BildDaten::schwere_luft`
    pub schwere_luft: Vec4,
    /// `BildDaten::meer`
    pub meer: Vec4,
}

impl Kartenwerte {
    #[expect(clippy::cast_possible_truncation)]
    fn aus(schwere: Vektor, dichte: f64, meer: Option<f64>) -> Self {
        let [x, y, z] = schwere.feld();
        let da = f64::from(u8::from(meer.is_some()));
        Self {
            schwere_luft: Vec4::from([x, y, z, dichte].map(|w| w as f32)),
            meer: Vec4::new(meer.unwrap_or_default() as f32, da as f32, 0.0, 0.0),
        }
    }

    /// Was für ein ganzes Blatt gilt, solange niemand am Ort gefragt hat.
    #[must_use]
    pub fn von_welt(welt: &Umwelt) -> Self {
        Self::aus(schwere(welt), welt.luftdichte, Some(welt.meereshoehe)).mit_ufer(welt)
    }

    /// Trägt Tidenhub und Dünung ein, nach denen sich der Bewuchs am Ufer richtet.
    #[must_use]
    pub fn mit_ufer(mut self, welt: &Umwelt) -> Self {
        (self.meer.z, self.meer.w) = (welt.tide, crate::uferfeld::DUENUNG);
        self
    }
}

impl From<&Umgebung> for Kartenwerte {
    fn from(u: &Umgebung) -> Self {
        Self::aus(u.schwere, u.luft.dichte, u.meer)
    }
}
