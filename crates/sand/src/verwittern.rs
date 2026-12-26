//! Verwischt Spuren im Nahfeld durch Regen, siehe `verwittern.wgsl`.
//!
//! Der Regen sammelt sich an, bis ein Durchgang lohnt. Bei Starkregen sind das
//! zwei je Sekunde, bei leichtem Regen einer in Minuten. Ohne Regen läuft
//! nichts.

use crate::rechnen::Kern;
use grafik::{Geraet, wgpu};

/// Glättung in m², die ein Durchgang mit Stärke 1/256 bewirkt: Fläche einer
/// Zelle von 1 mm durch 256.
const EINHEIT: f64 = 1e-6 / 256.0;
/// Ab dieser Stärke lohnt ein Durchgang, höchstens 51 ist stabil.
const LOHNT: f64 = 40.0;
const HOECHSTENS: f64 = 51.0;

pub struct Verwittern {
    rechnen: Kern,
    umschalten: Kern,
    ausbreiten: Kern,
    /// Glättung in m², die noch aussteht.
    offen: f64,
}

impl Verwittern {
    /// `quelle` sind `gemeinsam.wgsl`, `zone.wgsl`, `nah_bindung.wgsl` und
    /// `nah_feld.wgsl`, `layout` das des Schritts im Nahfeld.
    pub fn neu(g: &Geraet, quelle: &[&str], layout: &wgpu::BindGroupLayout) -> Self {
        let teile = [quelle, &[include_str!("verwittern.wgsl")]].concat();
        let m = g.shader("Verwittern", &teile);
        Self {
            rechnen: Kern::neu(g, &m, "verwittern", &[layout]),
            umschalten: Kern::neu(g, &m, "verwittern_umschalten", &[layout]),
            ausbreiten: Kern::neu(g, &m, "verwittern_ausbreiten", &[layout]),
            offen: 0.0,
        }
    }

    /// `glaettung` in m² kommt aus `wetter::spuren::Wirkung` seit dem letzten
    /// Aufruf.
    pub fn regnen(&mut self, glaettung: f64) {
        self.offen += glaettung;
    }

    /// Nach dem Rutschen, vor `folgen`. Holt höchstens einen Durchgang nach, 15 Aufrufe
    /// je Sekunde genügen weit. `direkt` wie in jedem Kern des Nahfelds.
    pub fn schritt(
        &mut self,
        d: &mut wgpu::ComputePass<'_>,
        gruppe: &wgpu::BindGroup,
        mut direkt: [u32; 8],
    ) {
        let Some(staerke) = faellig(&mut self.offen) else {
            return;
        };
        direkt[6] = staerke;
        self.rechnen.starten(d, &[gruppe], direkt, [160; 2]);
        self.umschalten.starten(d, &[gruppe], direkt, [10, 16]);
        self.ausbreiten.starten(d, &[gruppe], direkt, [10, 16]);
    }
}

/// Stärke des nächsten Durchgangs in 1/256, wenn genug zusammenkam. Mehr als einer
/// je Aufruf läuft nie, der Rest folgt in den nächsten.
fn faellig(offen: &mut f64) -> Option<u32> {
    let staerke = *offen / EINHEIT;
    if staerke < LOHNT {
        return None;
    }
    let jetzt = staerke.min(HOECHSTENS).floor();
    *offen -= jetzt * EINHEIT;
    Some(jetzt as u32)
}
