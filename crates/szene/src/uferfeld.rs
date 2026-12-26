//! Ufer und Seegang rund um ein ganzes Blatt, damit das Wasser überall branden
//! kann und geschützte Buchten ruhig bleiben.
//!
//! Lesen lässt es sich mit `ufer_bei` und `ufer_schutz_bei` aus `uferfeld.wgsl`.

use gelaende::gitter::{Gitter, Raster};
use gelaende::{Ankunftskarte, Gelaende, Wellengruppe};
use glam::Vec2;
use grafik::{Geraet, wgpu};

/// Laufrichtungen, für die der Schutz gerechnet ist. Die Nummer `i` läuft unter
/// `i / 8` Umdrehungen zu `+z`, positiv nach `+x`.
pub const RICHTUNGEN: usize = 8;
/// Periode der Welle, für die der Schutz gilt, in s: die Mitte der Dünung.
const PERIODE: f32 = 6.2;
/// Kante einer Zelle in m.
const WEITE_ART: f64 = 4.0;
const WEITE_SCHUTZ: f64 = 16.0;
/// Kennzeichnende Höhe der Dünung auf offener See im gewöhnlichen Passat, in m.
pub const DUENUNG: f32 = 0.64;
/// So weit vor einem Sprung der Strecke beginnt `eindeutig` zu sinken, in m.
const AUSLAUF: f32 = 24.0;

/// Werte ohne Grafikkarte.
pub struct Uferwerte {
    pub(crate) karte: Gitter<[f32; 2]>,
    pub(crate) art: Gitter<[u8; 4]>,
    pub(crate) schutz: Gitter<[u8; RICHTUNGEN]>,
}

fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Uferwerte {
    /// Zellen von `art` und `schutz` über diesem Blatt.
    pub(crate) fn raster(blatt: Raster) -> [Raster; 2] {
        [WEITE_ART, WEITE_SCHUTZ].map(|w| blatt.mit_weite(w))
    }

    /// Für ein Gelände mit Höhenraster, sonst `None`.
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "Laden: Uferfeld der Welt")]
    pub fn neu(g: &dyn Gelaende) -> Option<Self> {
        let raster = g.hoehenraster()?.raster;
        let (karte, schutz) = std::thread::scope(|s| {
            let schutz = s.spawn(|| schutz(g, raster));
            let karte = Gitter::aus(raster, |i, j| {
                let u = g.ufer(raster.ort(i, j));
                [u.strecke, u.abstand]
            });
            (karte, schutz.join().expect("Schutz rechnet durch"))
        });
        let art = art(g, &karte);
        Some(Self { karte, art, schutz })
    }
}

/// Eindeutigkeit, Fels, Klippe und Seegang.
fn art(g: &dyn Gelaende, karte: &Gitter<[f32; 2]>) -> Gitter<[u8; 4]> {
    let fein = karte.raster;
    let raster = fein.mit_weite(WEITE_ART);
    let je = fein.n / raster.n;
    // Auf der Mitte zwischen zwei Ufern steigt der Abstand nicht mehr.
    let mut frei = Gitter::aus(raster, |i, j| {
        let m = |v: usize| (v * je + je / 2).clamp(2, fein.n - 3);
        let (x, y) = (m(i), m(j));
        let d = |a: usize, b: usize| karte.bei(a, b)[1];
        let steigung = Vec2::new(d(x + 2, y) - d(x - 2, y), d(x, y + 2) - d(x, y - 2)).length()
            / (4.0 * fein.weite as f32);
        if steigung < 0.8 { 0.0 } else { AUSLAUF }
    });
    abstaende(&mut frei);
    Gitter::aus(raster, |i, j| {
        let p = raster.ort(i, j);
        let t = (frei.bei(i, j) / AUSLAUF).clamp(0.0, 1.0);
        let [fels, klippe] = g.kuestenart(p);
        [t * t * (3.0 - 2.0 * t), fels, klippe, g.ufer(p).kraft].map(byte)
    })
}

/// Macht aus Nullstellen den Weg zur nächsten in m, höchstens den alten Wert.
fn abstaende(g: &mut Gitter<f32>) {
    let n = g.raster.n;
    let kurz = g.raster.weite as f32;
    let quer = std::f32::consts::SQRT_2;
    let schritte = [(1, 0, 1.0), (0, 1, 1.0), (1, 1, quer), (-1, 1, quer)];
    for zurueck in [false, true] {
        for k in 0..n * n {
            let k = if zurueck { n * n - 1 - k } else { k };
            let (i, j) = ((k % n) as isize, (k / n) as isize);
            for (di, dj, l) in schritte {
                let s = if zurueck { 1 } else { -1 };
                let (a, b) = (i + s * di, j + s * dj);
                if (0..n as isize).contains(&a) && (0..n as isize).contains(&b) {
                    let w = g.werte[(b * n as isize + a) as usize] + l * kurz;
                    g.werte[k] = g.werte[k].min(w);
                }
            }
        }
    }
}

