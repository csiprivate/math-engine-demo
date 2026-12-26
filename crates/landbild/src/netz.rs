//! Auswahl der Netzstücke: nah fein, fern grob, nur was im Bild liegt.

use gelaende::gitter::Gitter;
use glam::{Mat4, Vec2, Vec3, Vec4};
use szene::{
    bild::{FEUERSICHT, SCHATTEN_SICHTEN},
    felder::GEBIET,
    ringe::FEINSTE,
};

/// Quadrate je Kante eines Stücks.
pub const STUECK: u32 = 16;
/// Reichweite einer Stufe in Quadratkanten, wie `REICHWEITE` im Shader.
const REICHWEITE: f32 = 190.0;
/// Strecke, auf der das Land unter dem Sand wegsinkt, wie im Shader.
const UNTERLAGE: f32 = 0.6;
/// So weit reicht die Feinform höchstens über und unter das Raster, in m.
/// Gemessen sind -0,75 und 1,31 m.
const FEINFORM: f32 = 1.6;

/// Kleinste und grösste Höhe über Quadraten, je Stufe doppelt so gross.
struct Hoehen {
    ecke: Vec2,
    /// Kante der kleinsten Quadrate in m.
    kante: f32,
    n: usize,
    stufen: Vec<Vec<Vec2>>,
}

impl Hoehen {
    fn neu(h: &Gitter<f32>) -> Self {
        /// Zellen des Rasters je kleinstem Quadrat.
        const ZELLEN: usize = 8;
        let n = h.raster.n / ZELLEN;
        let mut erste = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let (mut von, mut bis) = (f32::MAX, f32::MIN);
                // Eine Zelle über den Rand hinaus, dazwischen wird gemischt.
                for b in 0..=ZELLEN + 1 {
                    for a in 0..=ZELLEN + 1 {
                        let k = |v: usize, w: usize| (v * ZELLEN + w).max(1) - 1;
                        let grenze = h.raster.n - 1;
                        let w = h.bei(k(i, a).min(grenze), k(j, b).min(grenze));
                        (von, bis) = (von.min(w), bis.max(w));
                    }
                }
                erste.push(Vec2::new(von - FEINFORM, bis + FEINFORM));
            }
        }
        let mut stufen = vec![erste];
        let mut m = n;
        while m > 1 {
            let alt = &stufen[stufen.len() - 1];
            let halb = m / 2;
            let neu = (0..halb * halb)
                .map(|k| {
                    let ab = k / halb * 2 * m + k % halb * 2;
                    [alt[ab], alt[ab + 1], alt[ab + m], alt[ab + m + 1]]
                        .into_iter()
                        .fold(Vec2::new(f32::MAX, f32::MIN), |s, w| {
                            Vec2::new(s.x.min(w.x), s.y.max(w.y))
                        })
                })
                .collect();
            stufen.push(neu);
            m = halb;
        }
        Self {
            ecke: h.raster.ecke.as_vec2(),
            kante: (h.raster.weite * ZELLEN as f64) as f32,
            n,
            stufen,
        }
    }

    /// Quader des Quadrats, dessen Ecke und Kante aus der Teilung stammen.
    fn quader(&self, ecke: Vec2, kante: f32) -> (Vec3, Vec3) {
        let stufe = (kante / self.kante).max(1.0).log2().round() as usize;
        let stufe = stufe.min(self.stufen.len() - 1);
        let n = self.n >> stufe;
        let mitte = ecke + kante * 0.5 - self.ecke;
        let q = (mitte / (self.kante * (1 << stufe) as f32)).floor();
        let k = |v: f32| (v.max(0.0) as usize).min(n - 1);
        let h = self.stufen[stufe][k(q.y) * n + k(q.x)];
        (
            Vec3::new(ecke.x, h.x, ecke.y),
            Vec3::new(ecke.x + kante, h.y, ecke.y + kante),
        )
    }
}

/// Quadrate, in denen Bach oder Lagune liegen können, als Summen von der Ecke her.
struct Nass {
    ecke: Vec2,
    n: usize,
    summen: Vec<u32>,
}

impl Nass {
    /// Kante eines Quadrats in m, so gross wie das kleinste Netzstück.
    const KANTE: f32 = 4.0;

