//! Holt die Höhe des Bodens samt Gruben, Haufen und Mulden rund um das Auge auf die
//! CPU, ohne auf die Grafikkarte zu warten. Der Stand ist wenige Bilder alt und je nach
//! Rechner verschieden alt. Er taugt darum nur für das, was niemand abgleichen muss,
//! etwa fallendes Laub.

use crate::rechnen::Kern;
use glam::{IVec2, UVec2, Vec2};
use grafik::{Art, Geraet, wgpu};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use szene::{FELDER_WGSL, GEMEINSAM_WGSL, Szene};

const RASTER_N: u32 = 256;
/// Schrittweite in m, das Raster reicht 8 m weit.
const RASTER: f32 = 0.0625;
const BYTES: u64 = (RASTER_N * RASTER_N) as u64 * 4;
/// Ab so viel Änderung in m gilt eine Stelle als umgegraben.
const WECHSEL: f32 = 0.004;
/// Ab so viel Abstand in m vom gewachsenen Boden gilt eine geladene Stelle als umgegraben.
const GRUBE: f32 = 0.02;

const FREI: u8 = 0;
const UNTERWEGS: u8 = 1;
const BEREIT: u8 = 2;

struct Platz {
    puffer: wgpu::Buffer,
    zustand: Arc<AtomicU8>,
    nr: u64,
    ecke: IVec2,
}

struct Stand {
    nr: u64,
    ecke: IVec2,
    werte: Vec<f32>,
}

impl Stand {
    fn zelle(&self, p: IVec2) -> Option<f32> {
        let q = p - self.ecke;
        let innen = q.min_element() >= 0 && q.max_element() < RASTER_N.cast_signed();
        innen.then(|| self.werte[(q.y * RASTER_N.cast_signed() + q.x) as usize])
    }

    fn hoehe(&self, p: Vec2) -> Option<f32> {
        let q = p / RASTER;
        let (i, f) = (q.floor().as_ivec2(), q - q.floor());
        let z = |x, y| self.zelle(i + IVec2::new(x, y));
        let unten = z(0, 0)? * (1.0 - f.x) + z(1, 0)? * f.x;
        let oben = z(0, 1)? * (1.0 - f.x) + z(1, 1)? * f.x;
        Some(unten * (1.0 - f.y) + oben * f.y)
    }
}

pub struct Bodenhoehe {
    kern: Kern,
    aus: wgpu::Buffer,
    gruppe: wgpu::BindGroup,
    plaetze: Vec<Platz>,
    nr: u64,
    stand: Option<Stand>,
    /// Umgegrabenes, das noch niemand abgeholt hat, als Rechteck in m.
    wechsel: Option<(Vec2, Vec2)>,
    /// Seit Beginn hat sich irgendwo der Boden geändert.
    pub gegraben: bool,
    /// Gruben aus dem Spielstand sind umgegraben, auch wenn sie sich nicht mehr ändern.
    geladen: bool,
}

