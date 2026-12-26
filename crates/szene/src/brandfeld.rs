//! Was am Boden verbrannt ist: Kohle, Asche und Glut in Zellen von 25 cm rund um das
//! Auge. Das Feuer schreibt, alle Böden lesen `brand_bei` in `brandfeld.wgsl`.

use glam::Vec2;
use grafik::{Geraet, textur::Textur, wgpu};

/// Zellen je Kante und ihre Kante in m, wie in `brandfeld.wgsl`. Das Feld wiederholt
/// sich alle 256 m, gelesen wird nur bis [`REICHT`].
pub const N: i32 = 1024;
pub const KANTE: f32 = 0.25;
/// So weit um das Auge steht im Feld, was dort verbrannt ist, in m.
pub const REICHT: f32 = 120.0;
/// So viele Zellen je Kante fasst eine der Ferne zusammen. Ihre Karte wiederholt sich alle
/// 4 km.
pub const JE_FERNZELLE: i32 = 16;

/// Vier Werte je Zelle, die sich mit dem Auge über die Welt bewegen.
pub(crate) struct Weltraster {
    pub(crate) textur: Textur,
    werte: Vec<[u8; 4]>,
    /// Zeilen, die seit dem letzten Hochladen neu sind.
    neu: Option<[usize; 2]>,
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn gepackt(werte: [f32; 3]) -> [u8; 4] {
    let [r, g, b] = werte.map(|w| (w.clamp(0.0, 1.0) * 255.0).round() as u8);
    [r, g, b, 255]
}

fn platz([x, z]: [i32; 2]) -> [usize; 2] {
    [x, z].map(|v| v.rem_euclid(N).unsigned_abs() as usize)
}

pub struct Brandfeld {
    pub(crate) nah: Weltraster,
    pub(crate) fern: Weltraster,
}

impl Brandfeld {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        Self {
            nah: Weltraster::neu(g, "Brandfeld"),
            fern: Weltraster::neu(g, "Brandfeld Ferne"),
        }
    }

    /// In welcher Zelle ein Ort `[x, z]` liegt.
    #[must_use]
    pub fn zelle(ort: Vec2) -> [i32; 2] {
        (ort / KANTE).floor().as_ivec2().to_array()
    }

    /// Setzt Kohle, Asche und Glut einer Zelle, je 0 bis 1.
    pub fn setzen(&mut self, zelle: [i32; 2], werte: [f32; 3]) {
        self.nah.setzen(zelle, gepackt(werte));
    }

    /// Setzt das Mittel über [`JE_FERNZELLE`]² Zellen, von weitem zu sehen.
    pub fn fern_setzen(&mut self, fernzelle: [i32; 2], werte: [f32; 3]) {
        self.fern.setzen(fernzelle, gepackt(werte));
    }

    /// Vergisst die Nähe, etwa bevor das Feld an einem anderen Ort neu gefüllt wird.
    pub fn leeren(&mut self) {
        self.nah.leeren();
    }

    /// Bringt Geändertes auf die Karte, einmal je Bild.
    pub fn hochladen(&mut self, g: &Geraet) {
        self.nah.hochladen(g);
        self.fern.hochladen(g);
    }
}

impl Weltraster {
    pub(crate) fn neu(g: &Geraet, name: &'static str) -> Self {
        let n = N.unsigned_abs();
        let textur = Textur::neu(
            g,
            name,
            [n, n, 1],
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        Self {
            textur,
            werte: vec![[0; 4]; (n * n) as usize],
            neu: None,
        }
    }

    pub(crate) fn setzen(&mut self, zelle: [i32; 2], neu: [u8; 4]) {
        let [x, z] = platz(zelle);
        let alt = &mut self.werte[z * N.unsigned_abs() as usize + x];
        if *alt != neu {
            *alt = neu;
            let [von, bis] = self.neu.unwrap_or([z, z]);
            self.neu = Some([von.min(z), bis.max(z)]);
        }
    }

    pub(crate) fn leeren(&mut self) {
        self.werte.fill([0; 4]);
        self.neu = Some([0, N.unsigned_abs() as usize - 1]);
    }

    pub(crate) fn hochladen(&mut self, g: &Geraet) {
        let Some([von, bis]) = self.neu.take() else {
            return;
        };
        let n = N.unsigned_abs();
        let zeilen = &self.werte[von * n as usize..(bis + 1) * n as usize];
        #[expect(clippy::cast_possible_truncation)]
        let (von, hoch) = (von as u32, (bis + 1 - von) as u32);
        g.textur_schreiben(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x: 0, y: von, z: 0 },
                ..self.textur.textur.as_image_copy()
            },
            bytemuck::cast_slice(zeilen),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * n),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: n,
                height: hoch,
                depth_or_array_layers: 1,
            },
        );
    }
}
