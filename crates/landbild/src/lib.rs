//! Zeichnet das Land ausserhalb des gerechneten Gebiets, vom Fuss bis zum
//! Horizont, mit den Mustern aus dem Stoffkatalog.
//!
//! Höhen, Bodenarten und Pflanzendecke stehen in [`szene::ringe`]. Hier liegen
//! nur Netz und Farbe. Ein Gelände ohne Blatt, also die alte Bucht, braucht
//! dieses Paket nicht.

pub mod netz;
mod schaum;
mod suesswasser;

pub use schaum::KANTE as SCHAUMKANTE;

use bytemuck::{Pod, Zeroable};
use gelaende::boden::{
    BLOCKWERK, FELS, HUMUS, KIES, KORALLENSAND, STEINIGER_BODEN, TROPENBODEN, VULKANSAND, WALDBODEN,
};
use gelaende::{BodenartId, feinform::ARTEN};
use glam::{Vec2, Vec4};
use grafik::{Art, Geraet, teile::teil, wgpu};
use netz::{Netz, STUECK};
use std::{ops::Range, sync::Arc};
use stoffe::{Laubkachel, Raummuster, STOFFE_WGSL, StoffId, Stoffdaten, laubkachel, stoff};
use szene::{
    Aufbau, BildDaten, BildPuffer, Bildziele, FELDER_WGSL, GEMEINSAM_WGSL, Oberflaeche, Szene,
    flaeche,
    kennung::{self, KENNUNG_WGSL, KENNUNG_ZUERST},
};

const LAND_WGSL: &str = include_str!("land.wgsl");
const NETZ_WGSL: &str = include_str!("netz.wgsl");
/// Setzt `GEMEINSAM_WGSL`, `FELDER_WGSL` und `STOFFE_WGSL` voraus.
pub const ERDE_WGSL: &str = concat!(
    include_str!("flecken.wgsl"),
    include_str!("erdboden.wgsl"),
    include_str!("erde.wgsl")
);
/// Nur die Zusammensetzung der Erde, `erd_boden`. Setzt `GEMEINSAM_WGSL`, `FELDER_WGSL` und
/// `stoffe::ERDTON_WGSL` voraus.
pub const ERDBODEN_WGSL: &str = include_str!("erdboden.wgsl");
/// Fels im Land. Setzt `FELDER_WGSL` und [`ERDE_WGSL`] voraus.
/// Setzt [`stoffe::kueste_wgsl`] voraus.
pub const FELS_WGSL: &str = include_str!("fels.wgsl");
/// Nur die Flecken im Boden, setzt `STOFFE_WGSL` voraus.
pub const FLECKEN_WGSL: &str = include_str!("flecken.wgsl");
const DREIECKSECKEN: u32 = STUECK * STUECK * 6;
/// Gruppen zu 128 Dreiecken je Stück.
const GRUPPEN: u32 = DREIECKSECKEN / 3 / 128;
/// Stücke, für die der Puffer zu Beginn reicht. Bei Bedarf wächst er.
const STUECKE: u64 = 4096;

/// Entspricht `Zutat` in `land.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Zutat {
    /// Humus, Eisen, Krümel in m, Laub
    erde: Vec4,
    /// Anteile Erde, Fels, Sand und darin dunkler Sand
    teile: Vec4,
}

/// Entspricht `Zutaten` in `land.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Zutaten {
    arten: [Zutat; ARTEN],
    fels: Stoffdaten,
    /// Ton des hellen Sands, w ohne Bedeutung.
    sand: Vec4,
}

