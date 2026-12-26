//! Himmelslicht unter Bäumen.
//!
//! Ein Kronenfeld sagt je 2 m Boden, wie viel Laub in welcher Höhe steht. Daraus
//! entsteht rund um das Auge ein Raumraster: wie viel Himmel ein Ort sieht, und auf
//! welcher Seite. Blätter schwächen das Licht nach Beer und Lambert, siehe
//! `docs/recherche/licht-insel.md`, Abschnitt 5. Einzelne Lichtflecken der Sonne kommen
//! weiterhin aus den Schattenkarten.

use glam::{IVec2, Vec2, Vec3};
use kern::{
    aufgaben::{Arena, im_spiel},
    nebenbei::Reihe,
};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, OnceLock},
};
use szene::licht::{KRONEN_HOCH, KRONEN_N};

/// Kante einer Zelle in m. Wie in `licht.wgsl`.
pub const ZELLE: f32 = 2.0;
/// Halbe mittlere Schattenfläche der Blätter. Die Lücken zwischen den Kronen kennt das
/// Raster schon, ein Abzug dafür liess sechsmal zu viel Licht auf den Waldboden.
const DICHT: f32 = 0.5;
/// Blätter streuen und lassen durch. Im Grünen wirkt das Laub darum dünner: √(1 − 0,28).
const GRUEN: f32 = 0.849;
/// Höhenschichten des Laubs. Unterholz und Kronendach zählen getrennt, sonst sähe man flach
/// zwischen den Stämmen hindurch in den offenen Himmel.
const SCHICHTEN: usize = 24;
/// Nach so vielen m Weg entsteht das nächste Fenster.
const VORRAT: f32 = 24.0;

/// Laub eines Baums oder Buschs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Krone {
    /// Fuss des Stamms am Boden.
    pub ort: Vec3,
    /// Halbe Breite des Laubs in m.
    pub halb: f32,
    /// Unterkante und Oberkante des Laubs über dem Boden in m.
    pub unten: f32,
    pub oben: f32,
    /// Fläche aller Blätter in m², einseitig gezählt.
    pub blattflaeche: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Zelle {
    /// Blattfläche je Bodenfläche in jeder Schicht.
    laub: [f32; SCHICHTEN],
    /// Boden in m, gemittelt über die Kronen darüber.
    boden: f32,
}

/// Alle Kronen, nach Zellen summiert.
#[derive(Clone, Debug, Default)]
pub struct Kronenfeld {
    zellen: HashMap<IVec2, Zelle>,
    /// So weit über dem Boden reichen die Schichten, in m.
    hoch: f32,
}

impl Zelle {
    fn summe(&self) -> f32 {
        self.laub.iter().sum()
    }
}

impl Kronenfeld {
    #[must_use]
    pub fn neu(kronen: &[Krone]) -> Self {
        let mut zellen: HashMap<IVec2, Zelle> = HashMap::new();
        let hoch = kronen.iter().map(|k| k.oben).fold(4.0, f32::max);
        #[expect(clippy::cast_precision_loss)]
        let dick = hoch / SCHICHTEN as f32;
        for k in kronen {
            let mitte = Vec2::new(k.ort.x, k.ort.z);
            let halb = k.halb.max(0.5 * ZELLE);
            let von = ((mitte - halb) / ZELLE).floor().as_ivec2();
            let bis = ((mitte + halb) / ZELLE).floor().as_ivec2();
            // Vier Proben je Achse und Zelle, damit schmale Kronen nichts verlieren.
            let proben = |z: IVec2| {
                let drin = (0..16_i16).filter(|i| {
                    let teil = Vec2::new(f32::from(i % 4) + 0.5, f32::from(i / 4) + 0.5) / 4.0;
                    ((z.as_vec2() + teil) * ZELLE).distance(mitte) <= halb
                });
                drin.count()
            };
            let felder: Vec<_> = (von.y..=bis.y)
                .flat_map(|y| (von.x..=bis.x).map(move |x| IVec2::new(x, y)))
                .map(|z| (z, proben(z)))
                .filter(|(_, n)| *n > 0)
                .collect();
            let alle: usize = felder.iter().map(|(_, n)| n).sum();
            // Welcher Teil des Laubs in welcher Schicht liegt.
            let lang = (k.oben - k.unten).max(0.05);
            #[expect(clippy::cast_precision_loss)]
            let teile: [f32; SCHICHTEN] = std::array::from_fn(|i| {
                let von = i as f32 * dick;
                (k.unten + lang).min(von + dick) - k.unten.max(von)
            })
            .map(|m| m.max(0.0) / lang);
            for (z, n) in felder {
                #[expect(clippy::cast_precision_loss)]
                let laub = k.blattflaeche * n as f32 / alle as f32 / (ZELLE * ZELLE);
                let e = zellen.entry(z).or_default();
                let summe = e.summe() + laub;
                if summe <= 0.0 {
                    continue;
                }
                e.boden += (k.ort.y - e.boden) * laub / summe;
                for (da, teil) in e.laub.iter_mut().zip(teile) {
                    *da += laub * teil;
                }
            }
        }
        Self { zellen, hoch }
    }

