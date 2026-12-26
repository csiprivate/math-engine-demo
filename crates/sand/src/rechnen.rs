//! Rechendurchläufe mit Direktwerten und Texturen mit Verkleinerungsstufen.

use grafik::{Geraet, gleichlauf::nach, wgpu};

/// Bytes an Direktwerten, die jeder Kern annimmt.
pub const DIREKT: u32 = 32;

pub struct Kern {
    name: String,
    pipeline: grafik::Rechenpipeline,
}

impl Kern {
    pub fn neu(
        g: &Geraet,
        modul: &wgpu::ShaderModule,
        einsprung: &str,
        layouts: &[&wgpu::BindGroupLayout],
    ) -> Self {
        let layouts: Vec<_> = layouts.iter().map(|l| Some(*l)).collect();
        let layout = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(einsprung),
                bind_group_layouts: &layouts,
                immediate_size: DIREKT,
            });
        let pipeline = g.rechenpipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(einsprung),
            layout: Some(&layout),
            module: modul,
            entry_point: Some(einsprung),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            name: einsprung.to_owned(),
            pipeline,
        }
    }

    fn setzen(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 8],
    ) {
        d.set_pipeline(&self.pipeline);
        for (i, b) in (0..).zip(gruppen) {
            d.set_bind_group(i, *b, &[]);
        }
        d.set_immediates(0, bytemuck::cast_slice(&direkt));
    }

    pub fn starten(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 8],
        [x, y]: [u32; 2],
    ) {
        self.setzen(d, gruppen, direkt);
        d.dispatch_workgroups(x, y, 1);
        nach(d, &self.name);
    }

    /// Die Zahl der Arbeitsgruppen steht in `puffer` ab `stelle` (Bytes).
    pub fn starten_nach(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 8],
        puffer: &wgpu::Buffer,
        stelle: u64,
    ) {
        self.setzen(d, gruppen, direkt);
        d.dispatch_workgroups_indirect(puffer, stelle);
        nach(d, &self.name);
    }
}

/// Textur mit Verkleinerungsstufen und einer beschreibbaren Sicht je Stufe und
/// Schicht.
pub struct StufenTextur {
    pub sicht: wgpu::TextureView,
    stufen: u32,
    einzeln: Vec<wgpu::TextureView>,
}

impl StufenTextur {
    pub fn neu(
        g: &Geraet,
        name: &str,
        kante: u32,
        schichten: u32,
        stufen: u32,
        format: wgpu::TextureFormat,
    ) -> Self {
        use wgpu::TextureViewDimension::{D2, D2Array};
        let t = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width: kante,
                height: kante,
                depth_or_array_layers: schichten,
            },
            mip_level_count: stufen,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let einzeln = (0..schichten)
            .flat_map(|s| (0..stufen).map(move |m| (s, m)))
            .map(|(s, m)| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(D2),
                    base_mip_level: m,
                    mip_level_count: Some(1),
                    base_array_layer: s,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            sicht: t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(if schichten > 1 { D2Array } else { D2 }),
                ..Default::default()
            }),
            stufen,
            einzeln,
        }
    }

    pub fn stufe(&self, schicht: u32, stufe: u32) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(&self.einzeln[(schicht * self.stufen + stufe) as usize])
    }

    pub fn alles(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(&self.sicht)
    }
}

/// Zahl der Gruppen, die `n` Aufrufe in Blöcken zu `block` abdecken.
pub const fn gruppen(n: u32, block: u32) -> u32 {
    n.div_ceil(block)
}
