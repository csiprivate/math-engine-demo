//! Land ausserhalb des gerechneten Gebiets für die Grafikkarte.
//!
//! Der gröbste Ring ist das ganze Blatt des Geländes. Darüber liegen Ringe um
//! die Kamera mit gleich vielen, aber kleineren Zellen. Höhen und Böden kommen
//! aus [`Gelaende`], also aus derselben Rechnung wie für Spieler, Physik und
//! Server. Der Hintergrund rechnet nur die Streifen, die beim Gehen neu dazukommen.
//!
//! Zahl und Grösse der Ringe folgen aus dem Raster des Geländes, siehe
//! [`stufen`].

use crate::landschaft::SANDTIEFE;
use bytemuck::{Pod, Zeroable};
use gelaende::boden::{BLOCKWERK, KORALLENSAND, VULKANSAND};
use gelaende::feinform::ARTEN;
use gelaende::gitter::{Raster, zeilenweise};
use gelaende::{Boden, Gelaende};
use glam::{DVec2, IVec2, Vec2, ivec2};
use grafik::{Geraet, wgpu};
use kern::{
    aufgaben::{Arena, im_spiel},
    nebenbei::Reihe,
    waechter::{Angabe, Folge},
};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So viele Ringe fasst `Ringlage` in `ringe.wgsl`, WGSL verlangt dort eine
/// feste Zahl. Bei vierfacher Weite je Ring reicht das von 0,25 m bis 4 km je
/// Zelle. Braucht ein Gelände mehr, bricht [`stufen`] ab.
const PLAETZE: usize = 8;
/// Zellen des feinsten Rings in m. Der Fuss tastet mit 0,28 m Abstand.
pub const FEINSTE: f64 = 0.25;
/// Jeder Ring ist so viel gröber als der nächste.
const SPRUNG: f64 = 4.0;
/// Um so viele Zellen rückt ein Ring auf einmal nach.
const RUCK: i32 = 32;
/// So viele Blöcke rechnet der Hintergrund für einen Ring zugleich. Bis zum nächsten Streifen
/// vergehen auch im Rennen fast zwei Sekunden. Ein Streifen aus 512 Zellen brauchte auf zwei
/// Kernen 14 bis 30 ms (23. Dezember 2026, belegter Rechner).
const NEBENHER: usize = 2;
/// Ungefähr so viele Zellen hat ein Block. Er dauert wenige ms, dann kommt andere Arbeit dran.
const BLOCK: usize = 2048;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Ring {
    ecke: Vec2,
    null_ort: Vec2,
    weite: f32,
    kante: f32,
    frei: Vec2,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Ringlage {
    ringe: [Ring; PLAETZE],
    zahl: u32,
    zellen: i32,
    /// Mitte des Waldbodens, siehe [`crate::waldboden`]
    waldmitte: Vec2,
}

/// Weiten der Zellen vom feinsten Ring bis zum ganzen Blatt.
///
/// # Panics
///
/// Wenn das Blatt mehr Ringe braucht, als der Shader fasst.
#[must_use]
pub fn stufen(blatt: Raster) -> Vec<f64> {
    let mut weiten: Vec<f64> = std::iter::successors(Some(FEINSTE), |w| Some(w * SPRUNG))
        .take_while(|w| *w < blatt.weite * 0.99)
        .collect();
    weiten.push(blatt.weite);
    assert!(
        weiten.len() <= PLAETZE,
        "{} Ringe nötig, der Shader fasst {PLAETZE}",
        weiten.len()
    );
    weiten
}

/// Was die Ringe bisher gekostet haben, zum Melden.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Auslastung {
    pub zellen: u64,
    pub umzuege: u32,
    /// Längster Umzug von der Bestellung bis zum Einsetzen.
    pub laengster: Duration,
    /// Bilder, in denen ein Umzug noch rechnete. Das ist kein Mangel: Ein Ruck
    /// ist 32 Zellen gross, der Ring reicht 1024 Zellen um die Kamera. Beim
    /// feinsten sind das 8 gegen 256 m. Erst `verlassen` heisst zu spät.
    pub rechnend: u32,
    /// Bilder, in denen die Kamera einen Ring verlassen hatte. Dort lag nur der
    /// nächstgröbere.
    pub verlassen: u32,
    /// Bytes auf der Grafikkarte.
    pub speicher: u64,
}

