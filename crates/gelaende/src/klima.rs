//! Klima am Ort und Regen am Berg.

use crate::gitter::{Gitter, Raster};
use crate::rezept::Klimaregler;
use crate::zufall::weich;
use glam::{DVec2, Vec2};

/// Klima an einem Ort, ohne den Einfluss des Geländes ringsum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Klima {
    /// Jahresmittel in °C.
    pub temp_mittel: f32,
    /// Mittel des kältesten Monats in °C.
    pub temp_kaeltester: f32,
    /// Regen je Vierteljahr in mm, beginnend mit Januar.
    pub regen: [f32; 4],
    /// Mögliche Verdunstung im Jahr in mm.
    pub verdunstung: f32,
    /// Mittlerer Wind in 10 m Höhe, wohin er weht, in m/s.
    pub wind: Vec2,
    /// Untergrenze der Wolken in m.
    pub wolken_ab: f32,
}

/// Liefert das grossräumige Klima. Auf einem Planeten hängt es an Breite,
/// Meeresströmung und Jahreszeit, hier genügt [`Passat`].
pub trait Klimaquelle: Sync {
    fn bei(&self, p: DVec2, hoehe: f64) -> Klima;
}

/// Tropisches Meer im Nordostpassat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passat {
    /// Temperatur auf Meereshöhe in °C.
    pub temperatur: f32,
    /// Jahresregen über dem Meer in mm.
    pub regen: f32,
    pub wind: Vec2,
    pub wolken_ab: f32,
}

impl Default for Passat {
    fn default() -> Self {
        Self {
            temperatur: 26.8,
            regen: 1500.0,
            // Richtung wie in `szene::wind`: 0,42 rad von +z nach +x. Über
            // offener See weht es etwas stärker als dort an der Küste.
            wind: Vec2::new(0.407_76, 0.913_09) * 7.0,
            wolken_ab: 550.0,
        }
    }
}

impl Klimaquelle for Passat {
    fn bei(&self, _: DVec2, hoehe: f64) -> Klima {
        let temp = self.temperatur - 0.0065 * hoehe as f32;
        // Trockenzeit von Januar bis Mai, Regenzeit von Juli bis November.
        let anteil = [0.13, 0.19, 0.33, 0.35];
        Klima {
            temp_mittel: temp,
            temp_kaeltester: temp - 1.6,
            regen: anteil.map(|a| a * self.regen),
            verdunstung: 55.0 * temp,
            wind: self.wind,
            wolken_ab: self.wolken_ab,
        }
    }
}

/// Was der Wind auf dem Weg über das Land mitnimmt und verliert.
pub struct Wetterfelder {
    /// Jahresregen in mm.
    pub regen: Gitter<f32>,
    /// Weg des Winds über Land seit der letzten Küste in m.
    pub landweg: Gitter<f32>,
}

/// Schrittweite entlang des Winds in m.
const SCHRITT: f64 = 24.0;

/// Verfolgt die Luft bis zu 2,5 km gegen den Wind zurück. Aufsteigende Luft
/// regnet ab, hinter dem Kamm fehlt das Wasser.
///
/// Trocken wird es erst, wo die Luft wieder sinkt. Im Luv und auf dem Gipfel fällt
/// nie weniger als über der See. Auf Dominica ist es an den Gipfeln am nassesten
/// (Smith u. a. 2012), siehe `docs/recherche/wetter.md`.
pub fn wetter(
    form: &Gitter<f32>,
    ziel: Raster,
    regler: &Klimaregler,
    quelle: &dyn Klimaquelle,
) -> Wetterfelder {
    let weit = (2500.0_f64).min(form.raster.weite * form.raster.n as f64);
    let schritte = (weit / SCHRITT) as i32;
    // Der Regen fällt um den Versatz später, als die Luft steigt.
    let traege = (SCHRITT as f32 / regler.versatz.max(SCHRITT as f32)).min(1.0);
    let paare = Gitter::aus(ziel, |i, j| {
        let p = ziel.ort(i, j);
        let k = quelle.bei(p, f64::from(form.linear(p)));
        let gegen = -k.wind.as_dvec2().normalize_or(DVec2::Y) * SCHRITT;
        let kraft = k.wind.length() / 7.0;
        let (mut wasser, mut steigen, mut land) = (1.0_f32, 0.0_f32, 0.0_f32);
        // Wie weit die Luft seit dem letzten Kamm gesunken ist, in m.
        let mut gesunken = 0.0_f32;
        let mut vor = form.linear(p + gegen * f64::from(schritte)).max(0.0);
        for s in (0..schritte).rev() {
            let h = form.linear(p + gegen * f64::from(s));
            let hoch = h.max(0.0);
            let auf = hoch - vor;
            vor = hoch;
            wasser -= (auf.max(0.0) / 260.0) * wasser * regler.leetrocken;
            wasser += (1.0 - wasser) * SCHRITT as f32 / 2200.0;
            gesunken = (gesunken * (1.0 - SCHRITT as f32 / 2200.0) - auf).max(0.0);
            let g = (auf / SCHRITT as f32).max(0.0) * kraft * wasser;
            steigen += (g - steigen) * traege;
            land = if h > 0.0 { land + SCHRITT as f32 } else { 0.0 };
        }
        let jahr: f32 = k.regen.iter().sum();
        let lee = weich(8.0, 90.0, gesunken);
        let grund = 1.0 - lee * (1.0 - (wasser * wasser).max(0.45));
        let regen = jahr * grund * (1.0 + 4.0 * regler.hangregen * steigen);
        [regen, land]
    });
    let teil = |nr: usize| Gitter {
        raster: ziel,
        werte: paare.werte.iter().map(|w| w[nr]).collect(),
    };
    let mut regen = teil(0);
    regen.glaetten(40.0);
    Wetterfelder {
        regen,
        landweg: teil(1),
    }
}
