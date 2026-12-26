//! Zeichnen des Strands: Netz, Relief, Körnung und Nässe.

use crate::{
    grob::Grob,
    nah::NahBild,
    netz, netzhoehe,
    rechnen::{Kern, StufenTextur, gruppen},
    riffel,
};
use glam::{IVec2, UVec2, Vec2, Vec4};
use grafik::{Art, Geraet, spaeter, teile::teil, textur::Textur, wgpu};
use std::sync::Arc;
use stoffe::{
    AUSHUB_WGSL, Laubkachel, Raummuster, STOFFE_WGSL, StoffId, Stoffdaten, laubkachel, raummuster,
    stoff,
};
use szene::{
    Aufbau, BildDaten, BildPuffer, FELDER_WGSL, GEMEINSAM_WGSL, Szene, TIEFE_FORMAT,
    bereich::Umzug, flaeche,
};

/// Gebackene Rippeln und Mulden mit ihrem Filter.
pub struct Relief {
    pub bild: StufenTextur,
    pub filter: wgpu::Sampler,
}

impl Relief {
    pub fn neu(g: &Geraet, saat: u32) -> Self {
        Self {
            bild: riffel::backen(g, saat),
            // Schräg betrachtete Rippeln brauchen die Filterung in Blickrichtung.
            filter: g.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Sandrelief"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 8,
                ..Default::default()
            }),
        }
    }
}

/// Muster für Erde und für den Fels am Grund.
struct Muster {
    /// Nur, wo es Erde gibt.
    laub: Option<Arc<Laubkachel>>,
    /// Karte der Flecken und ihre Bindung zum Rechnen.
    flecken: Option<(Textur, wgpu::BindGroup)>,
    raum: Arc<Raummuster>,
    gestein: wgpu::Buffer,
}

/// Ton des hellen Sands dieser Welt, w Anteil Kalk. So steht er in den Shadern.
pub fn sandton(szene: &Szene) -> Vec4 {
    let sand = szene.bucht.gelaende().umwelt().sand;
    sand.ton.extend(sand.kalk)
}

pub struct Aussehen {
    kerne: Kerne,
    zeigt_aushub: bool,
    hat_sand: bool,
    hat_meer: bool,
    hat_fels: bool,
    decke_wahl: Kern,
    wahl_layout: wgpu::BindGroupLayout,
    wahl_gruppe: wgpu::BindGroup,
    decken: wgpu::Buffer,
    netzhoehe: netzhoehe::Netzhoehe,
    gruppe: wgpu::BindGroup,
    muster: Muster,
    pub netz: netz::Netz,
    ecken: wgpu::Buffer,
    stuecke: wgpu::Buffer,
    ansicht: wgpu::Buffer,
    /// Siehe [`sandton`].
    sand: Vec4,
}

/// Stücke, für die der Puffer zu Beginn reicht. Bei Bedarf wächst er.
const PLAETZE: u64 = 16_384;
const DREIECKSECKEN: u32 = netz::STUECK * netz::STUECK * 6;

/// Punkte je Kante der vorgerechneten Flecken, rund 6 cm. Die feinsten sind 70 cm weit.
const FLECKEN_N: u32 = 1024;
const FLECKEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Ihre Bindung in `erde_bild.wgsl`, hinter denen der Laubkachel
const FLECKEN_PLATZ: usize = 23;

/// Vor der Liste der Netzstücke stehen zwei Zeichenbefehle, der für das Netz und der für
/// das ganze Bild.
const DECKENKOPF: u64 = 36;

/// Tiefen in `zug_tiefe`: Boden, Sand auf Steinen, Umgegrabenes, Boden nahe am Meer,
/// blanker Fels
const ZUEGE: [f64; 5] = [0.375, 0.5, 0.625, 0.75, 0.875];

