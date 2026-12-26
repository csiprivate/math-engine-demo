//! Boulders of the bay, drawn without any mesh or texture. See `stones.wgsl`.

use glam::Vec4;
use grafik::{Art, Geraet, Zeichenpipeline, wgpu};
use szene::{BildDaten, FELDER_WGSL, GEMEINSAM_WGSL, Oberflaeche, Szene, flaeche};

const VERTICES: u32 = 96 * 48 * 6;

pub struct Stones {
    color: Zeichenpipeline,
    shadow: Zeichenpipeline,
    group: wgpu::BindGroup,
    count: u32,
}

impl Stones {
    pub fn new(g: &Geraet, scene: &Szene) -> Self {
        // Pebbles are too many for this simple drawing, boulders are enough here.
        let places: Vec<[Vec4; 3]> = (scene.bucht.steine.iter())
            .filter(|s| s.groesse.max_element() > 0.12)
            .map(|s| {
                let seed = (s.saat % 1000) as f32 * 0.37;
                [s.ort.extend(seed), s.lage.into(), s.groesse.extend(0.0)]
            })
            .collect();
        let buffer = g.speicher("stones", size_of_val(&places[..]).max(48) as u64);
        g.schreiben(&buffer, &places);
        let layout = g.layout("stones", &[Art::Lesen]);
        let module = g.shader(
            "stones",
            &[GEMEINSAM_WGSL, FELDER_WGSL, include_str!("stones.wgsl")],
        );
        let layouts = [&scene.bild_layout, &scene.felder.layout, &layout];
        Self {
            color: flaeche::pipeline(g, &module, "stone_vertex", Some("stone_color"), &layouts),
            shadow: flaeche::pipeline(g, &module, "stone_shadow", None, &layouts),
            group: g.gruppe("stones", &layout, &[buffer.as_entire_binding()]),
            count: places.len() as u32,
        }
    }

    fn draw(
        &self,
        p: &Zeichenpipeline,
        scene: &Szene,
        pass: &mut wgpu::RenderPass<'_>,
        level: u32,
    ) {
        pass.set_bind_group(1, &scene.felder.gruppe, &[]);
        pass.set_bind_group(2, &self.group, &[]);
        pass.set_pipeline(p);
        let bytes: Vec<u8> = [level, 0, 0, 0]
            .iter()
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        pass.set_immediates(0, &bytes);
        pass.draw(0..VERTICES, 0..self.count);
    }
}

impl Oberflaeche for Stones {
    fn vorbereiten(&mut self, _: &Geraet, _: &Szene, _: &mut wgpu::CommandEncoder, _: &BildDaten) {}

    fn zeichnen(&self, scene: &Szene, pass: &mut wgpu::RenderPass<'_>) {
        self.draw(&self.color, scene, pass, 0);
    }

    fn schatten(&self, scene: &Szene, pass: &mut wgpu::RenderPass<'_>, level: u32) {
        self.draw(&self.shadow, scene, pass, level);
    }
}
