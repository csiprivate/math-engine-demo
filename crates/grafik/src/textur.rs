//! Texturen mit den in der Engine üblichen Verwendungen.

use crate::Geraet;
use wgpu::{TextureFormat, TextureUsages};

/// Eine Textur mit ihrer vollständigen Ansicht.
pub struct Textur {
    pub textur: wgpu::Texture,
    pub sicht: wgpu::TextureView,
}

impl Textur {
    /// Feld oder Bild, das Rechendurchläufe beschreiben und Shader lesen.
    #[must_use]
    #[track_caller]
    pub fn feld(g: &Geraet, name: &str, breite: u32, hoehe: u32, format: TextureFormat) -> Self {
        let t = Self::neu(
            g,
            name,
            [breite, hoehe, 1],
            format,
            TextureUsages::STORAGE_BINDING
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC
                | TextureUsages::COPY_DST,
        );
        g.feld_eintragen(name, &t.textur);
        t
    }

    /// Ziel eines Zeichendurchlaufs, danach lesbar.
    #[must_use]
    #[track_caller]
    pub fn ziel(g: &Geraet, name: &str, breite: u32, hoehe: u32, format: TextureFormat) -> Self {
        Self::neu(
            g,
            name,
            [breite, hoehe, 1],
            format,
            TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC,
        )
    }

    #[must_use]
    #[track_caller]
    pub fn neu(
        g: &Geraet,
        name: &str,
        [breite, hoehe, schichten]: [u32; 3],
        format: TextureFormat,
        verwendung: TextureUsages,
    ) -> Self {
        g.herkunft_merken(name);
        let textur = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width: breite,
                height: hoehe,
                depth_or_array_layers: schichten,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: verwendung,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sicht = textur.create_view(&Default::default());
        Self { textur, sicht }
    }
}

impl<'a> From<&'a Textur> for wgpu::BindingResource<'a> {
    fn from(t: &'a Textur) -> Self {
        Self::TextureView(&t.sicht)
    }
}
