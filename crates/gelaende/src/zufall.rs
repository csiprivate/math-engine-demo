//! Zufall aus ganzzahliger Kachel und Saat.
//!
//! Kein Wert hängt an einer Kommazahl in Metern. Die Richtungen des Rauschens
//! stehen als Tabelle da, damit `sin` und `cos` des Systems nicht mitreden.

use glam::DVec2;

/// Mischt zwei ganze Zahlen und eine Saat zu 64 zufälligen Bit.
#[must_use]
pub fn mischen(x: i64, y: i64, saat: u64) -> u64 {
    let mut h = saat ^ x.cast_unsigned().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= y.cast_unsigned().wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// Gleichverteilt in 0..1.
#[must_use]
pub fn zufall(x: i64, y: i64, saat: u64) -> f32 {
    (mischen(x, y, saat) >> 40) as f32 / 16_777_216.0
}

/// Folge von Zufallszahlen für ein Ding mit eigener Kennung.
pub struct Wuerfel {
    schluessel: u64,
    nummer: i64,
}

impl Wuerfel {
    #[must_use]
    pub fn neu(x: i64, y: i64, saat: u64) -> Self {
        Self {
            schluessel: mischen(x, y, saat),
            nummer: 0,
        }
    }

    pub fn wurf(&mut self) -> f32 {
        self.nummer += 1;
        zufall(self.nummer, 0, self.schluessel)
    }

    pub fn zwischen(&mut self, von: f32, bis: f32) -> f32 {
        von + (bis - von) * self.wurf()
    }
}

const A: f32 = std::f32::consts::FRAC_1_SQRT_2;
const B: f32 = 0.923_879_5;
const C: f32 = 0.382_683_43;
/// Sechzehn Richtungen, gleichmässig im Kreis.
const RICHTUNGEN: [[f32; 2]; 16] = [
    [1.0, 0.0],
    [B, C],
    [A, A],
    [C, B],
    [0.0, 1.0],
    [-C, B],
    [-A, A],
    [-B, C],
    [-1.0, 0.0],
    [-B, -C],
    [-A, -A],
    [-C, -B],
    [0.0, -1.0],
    [C, -B],
    [A, -A],
    [B, -C],
];

/// Glattes Rauschen in etwa -1..1, ein Buckel misst rund `weite` Meter.
#[must_use]
pub fn rauschen(p: DVec2, weite: f64, saat: u64) -> f32 {
    let q = p / weite;
    let g = q.floor();
    let (ix, iy) = (g.x as i64, g.y as i64);
    let (fx, fy) = ((q.x - g.x) as f32, (q.y - g.y) as f32);
    let ecke = |dx: i64, dy: i64| {
        let r = RICHTUNGEN[(mischen(ix + dx, iy + dy, saat) >> 60) as usize];
        r[0] * (fx - dx as f32) + r[1] * (fy - dy as f32)
    };
    let weich = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (weich(fx), weich(fy));
    let oben = ecke(0, 0) * (1.0 - u) + ecke(1, 0) * u;
    let unten = ecke(0, 1) * (1.0 - u) + ecke(1, 1) * u;
    (oben * (1.0 - v) + unten * v) * std::f32::consts::SQRT_2
}

/// Überlagertes Rauschen. Jede Lage ist gedreht und gut halb so gross, damit
/// sich die Gitter nicht decken.
#[must_use]
pub fn lagen(p: DVec2, weite: f64, anzahl: u32, saat: u64) -> f32 {
    let (mut summe, mut staerke, mut q, mut w) = (0.0, 0.5, p, weite);
    for i in 0..anzahl {
        summe += staerke * rauschen(q, w, saat.wrapping_add(u64::from(i) * 7919));
        staerke *= 0.5;
        w *= 0.49;
        q = DVec2::new(0.8 * q.x - 0.6 * q.y, 0.6 * q.x + 0.8 * q.y);
    }
    summe
}

/// Rauschen mit scharfen Kämmen, 0..1.
#[must_use]
pub fn kaemme(p: DVec2, weite: f64, anzahl: u32, saat: u64) -> f32 {
    let (mut summe, mut staerke, mut q, mut w, mut vor) = (0.0, 0.55, p, weite, 1.0);
    for i in 0..anzahl {
        let r = 1.0 - rauschen(q, w, saat.wrapping_add(u64::from(i) * 6271)).abs() * 1.6;
        let r = r.max(0.0) * r.max(0.0);
        summe += staerke * r * vor;
        vor = r;
        staerke *= 0.5;
        w *= 0.47;
        q = DVec2::new(0.8 * q.x - 0.6 * q.y, 0.6 * q.x + 0.8 * q.y);
    }
    summe.min(1.0)
}

/// Weiche Stufe von 0 bei `von` nach 1 bei `bis`.
#[must_use]
pub fn weich(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
