//! Gemeinsame Szene: Kamera, Bildpuffer, Weltfelder und Form der Bucht.
//!
//! Hier steht, was die Bausteine Wasser, Sand, Fels, Licht und Physik
//! voneinander wissen müssen. Wer welches Feld schreibt, steht bei [`Felder`]
//! und in `docs/Schnittstellen.md`.
//!
//! Koordinaten in Metern, rechtshändig: `x` entlang des Ufers, `y` nach oben
//! mit dem Ruhewasser bei 0, `z` zum Land hin. Das Meer liegt bei negativem `z`.

mod aufbau;
mod bachstrom;
pub mod bereich;
pub mod bewuchs;
pub mod bild;
pub mod boden;
pub mod bodenvorrat;
pub mod brandfeld;
pub mod bucht;
pub mod felder;
pub mod flaeche;
pub mod kennung;
pub mod kronen;
pub mod lampen;
mod landablage;
pub mod landschaft;
pub mod landwind;
pub mod licht;
mod lichtquelle;
pub mod lichtraum;
pub mod pfadfeld;
pub mod pfuetzen;
pub mod rauschen;
pub mod regen;
pub mod ringe;
pub mod tritt;
pub mod trocken;
pub mod uferfeld;
pub mod umgebung;
pub mod umzug;
mod verbleib;
pub mod waldboden;
pub mod wiesenfeld;
pub mod wind;
pub mod zeichenliste;
pub mod zellen;

pub use aufbau::Aufbau;
pub use bild::{BildDaten, BildPuffer, Bildziele, Kamera, Sonne, TIEFE_FORMAT};
pub use bucht::Steinplatz;
pub use felder::{Eingriff, FELDER_WGSL, Felder, Gefuehrt, Koerper, NahLage, Rueckkraft};
pub use landschaft::{Bucht, Landschaft};
pub use licht::{LICHT_WGSL, LichtBindung, LichtDaten};
pub use lichtquelle::Lichtquelle;
pub use verbleib::VERBLEIB;

use felder::Hoehen;
use grafik::{Art, Geraet, textur::Textur, wgpu};

/// Gemeinsame WGSL-Bausteine. Kommt in jedem Shader an erster Stelle.
/// Belegt Gruppe 0 mit den Bilddaten.
/// Dünung und lange Wellen als Summe einzelner Wellen. Rechnet nur, die Wellen selbst
/// legt `wasser` an.
pub const SEEGANG_WGSL: &str = include_str!("seegang.wgsl");

/// Wasser ausserhalb des Gebiets für alles, was dort schwimmt, nach [`SEEGANG_WGSL`].
pub const SEE_WGSL: &str = include_str!("see.wgsl");

/// Brechung, Spiegelung und Sonnenglanz für jede Wasserfläche. Bindet selbst nichts,
/// erwartet aber `szene_hell` und `szene_tiefe`.
pub const WASSERLICHT_WGSL: &str = include_str!("wasserlicht.wgsl");

pub const GEMEINSAM_WGSL: &str = concat!(
    include_str!("masse.wgsl"),
    include_str!("gemeinsam.wgsl"),
    include_str!("wind.wgsl"),
    include_str!("regen.wgsl")
);

/// `grabtiefe`: wie tief hier je gegraben wurde. Bindet selbst nichts, erwartet aber `misch`.
pub const GRABTIEFE_WGSL: &str = include_str!("grabtiefe.wgsl");

/// Alles, was ein Baustein beim Anlegen braucht.
pub struct Szene {
    pub bucht: Landschaft,
    /// Wo gerade gerechnet wird, für alle Schritte. [`Self::folgen`] führt ihn.
    pub bereich: bereich::Bereich,
    vorrat: Option<bodenvorrat::Bodenvorrat>,
    leer: Option<umzug::Leer>,
    pub felder: Felder,
    pub licht: LichtBindung,
    /// Uniform [`BildDaten`], füllt das Spiel vor jedem Bild mit [`Self::bild_schreiben`].
    pub bilddaten: wgpu::Buffer,
    pub bild_layout: wgpu::BindGroupLayout,
    /// Gruppe 0 in allen Shadern.
    pub bild_gruppe: wgpu::BindGroup,
    /// Was der Regen zuerst trifft, aus seiner Richtung gesehen. `wetterbild` zeichnet
    /// sie, alle Flächen fragen danach mit `regen_frei`. Teil der Gruppe 0.
    pub regenkarte: Textur,
    /// Regenwasser in den Senken rund um das Auge. Teil der Gruppe 0.
    pub pfuetzen: pfuetzen::Pfuetzen,
    /// Nässe durch Regen je Schritt, füllt das Spiel im Voraus.
    pub regen: regen::Verlauf,
    /// Alle bewegten Lichter des Bilds, füllt das Spiel vor jedem Bild neu.
    pub lichter: Vec<Lichtquelle>,
    /// Alle Hohlräume an ihrem Platz in diesem Bild, füllt das Spiel ebenso.
    pub raeume: Vec<lichtraum::Raumlage>,
    /// Der Wind für alles, was weht, füllt das Spiel ebenso.
    pub wind: wind::Verlauf,
}

