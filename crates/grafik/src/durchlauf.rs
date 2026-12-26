//! Rechen- und Vollbilddurchläufe.
//!
//! Ohne Layouts leitet wgpu die Bindungen aus dem Shader ab. Solche Bindungen
//! passen nur zu dieser einen Pipeline. Wer die gemeinsamen Gruppen der Szene
//! benutzt, gibt für jede Gruppe ein Layout an ([`Geraet::layout`]).

use crate::{Geraet, Rechenpipeline, Zeichenpipeline};

fn pipeline_layout(
    g: &Geraet,
    name: &str,
    layouts: &[&wgpu::BindGroupLayout],
) -> Option<wgpu::PipelineLayout> {
    let layouts: Vec<_> = layouts.iter().map(|l| Some(*l)).collect();
    (!layouts.is_empty()).then(|| {
        g.device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            })
    })
}

fn gruppe(
    g: &Geraet,
    name: &str,
    layout: &wgpu::BindGroupLayout,
    teile: &[(u32, wgpu::BindingResource<'_>)],
) -> wgpu::BindGroup {
    let eintraege: Vec<_> = teile
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    g.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &eintraege,
    })
}

/// Ein Compute-Shader mit einem Einsprungpunkt.
pub struct Rechnung {
    name: String,
    pub pipeline: Rechenpipeline,
}

impl Rechnung {
    #[must_use]
    pub fn neu(
        g: &Geraet,
        modul: &wgpu::ShaderModule,
        einsprung: &str,
        layouts: &[&wgpu::BindGroupLayout],
    ) -> Self {
        let layout = pipeline_layout(g, einsprung, layouts);
        let pipeline = g.rechenpipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(einsprung),
            layout: layout.as_ref(),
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

    /// Bindet Ressourcen an Gruppe `nr`. Der Shader muss jede davon benutzen,
    /// sonst fehlt sie in der abgeleiteten Bindung.
    #[must_use]
    pub fn binden(
        &self,
        g: &Geraet,
        nr: u32,
        teile: &[(u32, wgpu::BindingResource<'_>)],
    ) -> wgpu::BindGroup {
        gruppe(
            g,
            &self.name,
            &self.pipeline.get_bind_group_layout(nr),
            teile,
        )
    }

    /// Startet die Rechnung mit der angegebenen Zahl an Arbeitsgruppen.
    pub fn starten(
        &self,
        durchlauf: &mut wgpu::ComputePass<'_>,
        gruppen: &[&wgpu::BindGroup],
        [x, y, z]: [u32; 3],
    ) {
        durchlauf.set_pipeline(&self.pipeline);
        for (i, b) in (0..).zip(gruppen) {
            durchlauf.set_bind_group(i, *b, &[]);
        }
        durchlauf.dispatch_workgroups(x, y, z);
        crate::gleichlauf::nach(durchlauf, &self.name);
    }
}

/// Ein Zeichendurchlauf, der mit einem Dreieck das ganze Bild füllt.
/// Der Shader liefert `vollbild` (Vertex) und den genannten Bildteil.
pub struct Vollbild {
    name: String,
    pub pipeline: Zeichenpipeline,
}

impl Vollbild {
    /// Vertexteil für alle Vollbilddurchläufe, `uv` läuft von oben links.
    pub const WGSL: &'static str = r"
struct VollbildAus {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn vollbild(@builtin(vertex_index) i: u32) -> VollbildAus {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return VollbildAus(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}
";

    #[must_use]
    pub fn neu(
        g: &Geraet,
        modul: &wgpu::ShaderModule,
        einsprung: &str,
        ziele: &[wgpu::TextureFormat],
        layouts: &[&wgpu::BindGroupLayout],
    ) -> Self {
        let layout = pipeline_layout(g, einsprung, layouts);
        let ziele: Vec<_> = ziele.iter().map(|f| Some((*f).into())).collect();
        let pipeline = g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(einsprung),
            layout: layout.as_ref(),
            vertex: wgpu::VertexState {
                module: modul,
                entry_point: Some("vollbild"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: modul,
                entry_point: Some(einsprung),
                compilation_options: Default::default(),
                targets: &ziele,
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            name: einsprung.to_owned(),
            pipeline,
        }
    }

    #[must_use]
    pub fn binden(
        &self,
        g: &Geraet,
        nr: u32,
        teile: &[(u32, wgpu::BindingResource<'_>)],
    ) -> wgpu::BindGroup {
        gruppe(
            g,
            &self.name,
            &self.pipeline.get_bind_group_layout(nr),
            teile,
        )
    }

    pub fn zeichnen(
        &self,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &[&wgpu::TextureView],
        gruppen: &[&wgpu::BindGroup],
    ) {
        let ziele: Vec<_> = ziele
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&self.name),
            color_attachments: &ziele,
            ..Default::default()
        });
        d.set_pipeline(&self.pipeline);
        for (i, b) in (0..).zip(gruppen) {
            d.set_bind_group(i, *b, &[]);
        }
        d.draw(0..3, 0..1);
    }
}