/// Ein gerechnetes Rechteck in Zellen des Rings.
pub(crate) struct Stueck {
    pub von: IVec2,
    pub gross: IVec2,
    pub hoehen: Vec<f32>,
    pub boden: Vec<[u8; 4]>,
    /// Aus [`dicke_packen`].
    pub loses: Vec<u8>,
}

/// Höhe und Boden einer Zelle, dazu die Dicke des Losen.
type Zelle = ((f32, [u8; 4]), u8);
type Zellen = Vec<Zelle>;

/// Ein Umzug, den der Hintergrund rechnet.
struct Umzug {
    ecke: IVec2,
    teile: Vec<(IVec2, IVec2)>,
    bloecke: Vec<(usize, Range<usize>)>,
    zellen: Reihe<Zellen>,
    seit: Instant,
}

struct Stufe {
    weite: f64,
    /// Zelle an der Ecke des gültigen Quadrats, vorher ist nichts gültig.
    ecke: Option<IVec2>,
    unterwegs: Option<Umzug>,
}

/// Werte des ganzen Blatts, ohne Grafikkarte gerechnet.
pub struct Blatt {
    pub(crate) raster: Raster,
    pub(crate) hoehen: Vec<f32>,
    pub(crate) boden: Vec<[u8; 4]>,
    pub(crate) loses: Vec<u8>,
}

