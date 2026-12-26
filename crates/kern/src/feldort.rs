//! Ort auf einem Kartenblatt für alles, was mit `f32` rechnet.
//!
//! Ein Ort in Metern ab Blattmitte ist als `f32` bei 1500 m nur auf 0,12 mm genau, ein
//! Schiffsdeck spränge um so viel. [`Feldort`] trennt darum wie [`Ort`] die Zelle zu 256 m
//! vom Rest. Welches Blatt gemeint ist, etwa eine Insel, ein Planet oder eine Station, sagt
//! das Bezugssystem des Aufrufers. Es steht nicht im Ort selbst.

use crate::kennung::BezugId;
use crate::kodierung::{Entpacker, Gelesen, Kodiert, Lesefehler, Packer};
use crate::raum::{Ort, Vektor, ZELLE};

/// Raster des Rests in x und z: 2⁻¹⁷ m, knapp 8 µm. Jedes Vielfache davon ist in einer
/// Zelle als `f32` genau darstellbar, darum gehen Unterschiede ohne Rundung auf.
pub const FEINHEIT: f64 = 1.0 / 131_072.0;

/// Zelle zu 256 m und Rest ab Zellmitte. Die Höhe `rest[1]` zählt ab dem Nullpunkt des
/// Blatts und hat keine Zelle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feldort {
    /// Zelle in x und z.
    pub zelle: [i32; 2],
    /// Meter, x und z in `[-128, 128)`.
    pub rest: [f32; 3],
}

impl Feldort {
    /// Aus Metern ab der Blattmitte, auf [`FEINHEIT`] gerundet. Die Meter müssen endlich
    /// und höchstens 2³⁸ sein.
    #[must_use]
    pub fn neu(meter: Vektor) -> Self {
        Self::aus([0; 2], meter)
    }

    /// Setzt Zelle und beliebig grossen Rest zur eindeutigen Form zusammen.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn aus(zelle: [i32; 2], rest: Vektor) -> Self {
        let teilen = |z: i32, v: f64| {
            // Erst runden, dann teilen: Sonst rundete ein Rest knapp unter 128 aus der
            // Zelle hinaus. Die Addition von 0 macht aus -0 eine 0.
            let v = (v / FEINHEIT).round() * FEINHEIT;
            let n = (v / ZELLE + 0.5).floor();
            (z.saturating_add(n as i32), (v - n * ZELLE + 0.0) as f32)
        };
        let (x, rx) = teilen(zelle[0], rest.x);
        let (z, rz) = teilen(zelle[1], rest.z);
        Self {
            zelle: [x, z],
            rest: [rx, (rest.y + 0.0) as f32, rz],
        }
    }

    /// Meter ab der Blattmitte. Zum Rechnen in `f64`, zum Weitergeben ist
    /// [`Self::ab`] der richtige Weg.
    #[must_use]
    pub fn meter(&self) -> Vektor {
        self.minus(&Self::default())
    }

    /// Weg von `b` nach `self` in m. In x und z exakt.
    #[must_use]
    pub fn minus(&self, b: &Self) -> Vektor {
        let zelle = |i: usize| zellweg(self.zelle[i], b.zelle[i]) * ZELLE;
        let [x, y, z] = std::array::from_fn(|i| f64::from(self.rest[i]) - f64::from(b.rest[i]));
        Vektor::neu(zelle(0) + x, y, zelle(1) + z)
    }

    /// Weg von einem Ursprung hierher, für Rechnungen in `f32` und die Grafikkarte. Bis
    /// 128 m vom Ursprung in x und z exakt.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn ab(&self, ursprung: &Self) -> [f32; 3] {
        self.minus(ursprung).feld().map(|v| v as f32)
    }

    #[must_use]
    pub fn verschoben(&self, weg: Vektor) -> Self {
        let r = Vektor::from(self.rest);
        Self::aus(self.zelle, r + weg)
    }

    /// Mitte der Zelle in Höhe 0, als Ursprung einer Physikzone oder eines Bilds.
    #[must_use]
    pub fn zellmitte(&self) -> Self {
        Self {
            zelle: self.zelle,
            rest: [0.0; 3],
        }
    }

    /// Derselbe Ort im Bezugssystem `bezug` des Blatts, für Server und Netz.
    #[must_use]
    pub fn ort(&self, bezug: BezugId) -> Ort {
        let zelle = [self.zelle[0].into(), 0, self.zelle[1].into()];
        Ort::aus(bezug, zelle, self.rest.into())
    }

    /// Gegenstück zu [`Self::ort`]. `None` weiter als rund 5 · 10¹¹ m vom Ursprung oder bei
    /// ungültigen Werten.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn von(ort: &Ort) -> Option<Self> {
        let [x, y, z] = ort.zelle;
        let zelle = [i32::try_from(x).ok()?, i32::try_from(z).ok()?];
        let hoch = Vektor::neu(0.0, y as f64 * ZELLE, 0.0);
        ort.gueltig().then(|| Self::aus(zelle, ort.versatz + hoch))
    }

    /// Endlich und in der eindeutigen Form.
    #[must_use]
    pub fn gueltig(&self) -> bool {
        let halb = -128.0..128.0;
        self.rest[1].is_finite() && halb.contains(&self.rest[0]) && halb.contains(&self.rest[2])
    }
}

/// Unterschied zweier Zellen. Als `i64`, denn er passt nicht immer in `i32`.
fn zellweg(a: i32, b: i32) -> f64 {
    #[expect(clippy::cast_precision_loss)]
    let weg = (i64::from(a) - i64::from(b)) as f64;
    weg
}

impl Kodiert for Feldort {
    fn schreiben(&self, p: &mut Packer) {
        for z in self.zelle {
            p.ganz(z.into());
        }
        for r in self.rest {
            p.f32(r);
        }
    }

    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let mut ort = Self::default();
        for z in &mut ort.zelle {
            *z = i32::try_from(e.ganz()?).map_err(|_| Lesefehler::Ungueltig("Feldort"))?;
        }
        for r in &mut ort.rest {
            *r = e.f32()?;
        }
        if ort.gueltig() {
            Ok(ort)
        } else {
            Err(Lesefehler::Ungueltig("Feldort"))
        }
    }
}
