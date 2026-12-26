//! Kurzschreibweise für Layouts und Bindungen. Die Nummer der Bindung ist die
//! Stelle in der Liste.

use crate::Geraet;
use wgpu::{BindingType, SamplerBindingType, StorageTextureAccess, TextureFormat};

/// Art einer Bindung im Shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// `var<uniform>`
    Uniform,
    /// `var<storage, read>`
    Lesen,
    /// `var<storage, read_write>`, nur in Rechendurchläufen
    Schreiben,
    /// `texture_2d<f32>`
    Textur,
    /// `texture_2d<u32>`
    TexturGanz,
    /// `texture_2d_array<f32>`
    TexturStapel,
    /// `texture_3d<f32>`
    TexturRaum,
    /// `texture_cube<f32>`
    Wuerfel,
    /// `texture_depth_2d`
    Tiefe,
    /// `texture_depth_2d_array`
    TiefeStapel,
    /// `texture_storage_2d<…, write>`, nur in Rechendurchläufen
    Feld(TextureFormat),
    /// `texture_storage_2d<…, read_write>`, nur in Rechendurchläufen
    FeldBeides(TextureFormat),
    /// `texture_storage_3d<…, write>`, nur in Rechendurchläufen
    FeldRaum(TextureFormat),
    /// `sampler`
    Filter,
    /// `sampler_comparison`
    Vergleich,
}

impl Art {
    fn typ(self) -> BindingType {
        use wgpu::{BufferBindingType, TextureSampleType, TextureViewDimension as Dim};
        let puffer = |ty| BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let textur = |sample_type, view_dimension| BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        };
        let feld = |access, format, view_dimension| BindingType::StorageTexture {
            access,
            format,
            view_dimension,
        };
        let zahl = TextureSampleType::Float { filterable: true };
        match self {
            Self::Uniform => puffer(BufferBindingType::Uniform),
            Self::Lesen => puffer(BufferBindingType::Storage { read_only: true }),
            Self::Schreiben => puffer(BufferBindingType::Storage { read_only: false }),
            Self::Textur => textur(zahl, Dim::D2),
            Self::TexturGanz => textur(TextureSampleType::Uint, Dim::D2),
            Self::TexturStapel => textur(zahl, Dim::D2Array),
            Self::TexturRaum => textur(zahl, Dim::D3),
            Self::Wuerfel => textur(zahl, Dim::Cube),
            Self::Tiefe => textur(TextureSampleType::Depth, Dim::D2),
            Self::TiefeStapel => textur(TextureSampleType::Depth, Dim::D2Array),
            Self::Feld(f) => feld(StorageTextureAccess::WriteOnly, f, Dim::D2),
            Self::FeldBeides(f) => feld(StorageTextureAccess::ReadWrite, f, Dim::D2),
            Self::FeldRaum(f) => feld(StorageTextureAccess::WriteOnly, f, Dim::D3),
            Self::Filter => BindingType::Sampler(SamplerBindingType::Filtering),
            Self::Vergleich => BindingType::Sampler(SamplerBindingType::Comparison),
        }
    }

    fn nur_rechnen(self) -> bool {
        matches!(
            self,
            Self::Schreiben | Self::Feld(_) | Self::FeldBeides(_) | Self::FeldRaum(_)
        )
    }
}

impl Geraet {
    /// Layout für alle Shaderstufen, in denen die Bindungen erlaubt sind.
    #[must_use]
    pub fn layout(&self, name: &str, arten: &[Art]) -> wgpu::BindGroupLayout {
        let eintraege: Vec<_> = (0..)
            .zip(arten)
            .map(|(binding, art)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: if art.nur_rechnen() {
                    wgpu::ShaderStages::COMPUTE
                } else {
                    wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX_FRAGMENT
                },
                ty: art.typ(),
                count: None,
            })
            .collect();
        self.device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(name),
                entries: &eintraege,
            })
    }

    #[must_use]
    pub fn gruppe(
        &self,
        name: &str,
        layout: &wgpu::BindGroupLayout,
        teile: &[wgpu::BindingResource<'_>],
    ) -> wgpu::BindGroup {
        let eintraege: Vec<_> = (0..)
            .zip(teile)
            .map(|(binding, r)| wgpu::BindGroupEntry {
                binding,
                resource: r.clone(),
            })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(name),
            layout,
            entries: &eintraege,
        })
    }
}