fn bild_layout(g: &Geraet) -> wgpu::BindGroupLayout {
    g.layout("Bilddaten", &[Art::Uniform, Art::Tiefe, Art::Textur])
}

impl Szene {
    /// Die Layouts dieser Szene, für Bausteine, die mehr nicht brauchen.
    #[must_use]
    pub fn aufbau(&self) -> Aufbau {
        Aufbau {
            bild: self.bild_layout.clone(),
            felder: self.felder.layout.clone(),
            licht: self.licht.layout.clone(),
        }
    }

    #[must_use]
    pub fn neu(g: &Geraet, saat: u32) -> Self {
        let bucht = Landschaft::neu(saat);
        let hoehen = Hoehen::holen(&bucht);
        Self::mit(g, bucht, &hoehen)
    }

    /// Bringt [`Self::lichter`] und [`Self::raeume`] auf die Karte. Gehört in jedes Bild, nachdem das Spiel sie
    /// gefüllt hat und bevor jemand zeichnet. Der Platz wächst mit ihrer Zahl.
    pub fn lichter_ordnen(&mut self, g: &Geraet) {
        self.lichter_ordnen_mit(g, self.lichter.len(), &[]);
    }

    /// Wie [`Self::lichter_ordnen`], wenn alle Lichter ab `ab` schon in `baum` geordnet sind.
    pub fn lichter_ordnen_mit(&mut self, g: &Geraet, ab: usize, baum: &[lampen::Lampenknoten]) {
        let mut andere = lampen::ordnen(&self.lichter[..ab]);
        lampen::verschieben(&mut andere, baum.len());
        self.licht.lampen_schreiben(g, [baum, &andere]);
        self.licht.raeume_schreiben(g, &self.raeume);
    }

    /// Füllt [`Self::bilddaten`] für alles, was als Nächstes eingereicht wird. Die Lage des
    /// Bereichs bleibt aus: Die Schritte davor im selben Paket brauchen noch die alte, und
    /// ein Umzug schreibt die neue selbst an seine Stelle.
    pub fn bild_schreiben(&self, g: &Geraet, daten: &BildDaten) {
        let bytes = bytemuck::bytes_of(daten);
        let ab = std::mem::offset_of!(BildDaten, bereich);
        let bis = ab + size_of_val(&daten.bereich);
        g.schreiben(&self.bilddaten, &bytes[..ab]);
        if bis < bytes.len() {
            g.schreiben_ab(&self.bilddaten, bis as u64, &bytes[bis..]);
        }
    }

    /// Schreibt die Lage des Bereichs an dieser Stelle der Befehle.
    fn bereich_schreiben(&self, g: &Geraet, befehle: &mut wgpu::CommandEncoder) {
        let ab = std::mem::offset_of!(BildDaten, bereich) as u64;
        let ecke = self.bereich.daten();
        g.im_ablauf_schreiben(befehle, &self.bilddaten, ab, bytemuck::bytes_of(&ecke));
        let m = self.bereich.mitte();
        // Hinter der Uferlinie, siehe `feldmitte` im Shader.
        let mitte = [m.x, m.y];
        g.im_ablauf_schreiben(
            befehle,
            &self.felder.uferlinie,
            66 * 16,
            bytemuck::bytes_of(&mitte),
        );
    }

    /// Wind `[x, z]` in m/s am Ort im Schritt `nr`, `hoehe` m über dem Boden, mit der
    /// Wirkung des Lands.
    #[must_use]
    pub fn wind_bei(&self, nr: kern::zeit::Schritt, ort: [f64; 2], hoehe: f64) -> [f64; 2] {
        self.bucht.wind_bei(&self.wind.bei(nr), ort, hoehe)
    }