fn anteil(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Vier Proben je Zelle, in Anteilen ihrer Kante.
const PROBEN: [DVec2; 4] = [
    DVec2::new(-0.25, -0.25),
    DVec2::new(0.25, -0.25),
    DVec2::new(-0.25, 0.25),
    DVec2::new(0.25, 0.25),
];

/// Die zwei häufigsten Bodenarten der Proben und der Anteil der zweiten. Mit
/// nur einer Probe zeichneten grobe Zellen ihr eigenes Raster nach.
fn boden_packen(proben: impl IntoIterator<Item = Boden>) -> [u8; 2] {
    let mut anteile = [0.0_f32; ARTEN];
    for b in proben {
        anteile[usize::from(b.art[0].0)] += 1.0 - b.mischung;
        anteile[usize::from(b.art[1].0)] += b.mischung;
    }
    let groesste = |anteile: &[f32; ARTEN]| {
        (0..ARTEN).fold(0, |g, i| if anteile[i] > anteile[g] { i } else { g })
    };
    let erste = groesste(&anteile);
    let menge = std::mem::take(&mut anteile[erste]);
    let zweite = groesste(&anteile);
    let rest = anteile[zweite];
    [
        (erste | zweite << 4) as u8,
        byte(rest / (menge + rest).max(1e-6)),
    ]
}

/// Grösste Dicke des losen Bodens in m, die ein Byte fasst. Wie `LOSES` in `ringe.wgsl`.
const LOSES: f32 = 4.0;

/// Dicke des losen Bodens in Schritten von 1,6 cm, so begrenzt wie im gerechneten Bereich.
/// Immer abgerundet und mit der dünnsten Probe: Auf blankem Fels steht genau 0.
fn dicke_packen(proben: &[Boden]) -> u8 {
    let duennste = proben.iter().fold(SANDTIEFE, |d, b| d.min(b.locker));
    (duennste / LOSES * 255.0).clamp(0.0, 255.0) as u8
}

/// Stufen je m Wassertiefe, 16 Bit reichen bis 15,5 m.
const TIEFENSTUFEN: f32 = 4096.0;
/// So hoch über dem Wasser zählt der Boden noch zum Ufer, in m. Tiefer sinkt der Wert nie.
const UFERHOCH: f32 = 0.5;

/// Tiefe von Bach oder Lagune in m, am Ufer unter 0, fern vom Wasser -0,5.
#[must_use]
pub fn wasserlage(g: &dyn Gelaende, p: DVec2) -> f32 {
    g.suesswasser(p).map_or(-UFERHOCH, |t| t.max(-UFERHOCH))
}

/// Tiefe von Bach oder Lagune in zwei Bytes, am Ufer unter 0. Das Meer zeichnet `wasser`.
/// `boden` ist die Höhe, die der Ring an diesem Ort zeigt.
fn tiefe_packen(g: &dyn Gelaende, p: DVec2, boden: f64) -> [u8; 2] {
    let tiefe = g
        .suesswasser(p)
        .map_or(-UFERHOCH, |t| t + (g.hoehe(p) - boden) as f32);
    (((tiefe + UFERHOCH) * TIEFENSTUFEN).clamp(0.0, 65535.0) as u16).to_be_bytes()
}

impl Blatt {
    /// Für ein Gelände mit Höhenraster, sonst `None`. Braucht rund eine Sekunde.
    #[must_use]
    pub fn neu(g: &dyn Gelaende) -> Option<Self> {
        let hoehen = g.hoehenraster()?;
        let raster = hoehen.raster;
        let mut zellen = vec![([0; 4], 0); raster.n * raster.n];
        zeilenweise(&mut zellen, raster.n, |j, zeile| {
            for (i, (z, loses)) in zeile.iter_mut().enumerate() {
                let p = raster.ort(i, j);
                let proben = PROBEN.map(|q| g.boden(p + q * raster.weite));
                let [arten, mischung] = boden_packen(proben);
                *loses = dicke_packen(&proben);
                *z = [arten, mischung, 0, 0];
                if hoehen.bei(i, j) > 0.0 {
                    let s = g.standort(p);
                    // Gras und Kraut überall, wo Wurzeln Platz haben und weder
                    // Salz noch Steilheit sie hindern.
                    // Sandstrand bleibt kahl, erst weit hinter der Krone keimt etwas.
                    let sand = [KORALLENSAND, VULKANSAND].contains(&proben[0].art[0]);
                    let strand = if sand {
                        0.6 * anteil(45.0, 90.0, g.ufer(p).abstand)
                    } else {
                        1.0
                    };
                    // Zwischen blanken Blöcken wächst kaum etwas.
                    let b = &proben[0];
                    let bloecke = f32::from(b.art[0] == BLOCKWERK) * (1.0 - b.mischung)
                        + f32::from(b.art[1] == BLOCKWERK) * b.mischung;
                    let decke = strand
                        * (1.0 - 0.9 * bloecke)
                        * anteil(0.30, 0.75, s.feuchte)
                        * anteil(0.08, 0.35, s.tiefe)
                        * anteil(0.45, 0.12, s.salz)
                        * anteil(66.0, 50.0, s.neigung)
                        * (1.0 - s.flut);
                    z[2] = byte(decke);
                    z[3] = byte(s.feuchte / 2.0);
                }
            }
        });
        let (boden, loses) = zellen.into_iter().unzip();
        Some(Self {
            raster,
            hoehen: hoehen.werte.clone(),
            boden,
            loses,
        })
    }
}

pub struct Ringe {
    waldmitte: Vec2,
    hoehen: wgpu::Texture,
    boden: wgpu::Texture,
    loses: wgpu::Texture,
    pub(crate) sicht_loses: wgpu::TextureView,
    pub(crate) sicht_hoehen: wgpu::TextureView,
    pub(crate) sicht_boden: wgpu::TextureView,
    pub(crate) lage: wgpu::Buffer,
    /// Vom feinsten zum gröbsten. Der letzte ist das Blatt und wandert nicht.
    stufen: Vec<Stufe>,
    blatt: Option<Raster>,
    form: Arc<dyn Gelaende>,
    auslastung: Auslastung,
}

impl Ringe {
    /// Ohne Blatt entstehen Platzhalter, und die Shader lesen die alte Bucht.
    #[must_use]
    /// `anfang` sind fertige Ringe, siehe [`anfangsringe`], dann wartet das erste
    /// [`Self::fuehren`] an ihrem Ort auf nichts.
    pub(crate) fn neu(
        g: &Geraet,
        form: &Arc<dyn Gelaende>,
        blatt: Option<&Blatt>,
        anfang: &[Stueck],
        waldmitte: Vec2,
    ) -> Self {
        let raster = blatt.map(|b| b.raster);
        let weiten = raster.map_or_else(Vec::new, stufen);
        let n = raster.map_or(1, |r| r.n as u32);
        let schichten = (weiten.len() as u32).max(1);
        let feld = |name, format| {
            g.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(name),
                size: wgpu::Extent3d {
                    width: n,
                    height: n,
                    depth_or_array_layers: schichten,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let hoehen = feld("Ringe Höhe", wgpu::TextureFormat::R32Float);
        let boden = feld("Ringe Boden", wgpu::TextureFormat::Rgba8Unorm);
        let loses = feld("Ringe Loses", wgpu::TextureFormat::R8Unorm);
        let sicht = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let mut s = Self {
            waldmitte,
            sicht_hoehen: sicht(&hoehen),
            sicht_boden: sicht(&boden),
            sicht_loses: sicht(&loses),
            hoehen,
            boden,
            loses,
            lage: g.uniform::<Ringlage>("Ringe Lage"),
            stufen: weiten
                .into_iter()
                .map(|weite| Stufe {
                    weite,
                    ecke: None,
                    unterwegs: None,
                })
                .collect(),
            blatt: raster,
            form: form.clone(),
            auslastung: Auslastung {
                speicher: u64::from(n) * u64::from(n) * u64::from(schichten) * 9,
                ..Auslastung::default()
            },
        };
        if let Some(b) = blatt {
            let letzte = s.stufen.len() - 1;
            let gross = IVec2::splat(b.raster.n as i32);
            s.hochladen(
                g,
                letzte,
                IVec2::ZERO,
                gross,
                (&b.hoehen, &b.boden, &b.loses),
            );
            s.stufen[letzte].ecke = Some(IVec2::ZERO);
            for (i, r) in anfang.iter().enumerate() {
                s.hochladen(g, i, r.von, r.gross, (&r.hoehen, &r.boden, &r.loses));
                s.stufen[i].ecke = Some(r.von);
            }
        }
        s.melden(g);
        s
    }

    /// Rückt die Ringe dorthin, wo sie der Vorlauf braucht, siehe [`mitte_vor_dem_vorlauf`].
    pub fn vor_dem_vorlauf(&mut self, g: &Geraet, anfang: DVec2) {
        if let Some(blatt) = self.blatt {
            self.fuehren(g, mitte_vor_dem_vorlauf(blatt, anfang), true);
        }
    }

    #[must_use]
    pub fn hoehen(&self) -> &wgpu::TextureView {
        &self.sicht_hoehen
    }

    /// Uniform `Ringlage`.
    #[must_use]
    pub fn lage(&self) -> &wgpu::Buffer {
        &self.lage
    }

    /// Zellen des feinsten Rings in m, `None` ohne Ringe.
    #[must_use]
    pub fn feinste(&self) -> Option<f64> {
        self.blatt.and(self.stufen.first()).map(|s| s.weite)
    }

    #[must_use]
    pub fn auslastung(&self) -> Auslastung {
        self.auslastung
    }

    /// Ort der Zelle 0. Das Blatt beginnt an seiner Ecke, die Ringe am Nullpunkt.
    fn null_ort(&self, stufe: usize) -> DVec2 {
        match self.blatt {
            Some(b) if stufe + 1 == self.stufen.len() => b.ecke,
            _ => DVec2::ZERO,
        }
    }

    fn melden(&self, g: &Geraet) {
        let n = self.blatt.map_or(0, |b| b.n as i32);
        let mut lage = Ringlage {
            zahl: self.stufen.len() as u32,
            zellen: n,
            waldmitte: self.waldmitte,
            ..Ringlage::default()
        };
        for (i, s) in self.stufen.iter().enumerate() {
            let null = self.null_ort(i);
            let ecke = s.ecke.unwrap_or_default().as_dvec2() * s.weite + null;
            lage.ringe[i] = Ring {
                ecke: ecke.as_vec2(),
                null_ort: null.as_vec2(),
                weite: s.weite as f32,
                kante: s.ecke.map_or(0.0, |_| (f64::from(n) * s.weite) as f32),
                frei: Vec2::ZERO,
            };
        }
        g.schreiben(&self.lage, &[lage]);
    }

    /// Schreibt ein Rechteck, am Rand der Textur in bis zu vier Teilen.
    fn hochladen(
        &self,
        g: &Geraet,
        stufe: usize,
        von: IVec2,
        gross: IVec2,
        (hoehen, boden, loses): (&[f32], &[[u8; 4]], &[u8]),
    ) {
        let n = self.hoehen.width() as i32;
        let rest = |v: i32| v.rem_euclid(n);
        let teile = |von: i32, gross: i32| {
            let ab = rest(von);
            let erster = gross.min(n - ab);
            [(ab, 0, erster), (0, erster, gross - erster)]
        };
        for (ty, qy, hoch) in teile(von.y, gross.y) {
            for (tx, qx, breit) in teile(von.x, gross.x) {
                if breit <= 0 || hoch <= 0 {
                    continue;
                }
                let ort = |textur| wgpu::TexelCopyTextureInfo {
                    texture: textur,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: tx as u32,
                        y: ty as u32,
                        z: stufe as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                };
                let lage = |bytes: u32| wgpu::TexelCopyBufferLayout {
                    offset: (qy * gross.x + qx) as u64 * u64::from(bytes),
                    bytes_per_row: Some(gross.x as u32 * bytes),
                    rows_per_image: None,
                };
                let umfang = wgpu::Extent3d {
                    width: breit as u32,
                    height: hoch as u32,
                    depth_or_array_layers: 1,
                };
                let bytes = bytemuck::cast_slice(hoehen);
                g.textur_schreiben(ort(&self.hoehen), bytes, lage(4), umfang);
                let bytes = boden.as_flattened();
                g.textur_schreiben(ort(&self.boden), bytes, lage(4), umfang);
                g.textur_schreiben(ort(&self.loses), loses, lage(1), umfang);
            }
        }
    }

    /// Einmal je Bild: übernimmt fertige Umzüge und bestellt neue. `warten`
    /// hält das Bild an, bis alle Ringe zur Kamera passen, etwa nach einem Sprung.
    pub fn fuehren(&mut self, g: &Geraet, auge: DVec2, warten: bool) {
        let Some(blatt) = self.blatt else { return };
        let n = blatt.n as i32;
        let mut neu = false;
        for i in 0..self.stufen.len() - 1 {
            let weite = self.stufen[i].weite;
            let soll = ecke_um(auge, weite, n);
            loop {
                // Eilt es und er rechnet noch, gilt er nicht mehr: Was fehlt, rechnet das Bild.
                if let Some(umzug) = self.stufen[i].unterwegs.take()
                    && (umzug.zellen.fertig() || !warten)
                {
                    if !umzug.zellen.fertig() {
                        self.stufen[i].unterwegs = Some(umzug);
                        self.auslastung.rechnend += 1;
                        break;
                    }
                    let (ecke, seit) = (umzug.ecke, umzug.seit);
                    for s in umzug.stuecke() {
                        self.auslastung.zellen += s.hoehen.len() as u64;
                        self.hochladen(g, i, s.von, s.gross, (&s.hoehen, &s.boden, &s.loses));
                    }
                    self.auslastung.umzuege += 1;
                    self.auslastung.laengster = self.auslastung.laengster.max(seit.elapsed());
                    self.stufen[i].ecke = Some(ecke);
                    neu = true;
                }
                if self.stufen[i].ecke == Some(soll) {
                    break;
                }
                let teile = fehlende(self.stufen[i].ecke, soll, n);
                if !warten {
                    self.stufen[i].unterwegs =
                        Some(Umzug::bestellen(&self.form, weite, teile, soll));
                    break;
                }
                for s in sofort(&*self.form, weite, &teile) {
                    self.auslastung.zellen += s.hoehen.len() as u64;
                    self.hochladen(g, i, s.von, s.gross, (&s.hoehen, &s.boden, &s.loses));
                }
                self.auslastung.umzuege += 1;
                self.stufen[i].ecke = Some(soll);
                neu = true;
            }
        }
        if neu {
            self.melden(g);
        }
        let draussen = |s: &Stufe| {
            s.ecke.is_none_or(|e| {
                let q = auge / s.weite - e.as_dvec2();
                q.min_element() < 0.0 || q.max_element() > f64::from(n)
            })
        };
        if self.stufen[..self.stufen.len() - 1].iter().any(draussen) {
            let angabe = Angabe {
                name: "szene/ringe",
                einheit: "Bilder",
                folge: Folge::Groeber,
                fest_weil: Some("die Kamera ist schneller als der Hintergrund"),
            };
            g.waechter
                .stelle(angabe, 0, self.auslastung.speicher)
                .entgangen(1);
            self.auslastung.verlassen += 1;
        }
    }
}

/// Ecke eines Rings mit `n` Zellen je Kante, wenn die Kamera bei `auge` steht.
fn ecke_um(auge: DVec2, weite: f64, n: i32) -> IVec2 {
    (auge / (weite * f64::from(RUCK))).round().as_ivec2() * RUCK - n / 2
}

/// Weite, Ecke und Kante der Ringe um `auge` ohne das Blatt, vom feinsten an.
pub(crate) fn ringplaetze(blatt: Raster, auge: DVec2) -> Vec<(f64, IVec2, IVec2)> {
    let n = blatt.n as i32;
    let mut weiten = stufen(blatt);
    weiten.pop();
    (weiten.into_iter())
        .map(|w| (w, ecke_um(auge, w, n), IVec2::splat(n)))
        .collect()
}

/// Alle Ringe um `auge` ausser dem Blatt, auf allen Kernen.
pub(crate) fn anfangsringe(form: &dyn Gelaende, auge: DVec2) -> Vec<Stueck> {
    let blatt = form.hoehenraster().map(|h| h.raster);
    let plaetze = blatt.map_or_else(Vec::new, |b| ringplaetze(b, auge));
    (plaetze.into_iter())
        .map(|(w, von, gross)| rechnen(form, w, von, gross))
        .collect()
}

/// Wo die Ringe vor dem Vorlauf liegen: um den Anfang des Spiels. Der Vorlauf braucht den
/// feinsten auch unter dem gerechneten Gebiet am Nullpunkt, reicht er nicht so weit, bleibt er
/// dort.
pub(crate) fn mitte_vor_dem_vorlauf(blatt: Raster, anfang: DVec2) -> DVec2 {
    let halb = 0.5 * blatt.n as f64 * FEINSTE - f64::from(RUCK) * FEINSTE;
    let weit = anfang.abs().max_element() + f64::from(crate::felder::GEBIET);
    if weit < halb { anfang } else { DVec2::ZERO }
}

/// Rechtecke in `neu`, die `alt` nicht abdeckt, beide mit der Kante `n`.
fn fehlende(alt: Option<IVec2>, neu: IVec2, n: i32) -> Vec<(IVec2, IVec2)> {
    let Some(alt) = alt.filter(|a| (*a - neu).abs().max_element() < n) else {
        return vec![(neu, IVec2::splat(n))];
    };
    let d = neu - alt;
    let mut aus = Vec::new();
    // Volle Spalten, danach die Zeilen über dem Rest.
    if d.x != 0 {
        let x = if d.x > 0 { alt.x + n } else { neu.x };
        aus.push((ivec2(x, neu.y), ivec2(d.x.abs(), n)));
    }
    if d.y != 0 {
        let y = if d.y > 0 { alt.y + n } else { neu.y };
        let x = neu.x.max(alt.x);
        aus.push((ivec2(x, y), ivec2(n - d.x.abs(), d.y.abs())));
    }
    aus
}

/// Teilt die Rechtecke in Blöcke aus ganzen Zeilen: Nummer des Rechtecks und seine Zeilen.
fn einteilen(teile: &[(IVec2, IVec2)]) -> Vec<(usize, Range<usize>)> {
    let mut aus = Vec::new();
    for (nr, (_, gross)) in teile.iter().enumerate() {
        let je = (BLOCK / gross.x as usize).max(1);
        let hoch = gross.y as usize;
        aus.extend((0..hoch).step_by(je).map(|ab| (nr, ab..hoch.min(ab + je))));
    }
    aus
}

/// Setzt die gerechneten Blöcke wieder zu ihren Rechtecken zusammen.
fn zusammensetzen(
    teile: &[(IVec2, IVec2)],
    bloecke: &[(usize, Range<usize>)],
    zellen: Vec<Zellen>,
) -> Vec<Stueck> {
    let mut aus: Vec<_> = (teile.iter())
        .map(|(von, gross)| Stueck {
            von: *von,
            gross: *gross,
            hoehen: Vec::with_capacity((gross.x * gross.y) as usize),
            boden: Vec::with_capacity((gross.x * gross.y) as usize),
            loses: Vec::with_capacity((gross.x * gross.y) as usize),
        })
        .collect();
    for ((nr, _), z) in bloecke.iter().zip(zellen) {
        aus[*nr].hoehen.extend(z.iter().map(|z| z.0.0));
        aus[*nr].boden.extend(z.iter().map(|z| z.0.1));
        aus[*nr].loses.extend(z.iter().map(|z| z.1));
    }
    aus
}

impl Umzug {
    fn bestellen(
        form: &Arc<dyn Gelaende>,
        weite: f64,
        teile: Vec<(IVec2, IVec2)>,
        ecke: IVec2,
    ) -> Self {
        let bloecke = einteilen(&teile);
        let (form, was, wo) = (form.clone(), bloecke.clone(), teile.clone());
        let zellen = Reihe::starten(bloecke.len(), 1, NEBENHER, move |b| {
            let (nr, zeilen) = &was[b.start];
            block(&*form, weite, wo[*nr], zeilen.clone())
        });
        Self {
            ecke,
            teile,
            bloecke,
            zellen,
            seit: Instant::now(),
        }
    }

    fn stuecke(self) -> Vec<Stueck> {
        zusammensetzen(&self.teile, &self.bloecke, self.zellen.nehmen())
    }
}

/// Rechnet auf allen Kernen, das Bild wartet darauf.
fn sofort(form: &dyn Gelaende, weite: f64, teile: &[(IVec2, IVec2)]) -> Vec<Stueck> {
    let bloecke = einteilen(teile);
    let zellen = im_spiel(Arena::Bild).sammeln(bloecke.len(), 1, |b| {
        let (nr, zeilen) = &bloecke[b.start];
        block(form, weite, teile[*nr], zeilen.clone())
    });
    zusammensetzen(teile, &bloecke, zellen)
}

fn block(
    form: &dyn Gelaende,
    weite: f64,
    (von, gross): (IVec2, IVec2),
    zeilen: Range<usize>,
) -> Zellen {
    let breit = gross.x as usize;
    let mut zellen = vec![((0.0, [0; 4]), 0); breit * zeilen.len()];
    for (j, zeile) in zeilen.zip(zellen.chunks_mut(breit)) {
        zeile_rechnen(form, weite, von + ivec2(0, j as i32), zeile);
    }
    zellen
}

/// Eine Zeile ab der Zelle `von`.
fn zeile_rechnen(form: &dyn Gelaende, weite: f64, von: IVec2, zeile: &mut [Zelle]) {
    // Grobe Zellen mitteln vier Punkte, sonst flimmern Blöcke und Rinnen.
    let proben: &[DVec2] = if weite > 2.0 * FEINSTE {
        &PROBEN
    } else {
        &[DVec2::ZERO]
    };
    let mut boeden = Vec::with_capacity(proben.len());
    for (i, z) in zeile.iter_mut().enumerate() {
        let c = von + ivec2(i as i32, 0);
        let p = (c.as_dvec2() + 0.5) * weite;
        let summe: f64 = proben.iter().map(|q| form.hoehe(p + *q * weite)).sum();
        let hoch = summe / proben.len() as f64;
        boeden.clear();
        boeden.extend(proben.iter().map(|q| form.boden(p + *q * weite)));
        let loses = dicke_packen(&boeden);
        let [arten, mischung] = boden_packen(boeden.drain(..));
        let [grob, fein] = tiefe_packen(form, p, hoch);
        *z = ((hoch as f32, [arten, mischung, grob, fein]), loses);
    }
}

/// Ein ganzes Rechteck beim Aufbau, auf allen Kernen.
fn rechnen(form: &dyn Gelaende, weite: f64, von: IVec2, gross: IVec2) -> Stueck {
    let breit = gross.x as usize;
    let mut zellen = vec![((0.0, [0; 4]), 0); breit * gross.y as usize];
    zeilenweise(&mut zellen, breit, |j, zeile| {
        zeile_rechnen(form, weite, von + ivec2(0, j as i32), zeile);
    });
    let ((hoehen, boden), loses) = zellen.into_iter().unzip();
    Stueck {
        von,
        gross,
        hoehen,
        boden,
        loses,
    }
}
