//! Auswahl der Netzstücke je Bild: ein Quadratbaum mit gleitenden Stufen.
//!
//! Jedes Stück hat 16 × 16 Quadrate. Ihre Kante wächst mit dem Abstand, damit
//! ein Quadrat im Bild überall wenige Punkte breit ist. Den Übergang zwischen
//! den Stufen macht der Shader (`netz_ort`), deshalb entstehen keine Risse.

use crate::umzug::zellen;
use glam::{IVec2, Mat4, UVec2, Vec2, Vec3, Vec4};
use szene::{
    Bucht,
    bereich::{Bereich, MITTIG, Umzug},
    bild::{FEUERSICHT, SCHATTEN_SICHTEN},
    felder::{BODEN_ZELLE, FERNE, GEBIET},
};

/// Quadrate je Kante eines Stücks.
pub const STUECK: u32 = 16;
/// Reichweite einer Stufe in Quadratkanten, wie `REICHWEITE` im Shader.
const REICHWEITE: f32 = 190.0;
/// Feinste Quadratkante in Metern.
const FEIN: f32 = GEBIET / 65_536.0;
const RASTER: usize = 1024;

/// Kleinste und grösste Höhe über Quadraten von 1 m bis 1024 m.
struct Hoehen {
    stufen: Vec<Vec<Vec2>>,
}

impl Hoehen {
    #[expect(clippy::cast_precision_loss)]
    #[expect(clippy::disallowed_methods, reason = "Laden: Netz des Strands")]
    fn neu(bucht: &Bucht) -> Self {
        let mut ecken = vec![0.0_f32; (RASTER + 1) * (RASTER + 1)];
        let teile = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        let zeilen = (RASTER + 1).div_ceil(teile);
        std::thread::scope(|s| {
            for (t, block) in ecken.chunks_mut(zeilen * (RASTER + 1)).enumerate() {
                s.spawn(move || {
                    for (k, h) in block.iter_mut().enumerate() {
                        let (i, j) = (k % (RASTER + 1), t * zeilen + k / (RASTER + 1));
                        let p = Vec2::new(i as f32, j as f32) - FERNE * 0.5;
                        *h = bucht.sandhoehe(p).max(bucht.grundhoehe(p));
                    }
                });
            }
        });
        let e = |i: usize, j: usize| ecken[j * (RASTER + 1) + i];
        let mut stufen = vec![
            (0..RASTER * RASTER)
                .map(|k| {
                    let (i, j) = (k % RASTER, k / RASTER);
                    let w = [e(i, j), e(i + 1, j), e(i, j + 1), e(i + 1, j + 1)];
                    let von = w.iter().copied().fold(f32::MAX, f32::min);
                    let bis = w.iter().copied().fold(f32::MIN, f32::max);
                    // Rippeln und kleine Buckel zwischen den Stützpunkten, dazu
                    // die Hügel unter Büscheln.
                    Vec2::new(von - 0.35, bis + 0.35)
                })
                .collect::<Vec<_>>(),
        ];
        let mut n = RASTER;
        while n > 1 {
            let (alt, m) = (&stufen[stufen.len() - 1], n / 2);
            let neu = (0..m * m)
                .map(|k| {
                    let (i, j) = (k % m * 2, k / m * 2);
                    [
                        alt[j * n + i],
                        alt[j * n + i + 1],
                        alt[j * n + n + i],
                        alt[j * n + n + i + 1],
                    ]
                    .into_iter()
                    .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.max(b.y)))
                    .unwrap_or(Vec2::ZERO)
                })
                .collect();
            stufen.push(neu);
            n = m;
        }
        Self { stufen }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn bereich(&self, ecke: Vec2, kante: f32) -> Vec2 {
        let stufe = (kante.max(1.0).log2().round() as usize).min(self.stufen.len() - 1);
        let n = RASTER >> stufe;
        // Die Stücke liegen nicht auf dem Raster, ihre Ränder können ins Nachbarfeld
        // reichen.
        let feld = |v: f32| {
            let k = ((v + FERNE * 0.5) / (RASTER / n) as f32).max(0.0) as usize;
            k.min(n - 1)
        };
        let innen = kante * 1e-3;
        let (von, bis) = (ecke + innen, ecke + kante - innen);
        (feld(von.y)..=feld(bis.y))
            .flat_map(|j| (feld(von.x)..=feld(bis.x)).map(move |i| j * n + i))
            .map(|k| self.stufen[stufe][k])
            .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.max(b.y)))
            .unwrap_or(Vec2::ZERO)
    }
}