/// Woraus jede Bodenart besteht. Alles geschätzt, die Farben kommen aus den
/// Mustern in `stoffe`.
fn zutaten(sand: gelaende::Sandart) -> Zutaten {
    let mut arten = [Zutat::default(); ARTEN];
    let mut setzen = |id: BodenartId, erde: [f32; 4], teile: [f32; 4]| {
        arten[usize::from(id.0)] = Zutat {
            erde: erde.into(),
            teile: teile.into(),
        };
    };
    setzen(KORALLENSAND, [0.0, 0.2, 0.002, 0.0], [0.0, 0.0, 1.0, 0.0]);
    setzen(VULKANSAND, [0.0, 0.2, 0.002, 0.0], [0.0, 0.0, 1.0, 1.0]);
    // Grober dunkler Sand mit etwas Lehm. Die Steine darin sind Körper, siehe `geroell`.
    setzen(KIES, [0.05, 0.2, 0.014, 0.0], [0.08, 0.0, 0.92, 0.40]);
    setzen(HUMUS, [0.80, 0.35, 0.003, 0.35], [1.0, 0.0, 0.0, 0.0]);
    setzen(WALDBODEN, [0.65, 0.35, 0.003, 0.95], [1.0, 0.0, 0.0, 0.0]);
    setzen(TROPENBODEN, [0.20, 0.82, 0.003, 0.08], [1.0, 0.0, 0.0, 0.0]);
    setzen(
        STEINIGER_BODEN,
        [0.12, 0.15, 0.010, 0.02],
        [0.80, 0.20, 0.0, 0.0],
    );
    setzen(BLOCKWERK, [0.15, 0.12, 0.012, 0.0], [0.12, 0.88, 0.0, 0.0]);
    setzen(FELS, [0.10, 0.25, 0.010, 0.0], [0.0, 1.0, 0.0, 0.0]);
    Zutaten {
        arten,
        fels: stoff(StoffId::Basalt).into(),
        sand: sand.ton.extend(0.0),
    }
}

/// Humus, Eisen, Krümel in m und Laub einer Bodenart, die ganz aus Erde besteht.
#[must_use]
pub fn erde(id: BodenartId) -> Option<[f32; 4]> {
    let z = zutaten(gelaende::Sandart::QUARZ).arten[usize::from(id.0)];
    (z.teile.x > 0.75).then(|| z.erde.to_array())
}

/// Dasselbe für das Lose auf Fels und Blockwerk, sonst wie [`erde`].
#[must_use]
pub fn erde_auf_fels(id: BodenartId) -> Option<[f32; 4]> {
    let z = zutaten(gelaende::Sandart::QUARZ).arten[usize::from(id.0)];
    (z.teile.x.max(z.teile.y) > 0.75).then(|| z.erde.to_array())
}

/// Anteil Sand, darin dunkler Sand, und die Krümelgrösse in m einer Bodenart.
#[must_use]
pub fn sand_und_korn(id: BodenartId) -> [f32; 3] {
    let z = zutaten(gelaende::Sandart::QUARZ).arten[usize::from(id.0)];
    [z.teile.z, z.teile.w, z.erde.z]
}

fn quellen() -> [String; 11] {
    [
        KENNUNG_ZUERST.to_owned(),
        GEMEINSAM_WGSL.to_owned(),
        KENNUNG_WGSL.to_owned(),
        FELDER_WGSL.to_owned(),
        laubkachel::bindungen_wgsl(2, 3),
        STOFFE_WGSL.to_owned(),
        stoffe::kueste_wgsl(),
        ERDE_WGSL.to_owned(),
        FELS_WGSL.to_owned(),
        NETZ_WGSL.to_owned(),
        LAND_WGSL.to_owned(),
    ]
}

/// Shader des Lands. Sie brauchen nur die Layouts der Szene und entstehen darum vor ihr.
pub struct Kerne {
    kennung: grafik::Zeichenpipeline,
    farbe: grafik::Zeichenpipeline,
    tiefe: grafik::Zeichenpipeline,
    layout: wgpu::BindGroupLayout,
    kennung_layout: wgpu::BindGroupLayout,
    wasser: suesswasser::Kern,
}

impl Kerne {
    #[must_use]
    pub fn neu(g: &Geraet, aufbau: &Aufbau) -> Self {
        let m = g.shader("Land", &quellen().each_ref().map(String::as_str));
        let layout = g.layout(
            "Land",
            &[Art::Lesen, Art::Uniform, Art::Uniform]
                .into_iter()
                .chain(laubkachel::ARTEN)
                .collect::<Vec<_>>(),
        );
        let kennung_layout = g.layout("Kennung", &kennung::ARTEN);
        let l = [&aufbau.bild, &aufbau.felder, &layout];
        let auswerten = [l[0], l[1], l[2], &kennung_layout];
        Self {
            kennung: kennung::schreib_pipeline(g, &m, ["land_ecken", "land_kennung"], &l),
            farbe: kennung::auswert_pipeline(g, &m, ["land_ecken", "land_farbe"], &auswerten),
            tiefe: flaeche::pipeline(g, &m, "land_schatten", None, &l),
            layout,
            kennung_layout,
            wasser: suesswasser::Kern::neu(g, aufbau),
        }
    }
}

