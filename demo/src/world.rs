//! The beach: one scene, four building blocks (sand, water, light, stones) and the order
//! in which they run. Reading this file is the quickest way into the engine.
//!
//! The engine itself names things in German, see `GLOSSARY.md`.

use crate::stones::Stones;
use glam::Vec3Swizzles;
use grafik::{Geraet, GpuMessung, wgpu};
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};
use licht::{Licht, passat::Haufen};
use sand::Sand;
use szene::{BildDaten, Bildziele, Eingriff, Kamera, Oberflaeche, Sonne, Szene};
use wasser::Wasser;

pub struct World {
    pub scene: Szene,
    pub targets: Bildziele,
    sand: Sand,
    water: Wasser,
    light: Licht,
    stones: Stones,
    step: Schritt,
    frame: u32,
    previous: Option<BildDaten>,
}

impl World {
    pub fn new(g: &Geraet, size: [u32; 2]) -> Self {
        // Everything about the bay follows from this one number.
        let mut scene = Szene::neu(g, 7);
        scene.felder.ringe.vor_dem_vorlauf(g, scene.bucht.anfang());
        let world = Self {
            sand: Sand::neu(g, &scene),
            water: Wasser::neu(g, &scene),
            light: Licht::neu(g, &scene, size),
            stones: Stones::new(g, &scene),
            targets: Bildziele::neu(g, size),
            step: Schritt::default(),
            frame: 0,
            previous: None,
            scene,
        };
        // Pipelines compile on helper threads.
        grafik::spaeter::abwarten();
        world
    }

    pub fn resize(&mut self, g: &Geraet, size: [u32; 2]) {
        self.targets = Bildziele::neu(g, size);
        self.light.groesse(g, &self.scene, size, size);
        self.previous = None;
    }

    /// Ground height without what has been dug since, in m.
    pub fn ground(&self, p: glam::Vec2) -> f32 {
        self.sand
            .boden_bei(p)
            .unwrap_or_else(|| self.scene.bucht.sandhoehe(p))
    }

    /// Seconds simulated so far.
    pub fn time(&self) -> f64 {
        self.step.0 as f64 / SCHRITTE_PRO_SEKUNDE as f64
    }

    /// The tool in the player's hand. Applies to all steps until the next call.
    pub fn use_tool(&self, g: &Geraet, tool: Eingriff) {
        g.schreiben(&self.scene.felder.eingriff, &[tool]);
    }

    /// The sand is computed finest around this point.
    pub fn focus(&mut self, p: glam::Vec2) {
        self.sand.nahfeld_setzen(p);
    }

    /// One step of the simulation, 1/120 s.
    pub fn simulate(&mut self, g: &Geraet, b: &mut wgpu::CommandEncoder) {
        self.step = self.step.naechster();
        self.sand.schritt(g, &self.scene, b, self.step);
        let wind = self.scene.wind.bei(self.step).mittel;
        self.water.wind_setzen(wind);
        self.water.schritt(g, &self.scene, b, self.step);
    }

    /// Draws the present state into `targets.fertig`.
    pub fn draw(
        &mut self,
        g: &Geraet,
        b: &mut wgpu::CommandEncoder,
        m: &mut GpuMessung,
        camera: &Kamera,
        sun: Sonne,
        dt: f32,
    ) {
        let seconds = self.time();
        self.scene
            .felder
            .ringe
            .fuehren(g, camera.auge.xz().as_dvec2(), self.previous.is_none());
        self.scene.lichter_ordnen(g);

        let mut data = BildDaten::neu(
            camera,
            self.previous.as_ref(),
            sun,
            self.targets.groesse,
            self.frame,
            seconds as f32,
            dt,
        );
        self.frame = self.frame.wrapping_add(1);
        data.bereich = self.scene.bereich.daten();

        // Cumulus clouds drift with the trade wind.
        self.light.haufen_setzen(Some(Haufen {
            bedeckung: 0.045,
            weg: [-seconds * 3.6, seconds * 7.2],
            wandel: (seconds / 1200.0).fract() as f32,
            ..Default::default()
        }));

        let scene = &self.scene;
        m.abschnitt(b, "sky", |b| self.light.vorbereiten(g, scene, b, &mut data));
        scene.bild_schreiben(g, &data);
        m.abschnitt(b, "sand", |b| self.sand.vorbereiten(g, scene, b, &data));
        m.abschnitt(b, "waves", |b| self.water.vorbereiten(g, scene, b, &data));

        let surfaces: [&dyn Oberflaeche; 2] = [&self.stones, &self.sand];
        m.abschnitt(b, "shadows", |b| {
            self.light.schatten(g, scene, b, &surfaces)
        });
        m.abschnitt(b, "surfaces", |b| {
            draw_surfaces(g, scene, b, &self.targets, &surfaces)
        });
        let z = &self.targets;
        m.abschnitt(b, "lighting", |b| self.light.beleuchten(g, scene, b, z));

        // Water looks through itself, so it needs the picture without it.
        for (from, to) in [
            (&z.puffer.tiefe, &z.tiefe_ohne_wasser),
            (&z.hell, &z.hell_ohne_wasser),
        ] {
            b.copy_texture_to_texture(
                from.textur.as_image_copy(),
                to.textur.as_image_copy(),
                from.textur.size(),
            );
        }
        m.abschnitt(b, "water", |b| {
            self.water.zeichnen(g, scene, b, z);
            self.light.dunst_vor_wasser(g, scene, b, z);
        });
        m.abschnitt(b, "finish", |b| self.light.abschliessen(g, scene, b, z));
        self.previous = Some(data);
    }
}

fn draw_surfaces(
    g: &Geraet,
    scene: &Szene,
    b: &mut wgpu::CommandEncoder,
    targets: &Bildziele,
    surfaces: &[&dyn Oberflaeche],
) {
    let p = &targets.puffer;
    let colors = [&p.farbe, &p.normale, &p.stoff, &p.bewegung].map(|t| {
        Some(wgpu::RenderPassColorAttachment {
            view: &t.sicht,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })
    });
    let mut pass = b.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("surfaces"),
        color_attachments: &colors,
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &p.tiefe.sicht,
            depth_ops: Some(wgpu::Operations {
                // Depth runs backwards: 0 is infinitely far away.
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.set_bind_group(0, &scene.bild_gruppe, &[]);
    for s in surfaces {
        s.zeichnen(scene, &mut pass);
    }
    for s in surfaces {
        s.nachziehen(scene, &mut pass);
    }
    drop(pass);
    szene::farben_zeichnen(g, scene, b, p, surfaces);
}