/// Felder je Kante des Bereichs, eines misst 1,024 m.
const M: u32 = 64;
/// So viele Stufen von [`Bereichshoehen`] sind auf Umzugsschritte ausgerichtet.
const M_STUFEN: u32 = 3;

/// Kleinste und grösste Höhe je Feld des Bereichs, jedes an seinem Platz. Wandert mit.
struct Bereichshoehen {
    /// Felder von 1,024, 2,048 und 4,096 m.
    stufen: [Vec<Vec2>; M_STUFEN as usize],
}

/// Höhen je halbes Feld, damit auch eine Kuppe mitten im Feld zählt.
#[expect(clippy::cast_precision_loss)]
fn feldhoehe(bucht: &Bucht, feld: IVec2) -> Vec2 {
    let mitte = Bereich::zellort(feld, M);
    let halb = 0.5 * GEBIET / M as f32;
    (0..9)
        .map(|k| mitte + (IVec2::new(k % 3, k / 3) - 1).as_vec2() * halb)
        .map(|p| Vec2::splat(bucht.sandhoehe(p).max(bucht.grundhoehe(p))))
        .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.max(b.y)))
        .unwrap_or(Vec2::ZERO)
}

/// Stelle einer Weltzelle in einem Feld mit `n` Zellen je Kante.
fn stelle(zelle: IVec2, n: u32) -> usize {
    let p = Bereich::platz(zelle, n).as_uvec2();
    (p.y * n + p.x) as usize
}

impl Bereichshoehen {
    fn neu(bucht: &Bucht, bereich: &Bereich) -> Self {
        let mut neu = Self {
            stufen: std::array::from_fn(|i| vec![Vec2::ZERO; (M >> i).pow(2) as usize]),
        };
        let platz = |k: u32| UVec2::new(k % M, k / M).as_ivec2();
        let felder = (0..M * M).map(|k| bereich.zelle_am_platz(platz(k), M));
        neu.eintragen(&felder.map(|f| (f, feldhoehe(bucht, f))).collect::<Vec<_>>());
        neu
    }

    fn eintragen(&mut self, felder: &[(IVec2, Vec2)]) {
        for (f, h) in felder {
            self.stufen[0][stelle(*f, M)] = *h;
        }
        for stufe in 1..M_STUFEN {
            let n = M >> stufe;
            let erste = |f: &&IVec2| (**f & ((1 << stufe) - 1)) == IVec2::ZERO;
            for f in felder.iter().map(|(f, _)| f).filter(erste) {
                let hier = *f >> stufe;
                let weit = [IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE]
                    .map(|o| self.stufen[stufe as usize - 1][stelle(hier * 2 + o, n * 2)])
                    .into_iter()
                    .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.max(b.y)));
                self.stufen[stufe as usize][stelle(hier, n)] = weit.unwrap_or(Vec2::ZERO);
            }
        }
    }

    fn bereich(&self, lage: &Bereich, ecke: Vec2, kante: f32) -> Vec2 {
        let felder = (kante * M as f32 / GEBIET).max(1.0);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let stufe = (felder.log2().round() as u32).min(M_STUFEN - 1);
        let n = M >> stufe;
        let [von, bis] = innere(lage, ecke, kante, n);
        (von.y..=bis.y)
            .flat_map(|z| (von.x..=bis.x).map(move |x| IVec2::new(x, z)))
            .map(|f| self.stufen[stufe as usize][stelle(f, n)])
            .reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.max(b.y)))
            .unwrap_or(Vec2::ZERO)
    }
}

/// Felder, die ein Umzug bringt.
pub fn neue_felder(umzug: &Umzug) -> Vec<IVec2> {
    umzug.streifen(M).iter().flat_map(zellen).collect()
}

