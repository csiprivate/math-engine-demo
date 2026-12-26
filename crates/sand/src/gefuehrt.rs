//! Brett und Stock als geführte Körper für die übrigen Bausteine, Plätze 0 und 1
//! in `Felder::gefuehrt`.

use grafik::{Art, Geraet, wgpu};
use szene::{GEMEINSAM_WGSL, Szene};

pub struct Gefuehrt {
    pipeline: grafik::Rechenpipeline,
    gruppe: wgpu::BindGroup,
}

impl Gefuehrt {
    pub fn neu(g: &Geraet, szene: &Szene, zustand: &wgpu::Buffer) -> Self {
        let layout = g.layout("Geräte eintragen", &[Art::Lesen, Art::Schreiben]);
        let modul = g.shader(
            "Geräte eintragen",
            &[GEMEINSAM_WGSL, include_str!("gefuehrt.wgsl")],
        );
        let ganz = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Geräte eintragen"),
                bind_group_layouts: &[Some(&szene.bild_layout), Some(&layout)],
                immediate_size: 4,
            });
        Self {
            pipeline: g.rechenpipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Geräte eintragen"),
                layout: Some(&ganz),
                module: &modul,
                entry_point: Some("geraete_eintragen"),
                compilation_options: Default::default(),
                cache: None,
            }),
            gruppe: g.gruppe(
                "Geräte eintragen",
                &layout,
                &[
                    zustand.as_entire_binding(),
                    szene.felder.gefuehrt.as_entire_binding(),
                ],
            ),
        }
    }

    /// Nach dem Schritt `nr` des Nahfelds.
    pub fn eintragen(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder, nr: u32) {
        let mut d = befehle.begin_compute_pass(&Default::default());
        d.set_pipeline(&self.pipeline);
        d.set_immediates(0, &nr.to_le_bytes());
        d.set_bind_group(0, &szene.bild_gruppe, &[]);
        d.set_bind_group(1, &self.gruppe, &[]);
        d.dispatch_workgroups(1, 1, 1);
    }
}
