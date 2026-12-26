//! Liegt die Kamera unter Wasser?

use grafik::{Geraet, Rechnung, Rueckleser, wgpu};
use szene::BildDaten;

/// Lage der Kamera zum Wasser, zwei bis drei Bilder alt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Auge {
    /// Tiefe des Auges unter der Wasserfläche in m, darüber negativ. Ohne
    /// Wasser an dieser Stelle -1000.
    pub tiefe: f32,
    /// Höhe des Wasserspiegels über dem Auge in m samt allen Wellen.
    pub spiegel: f32,
    /// Abstand von der Wasserfläche zum Grund in m.
    pub wasser: f32,
}

impl Auge {
    pub const TROCKEN: Self = Self {
        tiefe: -1000.0,
        spiegel: -1000.0,
        wasser: 0.0,
    };

    /// `stand` wie `auge_stand` in `unterwasser.wgsl`, `y` ist die Höhe des Auges.
    fn aus([spiegel, _, _, grund]: [f32; 4], y: f32) -> Self {
        if spiegel < -900.0 {
            return Self::TROCKEN;
        }
        Self {
            tiefe: spiegel - y,
            spiegel,
            wasser: (spiegel - grund).max(0.0),
        }
    }

    #[must_use]
    pub fn unter_wasser(&self) -> bool {
        self.tiefe > 0.0
    }
}

pub struct Augenmass {
    messen: Rechnung,
    /// Uniform `auge` in `unterwasser.wgsl`.
    pub stand: wgpu::Buffer,
    leser: Rueckleser,
    /// Augenhöhe je Bestellung, damit Spiegel und Auge vom selben Bild sind.
    hoehen: Vec<f32>,
    pub auge: Auge,
}

impl Augenmass {
    pub fn neu(g: &Geraet, modul: &wgpu::ShaderModule) -> Self {
        Self {
            messen: Rechnung::neu(g, modul, "auge_messen", &[]),
            stand: g.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Auge"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM
                    | wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            leser: Rueckleser::neu(g, "Auge lesbar", 16),
            hoehen: Vec::new(),
            auge: Auge::TROCKEN,
        }
    }

    /// Statt der Messung, wenn das Wasser am Auge schon bekannt ist.
    pub fn setzen(&mut self, g: &Geraet, bild: &BildDaten, stand: [f32; 4]) {
        g.schreiben(&self.stand, &[stand]);
        self.auge = Auge::aus(stand, bild.auge_zeit.y);
    }

    /// `gruppen` nennt je Gruppe die Bindungen, die `auge_messen` liest.
    pub fn rechnen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        bild: &BildDaten,
        gruppen: [&[(u32, wgpu::BindingResource<'_>)]; 4],
    ) {
        let (auge, hoehen) = (&mut self.auge, &mut self.hoehen);
        self.leser.abholen(|w: &[[f32; 4]], seit| {
            let ab = (seit as usize - 1).min(hoehen.len());
            hoehen.drain(..ab);
            if hoehen.is_empty() {
                return;
            }
            let y = hoehen.remove(0);
            *auge = Auge::aus(w[0], y);
        });
        let gebunden = [0, 1, 2, 3].map(|i: u32| {
            let mut teile = gruppen[i as usize].to_vec();
            if i == 3 {
                teile.push((26, self.stand.as_entire_binding()));
            }
            self.messen.binden(g, i, &teile)
        });
        self.messen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &gebunden.each_ref(),
            [1, 1, 1],
        );
        if self.leser.bestellen(befehle, &self.stand) {
            self.hoehen.push(bild.auge_zeit.y);
        }
    }
}
