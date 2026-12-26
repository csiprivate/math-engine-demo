//! Was an Gras und Kraut rund um das Auge steht: Deckung, Höhe und Dürre in Zellen von
//! 25,6 cm. Die Wiese schreibt es aus ihren Horsten, der Boden malt danach die Ferne und
//! liest `wiese_bei` in `wiesenfeld.wgsl`.

use glam::IVec2;
use grafik::{Geraet, textur::Textur, wgpu};

/// Zellen je Kante und ihre Kante in m, wie in `wiesenfeld.wgsl`. Das Feld wiederholt sich
/// alle 262 m, gelesen wird nur bis [`REICHT`].
pub const N: u32 = 1024;
pub const KANTE: f64 = 0.256;
/// So weit um das Auge gilt es, in m.
pub const REICHT: f64 = 120.0;
/// Geschrieben wird in Kacheln mit so vielen Zellen je Kante. Eine misst 16,384 m.
pub const KACHEL_N: u32 = 64;
pub const KACHEL: f64 = KANTE * KACHEL_N as f64;

pub struct Wiesenfeld {
    pub(crate) textur: Textur,
}

impl Wiesenfeld {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        let textur = Textur::neu(
            g,
            "Wiesenfeld",
            [N, N, 1],
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        Self { textur }
    }

    /// Setzt eine Kachel: je Zelle Deckung, Höhe in m, Anteil Dürres und ob es gilt, 0 bis
    /// 255. Zeilen laufen nach x.
    ///
    /// # Panics
    /// Wenn es nicht [`KACHEL_N`]² Zellen sind.
    pub fn setzen(&self, g: &Geraet, kachel: IVec2, zellen: &[[u8; 4]]) {
        assert_eq!(zellen.len(), (KACHEL_N * KACHEL_N) as usize);
        let je = (N / KACHEL_N).cast_signed();
        let platz = |k: i32| k.rem_euclid(je).cast_unsigned() * KACHEL_N;
        g.textur_schreiben(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: platz(kachel.x),
                    y: platz(kachel.y),
                    z: 0,
                },
                ..self.textur.textur.as_image_copy()
            },
            bytemuck::cast_slice(zellen),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * KACHEL_N),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: KACHEL_N,
                height: KACHEL_N,
                depth_or_array_layers: 1,
            },
        );
    }
}
