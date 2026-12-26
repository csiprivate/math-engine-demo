//! Gemeinsames Handwerkszeug der Durchläufe dieses Pakets.

use crate::luft::Eigen;
use grafik::{Art, Geraet, GpuMessung, Rechnung, wgpu};
use szene::{FELDER_WGSL, GEMEINSAM_WGSL, LICHT_WGSL, Szene};

pub const HALB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Welche gemeinsamen Gruppen ein Durchlauf liest. Wer eine Textur aus einer
/// Gruppe beschreibt, darf sie im selben Durchlauf nicht binden.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Zugriff {
    /// Bilddaten und eigene Werte.
    Eigen,
    /// Dazu die Weltfelder.
    Felder,
    /// Dazu Weltfelder und Lichtbindung.
    Alles,
}

pub struct Werk {
    leer_layout: wgpu::BindGroupLayout,
    leer: wgpu::BindGroup,
    /// Uniform [`Eigen`], in jedem eigenen Durchlauf an Bindung 0.
    pub eigen: wgpu::Buffer,
    pub filter: wgpu::Sampler,
    messung: Option<GpuMessung>,
}

impl Werk {
    pub fn neu(g: &Geraet) -> Self {
        let leer_layout = g.layout("Leer", &[]);
        let linear = wgpu::FilterMode::Linear;
        Self {
            leer: g.gruppe("Leer", &leer_layout, &[]),
            leer_layout,
            eigen: g.uniform::<Eigen>("Licht eigen"),
            filter: g.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Licht"),
                // Der Himmel läuft in der Breite um. Gespiegelt wirkt für die Höhe
                // wie Klemmen und lässt die Wolkenkachel trotzdem weiterlaufen.
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::MirrorRepeat,
                mag_filter: linear,
                min_filter: linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            messung: None,
        }
    }

    pub fn messen(&mut self, g: &Geraet) {
        self.messung = Some(GpuMessung::neu(g));
    }

    pub fn messung_beginnen(&mut self) {
        if let Some(m) = &mut self.messung {
            m.eingereicht();
            m.bild_beginnen();
        }
    }

    pub fn messung_abschliessen(&mut self, befehle: &mut wgpu::CommandEncoder) {
        if let Some(m) = &mut self.messung {
            m.bild_abschliessen(befehle);
        }
    }

    pub fn zeiten(&mut self, g: &Geraet) -> Vec<Vec<(&'static str, f64)>> {
        self.messung.as_mut().map_or_else(Vec::new, |m| {
            m.eingereicht();
            m.abholen(g)
        })
    }

    pub fn abschnitt(
        &mut self,
        befehle: &mut wgpu::CommandEncoder,
        name: &'static str,
        arbeit: impl FnOnce(&Self, &mut wgpu::CommandEncoder),
    ) {
        match self.messung.take() {
            Some(mut m) => {
                m.abschnitt(befehle, name, |b| arbeit(self, b));
                self.messung = Some(m);
            }
            None => arbeit(self, befehle),
        }
    }

    /// Rechnet alles der Reihe nach in einem einzigen Durchlauf. Nur wenn die Messung läuft,
    /// bekommt jeder Schritt seinen eigenen, denn sie zählt je Abschnitt.
    pub fn folge(
        &mut self,
        s: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        name: &'static str,
        folge: &[Rechenschritt<'_>],
    ) {
        if self.messung.is_some() {
            for teil in folge.chunk_by(|a, b| a.abschnitt == b.abschnitt) {
                self.abschnitt(befehle, teil[0].abschnitt, |w, b| {
                    for t in teil {
                        t.kern.laufen(w, s, b, &t.gruppe, t.mass);
                    }
                });
            }
            return;
        }
        let mut d = befehle.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(name),
            timestamp_writes: None,
        });
        for t in folge {
            let gruppen = self.gruppen(s, t.kern.zugriff, &t.gruppe);
            t.kern.rechnung.starten(&mut d, &gruppen, t.mass);
        }
    }

    pub fn modul(&self, g: &Geraet, name: &str, quellen: &[&str]) -> wgpu::ShaderModule {
        Self::modul_mit(g, name, LICHT_WGSL, quellen)
    }

    /// Für Bilder ohne [`szene::lichtraum::Lichtraum`].
    pub fn modul_ohne_raeume(
        &self,
        g: &Geraet,
        name: &str,
        quellen: &[&str],
    ) -> wgpu::ShaderModule {
        const SCHALTER: &str = "const LICHTRAEUME = true;";
        assert!(
            LICHT_WGSL.contains(SCHALTER),
            "Schalter fehlt in licht.wgsl"
        );
        let licht = LICHT_WGSL.replace(SCHALTER, "const LICHTRAEUME = false;");
        Self::modul_mit(g, name, &licht, quellen)
    }

    fn modul_mit(g: &Geraet, name: &str, licht: &str, quellen: &[&str]) -> wgpu::ShaderModule {
        let mut alle = vec![
            GEMEINSAM_WGSL,
            FELDER_WGSL,
            licht,
            include_str!("luft.wgsl"),
        ];
        alle.extend(quellen);
        g.shader(name, &alle)
    }

    pub fn layouts<'a>(
        &'a self,
        s: &'a Szene,
        zugriff: Zugriff,
        eigen: &'a wgpu::BindGroupLayout,
    ) -> [&'a wgpu::BindGroupLayout; 4] {
        let leer = &self.leer_layout;
        match zugriff {
            Zugriff::Eigen => [&s.bild_layout, leer, leer, eigen],
            Zugriff::Felder => [&s.bild_layout, &s.felder.layout, leer, eigen],
            Zugriff::Alles => [&s.bild_layout, &s.felder.layout, &s.licht.layout, eigen],
        }
    }

    pub fn gruppen<'a>(
        &'a self,
        s: &'a Szene,
        zugriff: Zugriff,
        eigen: &'a wgpu::BindGroup,
    ) -> [&'a wgpu::BindGroup; 4] {
        let leer = &self.leer;
        match zugriff {
            Zugriff::Eigen => [&s.bild_gruppe, leer, leer, eigen],
            Zugriff::Felder => [&s.bild_gruppe, &s.felder.gruppe, leer, eigen],
            Zugriff::Alles => [&s.bild_gruppe, &s.felder.gruppe, &s.licht.gruppe, eigen],
        }
    }
}