pub struct Land {
    netz: Netz,
    kerne: Kerne,
    gruppe: wgpu::BindGroup,
    ecken: wgpu::Buffer,
    stuecke: wgpu::Buffer,
    ansicht: wgpu::Buffer,
    zutaten: wgpu::Buffer,
    muster: Arc<Raummuster>,
    laub: Arc<Laubkachel>,
}

/// So viel weiter als das gewöhnliche Ufer reicht das Netz des Wassers, in m.
const UEBERTRITT: f32 = 12.0;

impl Land {
    /// `None` für ein Gelände ohne Blatt.
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene) -> Option<Self> {
        Self::mit_kernen(g, szene, || Kerne::neu(g, &szene.aufbau()))
    }

    /// Wie [`Self::neu`] mit Shadern, die schon entstehen.
    #[must_use]
    pub fn mit_kernen(g: &Geraet, szene: &Szene, kerne: impl FnOnce() -> Kerne) -> Option<Self> {
        let netz = {
            let form = szene.bucht.gelaende();
            // Bei Hochwasser tritt der Bach über, dort braucht es das feine Netz auch.
            let weit = |(ort, r): (Vec2, f32)| (ort, r + UEBERTRITT);
            let gewaesser: Vec<_> = form.gewaesser().into_iter().map(weit).collect();
            Netz::neu(form.hoehenraster()?, &gewaesser)
        };
        let kerne = kerne();
        let nummern = netz::ecken();
        let ecken = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Landecken"),
            size: size_of_val(&nummern[..]) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        g.schreiben(&ecken, &nummern);
        let stuecke = Self::platz(g, STUECKE * size_of::<Vec4>() as u64);
        let ansicht = g.uniform::<Vec4>("Land Ansicht");
        let tafel = g.uniform::<Zutaten>("Bodenzutaten");
        g.schreiben(&tafel, &[zutaten(szene.bucht.gelaende().umwelt().sand)]);
        let muster = Raummuster::geteilt(g);
        let laub = Laubkachel::geteilt(g);
        Some(Self {
            netz,
            gruppe: Self::binden(
                g,
                &kerne.layout,
                [&stuecke, &ansicht, &tafel],
                &laub,
                &muster,
            ),
            kerne,
            ecken,
            stuecke,
            ansicht,
            zutaten: tafel,
            muster,
            laub,
        })
    }

    /// Entsteht jedes Bild neu und gehört darum nicht in den Weltstand.
    fn platz(g: &Geraet, bytes: u64) -> wgpu::Buffer {
        g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Landstücke"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn binden(
        g: &Geraet,
        layout: &wgpu::BindGroupLayout,
        puffer: [&wgpu::Buffer; 3],
        laub: &Laubkachel,
        muster: &Raummuster,
    ) -> wgpu::BindGroup {
        let mut alle = puffer.map(wgpu::Buffer::as_entire_binding).to_vec();
        alle.extend(laub.bindungen(muster));
        g.gruppe("Land", layout, &alle)
    }

    /// Dreiecke im Bild und in allen Schattenstufen, zum Melden.
    #[must_use]
    pub fn dreiecke(&self) -> [u32; 2] {
        let je = DREIECKSECKEN / 3;
        let bild = self.netz.bereiche[0].len() as u32;
        [bild * je, (self.netz.stuecke.len() as u32 - bild) * je]
    }

    /// Ob Bach oder Lagune im Bild stehen.
    #[must_use]
    pub fn wasser_im_bild(&self) -> bool {
        !self.netz.wasser.is_empty()
    }

    /// Blöcke rund um `mitte`, hinter denen der Bach schäumt: Ort und Halbmesser.
    pub fn bloecke_setzen(&mut self, g: &Geraet, mitte: Vec2, bloecke: &[Vec4]) {
        self.kerne.wasser.schaum.setzen(g, mitte, bloecke);
    }

    /// Zeichnet Bach und Lagune über die beleuchtete Szene in `ziele.hell`. Setzt die Kopien
    /// ohne Wasser voraus. Tiefe und Bewegung gehören danach zur Wasserfläche. `schaumnetz`
    /// ist das des Meers, damit beide Schäume gleich aussehen.
    pub fn wasser_zeichnen(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
        schaumnetz: &wgpu::TextureView,
    ) {
        self.kerne.wasser.zeichnen(
            g,
            szene,
            befehle,
            ziele,
            (
                [&self.stuecke, &self.ansicht],
                &self.ecken,
                self.netz.wasser.clone(),
            ),
            (&self.muster, schaumnetz),
        );
    }

    fn zeichnen_bereich(
        &self,
        szene: &Szene,
        d: &mut wgpu::RenderPass<'_>,
        nr: usize,
        direkt: [u32; 4],
    ) {
        let bereich = self.netz.bereiche[nr].clone();
        if bereich.is_empty() {
            return;
        }
        d.set_bind_group(1, &szene.felder.gruppe, &[]);
        d.set_bind_group(2, &self.gruppe, &[]);
        d.set_index_buffer(self.ecken.slice(..), wgpu::IndexFormat::Uint16);
        d.set_immediates(0, bytemuck::cast_slice(&direkt));
        d.draw_indexed(0..DREIECKSECKEN, 0, bereich);
    }
}

