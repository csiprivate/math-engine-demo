//! Würfelrauschen als Textur, mit denselben Werten wie `wuerfel.wgsl`.

use grafik::{Geraet, wgpu};

const KANTE: u32 = 64;

fn wert([x, y, z]: [u32; 3]) -> f32 {
    let [mut x, mut y, mut z] =
        [x, y, z].map(|v| v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    [x, y, z] = [x, y, z].map(|v| v ^ (v >> 16));
    x = x.wrapping_add(y.wrapping_mul(z));
    #[expect(clippy::cast_precision_loss)]
    let w = (x >> 8) as f32 / 16_777_216.0;
    w * 2.0 - 1.0
}

pub fn textur(g: &Geraet) -> wgpu::TextureView {
    let werte: Vec<f32> = (0..KANTE.pow(3))
        .map(|i| wert([i % KANTE, i / KANTE % KANTE, i / (KANTE * KANTE)]))
        .collect();
    let groesse = wgpu::Extent3d {
        width: KANTE,
        height: KANTE,
        depth_or_array_layers: KANTE,
    };
    let t = g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Würfelrauschen"),
        size: groesse,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    g.textur_schreiben(
        t.as_image_copy(),
        bytemuck::cast_slice(&werte),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(KANTE * 4),
            rows_per_image: Some(KANTE),
        },
        groesse,
    );
    t.create_view(&Default::default())
}
