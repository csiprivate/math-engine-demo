//! Kachelbare Reliefs für Rippeln und Mulden, einmal beim Start gebacken.

use crate::rechnen::{Kern, StufenTextur, gruppen};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};

const N: u32 = 1024;
const SCHICHTEN: u32 = 3;
const STUFEN: u32 = 9;

pub fn backen(g: &Geraet, saat: u32) -> StufenTextur {
    let ziel = StufenTextur::neu(
        g,
        "Sandrelief",
        N,
        SCHICHTEN,
        STUFEN,
        TextureFormat::Rgba16Float,
    );
    let roh = Textur::feld(g, "Sandrelief roh", N, N, TextureFormat::R32Float);
    let leer = Textur::feld(g, "Leer", 1, 1, TextureFormat::R32Float);
    let frei = Textur::feld(g, "Leer", 1, 1, TextureFormat::Rgba16Float);
    let m = g.shader("Sandrelief", &[include_str!("riffel.wgsl")]);
    let layout = g.layout(
        "Sandrelief",
        &[
            Art::Feld(TextureFormat::R32Float),
            Art::Feld(TextureFormat::Rgba16Float),
            Art::Textur,
        ],
    );
    let kern = |name| Kern::neu(g, &m, name, &[&layout]);
    let (backen, ableiten, verkleinern) = (
        kern("relief_backen"),
        kern("relief_ableiten"),
        kern("relief_verkleinern"),
    );
    let gruppe = |a: wgpu::BindingResource<'_>, b, c| g.gruppe("Sandrelief", &layout, &[a, b, c]);
    let mut befehle = g.device.create_command_encoder(&Default::default());
    {
        let mut d = befehle.begin_compute_pass(&Default::default());
        for s in 0..SCHICHTEN {
            let direkt = [s, saat, 0, 0, 0, 0, 0, 0];
            backen.starten(
                &mut d,
                &[&gruppe((&roh).into(), (&frei).into(), (&leer).into())],
                direkt,
                [gruppen(N, 8); 2],
            );
            ableiten.starten(
                &mut d,
                &[&gruppe((&leer).into(), ziel.stufe(s, 0), (&roh).into())],
                direkt,
                [gruppen(N, 8); 2],
            );
            for stufe in 1..STUFEN {
                verkleinern.starten(
                    &mut d,
                    &[&gruppe(
                        (&leer).into(),
                        ziel.stufe(s, stufe),
                        ziel.stufe(s, stufe - 1),
                    )],
                    direkt,
                    [gruppen(N >> stufe, 8); 2],
                );
            }
        }
    }
    g.sofort_einreichen([befehle.finish()]);
    ziel
}