/// Ein Dreieck über das ganze Bild. `zug_tiefe` schreibt je Bildpunkt als Tiefe, welcher Zug
/// ihn zeichnet, die Züge danach bekommen nur ihre eigenen.
fn bild_pipeline(
    g: &Geraet,
    modul: &wgpu::ShaderModule,
    layouts: [&wgpu::BindGroupLayout; 4],
    einsprung: &str,
    zugtiefe: Option<f64>,
    constants: &[(&str, f64)],
) -> grafik::Zeichenpipeline {
    let layout = g
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Sandbild"),
            bind_group_layouts: &layouts.map(Some),
            immediate_size: flaeche::DIREKT,
        });
    let [farbe, normale, stoff, _] = BildPuffer::FORMATE;
    let farben = [farbe, normale, stoff].map(|f| Some(f.into()));
    g.zeichenpipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sandbild"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: modul,
            entry_point: Some("sand_voll"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("ZUGTIEFE", zugtiefe.unwrap_or(0.0))],
                ..Default::default()
            },
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: TIEFE_FORMAT,
            depth_write_enabled: Some(zugtiefe.is_none()),
            depth_compare: Some(if zugtiefe.is_some() {
                wgpu::CompareFunction::Equal
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: modul,
            entry_point: Some(einsprung),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            },
            targets: if zugtiefe.is_some() { &farben } else { &[] },
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Shader des Sands. Sie brauchen nur die Layouts der Szene und entstehen darum vor ihr.
pub struct Kerne {
    pub(crate) mit_erde: bool,
    /// Erster Zug: Tiefe, Bewegung und Kennung.
    lage: grafik::Zeichenpipeline,
    /// Verteilt die Bildpunkte auf die Züge danach.
    zug: grafik::Zeichenpipeline,
    /// Zweiter Zug für die Farbe, gibt es Erde, nur nahe am Meer.
    bild: grafik::Zeichenpipeline,
    /// Derselbe Zug abseits des Meers, nur für Erde und für jeden Boden, siehe `BODENART`.
    bild_binnen: Option<[grafik::Zeichenpipeline; 2]>,
    /// Derselbe Zug nur für blanken Fels.
    bild_fels: Option<grafik::Zeichenpipeline>,
    /// Rechnet die Flecken der Erde vor.
    flecken: Option<(Kern, wgpu::BindGroupLayout)>,
    /// Derselbe Zug nur für umgegrabene Erde und freigelegten Fels. Deren Muster kosten
    /// schon dadurch, dass sie im Shader stehen, darum hat der übrige Boden sie nicht.
    bild_aushub: grafik::Zeichenpipeline,
    bild_layout: wgpu::BindGroupLayout,
    tiefe: grafik::Zeichenpipeline,
    /// Sand auf Steinen, eine zweite Fläche über dem Boden.
    decke: grafik::Zeichenpipeline,
    decke_bild: grafik::Zeichenpipeline,
    netzhoehe: netzhoehe::Kerne,
    layout: wgpu::BindGroupLayout,
}

impl Kerne {
    /// `mit_erde` für ein Gebiet, in dem es nicht nur Sand gibt.
    #[must_use]
    pub fn neu(g: &Geraet, aufbau: &Aufbau, mit_erde: bool) -> Self {
        let mut bindungen = if mit_erde {
            laubkachel::bindungen_wgsl(2, 19)
        } else {
            raummuster::bindungen_wgsl(2, 19)
        };
        // Steht zuletzt, dahinter kommt nichts mehr.
        let platz = if mit_erde {
            FLECKEN_PLATZ + 3
        } else {
            19 + raummuster::ARTEN.len()
        };
        bindungen += &format!("@group(2) @binding({platz}) var steinhoch: texture_2d<f32>;\n");
        let kueste = stoffe::kueste_wgsl();
        let mut quellen = vec![
            GEMEINSAM_WGSL,
            FELDER_WGSL,
            include_str!("zone.wgsl"),
            include_str!("relief.wgsl"),
            include_str!("form.wgsl"),
            include_str!("spur.wgsl"),
            include_str!("aussehen.wgsl"),
            include_str!("netzhoehe.wgsl"),
            bindungen.as_str(),
            STOFFE_WGSL,
            AUSHUB_WGSL,
        ];
        if mit_erde {
            assert_eq!(FLECKEN_PLATZ, 19 + laubkachel::ARTEN.len());
            quellen.push(landbild::ERDE_WGSL);
            quellen.push(&kueste);
            quellen.push(landbild::FELS_WGSL);
            quellen.push(include_str!("erde_bild.wgsl"));
        } else {
            quellen.push(include_str!("erde_ohne.wgsl"));
        }
        let m = g.shader("Sand", &quellen);
        let mut arten = vec![
            Art::Lesen,
            Art::Uniform,
            Art::TexturStapel,
            Art::Filter,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Lesen,
            Art::Textur,
            Art::Textur,
            Art::Lesen,
            Art::Lesen,
            Art::Lesen,
            Art::Textur,
            Art::Lesen,
            Art::Textur,
            Art::Lesen,
        ];
        arten.push(Art::Uniform);
        if mit_erde {
            arten.extend(laubkachel::ARTEN);
            arten.extend([Art::Textur, Art::Textur, Art::Textur]);
        } else {
            arten.extend(raummuster::ARTEN);
        }
        assert_eq!(platz, arten.len());
        arten.push(Art::Textur);
        let layout = g.layout("Sand Aussehen", &arten);
        let l = [&aufbau.bild, &aufbau.felder, &layout];
        let bild_layout = g.layout("Sandbild", &[Art::Tiefe, Art::Textur]);
        let voll = [l[0], l[1], l[2], &bild_layout];
        let netzhoehe = netzhoehe::Kerne::neu(g, &m, &l);
        let netz = [l[0], l[1], l[2], &netzhoehe.lesen];
        let bild = |z, ohne: &[_]| bild_pipeline(g, &m, voll, "sand_farbe", Some(z), ohne);
        let [boden, stein, aushub, meer, fels] = ZUEGE;
        Self {
            mit_erde,
            decke: flaeche::pipeline(g, &m, "decke_ecken", Some("decke_lage"), &netz),
            zug: bild_pipeline(g, &m, voll, "zug_tiefe", None, &[]),
            decke_bild: bild_pipeline(g, &m, voll, "decke_farbe", Some(stein), &[]),
            bild: if mit_erde {
                bild(meer, &[("AUSHUB", 0.0), ("BODENART", 8.0)])
            } else {
                bild(boden, &[("AUSHUB", 0.0)])
            },
            bild_binnen: mit_erde
                .then(|| [1.0, 7.0].map(|art| bild(boden, &[("AUSHUB", 0.0), ("BODENART", art)]))),
            bild_fels: mit_erde.then(|| bild(fels, &[("AUSHUB", 0.0), ("BODENART", 64.0)])),
            flecken: mit_erde.then(|| {
                let m = g.shader(
                    "Flecken",
                    &[
                        GEMEINSAM_WGSL,
                        FELDER_WGSL,
                        &raummuster::bindungen_wgsl(2, 1),
                        STOFFE_WGSL,
                        landbild::FLECKEN_WGSL,
                        include_str!("flecken.wgsl"),
                    ],
                );
                let ziel = g.layout(
                    "Flecken",
                    &[Art::Feld(FLECKEN_FORMAT)]
                        .into_iter()
                        .chain(raummuster::ARTEN)
                        .collect::<Vec<_>>(),
                );
                let l = [&aufbau.bild, &aufbau.felder, &ziel];
                (Kern::neu(g, &m, "flecken_rechnen", &l), ziel)
            }),
            lage: flaeche::pipeline(g, &m, "sand_ecken", Some("sand_lage"), &netz),
            tiefe: flaeche::pipeline(g, &m, "sand_schatten", None, &l),
            // Bis er fertig ist, zeigt sich Aushub mit dem Muster des übrigen Bodens.
            bild_aushub: spaeter::nebenbei(|| bild(aushub, &[])),
            bild_layout,
            netzhoehe,
            layout,
        }
    }
}

impl Kerne {
    /// Rechnet die Flecken im ganzen Bereich. Danach ändern sie sich nie mehr, erst ein
    /// Umzug bringt neue.
    fn flecken_anlegen(
        &self,
        g: &Geraet,
        szene: &Szene,
        raum: &Raummuster,
    ) -> Option<(Textur, wgpu::BindGroup)> {
        let (_, layout) = self.flecken.as_ref()?;
        let karte = Textur::neu(
            g,
            "Flecken",
            [FLECKEN_N, FLECKEN_N, 1],
            FLECKEN_FORMAT,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let ziel = g.gruppe(
            "Flecken",
            layout,
            &[wgpu::BindingResource::from(&karte)]
                .into_iter()
                .chain(raum.bindungen())
                .collect::<Vec<_>>(),
        );
        let mut befehle = g.device.create_command_encoder(&Default::default());
        let alles = [UVec2::ZERO, UVec2::splat(FLECKEN_N)];
        self.flecken_rechnen(szene, &mut befehle, &ziel, &[alles]);
        g.sofort_einreichen([befehle.finish()]);
        Some((karte, ziel))
    }

    /// Je Rechteck der erste Platz und die Grösse.
    fn flecken_rechnen(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziel: &wgpu::BindGroup,
        rechtecke: &[[UVec2; 2]],
    ) {
        let Some((kern, _)) = &self.flecken else {
            return;
        };
        let mut d = befehle.begin_compute_pass(&Default::default());
        for [ab, groesse] in rechtecke {
            kern.starten(
                &mut d,
                &[&szene.bild_gruppe, &szene.felder.gruppe, ziel],
                [ab.x, ab.y, 0, 0, 0, 0, 0, 0],
                groesse.to_array().map(|n| gruppen(n, 8)),
            );
        }
    }
}

impl Aussehen {
    pub fn neu(
        g: &Geraet,
        szene: &Szene,
        kerne: Kerne,
        (relief, grob, nah): (&Relief, &Grob, &NahBild),
    ) -> Self {
        // Meist stimmt die Vermutung von vorhin.
        let kerne = if kerne.mit_erde == grob.hat_erde {
            kerne
        } else {
            Kerne::neu(g, &szene.aufbau(), grob.hat_erde)
        };
        let raum = Raummuster::geteilt(g);
        let gestein = g.uniform::<Stoffdaten>("Gestein am Grund");
        g.schreiben(&gestein, &[Stoffdaten::from(stoff(StoffId::Basalt))]);
        let muster = Muster {
            laub: grob.hat_erde.then(|| Laubkachel::geteilt(g)),
            flecken: kerne.flecken_anlegen(g, szene, &raum),
            raum,
            gestein,
        };
        let nummern = netz::ecken();
        let ecken = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Netzecken"),
            size: size_of_val(&nummern[..]) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        g.schreiben(&ecken, &nummern);
        let stuecke = g.speicher("Netzstücke", PLAETZE * 16);
        let ansicht = g.uniform::<[Vec4; 3]>("Ansicht");
        let decken = g.speicher("Decken", DECKENKOPF + PLAETZE * 4);
        let gruppe = Self::binden(
            g,
            &kerne.layout,
            [&stuecke, &ansicht, &decken],
            relief,
            grob,
            nah,
            &muster,
        );
        let wahl_layout = g.layout("Deckenwahl", &[Art::Lesen, Art::Lesen, Art::Schreiben]);
        let wahl_gruppe = Self::wahl_binden(g, &wahl_layout, [&stuecke, &nah.kacheln, &decken]);
        let wahl = g.shader(
            "Deckenwahl",
            &[szene::felder::MASSE_WGSL, include_str!("decke_wahl.wgsl")],
        );
        Self {
            netzhoehe: netzhoehe::Netzhoehe::neu(g, &kerne.netzhoehe, PLAETZE),
            kerne,
            zeigt_aushub: false,
            hat_sand: grob.hat_sand,
            hat_meer: grob.hat_meer,
            hat_fels: grob.hat_fels(),
            decke_wahl: Kern::neu(g, &wahl, "decke_waehlen", &[&wahl_layout]),
            wahl_layout,
            wahl_gruppe,
            decken,
            gruppe,
            muster,
            netz: netz::Netz::neu(&szene.bucht, &szene.bereich),
            ecken,
            stuecke,
            ansicht,
            sand: sandton(szene),
        }
    }

    fn wahl_binden(
        g: &Geraet,
        layout: &wgpu::BindGroupLayout,
        puffer: [&wgpu::Buffer; 3],
    ) -> wgpu::BindGroup {
        g.gruppe(
            "Deckenwahl",
            layout,
            &puffer.map(wgpu::Buffer::as_entire_binding),
        )
    }

    fn binden(
        g: &Geraet,
        layout: &wgpu::BindGroupLayout,
        [stuecke, ansicht, decken]: [&wgpu::Buffer; 3],
        relief: &Relief,
        grob: &Grob,
        nah: &NahBild,
        muster: &Muster,
    ) -> wgpu::BindGroup {
        let mut alle = vec![
            stuecke.as_entire_binding(),
            ansicht.as_entire_binding(),
            relief.bild.alles(),
            wgpu::BindingResource::Sampler(&relief.filter),
            (&grob.flaeche).into(),
            (&grob.zone).into(),
            nah.stufen_h.alles(),
            nah.stufen_n.alles(),
            nah.spuren.tafel.as_entire_binding(),
            (&nah.spuren.bild).into(),
            (&nah.zusatz).into(),
            nah.korn.as_entire_binding(),
            nah.kacheln.as_entire_binding(),
            decken.as_entire_binding(),
            (&nah.spuren.grob).into(),
            grob.ruhe.as_entire_binding(),
            (&grob.erde).into(),
            grob.misch.as_entire_binding(),
        ];
        alle.push(muster.gestein.as_entire_binding());
        match &muster.laub {
            Some(l) => {
                alle.extend(l.bindungen(&muster.raum));
                alle.extend(muster.flecken.iter().map(|(karte, _)| karte.into()));
                alle.push((&grob.sandart).into());
                alle.push((&grob.fels).into());
            }
            None => alle.extend(muster.raum.bindungen()),
        }
        alle.push(wgpu::BindingResource::TextureView(&nah.steinhoch));
        g.gruppe("Sand Aussehen", layout, &alle)
    }

    /// Flecken und Netz im neuen Streifen. Grund und Sand stehen dort schon.
    pub fn umziehen(
        &mut self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
        hoehen: &[(IVec2, Vec2)],
        hat_fels: bool,
    ) {
        self.hat_fels = hat_fels;
        if let Some((_, ziel)) = &self.muster.flecken {
            let neu = umzug.streifen(FLECKEN_N);
            let neu: Vec<_> = neu.iter().map(|s| [s.platz, s.groesse]).collect();
            self.kerne.flecken_rechnen(szene, befehle, ziel, &neu);
        }
        self.netz.umziehen(hoehen);
    }

    pub fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        (relief, grob, nah): (&Relief, &Grob, &NahBild),
        daten: &BildDaten,
        gegraben: bool,
    ) {
        let auge = daten.auge_zeit.truncate();
        let boden = szene.bucht.sandhoehe(Vec2::new(auge.x, auge.z));
        let ansicht = auge.extend((auge.y - boden).abs().max(0.12));
        self.netz.waehlen(
            &szene.bereich,
            ansicht,
            &daten.proj_sicht_ruhig,
            &daten.schatten,
            daten.schatten_faellig.x,
        );
        let bytes = size_of_val(&self.netz.stuecke[..]) as u64;
        let waechst = bytes > self.stuecke.size();
        if waechst {
            self.stuecke = g.speicher("Netzstücke", bytes.next_power_of_two());
            self.decken = g.speicher("Decken", DECKENKOPF + self.stuecke.size() / 4);
            (self.netzhoehe).wachsen(g, &self.kerne.netzhoehe, self.stuecke.size() / 16);
            self.wahl_gruppe = Self::wahl_binden(
                g,
                &self.wahl_layout,
                [&self.stuecke, &nah.kacheln, &self.decken],
            );
        }
        if waechst {
            self.gruppe = Self::binden(
                g,
                &self.kerne.layout,
                [&self.stuecke, &self.ansicht, &self.decken],
                relief,
                grob,
                nah,
                &self.muster,
            );
        }
        g.schreiben(&self.stuecke, &self.netz.stuecke);
        // Der erste Aushub wartet nicht auf seinen Shader, bis dahin zeigt er sich mit
        // dem Muster des übrigen Bodens.
        self.zeigt_aushub = gegraben && self.kerne.bild_aushub.bereit();
        let aushub = Vec4::X * f32::from(u8::from(self.zeigt_aushub));
        g.schreiben(&self.ansicht, &[ansicht, aushub, self.sand]);
        let anzahl = self.netz.bereiche[0].end;
        let bereich = szene.bereich.ecke();
        g.schreiben(&self.decken, &[DREIECKSECKEN, 0, 0, 0, 0, 3, 0, 0, 0]);
        self.decke_wahl.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&self.wahl_gruppe],
            [
                anzahl,
                0,
                bereich.x.cast_unsigned(),
                bereich.y.cast_unsigned(),
                0,
                0,
                0,
                0,
            ],
            [gruppen(anzahl, 64), 1],
        );
        self.netzhoehe.nachfuehren(
            g,
            &self.kerne.netzhoehe,
            szene,
            befehle,
            &self.gruppe,
            (anzahl, ansicht),
        );
    }

    fn stuecke(&self, szene: &Szene, d: &mut wgpu::RenderPass<'_>, bereich: usize, stufe: u32) {
        d.set_bind_group(1, &szene.felder.gruppe, &[]);
        d.set_bind_group(2, &self.gruppe, &[]);
        d.set_index_buffer(self.ecken.slice(..), wgpu::IndexFormat::Uint16);
        d.set_immediates(0, bytemuck::cast_slice(&[stufe, 0, 0, 0]));
        d.draw_indexed(0..DREIECKSECKEN, 0, self.netz.bereiche[bereich].clone());
    }

    /// Ein Dreieck über das ganze Bild statt des Netzes: Dessen Dreiecke sind oft kleiner
    /// als ein Viererblock, der dann mehrfach rechnet.
    fn ganzes_bild(&self, szene: &Szene, d: &mut wgpu::RenderPass<'_>) {
        if self.netz.bereiche[0].is_empty() {
            return;
        }
        d.set_bind_group(1, &szene.felder.gruppe, &[]);
        d.set_bind_group(2, &self.gruppe, &[]);
        d.set_immediates(0, bytemuck::cast_slice(&[0u32, 0, 0, 0]));
        d.draw(0..3, 0..1);
    }

    pub fn zeichnen(&self, szene: &Szene, d: &mut wgpu::RenderPass<'_>) {
        teil(d, "sandlage", |d| {
            d.set_bind_group(3, &self.netzhoehe.lesen, &[]);
            d.set_pipeline(&self.kerne.lage);
            self.stuecke(szene, d, 0, 0);
        });
        teil(d, "sanddecke", |d| {
            d.set_pipeline(&self.kerne.decke);
            d.draw_indexed_indirect(&self.decken, 0);
        });
    }

    /// Farbe, Normale und Stoff je Bildpunkt, wo nach dem ersten Zug Sand vorn liegt.
    pub fn farbe_verteilt(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        puffer: &BildPuffer,
    ) {
        let gruppe = g.gruppe(
            "Sandbild",
            &self.kerne.bild_layout,
            &[(&puffer.tiefe).into(), (&puffer.stoff_vorab).into()],
        );
        let zuege = |depth_ops| {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view: &puffer.zug.sicht,
                depth_ops,
                stencil_ops: None,
            })
        };
        {
            let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Bodenzüge verteilen"),
                depth_stencil_attachment: zuege(Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                })),
                ..Default::default()
            });
            d.set_bind_group(0, &szene.bild_gruppe, &[]);
            d.set_bind_group(3, &gruppe, &[]);
            teil(&mut d, "sand verteilen", |d| {
                d.set_pipeline(&self.kerne.zug);
                self.ganzes_bild(szene, d);
            });
        }
        let farben = [&puffer.farbe, &puffer.normale, &puffer.stoff].map(|t| {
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
            label: Some("Farbe des Bodens"),
            color_attachments: &farben,
            depth_stencil_attachment: zuege(None),
            ..Default::default()
        });
        d.set_bind_group(0, &szene.bild_gruppe, &[]);
        d.set_bind_group(3, &gruppe, &[]);
        teil(&mut d, "sand", |d| {
            // Zwei Züge sind am schnellsten: Der Rand zwischen Sand und Erde braucht ohnehin
            // beide Muster.
            let meer = self.hat_meer.then_some(&self.kerne.bild);
            let zuege = match &self.kerne.bild_binnen {
                Some([erde, alles]) => [Some(if self.hat_sand { alles } else { erde }), meer],
                None => [Some(&self.kerne.bild), None],
            };
            for zug in zuege.into_iter().flatten() {
                d.set_pipeline(zug);
                self.ganzes_bild(szene, d);
            }
        });
        if let Some(zug) = self.kerne.bild_fels.as_ref().filter(|_| self.hat_fels) {
            teil(&mut d, "felsgrund", |d| {
                d.set_pipeline(zug);
                self.ganzes_bild(szene, d);
            });
        }
        teil(&mut d, "sanddecke farbe", |d| {
            d.set_pipeline(&self.kerne.decke_bild);
            d.set_bind_group(1, &szene.felder.gruppe, &[]);
            d.set_bind_group(2, &self.gruppe, &[]);
            d.set_immediates(0, bytemuck::cast_slice(&[0u32, 0, 0, 0]));
            d.draw_indirect(&self.decken, 20);
        });
        if self.zeigt_aushub {
            teil(&mut d, "aushub", |d| {
                d.set_pipeline(&self.kerne.bild_aushub);
                self.ganzes_bild(szene, d);
            });
        }
    }

    pub fn schatten(&self, szene: &Szene, d: &mut wgpu::RenderPass<'_>, stufe: u32) {
        d.set_pipeline(&self.kerne.tiefe);
        self.stuecke(szene, d, stufe as usize + 1, stufe);
    }
}
