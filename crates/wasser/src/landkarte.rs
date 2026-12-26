//! Wo Wasser stehen kann, und ob davon etwas im Bild liegt.
//!
//! Mitten im Land kostete das Meer so viel wie am Strand: Das Netz ist um die Kamera am
//! dichtesten, dort liegt es aber unter dem Boden. Hier steht grob, wie tief das Gelände
//! reicht. Jede Antwort irrt nur zur sicheren Seite, darum ändert sich das Bild nicht.

use gelaende::gitter::{Gitter, Raster};
use glam::{DVec2, Mat4, Vec2, Vec3, Vec3Swizzles};
use std::collections::VecDeque;

/// Kante einer Zelle in m
const ZELLE: f64 = 32.0;
/// So tief darf der Boden unter dem Höhenraster liegen, etwa in einer Grube.
const GRUBE: f32 = 2.0;
/// Um so viel fällt übergeschwapptes Wasser je m Weg. Nach Manning flösse 0,5 m tiefes
/// Wasser dabei im Bewuchs mit 0,6 m³/s je m Kante, auf Sand mit 1,8. Über 7 m Freibord
/// wirft eine See von 5 m nach der Deichformel im Mittel 0,16 [V].
const REIBT: f32 = 0.01;
/// So tief ist übergeschwapptes Wasser im Verhältnis dazu, wie weit die Welle die Kante
/// überragt. Auf Deichkronen misst man ein Fünftel bis ein Drittel [V], tiefer als
/// [`SCHWALL`] in m wird es an Land nicht.
const SCHWAPPT: f32 = 1.0 / 3.0;
const SCHWALL: f32 = 2.0;
/// Gischt über dem höchsten Kamm in m
const GISCHT: f32 = 10.0;
/// Bis hierher reicht das Meer ausserhalb des Blatts, in m
const FERN: f32 = 100_000.0;
const SEKTOREN: u16 = 32;
/// Zugabe am Bildrand
const RAND: f32 = 1.05;

pub struct Landkarte {
    raster: Raster,
    /// Tiefster Punkt je Zelle
    tief: Vec<f32>,
    flut: Flut,
    /// Wo bei dieser [`Flut`] Wasser hinkommen könnte
    nass: Vec<bool>,
}

/// Wie hoch und wie weit Wasser vom Meer her höchstens kommt, in m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flut {
    /// Stand ohne Wellen, bei Flut und Sturm
    pub still: f32,
    /// So viel höher schlagen Wellen und Auflauf am Ufer
    pub wellen: f32,
    /// So weit läuft eine Welle über Land
    pub weit: f32,
}

impl Flut {
    /// `see` nennt Höhe der langen Wellen in m und ihre Periode in s, `schwere` steht in m/s².
    #[must_use]
    pub fn neu(still: f32, see: [f32; 2], schwere: f32) -> Self {
        // Kämme und Auflauf, reichlich. Mehr als etwa 1,5 Wellenhöhen misst man auch an
        // steilen Ufern kaum.
        let wellen = 3.0 * see[0];
        // Auch wer reibungsfrei aus dieser Höhe käme, liefe nur eine halbe Periode lang
        // landeinwärts, dann zieht die Welle zurück. Hier zählt die ganze.
        let weit = (2.0 * schwere * wellen).sqrt() * see[1];
        // In Stufen nach oben, sonst wäre bei jedem Bild alles neu zu rechnen.
        let auf = |w: f32, stufe: f32| (w / stufe).ceil() * stufe;
        Self {
            still: auf(still, 0.5),
            wellen: auf(wellen, 0.5),
            weit: auf(weit, ZELLE as f32),
        }
    }

    /// Höchste Stelle, die Wasser erreichen kann
    #[must_use]
    pub fn hoch(&self) -> f32 {
        self.still + self.wellen
    }
}

/// Lage des nächsten Wassers
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wassernaehe {
    /// Näher am Auge liegt sicher keines, in m.
    pub weit: f32,
    /// Falsch, wenn sicher keines im Bild ist.
    pub im_bild: bool,
}

