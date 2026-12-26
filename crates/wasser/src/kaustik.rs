//! Lichtnetz der Sonne am Grund, einmal je Bild um die Blickmitte.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3Swizzles, Vec4Swizzles};
use grafik::{Art, Geraet, teile::teil, textur::Textur, wgpu, wgpu::TextureFormat};
use szene::{BildDaten, GEMEINSAM_WGSL, Szene, felder::GEBIET};

use crate::wellen::{WELLEN_LESEN_WGSL, Wellen};

const KARTE: u32 = 1024;
/// Kantenlänge der Karte in m.
const KANTE: f32 = 14.0;
const ZELLEN: u32 = 448;

/// Entspricht `Kaustik` in `kaustik.wgsl` und `aussehen.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct KaustikDaten {
    mitte: Vec2,
    kante: f32,
    zellen: u32,
    /// Mitte des gerechneten Meers in m
    meer: Vec2,
    frei: Vec2,
}

pub struct Kaustik {
    pub karte: Textur,
    pub daten: wgpu::Buffer,
    pipeline: grafik::Zeichenpipeline,
    leer: wgpu::BindGroup,
    gruppen: [wgpu::BindGroup; 2],
    ecken: wgpu::Buffer,
}

impl Kaustik {
    #[must_use]
    pub fn neu(
        g: &Geraet,
        szene: &Szene,
        flaeche: &[Textur; 2],
        gefaelle: &Textur,
        wellen: &Wellen,
    ) -> Self {
        let karte = Textur::ziel(g, "Kaustik", KARTE, KARTE, TextureFormat::R16Float);
        let daten = g.uniform::<KaustikDaten>("Kaustik");
        let eigen_l = g.layout(
            "Kaustik",
            &[
                Art::Uniform,
                Art::Textur,
                Art::Textur,
                Art::TexturStapel,
                Art::Filter,
                Art::Filter,
            ],
        );
        let leer_l = g.layout("Leer", &[]);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Kaustik"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let m = g.shader(
            "Kaustik",
            &[
                GEMEINSAM_WGSL,
                WELLEN_LESEN_WGSL,
                include_str!("kaustik.wgsl"),
            ],
        );
        let layout = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Kaustik"),
                bind_group_layouts: &[
                    Some(&szene.bild_layout),
                    Some(&leer_l),
                    Some(&leer_l),
                    Some(&eigen_l),
                ],
                immediate_size: 0,
            });
        let summe = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Kaustik"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &m,
                entry_point: Some("kaustik_ecken"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("kaustik_farbe"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TextureFormat::R16Float,
                    blend: Some(wgpu::BlendState {
                        color: summe,
                        alpha: summe,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let breit = ZELLEN + 1;
        let ecken: Vec<u32> = (0..ZELLEN * ZELLEN)
            .flat_map(|i| {
                let a = i / ZELLEN * breit + i % ZELLEN;
                [a, a + 1, a + breit, a + breit, a + 1, a + breit + 1]
            })
            .collect();
        let puffer = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Kaustik Ecken"),
            size: size_of_val(&ecken[..]) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        g.schreiben(&puffer, &ecken);
        let gruppen = flaeche.each_ref().map(|f| {
            g.gruppe(
                "Kaustik",
                &eigen_l,
                &[
                    daten.as_entire_binding(),
                    f.into(),
                    gefaelle.into(),
                    wgpu::BindingResource::TextureView(&wellen.neigung),
                    wgpu::BindingResource::Sampler(&wellen.filter),
                    wgpu::BindingResource::Sampler(&filter),
                ],
            )
        });
        Self {
            karte,
            daten,
            pipeline,
            leer: g.gruppe("Leer", &leer_l, &[]),
            gruppen,
            ecken: puffer,
        }
    }

    /// `aktuell` nennt die Wasserfläche des laufenden Bildes, `meer` ist deren Mitte.
    pub fn zeichnen(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        bild: &BildDaten,
        (aktuell, meer): (usize, Vec2),
        trocken: impl Fn(Vec2, f32) -> bool,
    ) {
        // Vor die Kamera gelegt, denn dahinter sieht niemand die Karte.
        let auge = bild.auge_zeit.xyz();
        let vor = bild.proj_sicht_invers * glam::Vec4::new(0.0, 0.0, 0.5, 1.0);
        let vor = (vor.xyz() / vor.w - auge).xz().normalize_or_zero();
        #[expect(clippy::cast_precision_loss)]
        let punkt = KANTE / KARTE as f32;
        let grenze = Vec2::splat(GEBIET * 0.5 - KANTE * 0.56);
        let mitte = (auge.xz() + vor * KANTE * 0.42).clamp(meer - grenze, meer + grenze);
        g.schreiben(
            &self.daten,
            &[KaustikDaten {
                mitte: (mitte / punkt).round() * punkt,
                kante: KANTE,
                zellen: ZELLEN,
                meer,
                frei: Vec2::ZERO,
            }],
        );
        // Wo unter der ganzen Karte Land liegt, liest sie niemand.
        if trocken(mitte, 0.5 * KANTE) {
            return;
        }
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Kaustik"),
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
        d.set_pipeline(&self.pipeline);
        d.set_bind_group(0, &szene.bild_gruppe, &[]);
        d.set_bind_group(1, &self.leer, &[]);
        d.set_bind_group(2, &self.leer, &[]);
        d.set_bind_group(3, &self.gruppen[aktuell], &[]);
        d.set_index_buffer(self.ecken.slice(..), wgpu::IndexFormat::Uint32);
        teil(&mut d, "wasser: kaustik", |d| {
            d.draw_indexed(0..ZELLEN * ZELLEN * 6, 0, 0..1);
        });
    }
}
