//! Regenwasser in den Senken des Landes rund um das Auge.
//!
//! [`gelaende::zulauf`] sagt, wie tief jede Senke bis zum Überlauf fasst. Wie voll sie
//! gerade ist, rechnet das Wetter. Bei Trockenheit rechnet hier nichts.

use std::{collections::VecDeque, sync::Arc};

use gelaende::{
    Gelaende,
    zulauf::{ZELLE, Zulauf},
};
use glam::{DVec2, Vec2, Vec4};
use grafik::{Geraet, textur::Textur, wgpu};
use kern::nebenbei::Reihe;

/// Zellen je Kante, zusammen 128 m. Weiter weg sieht man eine Pfütze kaum noch.
const N: usize = 256;
/// So weit darf das Auge von der Mitte weg sein, bevor ein neues Fenster entsteht, in m.
const NEU_AB: f64 = 20.0;
/// Ab dieser Entfernung rechnet das Bild es selbst, etwa nach einem Sprung.
const SOFORT_AB: f64 = 60.0;
/// Tiefer als so viele m füllt der Regen keine Senke, sonst stünde in jedem Tal ein See.
/// Steht auch in `regen.wgsl`.
const HOECHSTENS: f32 = 0.35;

/// Je Zelle Tiefe bis zum Überlauf und die grösste Tiefe derselben Senke, beides in m.
struct Fenster {
    ecke: Vec2,
    werte: Vec<Vec2>,
}

impl Fenster {
    fn neu(form: &dyn Gelaende, mitte: DVec2) -> Self {
        #[expect(clippy::cast_precision_loss)]
        let z = Zulauf::um(form, mitte, (N + 8) as f64 * ZELLE).pfuetze;
        let n = z.raster.n;
        let rand = (n - N) / 2;
        // Unter dem Meer ist jede Senke schon voll.
        let meer = form.umwelt().meereshoehe;
        let tiefe = |i: usize| {
            let (x, y) = (i % N + rand, i / N + rand);
            let t = z.bei(x, y);
            if t > 0.0 && form.hoehe(z.raster.ort(x, y)) > meer {
                t
            } else {
                0.0
            }
        };
        let mut werte: Vec<Vec2> = (0..N * N).map(|i| Vec2::new(tiefe(i), 0.0)).collect();
        let mut offen = VecDeque::new();
        for start in 0..N * N {
            if werte[start].x <= 0.0 || werte[start].y != 0.0 {
                continue;
            }
            let mut senke = vec![start];
            werte[start].y = 1.0;
            offen.push_back(start);
            while let Some(k) = offen.pop_front() {
                for m in nachbarn(k) {
                    if werte[m].x > 0.0 && werte[m].y <= 0.0 {
                        werte[m].y = 1.0;
                        senke.push(m);
                        offen.push_back(m);
                    }
                }
            }
            let tiefste = senke.iter().map(|k| werte[*k].x).fold(0.0, f32::max);
            for k in senke {
                werte[k].y = tiefste;
            }
        }
        for w in &mut werte {
            *w = w.max(Vec2::ZERO);
        }
        // Trockene Zellen am Ufer kennen ihre Senke, sonst mischte sich dort eine zu
        // geringe Tiefe hinein.
        let alt = werte.clone();
        for (k, w) in werte.iter_mut().enumerate().filter(|(_, w)| w.x <= 0.0) {
            w.y = nachbarn(k).map(|m| alt[m].y).fold(0.0, f32::max);
        }
        let ecke = z.raster.ort(rand, rand) - DVec2::splat(0.5 * z.raster.weite);
        Self {
            ecke: ecke.as_vec2(),
            werte,
        }
    }

    fn mitte(&self) -> DVec2 {
        #[expect(clippy::cast_precision_loss)]
        let halb = N as f64 * ZELLE * 0.5;
        self.ecke.as_dvec2() + halb
    }

    /// Wie `regen_pfuetze` in `regen.wgsl`.
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn tiefe(&self, ort: Vec2, voll: f32) -> f32 {
        let q = (ort - self.ecke) / ZELLE as f32 - 0.5;
        if voll <= 0.0 || q.min_element() < 0.0 || q.max_element() >= (N - 1) as f32 {
            return 0.0;
        }
        let (i, f) = (q.floor().as_usizevec2(), q.fract());
        let wert = |x: usize, y: usize| self.werte[(i.y + y) * N + i.x + x];
        let w = (wert(0, 0).lerp(wert(1, 0), f.x)).lerp(wert(0, 1).lerp(wert(1, 1), f.x), f.y);
        (w.x - w.y + voll * w.y.min(HOECHSTENS)).max(0.0)
    }
}