impl Oberflaeche for Land {
    fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        _befehle: &mut wgpu::CommandEncoder,
        daten: &BildDaten,
    ) {
        let auge = daten.auge_zeit.truncate();
        let boden = szene.bucht.sandhoehe(Vec2::new(auge.x, auge.z));
        let ansicht = auge.extend((auge.y - boden).abs().max(0.12));
        self.netz.waehlen(
            szene.bereich.mitte(),
            ansicht,
            &daten.proj_sicht_ruhig,
            &daten.schatten,
            daten.schatten_faellig.x,
        );
        let bytes = size_of_val(&self.netz.stuecke[..]) as u64;
        if bytes > self.stuecke.size() {
            self.stuecke = Self::platz(g, bytes.next_power_of_two());
            self.gruppe = Self::binden(
                g,
                &self.kerne.layout,
                [&self.stuecke, &self.ansicht, &self.zutaten],
                &self.laub,
                &self.muster,
            );
        }
        g.schreiben(&self.stuecke, &self.netz.stuecke);
        g.schreiben(&self.ansicht, &[ansicht]);
    }

    /// Das Land läuft ganz über den Kennungspuffer.
    fn zeichnen(&self, _: &Szene, _: &mut wgpu::RenderPass<'_>) {}

    fn gruppen(&self) -> u32 {
        self.netz.bereiche[0].len() as u32 * GRUPPEN
    }

    fn kennung_zeichnen(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>, ab: u32) {
        teil(durchlauf, "land kennung", |d| {
            d.set_pipeline(&self.kerne.kennung);
            self.zeichnen_bereich(szene, d, 0, [0, ab, 0, 0]);
        });
    }

    fn auswerten(
        &self,
        g: &Geraet,
        szene: &Szene,
        durchlauf: &mut wgpu::RenderPass<'_>,
        puffer: &BildPuffer,
        eigene: Range<u32>,
    ) {
        let kennung = kennung::binden(g, &self.kerne.kennung_layout, puffer);
        teil(durchlauf, "land", |d| {
            d.set_pipeline(&self.kerne.farbe);
            d.set_bind_group(3, &kennung, &[]);
            self.zeichnen_bereich(szene, d, 0, [0, eigene.start, eigene.end, 0]);
        });
    }

    fn schatten(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>, stufe: u32) {
        teil(durchlauf, "schatten: land", |d| {
            d.set_pipeline(&self.kerne.tiefe);
            self.zeichnen_bereich(szene, d, stufe as usize + 1, [stufe, 0, 0, 0]);
        });
    }
}
