//! Kronendeckung als Feld auf der Grafikkarte, ein Byte je Zelle des Blatts.
//!
//! Die Werte kommen aus [`Kronendach`]. Ändert sich der Bestand, etwa weil ein Baum
//! fällt, schreibt [`Kronenfeld::auffrischen`] den betroffenen Ausschnitt neu.

use gelaende::Gelaende;
use gelaende::gitter::{Raster, zeilenweise};
use gelaende::kronen::Kronendach;
use glam::DVec2;
use grafik::{Geraet, wgpu};

/// Werte des ganzen Blatts, ohne Grafikkarte gerechnet.
pub struct Kronenwerte {
    raster: Raster,
    werte: Vec<u8>,
}

fn ausschnitt(dach: &dyn Kronendach, r: Raster, von: [usize; 2], gross: [usize; 2]) -> Vec<u8> {
    let mut werte = vec![0; gross[0] * gross[1]];
    zeilenweise(&mut werte, gross[0], |j, zeile| {
        for (i, w) in zeile.iter_mut().enumerate() {
            let d = dach.deckung(r.ort(von[0] + i, von[1] + j));
            *w = (d.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
    werte
}

impl Kronenwerte {
    /// `None` ohne Höhenraster oder ohne Wald.
    #[must_use]
    pub fn neu(g: &dyn Gelaende, dach: Option<&dyn Kronendach>) -> Option<Self> {
        let raster = g.hoehenraster()?.raster;
        let werte = ausschnitt(dach?, raster, [0; 2], [raster.n; 2]);
        Some(Self { raster, werte })
    }
}

pub struct Kronenfeld {
    textur: wgpu::Texture,
    pub(crate) sicht: wgpu::TextureView,
    raster: Option<Raster>,
}

impl Kronenfeld {
    #[must_use]
    pub fn neu(g: &Geraet, werte: Option<&Kronenwerte>) -> Self {
        let n = werte.map_or(1, |w| w.raster.n as u32);
        let textur = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Kronendeckung"),
            size: wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let s = Self {
            sicht: textur.create_view(&Default::default()),
            textur,
            raster: werte.map(|w| w.raster),
        };
        let frei = [0];
        s.schreiben(g, [0; 2], [n; 2], werte.map_or(&frei, |w| &w.werte));
        s
    }

    fn schreiben(&self, g: &Geraet, von: [u32; 2], gross: [u32; 2], werte: &[u8]) {
        g.textur_schreiben(
            wgpu::TexelCopyTextureInfo {
                texture: &self.textur,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: von[0],
                    y: von[1],
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            werte,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(gross[0]),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: gross[0],
                height: gross[1],
                depth_or_array_layers: 1,
            },
        );
    }

    /// Fragt das Dach im Umkreis neu, nachdem dort ein Baum dazukam oder verschwand.
    /// In einer Welt, die ohne Wald begann, geschieht nichts.
    pub fn auffrischen(&self, g: &Geraet, dach: &dyn Kronendach, mitte: DVec2, umkreis: f64) {
        let Some(r) = self.raster else { return };
        let (a, b) = (r.zelle(mitte - umkreis), r.zelle(mitte + umkreis));
        let gross = [b.0 - a.0 + 1, b.1 - a.1 + 1];
        let werte = ausschnitt(dach, r, [a.0, a.1], gross);
        let klein = |v: [usize; 2]| v.map(|v| v as u32);
        self.schreiben(g, klein([a.0, a.1]), klein(gross), &werte);
    }
}
