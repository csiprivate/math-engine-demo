//! Sortiert Wolkenkörper in Kacheln des Bilds.
//!
//! Ein Strahl prüft damit nur die wenigen Körper seiner Kachel, statt sich 60 km weit durch
//! die Zellen zu tasten. Alles gilt für ein Bild und ein Auge.

use crate::haufenfeld::sanft;
use glam::{IVec2, Mat4, UVec2, Vec2, Vec3, Vec3Swizzles, Vec4Swizzles};

/// Strahlen je Kante einer Kachel. Wie in `passat.wgsl`.
pub const KACHEL: u32 = 16;
/// Erdkrümmung, Absenkung je m² Entfernung.
const KRUEMMUNG: f32 = 1.0 / (2.0 * 6_360_000.0);

/// Ein lebender Körper, wie `Koerper` in `passat.wgsl`.
#[derive(Clone, Copy, Debug)]
pub struct Lebend {
    /// Mitte des Fusses gegenüber dem Auge, ohne Erdkrümmung.
    pub ort: Vec3,
    /// Weltmeter je Formmeter.
    pub mass: f32,
    /// Streckung in die Höhe.
    pub hoch: f32,
    /// Form plus 8 mal Vierteldrehung.
    pub nummer: f32,
    pub leben: f32,
}

impl Lebend {
    /// Blendet aus, was ferner als `strahl` Bogenmass je Strahl kaum noch gross ist. So
    /// springt nichts, wenn der Wind es näher bringt.
    pub fn verblasst(mut self, strahl: f32) -> Option<Self> {
        let gross = self.kasten().x / (self.ort.length() * strahl);
        self.leben *= sanft(1.2, 2.2, gross);
        (self.leben > 0.01).then_some(self)
    }
    /// Halbe Breite und Höhe seines Kastens in m, samt Neigung.
    pub fn kasten(&self) -> Vec2 {
        Vec2::new(0.47 * 900.0 + 90.0, 0.46 * 900.0 * self.hoch) * self.mass
    }
    /// Mitte des Fusses, wie sie über der gekrümmten Erde erscheint.
    fn gesenkt(&self) -> Vec3 {
        self.ort - Vec3::Y * (self.ort.xz().length_squared() * KRUEMMUNG)
    }
}

/// Kacheln, die diese vielen Strahlen brauchen.
pub fn raster(strahlen: UVec2) -> UVec2 {
    (strahlen + KACHEL - 1) / KACHEL
}

/// Bereich von Kacheln, beide Enden eingeschlossen.
type Rechteck = [IVec2; 2];

/// Kacheln, die ein Körper im Bild berührt.
pub fn im_bild(k: &Lebend, proj_sicht: Mat4, strahlen: UVec2) -> Option<Rechteck> {
    let kasten = k.kasten();
    let fuss = k.gesenkt();
    let raster = raster(strahlen).as_ivec2();
    // Mitte und halbe Ausdehnung des Kastens, beide durch die Abbildung geschickt.
    let c = proj_sicht * (fuss + Vec3::Y * (kasten.y * 0.5)).extend(0.0);
    let e = proj_sicht.x_axis.abs() * kasten.x
        + proj_sicht.y_axis.abs() * (kasten.y * 0.5)
        + proj_sicht.z_axis.abs() * kasten.x;
    if c.w + e.w <= 1.0 {
        return None;
    }
    let nah = c.w - e.w;
    if nah <= 1.0 {
        // Steht er halb hinter dem Auge, gilt vorsichtshalber das ganze Bild.
        return Some([IVec2::ZERO, raster - 1]);
    }
    // Der Rand liegt je nach Vorzeichen vorn oder hinten weiter aussen.
    let (klein, gross) = (c.xy() - e.xy(), c.xy() + e.xy());
    let fern = c.w + e.w;
    let klein = klein / Vec2::select(klein.cmplt(Vec2::ZERO), Vec2::splat(nah), Vec2::splat(fern));
    let gross = gross / Vec2::select(gross.cmpgt(Vec2::ZERO), Vec2::splat(nah), Vec2::splat(fern));
    let von = Vec2::new(klein.x, -gross.y) * 0.5 + 0.5;
    let bis = Vec2::new(gross.x, -klein.y) * 0.5 + 0.5;
    // Zwei Strahlen Rand, weil jedes Bild einen anderen Punkt der Gruppe trifft.
    let je = strahlen.as_vec2();
    let von = ((von * je - 2.0) / 16.0).floor().as_ivec2();
    let bis = ((bis * je + 2.0) / 16.0).floor().as_ivec2();
    let drin = bis.x >= 0 && bis.y >= 0 && von.x < raster.x && von.y < raster.y;
    drin.then(|| [von.max(IVec2::ZERO), bis.min(raster - 1)])
}