    /// Wie [`Self::neu`] mit Höhen, die schon bereitliegen.
    #[must_use]
    pub fn mit(g: &Geraet, bucht: Landschaft, hoehen: &Hoehen) -> Self {
        let felder = Felder::neu(g, &bucht, hoehen);
        let bilddaten = g.uniform::<BildDaten>("Bilddaten");
        let bereich = bucht.bereich.clone();
        // Schritte laufen auch vor dem ersten Bild oder ganz ohne. Mit lauter Nullen läge
        // der Bereich für sie 33 m daneben, und Steine fänden keinen Grund.
        // Ebenso fehlte ihnen die Schwere.
        let karte = umgebung::Kartenwerte::von_welt(bucht.gelaende().umwelt());
        let anfang = BildDaten {
            bereich: bereich.daten(),
            schwere_luft: karte.schwere_luft,
            meer: karte.meer,
            ..bytemuck::Zeroable::zeroed()
        };
        g.schreiben(&bilddaten, &[anfang]);
        let bild_layout = bild_layout(g);
        let regenkarte = tiefenkarte(g, "Regenkarte", REGENKARTE_N);
        let pfuetzen = pfuetzen::Pfuetzen::neu(g);
        let bild_gruppe = g.gruppe(
            "Bilddaten",
            &bild_layout,
            &[
                bilddaten.as_entire_binding(),
                (&regenkarte).into(),
                (&pfuetzen.textur).into(),
            ],
        );
        Self {
            bucht,
            bereich,
            vorrat: None,
            leer: None,
            felder,
            licht: LichtBindung::neu(g),
            bilddaten,
            bild_layout,
            bild_gruppe,
            regenkarte,
            pfuetzen,
            regen: regen::Verlauf::default(),
            lichter: Vec::new(),
            raeume: Vec::new(),
            wind: wind::Verlauf::default(),
        }
    }
}

/// Bildpunkte je Kante von [`Szene::regenkarte`].
pub const REGENKARTE_N: u32 = 1024;

/// Quadratische Tiefenkarte zum Zeichnen und Lesen.
#[must_use]
pub fn tiefenkarte(g: &Geraet, name: &str, n: u32) -> Textur {
    let zugriff = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    Textur::neu(g, name, [n, n, 1], TIEFE_FORMAT, zugriff)
}

/// Was ein Baustein in eine geteilte Schattenstufe zeichnet. Ruhendes steht in einer
/// eigenen Karte und entsteht nur neu, wenn [`BildDaten::stufe_faellig`] es sagt.
/// Bewegtes kommt darüber, sobald [`BildDaten::bewegt_faellig`] gilt.
///
/// Was ruht und was sich bewegt, legt der Baustein je Stufe fest, wenn ihr Ruhendes
/// neu entsteht, und bleibt bis zum nächsten Mal dabei. Sonst stünde ein Schatten
/// doppelt da oder fehlte. Was ruht, darf sich so lange auch im Bild nicht bewegen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schattenteil {
    Ruhend,
    Bewegt,
}

/// Kugel um etwas, das sich im letzten Bild bewegt hat: ein Schiff, eine Palme im
/// Wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bewegtes {
    pub mitte: glam::Vec3,
    pub radius: f32,
    /// Grösster Weg eines seiner Punkte in diesem Bild, in m.
    pub weg: f32,
    /// Weiter als das entfernt sich kein Punkt von einer früheren Lage, in m. Bei
    /// einem Baum ist es der doppelte Ausschlag im Wind, bei einem Schiff unendlich.
    pub hoechstens: f32,
}

/// Ein Baustein, der feste Oberflächen zeichnet, etwa Sand oder Fels.
pub trait Oberflaeche {
    /// Vor allen anderen Vorbereitungen des Bilds: Was Helfer schon rechnen können, bis
    /// [`Self::vorbereiten`] mit denselben Daten folgt.
    fn vorbereiten_beginnen(&mut self, _daten: &BildDaten) {}

