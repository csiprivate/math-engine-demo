//! Karte der Wasserspuren hinter den Blöcken im Bach, rund um den Betrachter.
//!
//! Sie entsteht nur neu, wenn sich der Ausschnitt oder die Blöcke ändern.

use glam::{Vec2, Vec4};
use grafik::{Art, Geraet, textur::Textur, wgpu};
use std::sync::atomic::{AtomicBool, Ordering};
use szene::{Aufbau, FELDER_WGSL, GEMEINSAM_WGSL, Szene};

pub(crate) const QUELLEN: [&str; 3] = [GEMEINSAM_WGSL, FELDER_WGSL, include_str!("schaum.wgsl")];

/// Kante des Ausschnitts in m und in Bildpunkten, 4 cm je Punkt.
pub const KANTE: f32 = 40.96;
const PUNKTE: u32 = 1024;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

pub(crate) struct Schaum {
    pipeline: grafik::Zeichenpipeline,
    layout: wgpu::BindGroupLayout,
    pub(crate) karte: Textur,
    /// Mitte und Kante des Ausschnitts
    pub(crate) ausschnitt: wgpu::Buffer,
    bloecke: wgpu::Buffer,
    zahl: u32,
    veraltet: AtomicBool,
}

impl Schaum {
    pub(crate) fn neu(g: &Geraet, aufbau: &Aufbau) -> Self {
        let m = g.shader("Schaumspuren", &QUELLEN);
        let layout = g.layout("Schaumspuren", &[Art::Lesen, Art::Uniform]);
        let anordnung = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Schaumspuren"),
                bind_group_layouts: &[Some(&aufbau.bild), Some(&aufbau.felder), Some(&layout)],
                immediate_size: 0,
            });
        let staerkste = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let pipeline = g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Schaumspuren"),
            layout: Some(&anordnung),
            vertex: wgpu::VertexState {
                module: &m,
                entry_point: Some("spur_ecken"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("spur_farbe"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: staerkste,
                        alpha: staerkste,
                    }),
                    write_mask: wgpu::ColorWrites::RED,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let ausschnitt = g.uniform::<Vec4>("Schaumausschnitt");
        g.schreiben(&ausschnitt, &[Vec4::new(0.0, 0.0, KANTE, 0.0)]);
        Self {
            pipeline,
            layout,
            karte: Textur::ziel(g, "Schaumspuren", PUNKTE, PUNKTE, FORMAT),
            ausschnitt,
            bloecke: Self::platz(g, 256),
            zahl: 0,
            veraltet: AtomicBool::new(true),
        }
    }

    /// Folgt aus den Steinen und gehört darum nicht in den Weltstand.
    fn platz(g: &Geraet, zahl: usize) -> wgpu::Buffer {
        g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Blöcke im Bach"),
            size: (zahl * size_of::<Vec4>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// `bloecke` sind Ort und Halbmesser.
    pub(crate) fn setzen(&mut self, g: &Geraet, mitte: Vec2, bloecke: &[Vec4]) {
        if self.zahl == 0 && bloecke.is_empty() {
            return;
        }
        if size_of_val(bloecke) as u64 > self.bloecke.size() {
            self.bloecke = Self::platz(g, bloecke.len().next_power_of_two());
        }
        if !bloecke.is_empty() {
            g.schreiben(&self.bloecke, bloecke);
        }
        g.schreiben(&self.ausschnitt, &[Vec4::new(mitte.x, mitte.y, KANTE, 0.0)]);
        self.zahl = u32::try_from(bloecke.len()).unwrap_or(u32::MAX);
        self.veraltet = AtomicBool::new(true);
    }

    pub(crate) fn zeichnen(&self, g: &Geraet, szene: &Szene, befehle: &mut wgpu::CommandEncoder) {
        if !self.veraltet.swap(false, Ordering::Relaxed) {
            return;
        }
        let eigen = g.gruppe(
            "Schaumspuren",
            &self.layout,
            &[&self.bloecke, &self.ausschnitt].map(wgpu::Buffer::as_entire_binding),
        );
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Schaumspuren"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.karte.sicht,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        for (i, gruppe) in (0..).zip([&szene.bild_gruppe, &szene.felder.gruppe, &eigen]) {
            d.set_bind_group(i, gruppe, &[]);
        }
        d.set_pipeline(&self.pipeline);
        d.draw(0..4, 0..self.zahl);
    }
}
