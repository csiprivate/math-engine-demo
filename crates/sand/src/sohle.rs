//! Was sich unter dem Fuss abdrückt. Das Spiel gibt die Sohle vor, eine Lederschuhsohle
//! sieht anders aus als ein Stiefel oder ein nackter Fuss.

use glam::{UVec2, Vec2};

/// Punkte der Karte, einer je Millimeter: quer und längs.
pub(crate) const PUNKTE: UVec2 = UVec2::new(160, 336);

/// Karte einer Sohle: je Millimeter der Abstand vom Umriss, innen negativ, und wie weit
/// die Unterseite dort über ihrer tiefsten Stelle liegt, beides in mm.
#[derive(Clone, Debug)]
pub struct Sohle {
    pub(crate) punkte: Vec<[f32; 2]>,
}

impl Sohle {
    /// `form` nennt zu einem Ort in mm Abstand und Höhe. x zeigt beim rechten Fuss nach
    /// aussen, y zur Spitze, der Ursprung liegt in der Mitte. Der linke ist sein
    /// Spiegelbild. Der Umriss muss in 150 x 320 mm passen.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn neu(form: impl Fn(Vec2) -> [f32; 2]) -> Self {
        let mitte = PUNKTE.as_vec2() * 0.5;
        let punkte = (0..PUNKTE.x * PUNKTE.y)
            .map(|k| Vec2::new((k % PUNKTE.x) as f32, (k / PUNKTE.x) as f32) + 0.5 - mitte)
            .map(form)
            .collect();
        Self { punkte }
    }

    /// Abstand und Höhe im Punkt der Karte bei `p` in mm.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn bei(&self, p: Vec2) -> [f32; 2] {
        let q = (p + PUNKTE.as_vec2() * 0.5).max(Vec2::ZERO).floor();
        let q = UVec2::new(q.x as u32, q.y as u32).min(PUNKTE - 1);
        self.punkte[(q.y * PUNKTE.x + q.x) as usize]
    }

    /// Glatte Sohle ohne Absatz, solange das Spiel keine nennt.
    #[must_use]
    pub fn glatt() -> Self {
        Self::neu(|p| {
            let d = umriss(
                p,
                &[
                    (Vec2::new(0.0, -104.0), 34.0),
                    (Vec2::new(4.0, -18.0), 28.0),
                    (Vec2::new(-2.0, 58.0), 47.0),
                    (Vec2::new(-6.0, 104.0), 35.0),
                ],
            );
            [d, 3.0 * weich(-3.0, 0.0, d)]
        })
    }
}

/// Abstand von einem Umriss aus Kreisen, die je zwei und zwei ineinander übergehen, innen
/// negativ, in mm.
#[must_use]
pub fn umriss(p: Vec2, kreise: &[(Vec2, f32)]) -> f32 {
    (kreise.windows(2))
        .map(|k| {
            let ((a, ra), (b, rb)) = (k[0], k[1]);
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            p.distance(a.lerp(b, t)) - (ra + (rb - ra) * t)
        })
        .fold(f32::MAX, f32::min)
}

/// Weicher Übergang von 0 bei `von` zu 1 bei `bis`.
#[must_use]
pub fn weich(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