impl Bodenhoehe {
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        let masse = format!("const RASTER_N = {RASTER_N}u;\nconst RASTER = {RASTER};\n");
        let m = g.shader(
            "Bodenhöhe",
            &[
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                &masse,
                include_str!("bodenhoehe.wgsl"),
            ],
        );
        let layout = g.layout("Bodenhöhe", &[Art::Schreiben]);
        let aus = g.speicher("Bodenhöhe", BYTES);
        let platz = |_| Platz {
            puffer: g.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Bodenhöhe lesbar"),
                size: BYTES,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            zustand: Arc::new(AtomicU8::new(FREI)),
            nr: 0,
            ecke: IVec2::ZERO,
        };
        Self {
            kern: Kern::neu(
                g,
                &m,
                "bodenhoehe",
                &[&szene.bild_layout, &szene.felder.layout, &layout],
            ),
            gruppe: g.gruppe("Bodenhöhe", &layout, &[aus.as_entire_binding()]),
            aus,
            plaetze: (0..3).map(platz).collect(),
            nr: 0,
            stand: None,
            wechsel: None,
            gegraben: false,
            geladen: false,
        }
    }

    /// Fragt in jedem vierten Bild. Sind alle Plätze unterwegs, fällt die Frage aus.
    pub fn fragen(&mut self, szene: &Szene, befehle: &mut wgpu::CommandEncoder, auge: Vec2) {
        self.nr += 1;
        if !self.nr.is_multiple_of(4) {
            return;
        }
        let frei = |p: &&mut Platz| p.zustand.load(Ordering::Acquire) == FREI;
        let Some(p) = self.plaetze.iter_mut().find(frei) else {
            return;
        };
        let ecke = (auge / RASTER).round().as_ivec2() - IVec2::splat(RASTER_N.cast_signed() / 2);
        (p.nr, p.ecke) = (self.nr, ecke);
        let UVec2 { x, y } = ecke.as_uvec2();
        self.kern.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&szene.bild_gruppe, &szene.felder.gruppe, &self.gruppe],
            [x, y, 0, 0, 0, 0, 0, 0],
            [RASTER_N / 8; 2],
        );
        befehle.copy_buffer_to_buffer(&self.aus, 0, &p.puffer, 0, BYTES);
        p.zustand.store(UNTERWEGS, Ordering::Release);
        let zustand = p.zustand.clone();
        befehle.map_buffer_on_submit(&p.puffer, wgpu::MapMode::Read, .., move |e| {
            zustand.store(if e.is_ok() { BEREIT } else { FREI }, Ordering::Release);
        });
    }

    /// Nach dem Laden gilt der Boden mit dem Stand davor nichts mehr.
    pub fn neu_beginnen(&mut self) {
        for p in &mut self.plaetze {
            p.nr = 0;
        }
        (self.stand, self.geladen, self.gegraben) = (None, true, true);
    }

    /// Übernimmt den jüngsten angekommenen Stand.
    pub fn abholen(&mut self, g: &Geraet, szene: &Szene) {
        let mut neu: Option<Stand> = None;
        for p in &self.plaetze {
            let steht = |z| p.zustand.load(Ordering::Acquire) == z;
            if steht(FREI) || !g.ankunft.gilt("sand/bodenhöhe", || steht(BEREIT)) {
                continue;
            }
            let bisher = neu.as_ref().or(self.stand.as_ref()).map_or(0, |s| s.nr);
            if p.nr > bisher
                && let Ok(sicht) = p.puffer.slice(..).get_mapped_range()
            {
                neu = Some(Stand {
                    nr: p.nr,
                    ecke: p.ecke,
                    werte: bytemuck::pod_collect_to_vec(&sicht),
                });
            }
            p.puffer.unmap();
            p.zustand.store(FREI, Ordering::Release);
        }
        let Some(neu) = neu else { return };
        self.wechsel_suchen(&neu, szene);
        self.stand = Some(neu);
    }

    fn wechsel_suchen(&mut self, neu: &Stand, szene: &Szene) {
        let n = RASTER_N.cast_signed();
        for (k, h) in (0_i32..).zip(&neu.werte) {
            let p = neu.ecke + IVec2::new(k % n, k / n);
            let o = p.as_vec2() * RASTER;
            let alt = self.stand.as_ref().and_then(|s| s.zelle(p));
            let anders = match alt {
                Some(a) => (a - h).abs() > WECHSEL,
                None => self.geladen && (szene.bucht.sandhoehe(o) - h).abs() > GRUBE,
            };
            if anders {
                self.gegraben = true;
                self.wechsel = Some(self.wechsel.map_or((o, o), |(a, b)| (a.min(o), b.max(o))));
            }
        }
    }

    pub fn hoehe(&self, p: Vec2) -> Option<f32> {
        self.stand.as_ref()?.hoehe(p)
    }

    /// Mitte und Halbmesser von allem, was sich seit der letzten Frage geändert hat.
    pub fn wechsel(&mut self) -> Option<(Vec2, f32)> {
        let (a, b) = self.wechsel.take()?;
        Some((0.5 * (a + b), 0.5 * a.distance(b) + RASTER))
    }
}