/// Kacheln, die ein Körper im Rundbild berührt. Die Spalten laufen um.
pub fn im_rund(k: &Lebend, strahlen: UVec2) -> Rechteck {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let kasten = k.kasten();
    let fuss = k.gesenkt();
    let raster = raster(strahlen).as_ivec2();
    let weit = fuss.xz().length();
    let halb = kasten.x * std::f32::consts::SQRT_2;
    let zeile = |hoehe: f32| (hoehe.max(0.0) / FRAC_PI_2).sqrt() * strahlen.as_vec2().y / 16.0;
    #[expect(clippy::cast_possible_truncation)]
    if weit <= halb * 1.05 {
        // Über dem Auge: alle Richtungen, ab dem flachsten Rand.
        let unten = fuss.y.max(1.0).atan2(weit + halb);
        return [
            IVec2::new(0, zeile(unten).floor() as i32 - 1).max(IVec2::ZERO),
            raster - 1,
        ];
    }
    let mitte = fuss.x.atan2(-fuss.z) / TAU + 0.5;
    let breit = (halb / weit).asin() / TAU;
    let je = strahlen.as_vec2().x / 16.0;
    let unten = fuss.y.atan2(weit + halb).min(fuss.y.atan2(weit - halb));
    let oben = (fuss.y + kasten.y).atan2(weit - halb).min(PI);
    #[expect(clippy::cast_possible_truncation)]
    let r = [
        IVec2::new(
            ((mitte - breit) * je - 0.1).floor() as i32,
            ((zeile(unten) - 0.1).floor() as i32).clamp(0, raster.y - 1),
        ),
        IVec2::new(
            ((mitte + breit) * je + 0.1).floor() as i32,
            ((zeile(oben) + 0.1).floor() as i32).clamp(0, raster.y - 1),
        ),
    ];
    r
}

/// Reiht die Körper je Kachel auf, in der Reihenfolge, in der sie kommen. Zuerst die Breite
/// des Rasters, der Anfang der Körper, zwei freie Plätze, dann je Kachel Anfang und Zahl,
/// die Nummern und die Körper zu acht Zahlen.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
pub fn aufreihen(
    koerper: &[(Lebend, Rechteck)],
    raster: UVec2,
    spalten: std::ops::Range<u32>,
) -> Vec<u32> {
    let zahl = (raster.x * raster.y) as usize;
    let kopf = 4 + 2 * zahl;
    let mut je = vec![0_u32; zahl];
    let kacheln = |r: &Rechteck| {
        let r = *r;
        let spalten = spalten.clone();
        (r[0].y..=r[1].y).flat_map(move |y| {
            let spalten = spalten.clone();
            (r[0].x..=r[1].x.min(r[0].x + raster.x as i32 - 1)).filter_map(move |x| {
                let x = x.rem_euclid(raster.x as i32) as u32;
                spalten
                    .contains(&x)
                    .then_some((y as u32 * raster.x + x) as usize)
            })
        })
    };
    for (_, r) in koerper {
        for k in kacheln(r) {
            je[k] += 1;
        }
    }
    let nummern: u32 = je.iter().sum();
    let ab_koerper = kopf + nummern as usize;
    let mut aus = vec![0_u32; ab_koerper + 8 * koerper.len()];
    aus[0] = raster.x;
    aus[1] = ab_koerper as u32;
    let mut stelle = kopf as u32;
    for (k, je) in je.iter().enumerate() {
        aus[4 + 2 * k] = stelle;
        stelle += je;
    }
    for (nr, (k, r)) in koerper.iter().enumerate() {
        for kachel in kacheln(r) {
            let platz = 4 + 2 * kachel;
            let frei = (aus[platz] + aus[platz + 1]) as usize;
            aus[frei] = nr as u32;
            aus[platz + 1] += 1;
        }
        let werte = [
            k.ort.x, k.ort.y, k.ort.z, k.mass, k.hoch, k.nummer, k.leben, 0.0,
        ];
        aus[ab_koerper + 8 * nr..][..8].copy_from_slice(&werte.map(f32::to_bits));
    }
    aus
}