impl Wassernaehe {
    /// Gilt, wo niemand das Gelände kennt.
    pub const UEBERALL: Self = Self {
        weit: 0.0,
        im_bild: true,
    };
}

impl Landkarte {
    pub fn neu(hoehen: &Gitter<f32>) -> Self {
        let fein = hoehen.raster;
        let raster = fein.mit_weite(ZELLE);
        let teiler = fein.n / raster.n;
        let tief = (0..raster.n * raster.n)
            .map(|k| {
                // Eine Zelle mehr ringsum, denn dazwischen wird gemischt.
                let von = |i: usize| (i * teiler).saturating_sub(1);
                let bis = |i: usize| ((i + 1) * teiler + 1).min(fein.n);
                let (i, j) = (k % raster.n, k / raster.n);
                (von(j)..bis(j))
                    .flat_map(|z| &hoehen.werte[z * fein.n + von(i)..z * fein.n + bis(i)])
                    .fold(f32::INFINITY, |a, b| a.min(*b))
            })
            .collect();
        let mut karte = Self {
            nass: Vec::new(),
            flut: Flut::default(),
            raster,
            tief,
        };
        karte.fluten();
        karte
    }

    /// Setzt, wie hoch das Wasser steigen kann.
    pub fn steigen(&mut self, flut: Flut) {
        if flut != self.flut {
            self.flut = flut;
            self.fluten();
        }
    }

    fn nachbarn(n: usize, k: usize) -> impl Iterator<Item = usize> {
        let (i, j) = (k % n, k / n);
        (j.saturating_sub(1)..=(j + 1).min(n - 1))
            .flat_map(move |z| (i.saturating_sub(1)..=(i + 1).min(n - 1)).map(move |x| z * n + x))
    }

    /// Eine Welle verliert landeinwärts gleichmässig an Höhe. Was sie über eine Kante
    /// wirft, läuft dahinter noch bergab, so weit es geht.
    fn fluten(&mut self) {
        let (n, flut) = (self.raster.n, self.flut);
        #[expect(clippy::cast_possible_truncation)]
        let weite = self.raster.weite as f32;
        // Abstand in Zellen, schräg wie gerade gezählt und damit eher zu klein.
        let mut abstand = vec![u32::MAX; n * n];
        let mut reihe: VecDeque<usize> = (0..n * n)
            .filter(|&k| {
                let (i, j) = (k % n, k / n);
                // Ausserhalb des Blatts ist überall Meer.
                let rand = i == 0 || j == 0 || i + 1 == n || j + 1 == n;
                rand || self.tief[k] < flut.still + GRUBE
            })
            .collect();
        for k in &reihe {
            abstand[*k] = 0;
        }
        while let Some(k) = reihe.pop_front() {
            for m in Self::nachbarn(n, k) {
                if abstand[m] == u32::MAX {
                    abstand[m] = abstand[k] + 1;
                    reihe.push_back(m);
                }
            }
        }
        self.nass = vec![false; n * n];
        // So hoch steht je Zelle höchstens, was darüber hinausläuft
        let mut stand = vec![f32::NEG_INFINITY; n * n];
        for k in 0..n * n {
            #[expect(clippy::cast_precision_loss)]
            let weg = abstand[k].saturating_sub(1) as f32 * weite;
            let rest = (1.0 - weg / flut.weit.max(1.0)).max(0.0);
            let hoch = flut.still + flut.wellen * rest;
            let ueber = hoch - self.tief[k];
            self.nass[k] = ueber > -GRUBE;
            if ueber > 0.0 {
                stand[k] = self.tief[k] + (SCHWAPPT * ueber).min(SCHWALL);
                reihe.push_back(k);
            }
        }
        while let Some(k) = reihe.pop_front() {
            for m in Self::nachbarn(n, k) {
                let hoch = stand[k].min(self.tief[m] + SCHWALL) - REIBT * weite;
                if self.tief[m] < hoch && stand[m] < hoch {
                    stand[m] = hoch;
                    self.nass[m] = true;
                    reihe.push_back(m);
                }
            }
        }
    }