    #[must_use]
    pub fn leer(&self) -> bool {
        self.zellen.is_empty()
    }

    /// Dasselbe Feld, von dessen Laub der Anteil `weg` an der Säule fehlt, 0 bis 1.
    fn gelichtet(&self, weg: impl Fn(Vec2) -> f32) -> Self {
        let zellen = self.zellen.iter().map(|(ort, z)| {
            let mitte = (ort.as_vec2() + 0.5) * ZELLE;
            // Ein Rest bleibt, sonst vergässe die Zelle ihre Bodenhöhe.
            let rest = (1.0 - weg(mitte)).clamp(1e-4, 1.0);
            let laub = z.laub.map(|l| l * rest);
            (*ort, Zelle { laub, ..*z })
        });
        Self {
            zellen: zellen.collect(),
            hoch: self.hoch,
        }
    }
}

/// Raumraster um das Auge, fertig für die Karte.
pub struct Fenster {
    /// Ecke in m, gehört in `LichtDaten`.
    pub ecke: Vec2,
    pub hoch: f32,
    /// Offener Himmel als Mittel und Richtung xyz, in halber Genauigkeit.
    pub offen: Vec<[u16; 4]>,
    /// Boden in m je Säule.
    pub boden: Vec<f32>,
}

/// Zahl zwischen -1 und 1 als halbe Gleitkommazahl. Unter 6e-5 wird sie null.
#[expect(clippy::cast_possible_truncation)]
fn halb(x: f32) -> u16 {
    let b = x.to_bits();
    let vorzeichen = (b >> 16) & 0x8000;
    let hoch = (b >> 23) & 0xff;
    if hoch <= 112 {
        return vorzeichen as u16;
    }
    (vorzeichen | ((hoch - 112) << 10) | ((b >> 13) & 0x3ff)) as u16
}

const N: usize = KRONEN_N as usize;
const H: usize = KRONEN_HOCH as usize;

/// Sinus der Höhe dreier Kränze und ihre Gewichte, nach Gauss über die Halbkugel.
const KRAENZE: [[f32; 2]; 3] = [[0.1127, 0.2778], [0.5, 0.4444], [0.8873, 0.2778]];
const RICHTUNGEN: u8 = 8;

/// Mittel und Richtung des offenen Himmels aus Durchlässen je Kranz und Richtung. Für
/// eine Fläche mit der Normalen n gilt danach `w + 2/3 · dot(xyz, n)`.
fn buendeln(durchlass: impl Fn(Vec3) -> f32) -> [f32; 4] {
    let (mut mittel, mut kosinus, mut seite) = (0.0, 0.0, Vec2::ZERO);
    for [auf, gewicht] in KRAENZE {
        for k in 0..RICHTUNGEN {
            let a = f32::from(k) * std::f32::consts::TAU / f32::from(RICHTUNGEN);
            let quer = Vec2::from_angle(a) * (1.0 - auf * auf).sqrt();
            let t = durchlass(Vec3::new(quer.x, auf, quer.y)) * gewicht / f32::from(RICHTUNGEN);
            mittel += t;
            kosinus += 2.0 * auf * t;
            seite += 1.5 * quer * t;
        }
    }
    [seite.x, 1.5 * (kosinus - mittel), seite.y, mittel]
}

/// Was alle Schichten eines Fensters brauchen.
struct Bau {
    von: IVec2,
    hoch: f32,
    /// Breiter als das Fenster, denn Strahlen gehen über den Rand hinaus.
    raster: Vec<Zelle>,
}

