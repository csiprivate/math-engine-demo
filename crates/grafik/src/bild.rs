//! Bilder aus der Grafikkarte als PNG sichern.

use crate::Geraet;
use std::{fs::File, io::BufWriter, path::Path};

/// Schreibt eine `Rgba8Unorm`- oder `Rgba8UnormSrgb`-Textur als PNG.
#[expect(
    clippy::disallowed_methods,
    reason = "Prüfwerkzeug: speichert ein Bild"
)]
pub fn speichern(g: &Geraet, textur: &wgpu::Texture, pfad: &Path) -> Result<(), String> {
    let (breite, hoehe) = (textur.width(), textur.height());
    let zeile = (breite * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let puffer = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Bildkopie"),
        size: u64::from(zeile) * u64::from(hoehe),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut befehle = g.device.create_command_encoder(&Default::default());
    befehle.copy_texture_to_buffer(
        textur.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &puffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(zeile),
                rows_per_image: None,
            },
        },
        textur.size(),
    );
    g.sofort_einreichen([befehle.finish()]);
    let roh: Vec<u8> = g.abbilden(&puffer)?;
    let mut daten = Vec::with_capacity((breite * hoehe * 4) as usize);
    for z in roh.chunks_exact(zeile as usize) {
        daten.extend_from_slice(&z[..(breite * 4) as usize]);
    }

    let datei = File::create(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
    let mut png = png::Encoder::new(BufWriter::new(datei), breite, hoehe);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .and_then(|mut w| w.write_image_data(&daten))
        .map_err(|e| format!("{}: {e}", pfad.display()))
}