    fn neu((ecke, kante): (Vec2, f32), kreise: &[(Vec2, f32)]) -> Self {
        let n = (kante / Self::KANTE).ceil() as usize;
        let mut da = vec![false; n * n];
        for &(mitte, halb) in kreise {
            let k = |v: f32| (v / Self::KANTE).clamp(0.0, (n - 1) as f32) as usize;
            let (von, bis) = (mitte - halb - ecke, mitte + halb - ecke);
            for j in k(von.y)..=k(bis.y) {
                da[j * n + k(von.x)..=j * n + k(bis.x)].fill(true);
            }
        }
        let m = n + 1;
        let mut summen = vec![0; m * m];
        for j in 0..n {
            for i in 0..n {
                summen[(j + 1) * m + i + 1] =
                    u32::from(da[j * n + i]) + summen[j * m + i + 1] + summen[(j + 1) * m + i]
                        - summen[j * m + i];
            }
        }
        Self { ecke, n, summen }
    }

    fn da(&self, ecke: Vec2, kante: f32) -> bool {
        let k = |v: f32| (v.max(0.0) as usize).min(self.n);
        let von = ((ecke - self.ecke) / Self::KANTE).floor();
        let bis = ((ecke + kante - self.ecke) / Self::KANTE).ceil();
        let s = |i: f32, j: f32| self.summen[k(j) * (self.n + 1) + k(i)];
        s(bis.x, bis.y) + s(von.x, von.y) > s(von.x, bis.y) + s(bis.x, von.y)
    }
}

pub struct Netz {
    hoehen: Hoehen,
    nass: Nass,
    /// Ecke und Kante des ganzen Blatts in m.
    blatt: (Vec2, f32),
    /// xy Ecke, z Quadratkante, w 1 bei gleitender Stufe.
    pub stuecke: Vec<Vec4>,
    /// Beginn und Ende in `stuecke`: zuerst das Bild, dann die Schattenstufen.
    pub bereiche: [std::ops::Range<u32>; SCHATTEN_SICHTEN + 1],
    /// Stücke, in denen Süsswasser liegen kann, hinten angehängt: die aus dem Bild noch
    /// einmal, dazu solche unter dem Sand des Bereichs.
    pub wasser: std::ops::Range<u32>,
}

/// Prüft einen Quader gegen die vier Seiten der Sicht.
fn sichtbar(m: &Mat4, von: Vec3, bis: Vec3) -> bool {
    let z = m.transpose();
    let seiten = [
        z.w_axis + z.x_axis,
        z.w_axis - z.x_axis,
        z.w_axis + z.y_axis,
        z.w_axis - z.y_axis,
    ];
    seiten.iter().all(|e| {
        let n = e.truncate();
        let p = Vec3::select(n.cmpge(Vec3::ZERO), bis, von);
        n.dot(p) + e.w >= 0.0
    })
}

const VIERTEL: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE];

impl Netz {
    #[must_use]
    pub fn neu(h: &Gitter<f32>, gewaesser: &[(Vec2, f32)]) -> Self {
        let blatt = (
            h.raster.ecke.as_vec2(),
            (h.raster.weite * h.raster.n as f64) as f32,
        );
        Self {
            hoehen: Hoehen::neu(h),
            nass: Nass::neu(blatt, gewaesser),
            blatt,
            wasser: 0..0,
            stuecke: Vec::new(),
            bereiche: Default::default(),
        }
    }

    /// Liegt ein Quadrat ganz unter dem Sand, zeichnet er allein. Am Rand des Bereichs
    /// überlappen sich beide, siehe `unter_sand` im Shader. `ecke` zählt ab der Mitte
    /// des Bereichs.
    fn unter_sand(ecke: Vec2, kante: f32) -> bool {
        let halb = 0.5 * GEBIET - 2.0 * kante / STUECK as f32 - UNTERLAGE;
        ecke.cmpge(Vec2::splat(-halb)).all() && (ecke + kante).cmple(Vec2::splat(halb)).all()
    }