/// Eine Rechnung samt Layout ihrer eigenen Gruppe. Bindung 0 ist immer
/// [`Werk::eigen`], die übrigen folgen der Liste.
pub struct Kern {
    rechnung: Rechnung,
    layout: wgpu::BindGroupLayout,
    zugriff: Zugriff,
    name: &'static str,
}

impl Kern {
    pub fn neu(
        g: &Geraet,
        w: &Werk,
        s: &Szene,
        modul: &wgpu::ShaderModule,
        name: &'static str,
        zugriff: Zugriff,
        arten: &[Art],
    ) -> Self {
        let mut alle = vec![Art::Uniform];
        alle.extend(arten);
        let layout = g.layout(name, &alle);
        let rechnung = Rechnung::neu(g, modul, name, &w.layouts(s, zugriff, &layout));
        Self {
            rechnung,
            layout,
            zugriff,
            name,
        }
    }

    pub fn gruppe(
        &self,
        g: &Geraet,
        w: &Werk,
        teile: &[wgpu::BindingResource<'_>],
    ) -> wgpu::BindGroup {
        let mut alle = vec![w.eigen.as_entire_binding()];
        alle.extend_from_slice(teile);
        g.gruppe(self.name, &self.layout, &alle)
    }

    /// Rechnet mit `mass` Arbeitsgruppen in einem eigenen Durchlauf.
    pub fn laufen(
        &self,
        w: &Werk,
        s: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        gruppe: &wgpu::BindGroup,
        mass: [u32; 3],
    ) {
        self.laufen_mehrfach(w, s, befehle, &[&(gruppe.clone(), mass)]);
    }

    /// Mehrere unabhängige Aufträge im selben Durchlauf. Schreiben sie in
    /// verschiedene Stufen, wartet keiner auf den anderen.
    pub fn laufen_mehrfach(
        &self,
        w: &Werk,
        s: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        auftraege: &[&(wgpu::BindGroup, [u32; 3])],
    ) {
        let mut d = befehle.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.name),
            timestamp_writes: None,
        });
        for (gruppe, mass) in auftraege {
            self.rechnung
                .starten(&mut d, &w.gruppen(s, self.zugriff, gruppe), *mass);
        }
    }
}

/// Eine Rechnung in einer [`Werk::folge`].
pub struct Rechenschritt<'a> {
    pub abschnitt: &'static str,
    pub kern: &'a Kern,
    pub gruppe: wgpu::BindGroup,
    pub mass: [u32; 3],
}

/// Arbeitsgruppen zu 8 × 8, die ein Bild dieser Grösse abdecken.
pub fn kacheln([b, h]: [u32; 2]) -> [u32; 3] {
    [b.div_ceil(8), h.div_ceil(8), 1]
}

/// Textur mit Verkleinerungsstufen oder Tiefe, dazu eine Ansicht je Stufe.
pub struct Stapel {
    pub ganz: wgpu::TextureView,
    pub stufen: Vec<wgpu::TextureView>,
    pub groesse: [u32; 2],
}

impl Stapel {
    pub fn neu(
        g: &Geraet,
        name: &str,
        groesse: [u32; 2],
        stufen: u32,
        format: wgpu::TextureFormat,
    ) -> Self {
        let t = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width: groesse[0],
                height: groesse[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: stufen,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self {
            ganz: t.create_view(&Default::default()),
            stufen: (0..stufen)
                .map(|i| {
                    t.create_view(&wgpu::TextureViewDescriptor {
                        base_mip_level: i,
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect(),
            groesse,
        }
    }

    pub fn mass(&self, stufe: u32) -> [u32; 2] {
        self.groesse.map(|n| (n >> stufe).max(1))
    }
}

pub fn raum(
    g: &Geraet,
    name: &str,
    [width, height, depth_or_array_layers]: [u32; 3],
) -> wgpu::TextureView {
    g.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: HALB,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}

pub fn blick(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(v)
}
