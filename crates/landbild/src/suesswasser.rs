//! Bach und Lagune als klares Wasser über dem trocken gezeichneten Grund.
//!
//! Der Zug läuft nach dem Licht und vor dem Meer. Er benutzt die Netzstücke des Lands, die
//! Süsswasser enthalten, und liest das Bild ohne Wasser.

use crate::{DREIECKSECKEN, NETZ_WGSL, schaum::Schaum};
use grafik::{Art, Geraet, teile::teil, wgpu};
use std::ops::Range;
use stoffe::Raummuster;
use szene::{
    Aufbau, BildPuffer, Bildziele, FELDER_WGSL, GEMEINSAM_WGSL, LICHT_WGSL, Szene,
    WASSERLICHT_WGSL, bild::TIEFE_FORMAT,
};

pub(crate) const QUELLEN: [&str; 6] = [
    GEMEINSAM_WGSL,
    FELDER_WGSL,
    LICHT_WGSL,
    WASSERLICHT_WGSL,
    NETZ_WGSL,
    include_str!("suesswasser.wgsl"),
];

pub(crate) struct Kern {
    farbe: grafik::Zeichenpipeline,
    /// Dasselbe Wasser über den Zellen des gerechneten Bachstücks
    bach: grafik::Zeichenpipeline,
    eigen: wgpu::BindGroupLayout,
    pub(crate) schaum: Schaum,
}

impl Kern {
    pub(crate) fn neu(g: &Geraet, aufbau: &Aufbau) -> Self {
        let m = g.shader("Süsswasser", &QUELLEN);
        let eigen = g.layout(
            "Süsswasser",
            &[
                Art::Lesen,
                Art::Uniform,
                Art::Textur,
                Art::Tiefe,
                Art::Textur,
                Art::Uniform,
                Art::Lesen,
                Art::TexturRaum,
                Art::Filter,
                Art::Textur,
            ],
        );
        let layout = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Süsswasser"),
                bind_group_layouts: &[
                    Some(&aufbau.bild),
                    Some(&aufbau.felder),
                    Some(&aufbau.licht),
                    Some(&eigen),
                ],
                immediate_size: 0,
            });
        let [farbe, bach] = ["suess_ecken", "bach_ecken"].map(|ecken| {
            g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Süsswasser"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &m,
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
                    module: &m,
                    entry_point: Some("suess_farbe"),
                    compilation_options: Default::default(),
                    targets: &[Bildziele::HELL, BildPuffer::FORMATE[3]].map(|f| Some(f.into())),
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        Self {
            farbe,
            bach,
            eigen,
            schaum: Schaum::neu(g, aufbau),
        }
    }

    /// `puffer` sind Netzstücke und Ansicht, `ecken` die Eckennummern eines Stücks,
    /// `bereich` die Stücke mit Wasser.
    pub(crate) fn zeichnen(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
        (puffer, ecken, bereich): ([&wgpu::Buffer; 2], &wgpu::Buffer, Range<u32>),
        (muster, schaumnetz): (&Raummuster, &wgpu::TextureView),
    ) {
        self.schaum.zeichnen(g, szene, befehle);
        let [_, gefaelle, filter] = &muster.bindungen();
        let eigen = g.gruppe(
            "Süsswasser",
            &self.eigen,
            &[
                puffer[0].as_entire_binding(),
                puffer[1].as_entire_binding(),
                (&ziele.hell_ohne_wasser).into(),
                (&ziele.tiefe_ohne_wasser).into(),
                (&self.schaum.karte).into(),
                self.schaum.ausschnitt.as_entire_binding(),
                szene.felder.bachkacheln.as_entire_binding(),
                gefaelle.clone(),
                filter.clone(),
                wgpu::BindingResource::TextureView(schaumnetz),
            ],
        );
        let laden = wgpu::StoreOp::Store;
        let farben = [&ziele.hell.sicht, &ziele.puffer.bewegung.sicht].map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: laden,
                },
            })
        });
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Süsswasser"),
            color_attachments: &farben,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &ziele.puffer.tiefe.sicht,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: laden,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let gruppen = [
            &szene.bild_gruppe,
            &szene.felder.gruppe,
            &szene.licht.gruppe,
            &eigen,
        ];
        for (i, gruppe) in (0..).zip(gruppen) {
            d.set_bind_group(i, gruppe, &[]);
        }
        teil(&mut d, "süsswasser", |d| {
            d.set_pipeline(&self.farbe);
            d.set_index_buffer(ecken.slice(..), wgpu::IndexFormat::Uint16);
            d.draw_indexed(0..DREIECKSECKEN, 0, bereich);
        });
        if szene.felder.bachecke.is_some() {
            teil(&mut d, "bach", |d| {
                d.set_pipeline(&self.bach);
                d.draw_indirect(&szene.felder.bachauftrag, 16);
            });
        }
    }
}