fn schutz(g: &dyn Gelaende, blatt: Raster) -> Gitter<[u8; RICHTUNGEN]> {
    let gruppen: Vec<_> = (0..RICHTUNGEN)
        .map(|i| Wellengruppe {
            periode: PERIODE,
            richtung: i as f32 / RICHTUNGEN as f32 * std::f32::consts::TAU,
        })
        .collect();
    let karte = Ankunftskarte::neu(g, &gruppen);
    let raster = blatt.mit_weite(WEITE_SCHUTZ);
    // Im Land gilt der nächste Wert vom Wasser, sonst zöge es das Ufer auf 0.
    let nass = |i: usize, j: usize| g.hoehe(raster.ort(i, j)) < -0.6;
    let mut werte = Gitter::aus(raster, |i, j| {
        if !nass(i, j) {
            return [-1.0; RICHTUNGEN];
        }
        std::array::from_fn(|r| karte.bei(r, raster.ort(i, j))[1])
    });
    while werte.werte.iter().any(|w| w[0] < 0.0) {
        let alt = &werte;
        let n = raster.n;
        let neu = Gitter::aus(raster, |i, j| {
            let hier = alt.bei(i, j);
            if hier[0] >= 0.0 {
                return hier;
            }
            let (mut summe, mut zahl) = ([0.0; RICHTUNGEN], 0.0_f32);
            for b in j.saturating_sub(1)..=(j + 1).min(n - 1) {
                for a in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                    let w = alt.bei(a, b);
                    if w[0] >= 0.0 {
                        zahl += 1.0;
                        summe.iter_mut().zip(w).for_each(|(s, w)| *s += w);
                    }
                }
            }
            if zahl > 0.0 {
                summe.map(|s| s / zahl)
            } else {
                hier
            }
        });
        // Ein Blatt ganz ohne Wasser hat keinen Seegang.
        if neu.werte.iter().all(|w| w[0] < 0.0) {
            return Gitter::aus(raster, |_, _| [0; RICHTUNGEN]);
        }
        werte = neu;
    }
    Gitter::aus(raster, |i, j| werte.bei(i, j).map(byte))
}

/// Texturen zu [`Uferwerte`], ohne Blatt nur Platzhalter.
pub struct Uferfeld {
    pub(crate) karte: wgpu::TextureView,
    pub(crate) art: wgpu::TextureView,
    pub(crate) schutz: wgpu::TextureView,
}

impl Uferfeld {
    /// Schutz der Buchten vor Wellen je Richtung.
    #[must_use]
    pub fn schutz(&self) -> &wgpu::TextureView {
        &self.schutz
    }

    #[must_use]
    pub fn neu(g: &Geraet, werte: Option<&Uferwerte>) -> Self {
        use wgpu::TextureFormat::{Rg32Float, Rgba8Unorm};
        let Some(w) = werte else {
            return Self {
                karte: feld(g, "Uferkarte", Rg32Float, 1, &[&[0; 8]], false),
                art: feld(g, "Uferart", Rgba8Unorm, 1, &[&[0; 4]], false),
                schutz: feld(g, "Uferschutz", Rgba8Unorm, 1, &[&[0_u8; 4][..]; 2], true),
            };
        };
        let schicht = |ab: usize| -> Vec<u8> {
            let vier = |z: &[u8; RICHTUNGEN]| [z[ab], z[ab + 1], z[ab + 2], z[ab + 3]];
            w.schutz.werte.iter().flat_map(vier).collect()
        };
        let karte = bytemuck::cast_slice(&w.karte.werte);
        let art = w.art.werte.as_flattened();
        let (n, m, k) = (w.karte.raster.n, w.art.raster.n, w.schutz.raster.n);
        Self {
            karte: feld(g, "Uferkarte", Rg32Float, n, &[karte], false),
            art: feld(g, "Uferart", Rgba8Unorm, m, &[art], false),
            schutz: feld(
                g,
                "Uferschutz",
                Rgba8Unorm,
                k,
                &[&schicht(0), &schicht(4)],
                true,
            ),
        }
    }
}

fn feld(
    g: &Geraet,
    name: &str,
    format: wgpu::TextureFormat,
    n: usize,
    schichten: &[&[u8]],
    stapel: bool,
) -> wgpu::TextureView {
    let gross = |tief: usize| wgpu::Extent3d {
        width: n as u32,
        height: n as u32,
        depth_or_array_layers: tief as u32,
    };
    let textur = g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size: gross(schichten.len()),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (z, bytes) in (0_u32..).zip(schichten) {
        let ort = wgpu::TexelCopyTextureInfo {
            texture: &textur,
            mip_level: 0,
            origin: wgpu::Origin3d { x: 0, y: 0, z },
            aspect: wgpu::TextureAspect::All,
        };
        let lage = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((bytes.len() / n) as u32),
            rows_per_image: None,
        };
        g.textur_schreiben(ort, bytes, lage, gross(1));
    }
    textur.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(if stapel {
            wgpu::TextureViewDimension::D2Array
        } else {
            wgpu::TextureViewDimension::D2
        }),
        ..Default::default()
    })
}
