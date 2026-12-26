//! Pipelines für feste Oberflächen, passend zu den gemeinsamen Bildpuffern.

use crate::{BildPuffer, TIEFE_FORMAT};
use grafik::{Geraet, wgpu};

/// Bytes an Direktwerten (`var<immediate>`), die jede dieser Pipelines annimmt.
pub const DIREKT: u32 = 16;

/// Legt eine Pipeline an. Ohne `farbe` zeichnet sie nur Tiefe, für Schatten.
#[must_use]
pub fn pipeline(
    g: &Geraet,
    modul: &wgpu::ShaderModule,
    ecken: &str,
    farbe: Option<&str>,
    layouts: &[&wgpu::BindGroupLayout],
) -> grafik::Zeichenpipeline {
    let layouts: Vec<_> = layouts.iter().map(|l| Some(*l)).collect();
    let layout = g
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(ecken),
            bind_group_layouts: &layouts,
            immediate_size: DIREKT,
        });
    let ziele = BildPuffer::FORMATE.map(|f| Some(f.into()));
    g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(ecken),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: modul,
            entry_point: Some(ecken),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: TIEFE_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: farbe.map(|f| wgpu::FragmentState {
            module: modul,
            entry_point: Some(f),
            compilation_options: Default::default(),
            targets: &ziele,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Für den Zug, der Farbe nur noch dort rechnet, wo eine Oberfläche schon vorn liegt. Sie
/// zeichnet dazu ihr Netz noch einmal, die Tiefe steht schon da und lässt sich zugleich
/// lesen.
///
/// Der Vorsprung zum Auge gleicht Rundungsfehler aus. Was damit zu viel durchkommt, muss
/// der Bildteil verwerfen: Er weiss je Bildpunkt, wem er gehört. Ein Durchlauf über das
/// ganze Bild brächte dasselbe, kostet aber viel mehr, wenn nur zwischen Blättern noch
/// etwas zu sehen ist.
#[must_use]
pub fn wo_sichtbar() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: TIEFE_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
        stencil: Default::default(),
        bias: wgpu::DepthBiasState {
            constant: 4,
            ..Default::default()
        },
    }
}

/// Die Tiefe in einem solchen Zug, nur zum Prüfen.
#[must_use]
pub fn nur_pruefen(puffer: &BildPuffer) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view: &puffer.tiefe.sicht,
        depth_ops: None,
        stencil_ops: None,
    }
}