/// So viele Zellen stehen auf jeder Seite über.
const RAND: usize = 40;
const BREIT: usize = N + 2 * RAND;

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
impl Bau {
    fn neu(feld: &Kronenfeld, auge: Vec2) -> Self {
        let hoch = feld.hoch;
        let von = (auge / ZELLE).round().as_ivec2() - (N / 2) as i32;
        let raster = (0..BREIT * BREIT)
            .map(|i| {
                let p = IVec2::new((i % BREIT) as i32, (i / BREIT) as i32) - RAND as i32 + von;
                feld.zellen.get(&p).copied().unwrap_or_default()
            })
            .collect();
        Self { von, hoch, raster }
    }

    /// Einige Lagen einer Scheibe des Raumrasters. Alle Lagen von 128 Scheiben ergeben das
    /// Fenster.
    fn schicht(&self, z: usize, lagen: Range<usize>) -> Vec<[u16; 4]> {
        let Self { hoch, raster, .. } = self;
        let hoch = *hoch;
        let dick = hoch / SCHICHTEN as f32;
        let (rand, breit) = (RAND as i32, BREIT as i32);
        let durchlass = |start: Vec3, r: Vec3| {
            let quer = Vec2::new(r.x, r.z).length().max(1e-4);
            let lang = (0.75 / quer).min(1.0 / r.y);
            let mut tau = 0.0;
            let mut t = 0.5 * lang;
            loop {
                let p = start + r * t;
                if p.y >= hoch || tau > 20.0 {
                    break;
                }
                let (x, z) = (p.x.floor() as i32 + rand, p.z.floor() as i32 + rand);
                if x < 0 || z < 0 || x >= breit || z >= breit {
                    break;
                }
                let c = &raster[(z * breit + x) as usize];
                tau += c.laub[((p.y / dick) as usize).min(SCHICHTEN - 1)] / dick * lang;
                t += lang;
            }
            (-DICHT * GRUEN * tau).exp()
        };
        // Waagrecht in Zellen, senkrecht in m.
        let ort = |x: usize, y: usize, z: usize| {
            // Unten dichter, dort steht das Unterholz. `licht.wgsl` zieht dafür die Wurzel.
            let h = ((y as f32 + 0.5) / H as f32).powi(2) * hoch;
            Vec3::new(x as f32 + 0.5, h, z as f32 + 0.5)
        };
        lagen
            .flat_map(|y| (0..N).map(move |x| (x, y)))
            .map(|(x, y)| {
                let start = ort(x, y, z);
                let bund = buendeln(|r| durchlass(start, Vec3::new(r.x / ZELLE, r.y, r.z / ZELLE)));
                bund.map(|w| halb(w.clamp(-1.0, 1.0)))
            })
            .collect()
    }

    fn fenster(&self, schichten: &[Vec<[u16; 4]>], boden: Vec<f32>) -> Fenster {
        Fenster {
            ecke: self.von.as_vec2() * ZELLE,
            hoch: self.hoch,
            offen: schichten.concat(),
            boden,
        }
    }
}

impl Fenster {
    /// Rechnet auf allen Kernen und wartet darauf, 256 m Kante in rund 50 ms.
    #[must_use]
    pub fn neu(feld: &Kronenfeld, auge: Vec2) -> Self {
        let bau = Bau::neu(feld, auge);
        let schichten = im_spiel(Arena::Bild).sammeln(N, 1, |z| bau.schicht(z.start, 0..H));
        bau.fenster(&schichten, boden_fuellen(&bau.raster, BREIT, RAND))
    }
}

/// In so vielen Stücken entsteht nebenbei eine Scheibe. Am Stück hielt eine den Kern bis zu
/// 24 ms fest.
const JE_SCHEIBE: usize = 4;

/// Ein Fenster, das nebenbei entsteht, ein Stück nach dem anderen. Ein Kern braucht dafür
/// rund eine Sekunde.
struct Kommt {
    auge: Vec2,
    bau: Arc<OnceLock<Bau>>,
    boden: Arc<OnceLock<Vec<f32>>>,
    schichten: Reihe<Vec<[u16; 4]>>,
}

impl Kommt {
    fn bestellen(feld: Arc<Kronenfeld>, auge: Vec2) -> Self {
        let (bau, boden) = (Arc::new(OnceLock::new()), Arc::new(OnceLock::new()));
        let (eigener, unten) = (bau.clone(), boden.clone());
        // Das letzte Stück ist der Boden.
        let schichten = Reihe::starten(N * JE_SCHEIBE + 1, 1, 1, move |s| {
            let bau = eigener.get_or_init(|| Bau::neu(&feld, auge));
            let (z, teil) = (s.start / JE_SCHEIBE, s.start % JE_SCHEIBE);
            if z == N {
                unten.get_or_init(|| boden_fuellen(&bau.raster, BREIT, RAND));
                return Vec::new();
            }
            bau.schicht(z, teil * H / JE_SCHEIBE..(teil + 1) * H / JE_SCHEIBE)
        });
        Self {
            auge,
            bau,
            boden,
            schichten,
        }
    }

