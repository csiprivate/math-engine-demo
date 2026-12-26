//! Der Waldboden aus [`gelaende::waldboden`] auf der Grafikkarte, für `waldboden_bei`.

use gelaende::waldboden::{N, Waldboden};
use grafik::{Geraet, wgpu};

/// Fest, solange die Welt steht. Ohne Wald eine einzige leere Zelle.
pub struct Waldfeld {
    pub(crate) sicht: wgpu::TextureView,
}

impl Waldfeld {
    #[must_use]
    pub fn neu(g: &Geraet, boden: Option<&Waldboden>) -> Self {
        let n = boden.map_or(1, |_| N as u32);
        let leer = [vec![[0_u8; 4]]];
        let stufen = boden.map_or(&leer[..], Waldboden::stufen);
        let textur = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Waldboden"),
            size: wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: stufen.len() as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        g.textur_schreiben(
            textur.as_image_copy(),
            bytemuck::cast_slice(&stufen.concat()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * n),
                rows_per_image: Some(n),
            },
            textur.size(),
        );
        let sicht = textur.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Self { sicht }
    }
}