/// Kleinste und grösste Höhe dieser Felder.
pub fn neue_hoehen(bucht: &Bucht, felder: &[IVec2]) -> Vec<(IVec2, Vec2)> {
    (felder.iter())
        .map(|f| (*f, feldhoehe(bucht, *f)))
        .collect()
}

/// Erste und letzte Weltzelle eines Quadrats bei `n` Zellen je Kante, auf den Bereich
/// begrenzt.
fn innere(lage: &Bereich, ecke: Vec2, kante: f32, n: u32) -> [IVec2; 2] {
    let ab = (lage.ecke() - MITTIG) * (n / 16).cast_signed();
    let innen = kante * 1e-3;
    [ecke + innen, ecke + kante - innen]
        .map(|p| Bereich::zelle(p, n).clamp(ab, ab + n.cast_signed() - 1))
}

enum Hoehenquelle {
    /// Das ganze Land der alten Bucht, sie wandert nie.
    Land(Hoehen),
    Bereich(Bereichshoehen),
}

pub struct Netz {
    hoehen: Hoehenquelle,
    /// Kante des gezeichneten Quadrats um die Mitte des Bereichs in m.
    wurzel: f32,
    /// Felder des Bereichs, in denen das Nahfeld schon war, jedes an seinem Platz. Dort
    /// können Gruben und Haufen weit von der Ausgangsform abweichen.
    veraendert: Vec<bool>,
    /// xy Ecke, z Quadratkante, w 1 bei gleitender Stufe.
    pub stuecke: Vec<Vec4>,
    /// Beginn und Ende in `stuecke`: zuerst das Bild, dann die Schattenstufen.
    pub bereiche: [std::ops::Range<u32>; SCHATTEN_SICHTEN + 1],
}

/// Prüft einen Quader gegen die Seiten der Sicht. Nur seitlich, die nahe und
/// ferne Ebene sparen beim Boden nichts.
fn sichtbar(m: &Mat4, von: Vec3, bis: Vec3) -> bool {
    let z = m.transpose();
    [
        z.w_axis + z.x_axis,
        z.w_axis - z.x_axis,
        z.w_axis + z.y_axis,
        z.w_axis - z.y_axis,
    ]
    .iter()
    .all(|e| {
        let n = e.truncate();
        let p = Vec3::select(n.cmpge(Vec3::ZERO), bis, von);
        n.dot(p) + e.w >= 0.0
    })
}

impl Netz {
    pub fn neu(bucht: &Bucht, bereich: &Bereich) -> Self {
        // Hat das Gelände ein Blatt, zeichnet `landbild` alles ausserhalb.
        let (hoehen, wurzel) = if bucht.gelaende().hoehenraster().is_some() {
            let hoehen = Bereichshoehen::neu(bucht, bereich);
            (Hoehenquelle::Bereich(hoehen), GEBIET)
        } else {
            (Hoehenquelle::Land(Hoehen::neu(bucht)), FERNE)
        };
        Self {
            hoehen,
            wurzel,
            veraendert: vec![false; (M * M) as usize],
            stuecke: Vec::new(),
            bereiche: Default::default(),
        }
    }

    /// Merkt sich den Ort des Nahfelds.
    pub fn nahfeld(&mut self, bereich: &Bereich, ecke: Vec2, kante: f32) {
        let [von, bis] = innere(bereich, ecke, kante, M);
        for z in von.y..=bis.y {
            for x in von.x..=bis.x {
                self.veraendert[stelle(IVec2::new(x, z), M)] = true;
            }
        }
    }

    /// Der Bereich ist umgezogen, die neuen Felder sind unberührt. `neu` kommt aus
    /// [`neue_hoehen`].
    pub fn umziehen(&mut self, neu: &[(IVec2, Vec2)]) {
        for (f, _) in neu {
            self.veraendert[stelle(*f, M)] = false;
        }
        if let Hoehenquelle::Bereich(h) = &mut self.hoehen {
            h.eintragen(neu);
        }
    }

