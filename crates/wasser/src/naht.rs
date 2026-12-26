//! Quadrate in Feldern, in denen jede Weltzelle am Platz modulo n liegt. Sie können über die
//! Naht reichen und zerfallen dann in bis zu vier Teile.

use glam::{IVec2, UVec2};
use grafik::{textur::Textur, wgpu};
use szene::bereich::Bereich;

/// Teile eines Quadrats aus `groesse` Zellen ab der Weltzelle `erste`: Stelle im Quadrat,
/// Platz im Feld mit `n` Zellen je Kante, Mass.
fn teile(erste: IVec2, groesse: u32, n: u32) -> Vec<[UVec2; 3]> {
    let ab = Bereich::platz(erste, n).as_uvec2();
    let achse = |ab: u32| {
        let vorn = groesse.min(n - ab);
        [(0, ab, vorn), (vorn, 0, groesse - vorn)]
    };
    let mut alle = Vec::new();
    for (y, py, hoch) in achse(ab.y) {
        for (x, px, breit) in achse(ab.x) {
            if hoch > 0 && breit > 0 {
                alle.push([(x, y), (px, py), (breit, hoch)].map(UVec2::from));
            }
        }
    }
    alle
}

fn stelle(t: &wgpu::Texture, ab: UVec2) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture: t,
        mip_level: 0,
        origin: wgpu::Origin3d {
            x: ab.x,
            y: ab.y,
            z: 0,
        },
        aspect: wgpu::TextureAspect::All,
    }
}

/// Kopiert zwischen einem ganzen Quadrat und dem Feld, in dem es ab `erste` liegt.
pub fn kopieren(
    befehle: &mut wgpu::CommandEncoder,
    quadrat: &Textur,
    feld: &Textur,
    erste: IVec2,
    ins_feld: bool,
) {
    let (groesse, n) = (quadrat.textur.width(), feld.textur.width());
    for [q, f, mass] in teile(erste, groesse, n) {
        let (q, f) = (stelle(&quadrat.textur, q), stelle(&feld.textur, f));
        let (von, nach) = if ins_feld { (q, f) } else { (f, q) };
        let gross = wgpu::Extent3d {
            width: mass.x,
            height: mass.y,
            depth_or_array_layers: 1,
        };
        befehle.copy_texture_to_texture(von, nach, gross);
    }
}
