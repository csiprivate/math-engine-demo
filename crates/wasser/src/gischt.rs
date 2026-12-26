//! Tropfen und Sprühnebel an Lippe, Aufschlag und Fels.

use crate::rechner::Rechner;
use grafik::{Art, Geraet, Zaehlart, Zaehlung, wgpu};
use kern::{
    waechter::{Angabe, Folge},
    zeit::Schritt,
};
use schwimmkoerper::trocken::TROCKEN_WGSL;
use szene::{
    Bildziele, FELDER_WGSL, GEMEINSAM_WGSL, LICHT_WGSL, Szene, TIEFE_FORMAT, bild::BildPuffer,
};

/// Plätze im Ringpuffer. Sind alle belegt, ersetzen neue Tropfen die ältesten.
const TROPFEN: u32 = 32_768;

/// Womit jeder Shader Tropfen in den Ringpuffer legt. Er bindet dafür `tropfen` und `kopf`.
pub const TROPFENPLATZ_WGSL: &str = include_str!("tropfenplatz.wgsl");

pub struct Gischt {
    bewegen: Rechner,
    gruppe: wgpu::BindGroup,
    pub tropfen: wgpu::Buffer,
    /// Zählt alle je geworfenen Tropfen und die verdrängten, siehe `tropfenplatz.wgsl`.
    pub kopf: wgpu::Buffer,
    _verdraengt: Zaehlung,
    bild: grafik::Zeichenpipeline,
    lesen: wgpu::BindGroupLayout,
}

impl Gischt {
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        let tropfen = g.speicher("Gischt", u64::from(TROPFEN) * 32);
        let kopf = g.speicher("Gischt Zähler", 8);
        // In Prüfungen kein Mangel: Bei starker Brandung geschieht es, wie oft, ist noch
        // nicht gemessen.
        let verdraengt = g.zaehlstelle(
            Angabe {
                name: "wasser/tropfen im flug ersetzt",
                einheit: "Tropfen",
                folge: Folge::Groeber,
                fest_weil: Some("erst zählen, dann über den Platz entscheiden"),
            },
            [0, 0],
            &kopf,
            4,
            Zaehlart::Fortlaufend,
        );
        let eigen_l = g.layout("Gischt", &[Art::Schreiben, Art::Textur]);
        let m = g.shader(
            "Gischt",
            &[GEMEINSAM_WGSL, FELDER_WGSL, include_str!("gischt.wgsl")],
        );
        let bild_l = g.layout(
            "Gischtbild",
            &[Art::Lesen, Art::Uniform, Art::Lesen, Art::Lesen],
        );
        let leer_l = g.layout("Leer", &[]);
        let mb = g.shader(
            "Gischtbild",
            &[
                GEMEINSAM_WGSL,
                LICHT_WGSL,
                TROCKEN_WGSL,
                include_str!("rumpf.wgsl"),
                include_str!("gischt_bild.wgsl"),
            ],
        );
        let layout = g
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Gischt"),
                bind_group_layouts: &[
                    Some(&szene.bild_layout),
                    Some(&leer_l),
                    Some(&szene.licht.layout),
                    Some(&bild_l),
                ],
                immediate_size: 0,
            });
        let bild = g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Gischt"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &mb,
                entry_point: Some("tropfen_ecken"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TIEFE_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &mb,
                entry_point: Some("tropfen_farbe"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: Bildziele::HELL,
                        blend: Some(crate::netz::DURCHSICHTIG),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: BildPuffer::FORMATE[3],
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            bewegen: Rechner::neu(g, &m, "bewegen", &[&eigen_l, &szene.felder.layout]),
            gruppe: g.gruppe(
                "Gischt",
                &eigen_l,
                &[tropfen.as_entire_binding(), (&szene.felder.meer).into()],
            ),
            lesen: bild_l,
            tropfen,
            kopf,
            _verdraengt: verdraengt,
            bild,
        }
    }

    /// Rechnet 1/60 s bis zum Schritt `nr`.
    pub fn rechnen(&self, d: &mut wgpu::ComputePass<'_>, szene: &Szene, nr: Schritt) {
        let wind = szene.wind.bei(nr).daten().to_array();
        self.bewegen.starten(
            d,
            &[&self.gruppe, &szene.felder.gruppe],
            wind.map(f32::to_bits),
            [TROPFEN / 64, 1, 1],
        );
    }

    /// `felder` sind der Stand am Auge und die Lagen und Tafeln der Rümpfe.
    pub fn gruppe(&self, g: &Geraet, felder: [&wgpu::Buffer; 3]) -> wgpu::BindGroup {
        let [auge, lagen, grenzen] = felder.map(wgpu::Buffer::as_entire_binding);
        g.gruppe(
            "Gischtbild",
            &self.lesen,
            &[self.tropfen.as_entire_binding(), auge, lagen, grenzen],
        )
    }

    /// Gruppe 0 und 2 sind bereits gebunden, `lesen` kommt aus [`Self::gruppe`].
    pub fn zeichnen(&self, d: &mut wgpu::RenderPass<'_>, lesen: &wgpu::BindGroup) {
        d.set_pipeline(&self.bild);
        d.set_bind_group(3, lesen, &[]);
        d.draw(0..4, 0..TROPFEN);
    }
}
