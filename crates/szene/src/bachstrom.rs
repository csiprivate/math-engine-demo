//! Strömung der Bäche für die Grafikkarte, gelesen von `bachstrom.wgsl`.
//!
//! Liest [`Gelaende::bachstrom`](gelaende::Gelaende::bachstrom). Eine einzige Textur hält das
//! Suchgitter und die Punkte aller Bäche. Sie ändert sich nie.

use gelaende::bachstueck::Stromstelle;
use glam::Vec2;
use grafik::{Geraet, textur::Textur, wgpu};

/// Einträge je Zeile der Textur, ebenso im Shader.
const BREITE: usize = 256;
/// Einträge je Bachpunkt.
const JE: usize = 6;
/// Zelle des Suchgitters in m.
const WEITE: f32 = 8.0;
/// So weit gilt der nächste Bachpunkt, in m. Die Enden der grössten Lagunen liegen 95 m vom Bach
/// und müssen mit ihm steigen.
const NAHE: f32 = 104.0;

fn packen(baeche: &[Vec<Stromstelle>]) -> Vec<[f32; 4]> {
    let alle = || baeche.iter().flatten();
    if alle().next().is_none() {
        return vec![[0.0; 4]];
    }
    let ecke = alle().fold(Vec2::MAX, |m, s| m.min(s.ort)) - NAHE;
    let ende = alle().fold(Vec2::MIN, |m, s| m.max(s.ort)) + NAHE;
    let zahl = ((ende - ecke) / WEITE).ceil().as_ivec2();
    let mut gitter = vec![(NAHE, -1.0_f32); (zahl.x * zahl.y) as usize];
    let mut punkte = Vec::new();
    for s in baeche.iter().flat_map(|b| b.iter().map(Some).chain([None])) {
        let nr = (punkte.len() / JE) as f32;
        let Some(s) = s else {
            punkte.extend([[0.0; 4]; JE]);
            continue;
        };
        punkte.push([s.ort.x, s.ort.y, s.fluss.max(1e-6), s.steil]);
        punkte.push([s.nach.x, s.nach.y, s.spiegel, s.breite]);
        punkte.extend(s.stand.as_chunks::<4>().0);
        punkte.push([s.menge, s.frei[0], s.frei[1], 0.0]);
        let von = ((s.ort - NAHE - ecke) / WEITE).floor().as_ivec2();
        let bis = ((s.ort + NAHE - ecke) / WEITE).floor().as_ivec2();
        for j in von.y.max(0)..=bis.y.min(zahl.y - 1) {
            for i in von.x.max(0)..=bis.x.min(zahl.x - 1) {
                let mitte = ecke + (Vec2::new(i as f32, j as f32) + 0.5) * WEITE;
                let z = &mut gitter[(j * zahl.x + i) as usize];
                let weg = mitte.distance(s.ort);
                if weg < z.0 {
                    *z = (weg, nr);
                }
            }
        }
    }
    let ab = 2 + gitter.len();
    let mut werte = vec![
        [ecke.x, ecke.y, WEITE, zahl.x as f32],
        [zahl.y as f32, ab as f32, (punkte.len() / JE) as f32, 0.0],
    ];
    werte.extend(gitter.iter().map(|z| [z.1, 0.0, 0.0, 0.0]));
    werte.extend(punkte);
    werte
}

pub(crate) fn hochladen(g: &Geraet, baeche: &[Vec<Stromstelle>]) -> Textur {
    let mut werte = packen(baeche);
    let zeilen = werte.len().div_ceil(BREITE);
    werte.resize(zeilen * BREITE, [0.0; 4]);
    let (breite, zeilen) = (BREITE as u32, zeilen as u32);
    let t = Textur::feld(
        g,
        "Bachstrom",
        breite,
        zeilen,
        wgpu::TextureFormat::Rgba32Float,
    );
    g.textur_schreiben(
        t.textur.as_image_copy(),
        bytemuck::cast_slice(&werte),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * breite),
            rows_per_image: None,
        },
        t.textur.size(),
    );
    t
}