    fn blatt(&self) -> [Vec2; 2] {
        let kante = self.raster.n as f64 * self.raster.weite;
        [self.raster.ecke, self.raster.ecke + kante].map(|p| p.as_vec2())
    }

    /// Zellen, in denen Wasser stehen könnte, mit ihren Ecken
    fn nasse(&self) -> impl Iterator<Item = [Vec2; 2]> {
        let r = self.raster;
        self.nass
            .iter()
            .enumerate()
            .filter(|(_, nass)| **nass)
            .map(move |(k, _)| {
                let ecke = r.ecke + DVec2::new((k % r.n) as f64, (k / r.n) as f64) * r.weite;
                [ecke, ecke + r.weite].map(|p| p.as_vec2())
            })
    }

    /// Steht im Quadrat um `mitte` sicher kein Wasser?
    pub fn trocken(&self, mitte: Vec2, halb: f32) -> bool {
        let [von, bis] = self.blatt();
        (mitte - halb).cmpge(von).all()
            && (mitte + halb).cmple(bis).all()
            && self
                .nasse()
                .all(|[a, b]| (a - mitte).max(mitte - b).max_element() > halb)
    }

    pub fn naehe(&self, auge: Vec3, proj_sicht: &Mat4) -> Wassernaehe {
        let hoch = self.flut.hoch();
        let [von, bis] = self.blatt();
        let p = auge.xz();
        let rand = (p - von).min(bis - p).min_element();
        if rand <= 0.0 {
            return Wassernaehe::UEBERALL;
        }
        let sichtbar = |ecken: [Vec2; 4]| im_bild(proj_sicht, ecken, [-hoch, hoch + GISCHT]);
        // Ausserhalb des Blatts ist überall Meer.
        let nah = 0.99 * rand;
        let mut n = Wassernaehe {
            weit: rand,
            im_bild: (0..SEKTOREN).any(|i| {
                let strahl = |i: u16| {
                    Vec2::from_angle(std::f32::consts::TAU * f32::from(i) / f32::from(SEKTOREN))
                };
                let (a, b) = (strahl(i), strahl(i + 1));
                sichtbar([p + a * nah, p + b * nah, p + a * FERN, p + b * FERN])
            }),
        };
        for [a, b] in self.nasse() {
            n.weit = n.weit.min((a - p).max(p - b).max(Vec2::ZERO).length());
            n.im_bild = n.im_bild || sichtbar([a, b, Vec2::new(a.x, b.y), Vec2::new(b.x, a.y)]);
        }
        n
    }
}

/// Falsch, wenn vom Quadrat um `mitte` sicher kein Wasser im Bild ist, auch keine Gischt.
pub fn quadrat_im_bild(proj_sicht: &Mat4, mitte: Vec2, halb: f32, hoch: f32) -> bool {
    let ecken = [[-1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [1.0, -1.0]];
    let ecken = ecken.map(|e| mitte + halb * Vec2::from(e));
    im_bild(proj_sicht, ecken, [-hoch, hoch + GISCHT])
}

/// Falsch, wenn alle Ecken der Säule jenseits derselben Seite des Bilds liegen.
fn im_bild(proj_sicht: &Mat4, ecken: [Vec2; 4], hoehen: [f32; 2]) -> bool {
    let mut draussen = [true; 5];
    for e in ecken {
        for y in hoehen {
            let q = *proj_sicht * Vec3::new(e.x, y, e.y).extend(1.0);
            let w = RAND * q.w;
            for (d, hier) in
                draussen
                    .iter_mut()
                    .zip([q.x < -w, q.x > w, q.y < -w, q.y > w, q.w <= 0.0])
            {
                *d &= hier;
            }
        }
    }
    !draussen.contains(&true)
}