    /// Erst rufen, wenn alle Schichten da sind.
    fn holen(self) -> Option<Fenster> {
        let schichten = self.schichten.nehmen();
        Some((self.bau.get()?).fenster(&schichten, self.boden.get()?.clone()))
    }
}

/// Boden je Säule. Wo keine Krone steht, gilt der nächste bekannte.
fn boden_fuellen(raster: &[Zelle], breit: usize, rand: usize) -> Vec<f32> {
    let mut boden: Vec<Option<f32>> = raster
        .iter()
        .map(|z| (z.summe() > 0.0).then_some(z.boden))
        .collect();
    let bekannt = boden.iter().flatten().count();
    if bekannt == 0 {
        return vec![0.0; N * N];
    }
    // Jede Runde wächst das Bekannte um eine Zelle.
    while boden.iter().any(Option::is_none) {
        let alt = boden.clone();
        for (i, b) in boden.iter_mut().enumerate().filter(|(_, b)| b.is_none()) {
            let (x, z) = (i % breit, i / breit);
            let nachbarn = [
                (x > 0).then(|| i - 1),
                (x + 1 < breit).then(|| i + 1),
                (z > 0).then(|| i - breit),
                (z + 1 < breit).then(|| i + breit),
            ];
            let werte: Vec<f32> = nachbarn
                .into_iter()
                .flatten()
                .filter_map(|n| alt[n])
                .collect();
            if !werte.is_empty() {
                #[expect(clippy::cast_precision_loss)]
                let mittel = werte.iter().sum::<f32>() / werte.len() as f32;
                *b = Some(mittel);
            }
        }
    }
    (0..N * N)
        .map(|i| boden[(i / N + rand) * breit + i % N + rand].unwrap_or(0.0))
        .collect()
}

/// Hält das Fenster rund um das Auge. Es entsteht im Hintergrund.
#[derive(Default)]
pub struct Kronen {
    /// Wie gewachsen. Der Brand zählt immer von hier aus.
    voll: Option<Arc<Kronenfeld>>,
    feld: Option<Arc<Kronenfeld>>,
    /// Das Feld hat sich geändert, das Fenster zeigt noch das alte.
    veraltet: bool,
    mitte: Option<Vec2>,
    kommt: Option<Kommt>,
    /// xy Ecke, z Kehrwert der Kante, w Höhe. Null ohne Bäume.
    pub lage: glam::Vec4,
}

impl Kronen {
    pub fn setzen(&mut self, feld: Option<Kronenfeld>) {
        let voll = feld.filter(|f| !f.leer()).map(Arc::new);
        *self = Self {
            feld: voll.clone(),
            voll,
            ..Self::default()
        };
    }

    /// Siehe [`crate::Licht::kronen_lichten`].
    pub fn lichten(&mut self, weg: impl Fn(Vec2) -> f32) {
        if let Some(voll) = &self.voll {
            self.feld = Some(Arc::new(voll.gelichtet(weg)));
            self.veraltet = true;
        }
    }

    /// Ein neues Fenster, sobald es bereit ist. Das erste wartet.
    pub fn fuehren(&mut self, auge: Vec2) -> Option<Fenster> {
        let feld = self.feld.as_ref()?;
        let fertig = if self.mitte.is_none() {
            Some((auge, Fenster::neu(feld, auge)))
        } else {
            let da = self.kommt.take_if(|k| k.schichten.fertig());
            da.and_then(|k| Some((k.auge, k.holen()?)))
        };
        if let Some((ort, f)) = &fertig {
            self.mitte = Some(*ort);
            #[expect(clippy::cast_precision_loss)]
            let kante = N as f32 * ZELLE;
            self.lage = f.ecke.extend(1.0 / kante).extend(f.hoch);
        }
        let weit = self.mitte.is_some_and(|m| m.distance(auge) > VORRAT);
        if (weit || self.veraltet) && self.kommt.is_none() {
            self.veraltet = false;
            self.kommt = Some(Kommt::bestellen(Arc::clone(feld), auge));
        }
        fertig.map(|(_, f)| f)
    }
}