    /// `mitte` ist die des gerechneten Bereichs, `auge.w` die Höhe des Auges über dem
    /// Boden, `faellig` nennt je Bit
    /// eine Schattenstufe, die dieses Bild neu zeichnet.
    pub fn waehlen(
        &mut self,
        mitte: Vec2,
        auge: Vec4,
        sicht: &Mat4,
        schatten: &[Mat4; SCHATTEN_SICHTEN],
        faellig: u32,
    ) {
        self.stuecke.clear();
        // Bach und Lagune zeichnet auch im Bereich niemand sonst.
        let mut nur_wasser = Vec::new();
        let mut stapel = vec![self.blatt];
        while let Some((ecke, kante)) = stapel.pop() {
            let (von, bis) = self.hoehen.quader(ecke, kante);
            let bedeckt = Self::unter_sand(ecke - mitte, kante);
            if bedeckt && !self.nass.da(ecke, kante) || !sichtbar(sicht, von, bis) {
                continue;
            }
            let quad = kante / STUECK as f32;
            let p = Vec2::new(auge.x, auge.z);
            let d = (p.clamp(ecke, ecke + kante) - p).extend(auge.w).length();
            if quad > FEINSTE as f32 && d < quad * 0.5 * REICHWEITE {
                let h = kante * 0.5;
                stapel.extend(VIERTEL.map(|v| (ecke + v * h, h)));
            } else {
                let ziel = if bedeckt {
                    &mut nur_wasser
                } else {
                    &mut self.stuecke
                };
                ziel.push(Vec4::new(ecke.x, ecke.y, quad, 1.0));
            }
        }
        // Nahes zuerst, dann fällt Verdecktes schon im Vorlauf weg.
        let p = Vec2::new(auge.x, auge.z);
        self.stuecke.sort_by_cached_key(|s| {
            let ecke = Vec2::new(s.x, s.y);
            (p.clamp(ecke, ecke + s.z * STUECK as f32).distance(p) * 16.0) as u32
        });
        let mut ende = self.stuecke.len() as u32;
        self.bereiche[0] = 0..ende;
        for (i, m) in schatten.iter().enumerate() {
            // Rund sechzehn Texel der Schattenkarte je Quadrat, feiner als der
            // feinste Ring lohnt nie.
            let quad = (0.031_25 * (1_u32 << if i == FEUERSICHT { 2 } else { i }) as f32)
                .max(FEINSTE as f32);
            if *m != Mat4::ZERO && faellig >> i & 1 == 1 {
                stapel.push(self.blatt);
            }
            while let Some((ecke, kante)) = stapel.pop() {
                let (von, bis) = self.hoehen.quader(ecke, kante);
                if Self::unter_sand(ecke - mitte, kante) || !sichtbar(m, von, bis) {
                    continue;
                }
                if kante > quad * STUECK as f32 {
                    let h = kante * 0.5;
                    stapel.extend(VIERTEL.map(|v| (ecke + v * h, h)));
                } else {
                    self.stuecke
                        .push(Vec4::new(ecke.x, ecke.y, kante / STUECK as f32, 0.0));
                }
            }
            let neu = self.stuecke.len() as u32;
            self.bereiche[i + 1] = ende..neu;
            ende = neu;
        }
        for k in self.bereiche[0].clone() {
            let s = self.stuecke[k as usize];
            if self.nass.da(Vec2::new(s.x, s.y), s.z * STUECK as f32) {
                self.stuecke.push(s);
            }
        }
        self.stuecke.append(&mut nur_wasser);
        self.wasser = ende..self.stuecke.len() as u32;
    }
}

/// Eckennummern eines Stücks, 17 × 17 Ecken. Je 128 Dreiecke bilden eine Gruppe aus
/// 8 × 8 Quadraten, je 32 darin eine Untergruppe aus 4 × 4.
#[must_use]
pub fn ecken() -> Vec<u16> {
    let n = 17_u16;
    // Verschränkte Bits: Benachbarte Quadrate folgen aufeinander.
    let gerade = |k: u16| (0..4).fold(0, |s, b| s | (k >> (2 * b) & 1) << b);
    (0..16 * 16_u16)
        .flat_map(|k| {
            let a = gerade(k >> 1) * n + gerade(k);
            [a, a + n, a + 1, a + 1, a + n, a + n + 1]
        })
        .collect()
}
