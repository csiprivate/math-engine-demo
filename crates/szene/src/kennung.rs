//! Kennungspuffer des gemeinsamen Zeichenwegs (Renderingplan, Abschnitte 31 und 32).
//!
//! Zuerst entsteht je Bildpunkt nur, welches Dreieck vorn liegt, und seine Tiefe.
//! Danach rechnet jede Oberfläche ihren Stoff genau dort, wo sie zu sehen ist, und nur
//! einmal je Bildpunkt.
//!
//! Eine Kennung hat 32 Bit: oben 24 für die Gruppe, unten 8 für das Dreieck darin.
//! Gruppe 0 heisst, dass nichts getroffen ist. Die Oberflächen teilen sich die Nummern
//! in der Reihenfolge, in der sie zeichnen. Eine Nummer gilt nur für dieses eine Bild.
//!
//! Solange nicht alle Pakete gewechselt haben, kommt dieser Weg nach dem gewöhnlichen
//! Durchlauf und benutzt dessen Tiefe. Eine Kennung steht so nur, wo wirklich nichts
//! anderes davor liegt.

use crate::{
    BildPuffer, Oberflaeche, Szene, TIEFE_FORMAT,
    flaeche::{self, DIREKT},
};
use grafik::{Art, Geraet, wgpu};

/// Muss vor allem anderen im Shader stehen, der Kennungen schreibt.
pub const KENNUNG_ZUERST: &str = "enable primitive_index;\n";
/// Schreiben und Auswerten. Setzt `GEMEINSAM_WGSL` voraus und belegt Gruppe 3.
pub const KENNUNG_WGSL: &str = include_str!("kennung.wgsl");
/// Bindungen der Gruppe 3 in [`KENNUNG_WGSL`].
pub const ARTEN: [Art; 2] = [Art::TexturGanz, Art::Tiefe];
/// So viele Gruppen fasst eine Ansicht, die Nummer 0 bleibt frei.
pub const GRUPPEN_MAX: u32 = (1 << 24) - 1;

/// Gruppe 3 beim Auswerten.
#[must_use]
pub fn binden(g: &Geraet, layout: &wgpu::BindGroupLayout, puffer: &BildPuffer) -> wgpu::BindGroup {
    g.gruppe(
        "Kennung",
        layout,
        &[(&puffer.kennung).into(), (&puffer.tiefe).into()],
    )
}

fn pipeline_layout(
    g: &Geraet,
    name: &str,
    layouts: &[&wgpu::BindGroupLayout],
) -> wgpu::PipelineLayout {
    let layouts: Vec<_> = layouts.iter().map(|l| Some(*l)).collect();
    g.device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &layouts,
            immediate_size: DIREKT,
        })
}

/// Schreibt Kennungen. `bildteil` gibt ein `u32` zurück und darf verwerfen.
#[must_use]
pub fn schreib_pipeline(
    g: &Geraet,
    modul: &wgpu::ShaderModule,
    [ecken, bildteil]: [&str; 2],
    layouts: &[&wgpu::BindGroupLayout],
) -> grafik::Zeichenpipeline {
    let layout = pipeline_layout(g, bildteil, layouts);
    g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(bildteil),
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
        fragment: Some(wgpu::FragmentState {
            module: modul,
            entry_point: Some(bildteil),
            compilation_options: Default::default(),
            targets: &[Some(BildPuffer::KENNUNG.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Rechnet den Stoff. `ecken` stellt dasselbe Netz wie beim Schreiben der Kennungen, die
/// Karte rechnet dann nur, wo es vorn liegt, siehe [`flaeche::wo_sichtbar`]. `bildteil` gibt
/// `BildAus` zurück und verwirft, was ihm nicht gehört.
#[must_use]
pub fn auswert_pipeline(
    g: &Geraet,
    modul: &wgpu::ShaderModule,
    [ecken, bildteil]: [&str; 2],
    layouts: &[&wgpu::BindGroupLayout],
) -> grafik::Zeichenpipeline {
    let layout = pipeline_layout(g, bildteil, layouts);
    g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(bildteil),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: modul,
            entry_point: Some(ecken),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(flaeche::wo_sichtbar()),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: modul,
            entry_point: Some(bildteil),
            compilation_options: Default::default(),
            targets: &BildPuffer::FORMATE.map(|f| Some(f.into())),
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Beide Züge aller Oberflächen, die Gruppen haben. Gehört hinter den Durchlauf mit
/// [`Oberflaeche::zeichnen`] und vor [`crate::farben_zeichnen`].
///
/// # Panics
/// Wenn die Gruppen einer Ansicht nicht in die Kennung passen. Bis dahin fehlen noch
/// Grössenordnungen, abgeschnittene Nummern zeigten falsche Flächen.
pub fn zeichnen(
    g: &Geraet,
    szene: &Szene,
    befehle: &mut wgpu::CommandEncoder,
    puffer: &BildPuffer,
    flaechen: &[&dyn Oberflaeche],
) {
    let mut ab = 1_u32;
    let mut teilnehmer = Vec::new();
    for f in flaechen {
        let zahl = f.gruppen();
        if zahl > 0 {
            let bis = ab.checked_add(zahl).filter(|b| *b <= GRUPPEN_MAX + 1);
            let bis = bis.expect("mehr Gruppen, als eine Kennung unterscheidet");
            teilnehmer.push((f, ab..bis));
            ab = bis;
        }
    }
    if teilnehmer.is_empty() {
        return;
    }
    let laden = wgpu::Operations {
        load: wgpu::LoadOp::Load,
        store: wgpu::StoreOp::Store,
    };
    {
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Kennungen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &puffer.kennung.sicht,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &puffer.tiefe.sicht,
                depth_ops: Some(laden),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        d.set_bind_group(0, &szene.bild_gruppe, &[]);
        for (f, eigene) in &teilnehmer {
            f.kennung_zeichnen(szene, &mut d, eigene.start);
        }
    }
    let farben = [
        &puffer.farbe,
        &puffer.normale,
        &puffer.stoff,
        &puffer.bewegung,
    ]
    .map(|t| {
        Some(wgpu::RenderPassColorAttachment {
            view: &t.sicht,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })
    });
    let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Kennungen auswerten"),
        color_attachments: &farben,
        depth_stencil_attachment: Some(flaeche::nur_pruefen(puffer)),
        ..Default::default()
    });
    d.set_bind_group(0, &szene.bild_gruppe, &[]);
    for (f, eigene) in teilnehmer {
        f.auswerten(g, szene, &mut d, puffer, eigene);
    }
}