/// Ort und Tiefe der tiefsten Zelle jeder Senke im Fenster um `mitte`, für Prüfungen.
#[must_use]
pub fn senken(form: &dyn Gelaende, mitte: DVec2) -> Vec<(DVec2, f32)> {
    let f = Fenster::neu(form, mitte);
    #[expect(clippy::cast_precision_loss)]
    let ort = |k: usize| {
        let zelle = DVec2::new((k % N) as f64, (k / N) as f64) + 0.5;
        f.ecke.as_dvec2() + zelle * ZELLE
    };
    let tiefste = |(_, w): &(usize, &Vec2)| w.x > 0.0 && w.x >= w.y;
    let alle = f.werte.iter().enumerate().filter(tiefste);
    alle.map(|(k, w)| (ort(k), w.x)).collect()
}

/// Wassertiefen im Quadrat mit `kante` m um `mitte`, alle 0,25 m eine, für Prüfungen.
#[must_use]
pub fn tiefen(form: &dyn Gelaende, mitte: DVec2, kante: f64, voll: f32) -> Vec<f32> {
    let f = Fenster::neu(form, mitte);
    #[expect(clippy::cast_possible_truncation)]
    let n = (kante / 0.25) as i32;
    (0..n * n)
        .map(|k| {
            let zelle = DVec2::new(f64::from(k % n), f64::from(k / n)) + 0.5;
            f.tiefe((mitte + zelle * 0.25 - 0.5 * kante).as_vec2(), voll)
        })
        .collect()
}

fn nachbarn(k: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (k % N, k / N);
    let um = |a: usize| a.saturating_sub(1)..=(a + 1).min(N - 1);
    um(y)
        .flat_map(move |j| um(x).map(move |i| j * N + i))
        .filter(move |m| *m != k)
}

pub struct Pfuetzen {
    pub(crate) textur: Textur,
    fenster: Option<Fenster>,
    kommt: Option<Reihe<Fenster>>,
    voll: f32,
}

impl Pfuetzen {
    pub(crate) fn neu(g: &Geraet) -> Self {
        Self {
            textur: textur(g, "Pfützen", N as u32),
            fenster: None,
            kommt: None,
            voll: 0.0,
        }
    }

    /// Einmal je Bild, vor [`Self::lage`]. `voll` von 0 leer bis 1.
    pub fn fuehren(&mut self, g: &Geraet, form: &Arc<dyn Gelaende>, auge: DVec2, voll: f32) {
        self.voll = voll;
        if self.voll <= 0.0 {
            return;
        }
        let weit = |f: &Option<Fenster>| {
            f.as_ref()
                .map_or(f64::INFINITY, |f| f.mitte().distance(auge))
        };
        // Setzt der Regen erst ein, sind die Senken noch leer, das Fenster kommt später.
        let fertig = if self.fenster.is_some() && weit(&self.fenster) > SOFORT_AB {
            // Was gerade rechnet, gilt für einen Ort von vorhin.
            self.kommt = None;
            Some(Fenster::neu(&**form, auge))
        } else {
            let da = self.kommt.take_if(|k| k.fertig());
            da.and_then(|k| k.nehmen().pop())
        };
        if let Some(f) = fertig {
            self.hochladen(g, &f);
            self.fenster = Some(f);
        }
        if weit(&self.fenster) > NEU_AB && self.kommt.is_none() {
            let form = form.clone();
            self.kommt = Some(Reihe::starten(1, 1, 1, move |_| Fenster::neu(&*form, auge)));
        }
    }

    /// Für [`crate::BildDaten::pfuetzen`]: Ecke und Kante des Fensters in m, dann wie voll
    /// die Senken stehen. Ohne Wasser ganz 0.
    #[must_use]
    pub fn lage(&self) -> Vec4 {
        if self.voll <= 0.0 {
            return Vec4::ZERO;
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let kante = (N as f64 * ZELLE) as f32;
        self.fenster.as_ref().map_or(Vec4::ZERO, |f| {
            Vec4::new(f.ecke.x, f.ecke.y, kante, self.voll)
        })
    }

    /// So tief steht dort gerade Regenwasser in einer Senke, in m.
    #[must_use]
    pub fn tiefe(&self, ort: Vec2) -> f32 {
        self.fenster
            .as_ref()
            .map_or(0.0, |f| f.tiefe(ort, self.voll))
    }

    fn hochladen(&self, g: &Geraet, f: &Fenster) {
        let n = N as u32;
        g.textur_schreiben(
            self.textur.textur.as_image_copy(),
            bytemuck::cast_slice(&f.werte),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8 * n),
                rows_per_image: Some(n),
            },
            self.textur.textur.size(),
        );
    }
}

/// Leer, für Gruppen, in denen niemand nach Pfützen fragt, mit `n` 1.
#[must_use]
pub fn textur(g: &Geraet, name: &str, n: u32) -> Textur {
    let zugriff = wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING;
    Textur::neu(g, name, [n, n, 1], wgpu::TextureFormat::Rg32Float, zugriff)
}
