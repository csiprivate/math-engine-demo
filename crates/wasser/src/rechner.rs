//! Rechendurchlauf mit Direktwerten. `grafik::Rechnung` nimmt keine an.

use grafik::{Geraet, gleichlauf::nach, wgpu};

/// Bytes an Direktwerten, die jede dieser Pipelines annimmt.
pub const DIREKT: u32 = 16;

pub struct Rechner {
    name: String,
    pipeline: grafik::Rechenpipeline,
}

impl Rechner {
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
            // Jeder Kern setzt seinen gemeinsamen Speicher selbst. Das
            // Nullen von 16 KB je Arbeitsgruppe kostet spürbar Zeit.
            compilation_options: wgpu::PipelineCompilationOptions {
                zero_initialize_workgroup_memory: false,
                ..Default::default()
            },
            cache: None,
        });
        Self {
            name: einsprung.to_owned(),
            pipeline,
        }
    }

    fn einrichten(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 4],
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
        direkt: [u32; 4],
        [x, y, z]: [u32; 3],
    ) {
        self.einrichten(d, gruppen, direkt);
        d.dispatch_workgroups(x, y, z);
        nach(d, &self.name);
    }

    /// Wie [`Self::starten_nach`], der Auftrag beginnt bei `ab` Bytes.
    pub fn starten_ab(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 4],
        auftrag: &wgpu::Buffer,
        ab: u32,
    ) {
        self.einrichten(d, gruppen, direkt);
        d.dispatch_workgroups_indirect(auftrag, ab.into());
        nach(d, &self.name);
    }

    /// Wie [`Self::starten`], die Zahl der Arbeitsgruppen steht in `auftrag`.
    pub fn starten_nach(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        direkt: [u32; 4],
        auftrag: &wgpu::Buffer,
    ) {
        self.einrichten(d, gruppen, direkt);
        d.dispatch_workgroups_indirect(auftrag, 0);
        nach(d, &self.name);
    }
}