    /// Vor dem Zeichnen, einmal je Bild: Auswahl, Detailstufen, Puffer.
    fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        daten: &BildDaten,
    );

    /// Zeichnet in die Bildpuffer. Ziele und Reihenfolge stehen bei [`BildPuffer`].
    /// Gruppe 0 ist bereits gebunden.
    fn zeichnen(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>);

    /// Am Ende desselben Durchlaufs, wenn alle gezeichnet haben. Wer in [`Self::zeichnen`] nur
    /// seine Tiefe schrieb, rechnet hier Farbe, Normale, Stoff und Bewegung, und zwar nur noch
    /// dort, wo er wirklich zu sehen ist. Gruppe 0 ist bereits gebunden.
    fn nachziehen(&self, _szene: &Szene, _durchlauf: &mut wgpu::RenderPass<'_>) {}

    /// Wie [`Oberflaeche::farbe_zeichnen`], aber in eigenen Durchläufen davor. Für
    /// Oberflächen, die ihre Bildpunkte erst als Tiefe auf mehrere Züge verteilen.
    fn farbe_verteilt(
        &self,
        _g: &Geraet,
        _szene: &Szene,
        _befehle: &mut wgpu::CommandEncoder,
        _puffer: &BildPuffer,
    ) {
    }

    /// Zweiter Zug für Oberflächen mit teurer Farbe und kleinen Dreiecken: Im ersten
    /// schreiben sie nur Tiefe, Bewegung und eine Kennung in `stoff`, hier füllen sie
    /// Farbe, Normale und Stoff je sichtbarem Bildpunkt genau einmal. Tiefe, Bewegung
    /// und `puffer.stoff_vorab` sind dabei lesbar. Gruppe 0 ist bereits gebunden.
    fn farbe_zeichnen(
        &self,
        _g: &Geraet,
        _szene: &Szene,
        _durchlauf: &mut wgpu::RenderPass<'_>,
        _puffer: &BildPuffer,
    ) {
    }

    /// Dreiecksgruppen dieser Oberfläche im Bild, höchstens 256 Dreiecke je Gruppe.
    /// Über null läuft sie auf dem gemeinsamen Zeichenweg, siehe [`kennung`], und
    /// zeichnet in [`Self::zeichnen`] nichts davon.
    fn gruppen(&self) -> u32 {
        0
    }

    /// Schreibt für jeden Bildpunkt Tiefe und Kennung. Die eigenen Gruppen zählen ab
    /// `ab`. Gruppe 0 ist bereits gebunden.
    fn kennung_zeichnen(&self, _szene: &Szene, _durchlauf: &mut wgpu::RenderPass<'_>, _ab: u32) {}

    /// Rechnet Farbe, Normale, Stoff und Bewegung, wo eine der Gruppen aus `eigene`
    /// vorn liegt. Tiefe und Kennung sind dabei lesbar. Gruppe 0 ist bereits gebunden.
    fn auswerten(
        &self,
        _g: &Geraet,
        _szene: &Szene,
        _durchlauf: &mut wgpu::RenderPass<'_>,
        _puffer: &BildPuffer,
        _eigene: std::ops::Range<u32>,
    ) {
    }

    /// Was selbst leuchtet, additiv auf das beleuchtete Bild, nach dem Wasser.
    fn glut_zeichnen(&self, _: &Szene, _: &mut wgpu::CommandEncoder, _: &Bildziele) {}

    /// Zeichnet nur die Tiefe aus Sicht der Sonne in eine Schattenstufe.
    /// `stufe` zählt in `BildDaten::schatten`.
    /// Gruppe 0 ist bereits gebunden, Vergleich `Greater` wie im Hauptbild.
    fn schatten(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>, stufe: u32);

    /// Grosses, das sich im letzten Bild bewegt hat. Eine Schattenstufe, in der es
    /// steht, entsteht neu, sobald es sich um einen halben Texel von seinem Abbild
    /// entfernt haben kann. Sonst fiele sein Schatten von einer früheren Lage auf es
    /// zurück. Vieles Kleine, etwa ein Wald, gehört in wenige Kugeln.
    fn bewegt(&self) -> Vec<Bewegtes> {
        Vec::new()
    }

    /// Kann [`Self::schattenteil`] trennen, was [`Self::bewegt`] meldet? Sonst entsteht
    /// eine Stufe mit seinem Bewegten jedes Mal ganz neu.
    fn teilt(&self) -> bool {
        false
    }

    /// Wie [`Self::schatten`], aber nur ein Teil. Ohne Angabe ruht alles.
    fn schattenteil(
        &self,
        szene: &Szene,
        durchlauf: &mut wgpu::RenderPass<'_>,
        stufe: u32,
        teil: Schattenteil,
    ) {
        if teil == Schattenteil::Ruhend {
            self.schatten(szene, durchlauf, stufe);
        }
    }
}

/// Zweiter Zug aller Oberflächen, nach dem Durchlauf mit [`Oberflaeche::zeichnen`].
pub fn farben_zeichnen(
    g: &Geraet,
    szene: &Szene,
    befehle: &mut wgpu::CommandEncoder,
    puffer: &BildPuffer,
    flaechen: &[&dyn Oberflaeche],
) {
    befehle.copy_texture_to_texture(
        puffer.stoff.textur.as_image_copy(),
        puffer.stoff_vorab.textur.as_image_copy(),
        puffer.stoff.textur.size(),
    );
    for f in flaechen {
        f.farbe_verteilt(g, szene, befehle, puffer);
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
        label: Some("Farbe der Oberflächen"),
        color_attachments: &farben,
        depth_stencil_attachment: Some(flaeche::nur_pruefen(puffer)),
        ..Default::default()
    });
    d.set_bind_group(0, &szene.bild_gruppe, &[]);
    for f in flaechen {
        f.farbe_zeichnen(g, szene, &mut d, puffer);
    }
}