    fn quader(&self, bereich: &Bereich, ecke: Vec2, kante: f32) -> (Vec3, Vec3) {
        let mut h = match &self.hoehen {
            Hoehenquelle::Land(h) => h.bereich(ecke, kante),
            Hoehenquelle::Bereich(h) => h.bereich(bereich, ecke, kante),
        };
        let ab = ecke - bereich.mitte();
        let drin = (ab + kante).cmpge(Vec2::splat(-GEBIET * 0.5)).all()
            && ab.cmple(Vec2::splat(GEBIET * 0.5)).all();
        if drin {
            let [von, bis] = innere(bereich, ecke, kante, M);
            let mut felder =
                (von.y..=bis.y).flat_map(|z| (von.x..=bis.x).map(move |x| IVec2::new(x, z)));
            if felder.any(|f| self.veraendert[stelle(f, M)]) {
                h += Vec2::new(-1.6, 3.0);
            }
        }
        (
            Vec3::new(ecke.x, h.x, ecke.y),
            Vec3::new(ecke.x + kante, h.y, ecke.y + kante),
        )
    }

    /// `auge.w` ist die Höhe des Auges über dem Boden, `faellig` nennt je Bit eine
    /// Schattenstufe, die dieses Bild neu zeichnet. Die übrigen bleiben leer.
    #[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn waehlen(
        &mut self,
        bereich: &Bereich,
        auge: Vec4,
        sicht: &Mat4,
        schatten: &[Mat4; SCHATTEN_SICHTEN],
        faellig: u32,
    ) {
        self.stuecke.clear();
        let anfang = bereich.mitte() - self.wurzel * 0.5;
        let mut stapel = vec![(anfang, self.wurzel)];
        while let Some((ecke, kante)) = stapel.pop() {
            let (von, bis) = self.quader(bereich, ecke, kante);
            if !sichtbar(sicht, von, bis) {
                continue;
            }
            let quad = kante / STUECK as f32;
            let p = Vec2::new(auge.x, auge.z);
            let d = (p.clamp(ecke, ecke + kante) - p).extend(auge.w).length();
            if quad > FEIN && d < quad * 0.5 * REICHWEITE {
                let h = kante * 0.5;
                for v in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                    stapel.push((ecke + v * h, h));
                }
            } else {
                self.stuecke.push(Vec4::new(ecke.x, ecke.y, quad, 1.0));
            }
        }
        let mut ende = self.stuecke.len() as u32;
        self.bereiche[0] = 0..ende;
        // Bei tiefer Sonne zieht sich eine Stufe weit über den Boden, dort genügen
        // gröbere Quadrate. Die Tiefe der Karte läuft entlang der Sonnenrichtung.
        let sonne = schatten[0].row(2).truncate().normalize_or_zero();
        let tief = sonne.y.abs() < 0.45;
        for (i, m) in schatten.iter().enumerate() {
            let fein = if i == FEUERSICHT { 2 } else { i };
            // Sechzehn Texel der Schattenkarte je Quadrat. Rippeln und
            // Spurkanten verfolgt der Bildshader selbst.
            let quad =
                BODEN_ZELLE * (1_u32 << fein) as f32 * if fein >= 2 && tief { 2.0 } else { 1.0 };
            if *m != Mat4::ZERO && faellig >> i & 1 == 1 {
                stapel.push((anfang, self.wurzel));
            }
            while let Some((ecke, kante)) = stapel.pop() {
                let (von, bis) = self.quader(bereich, ecke, kante);
                if !sichtbar(m, von, bis) {
                    continue;
                }
                if kante > quad * STUECK as f32 {
                    let h = kante * 0.5;
                    for v in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                        stapel.push((ecke + v * h, h));
                    }
                } else {
                    self.stuecke.push(Vec4::new(ecke.x, ecke.y, quad, 0.0));
                }
            }
            let neu = self.stuecke.len() as u32;
            self.bereiche[i + 1] = ende..neu;
            ende = neu;
        }
    }
}

/// Eckennummern eines Stücks, 17 × 17 Ecken.
pub fn ecken() -> Vec<u16> {
    let n = 17_u16;
    (0..16 * 16_u16)
        .flat_map(|k| {
            let a = k / 16 * n + k % 16;
            [a, a + n, a + 1, a + 1, a + n, a + n + 1]
        })
        .collect()
}
