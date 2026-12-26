//! Weltfelder, über die sich die Bausteine austauschen.

use crate::bereich::Bereich;
use crate::bewuchs::Huegelkarte;
use crate::kronen::{Kronenfeld, Kronenwerte};
use crate::landablage::Landwerte;
use crate::landschaft::Landschaft;
use crate::ringe::Ringe;
use crate::uferfeld::Uferfeld;
use crate::waldboden::Waldfeld;
use crate::{brandfeld::Brandfeld, pfadfeld::Pfadfeld, wiesenfeld::Wiesenfeld};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec4};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::{pruefsumme::Pruefsumme, zwischenspeicher::Zwischenspeicher};
use std::sync::atomic::{AtomicU32, Ordering};

/// Kantenlänge des simulierten Gebiets in Metern, Mitte im Ursprung.
pub const GEBIET: f32 = 65.536;
/// Zellen je Kante für Boden, Feuchte und Hindernisse (32 mm).
pub const BODEN_N: u32 = 2048;
/// Zellen je Kante für das Wasser (64 mm).
pub const WASSER_N: u32 = 1024;
/// Zellen je Kante eines gerechneten Bachstücks zu 64 mm.
pub const BACH_N: u32 = 512;
/// Kante eines Bachstücks in m.
pub const BACH_KANTE: f32 = 32.768;
/// Auf dem Umzugsraster des Bereichs, damit die Bodenzellen aufeinanderliegen.
const BACH_ECKE: Vec2 = Vec2::new(-135.168, 49.152);
/// Kantenlänge dieser Zellen in Metern.
pub const BODEN_ZELLE: f32 = GEBIET / BODEN_N as f32;
pub const WASSER_ZELLE: f32 = GEBIET / WASSER_N as f32;
/// Zellen je Kante des steinfreien Wassers für ausserhalb des Gebiets.
pub const FERN_N: u32 = 512;
/// Kantenlänge des Fernfelds in Metern, Mitte im Ursprung.
pub const FERNE: f32 = 1024.0;
pub const FERNE_N: u32 = 1024;
/// Feines Höhenfeld der Dünen: Ecke, Ausdehnung in m und Punkte. Steht auch in
/// `felder.wgsl`.
pub const DUENEN_ECKE: Vec2 = Vec2::new(-96.0, 14.0);
pub const DUENEN: Vec2 = Vec2::new(192.0, 96.0);
pub const DUENEN_N: [u32; 2] = [1024, 512];
/// Kantenlänge des feinen Nahfelds in Metern.
pub const NAH: f32 = 2.56;
/// Zellen je Kante im Nahfeld, genau 1 mm (Engineplan § 18).
pub const NAH_N: u32 = 2560;
/// Einträge in [`Felder::koerper`], weit mehr, als die Karte je in Echtzeit rechnet. So
/// muss niemand neu binden, wenn die Physik ihre eigenen, viel grösseren Puffer
/// vergrössert. Wie viele davon gelten, sagt [`Felder::koerperzahl`], auf der Karte steht
/// das im letzten.
pub const KOERPER_FELD: usize = 1 << 14;

/// Grösse von [`Felder::auflage`]: je Körper 48 Bytes, 32 Karten zu 48 × 48
/// Feldern und deren Liste.
pub const AUFLAGE_BYTES: u64 = 256 * 48 + 32 * 48 * 48 * 8 + 16 + 32 * 4;

/// Plätze für geführte Körper in [`Felder::gefuehrt`].
pub const GEFUEHRT_MAX: usize = 32;

/// Lage des Nahfelds. Entspricht `NahLage` in `felder.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct NahLage {
    /// Ecke mit den kleinsten Koordinaten, auf ganze 128 mm gerastet.
    pub ecke: Vec2,
    /// 1, wenn das Nahfeld gültige Werte enthält, sonst 0.
    pub gueltig: f32,
    pub frei: f32,
}

/// Ein bewegter Körper, wie ihn Sand, Wasser und Fels sehen. Entspricht
/// `Koerper` in `felder.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Koerper {
    /// xyz Schwerpunkt in m, w Hüllradius in m. Radius 0 heisst unbenutzt.
    pub ort_radius: Vec4,
    /// Schwerpunkt im vorigen Schritt, w Masse in kg.
    pub vorher_masse: Vec4,
    /// Drehung als Quaternion xyzw.
    pub lage: Vec4,
    /// Halbe Ausdehnung entlang der eigenen Achsen, w Kennung des Steinplatzes.
    pub groesse_id: Vec4,
    /// Geschwindigkeit in m/s. w trägt den Anteil t des Volumens unter Wasser: 1 + t
    /// bei gehaltenem Körper, −t bei freiem.
    pub tempo: Vec4,
    /// Drehgeschwindigkeit in rad/s, w Höhe des Sands darunter in m. Bei einem
    /// schlafenden Körper ist es die beim Einschlafen.
    pub drehung: Vec4,
}

impl Koerper {
    /// Anteil des Volumens unter Wasser, 0 bis 1.
    pub fn taucht(&self) -> f32 {
        let w = self.tempo.w;
        if w > 0.5 { w - 1.0 } else { -w }
    }

    /// Steht genau still. Das tut im Löser nur, wer schläft.
    pub fn still(&self) -> bool {
        self.tempo.truncate() == Vec3::ZERO && self.drehung.truncate() == Vec3::ZERO
    }
}

/// Eingriff des Spielers im laufenden Schritt. Entspricht `Eingriff` in
/// `felder.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Eingriff {
    /// Ort in m, w Radius in m.
    pub ort_radius: Vec4,
    /// Richtung der Bewegung in m je Schritt, w Art, siehe Konstanten.
    /// Beim Fuss steht in y das Tempo der Landung in m/s, 0 beim Gehen.
    pub weg_art: Vec4,
}

impl Eingriff {
    pub const KEINER: f32 = 0.0;
    pub const GRABEN: f32 = 1.0;
    pub const SCHUETTEN: f32 = 2.0;
    pub const GLAETTEN: f32 = 3.0;
    pub const FUSS: f32 = 4.0;
    /// Ein Stock ritzt, der Radius ist der des Werkzeugs, nicht der Rille.
    pub const STOCK: f32 = 5.0;
}

/// Ein Körper, den jemand führt statt der Physik: Brett, Stock, Schaufel, Fuss.
/// Er verdrängt alles Lose und spürt dessen Rückkraft. Entspricht `Gefuehrt` in
/// `felder.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Gefuehrt {
    /// Mitte in m, w Art, siehe Konstanten.
    pub ort: Vec4,
    /// Drehung als Quaternion xyzw.
    pub lage: Vec4,
    /// Halbe Ausdehnung entlang der eigenen Achsen. Bei der Kapsel x der
    /// Halbmesser und y die halbe Länge der Achse ohne Kappen, entlang y. w ist
    /// der Reibbeiwert gegen Kiesel.
    pub halb: Vec4,
    /// Geschwindigkeit in m/s, w die höchste Kraft in N, mit der es geführt wird.
    pub tempo: Vec4,
    /// Drehgeschwindigkeit in rad/s, w der Schritt, nach dem Ort und Lage gelten,
    /// modulo [`Gefuehrt::UHR`]. Bis zum nächsten Schreiben läuft es gleichmässig
    /// weiter.
    pub drehung: Vec4,
}

impl Gefuehrt {
    /// Unbenutzter Platz, dahinter können weitere belegt sein.
    pub const LEER: f32 = 0.0;
    /// Ab hier ist kein Platz mehr belegt, Leser dürfen aufhören.
    pub const ENDE: f32 = -1.0;
    pub const QUADER: f32 = 1.0;
    pub const KAPSEL: f32 = 2.0;
    pub const ELLIPSOID: f32 = 3.0;
    pub const UHR: u64 = 4096;
    /// Nur in `Physik::teile_setzen`: So oft zur Art dazu, wie der Platz in
    /// [`Felder::gefuehrt`] plus 1 nennt, und dieser Platz spürt die Last des Teils mit. Beide
    /// müssen zum selben starren Ding gehören.
    pub const VERTRITT: f32 = 4.0;
}

/// Was ein geführter Körper im letzten Schritt gespürt hat. Entspricht
/// `Rueckkraft` in `felder.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Rueckkraft {
    /// Kraft der Steine auf den Körper in N, w Zahl der Berührungen.
    pub kraft: Vec4,
    /// Drehmoment um seine Mitte in Nm.
    pub moment: Vec4,
}

/// Jedes Feld hat genau einen Schreiber. Alle anderen lesen nur. Der Schreiber
/// rechnet in eigenen Puffern und legt hier am Ende des Schritts den
/// bestätigten Stand ab.
///
/// Texel `(i, j)` liegt bei `x = (i + 0.5) / N * GEBIET - GEBIET / 2`, ebenso
/// `z` aus `j`.
pub struct Felder {
    /// Fester Untergrund in m, `R32Float`. Schreiber: Sand (Start: Bucht).
    pub grund: Textur,
    /// Sanddicke über dem Untergrund in m, `R32Float`. Schreiber: Sand.
    pub sand: Textur,
    /// Porenfeuchte 0..1, Wasserfilm in m, Verdichtung 0..1, Schaumrest 0..1,
    /// `Rgba16Float`. Schreiber: Sand.
    pub feuchte: Textur,
    /// Oberkante der Steine in m, ohne Stein -1000, `R32Float`. Schreiber: Fels.
    pub hindernis: Textur,
    /// Was der Boden für das Wasser ist, `Rg32Float`: Oberkante des Steins, der
    /// hier auf dem Sand steht, ohne ihn -1000, und die Unterkante des nächsten
    /// Steins darüber, ohne ihn 1000. Unter einem Überhang läuft Wasser durch.
    /// Schreiber: Fels.
    pub sohle: Textur,
    /// Höchste Oberseite aller Steine in m, auch solcher, die auf anderen liegen, ohne Stein
    /// -1000, `R32Float`. Nicht in [`Self::gruppe`]. Schreiber: Fels.
    pub steinhoch: Textur,
    /// Wassertiefe in m, Fluss x und z in m²/s, Boden samt Steinen in m,
    /// `Rgba32Float`.
    /// Schreiber: Wasser.
    pub wasser: Textur,
    /// Das Meer der Bucht fest um den Nullpunkt, Zellen wie `wasser`. Auch `schaum` gehört
    /// ihm und liegt fest. Schreiber: Wasser.
    /// Nicht in [`Self::gruppe`], dort ist kein Platz mehr für eine Textur.
    pub meer: Textur,
    /// Schaumdichte 0..1, Alter in s, Schwebstoff in kg/m³, Turbulenz,
    /// `Rgba16Float`. Schreiber: Wasser.
    pub schaum: Textur,
    /// Boden, den das Wasser mitträgt, in kg/m³ Feinstoff, der gleich stark trübte,
    /// `R32Float`, Zellen wie `wasser`. Schreiber: Sand.
    pub schwebstoff: Textur,
    /// Wie `wasser` und `schaum`, aber ohne jeden Stein und mit [`FERN_N`]
    /// Zellen. Gilt ausserhalb des Gebiets, der Ort dafür kommt aus `vertreter`
    /// in [`FELDER_WGSL`]. Schreiber: Wasser.
    pub wasser_fern: Textur,
    /// Gerechnetes Bachstück, Inhalt wie `wasser`. Schreiber: Wasser.
    pub bach: Textur,
    /// Schaumdichte und Höhenverlust in m/s dazu, `Rgba16Float`. Schreiber: Wasser.
    pub bachschaum: Textur,
    /// Neigung des Spiegels in xy, z Zellen bis zum Wasser, w dessen Spiegel in m,
    /// `Rgba16Float`. Schreiber: Wasser.
    pub bachneigung: Textur,
    /// Kacheln des Bachstücks mit Wasser und ihre Zahl, siehe `kacheln.wgsl` im Wasser.
    pub bachkacheln: wgpu::Buffer,
    pub bachauftrag: wgpu::Buffer,
    /// Steine und liegendes Holz im Bachstück, Inhalt wie `sohle`, in halb so grossen Zellen
    /// wie `bach`. Schreiber: Fels.
    pub bachsohle: Textur,
    /// Inhalt wie `steinhoch`, Zellen wie `bachsohle`
    pub bachsteinhoch: Textur,
    /// Ecke des Bachstücks in m, `None` ohne eines
    pub bachecke: Option<Vec2>,
    /// Wasser, das das Bachstück beim Weiterziehen verlassen hat, je Weltzelle am Platz modulo
    /// [`WASSER_N`], und das Bett dazu. Schreiber: Wasser.
    pub bachgemerkt: Textur,
    pub bachgemerkt_bett: Textur,
    pub schaum_fern: Textur,
    /// Uferlinie z(x) des ruhenden Wassers für x von -512 bis 512 in
    /// 4-m-Schritten, Uniform, ändert sich nicht.
    pub uferlinie: wgpu::Buffer,
    /// Oberfläche ausserhalb des Gebiets in m, `R32Float`, ändert sich nicht.
    pub ferne: Textur,
    /// Über den Dünen im Abstand von 19 cm, `Rg32Float`: x wie `ferne`, y der Wind an
    /// den Büscheln, -1 im Windschatten, 1 wo er davor den Sand ausbläst. Ändert sich nicht.
    pub duenen: Textur,
    /// Sandoberfläche im Nahfeld in m, `R32Float`, 1 mm. Schreiber: Sand.
    pub nah_hoehe: Textur,
    /// Wie `feuchte`, für das Nahfeld. Schreiber: Sand.
    pub nah_feuchte: Textur,
    /// Uniform [`NahLage`]. Schreiber: Sand.
    pub nah_lage: wgpu::Buffer,
    /// Storage mit [`KOERPER_FELD`] Einträgen [`Koerper`]. Schreiber: Physik.
    pub koerper: wgpu::Buffer,
    /// Uniform [`Eingriff`]. Schreiber: Spiel.
    pub eingriff: wgpu::Buffer,
    /// Uniform mit [`GEFUEHRT_MAX`] Einträgen [`Gefuehrt`], auch als Storage
    /// beschreibbar. Je Platz ein Schreiber, der ihn für sich vergibt. Die Leser
    /// behandeln alle gleich. Heute 0 und 1 der Sand auf der Karte, der Rest das
    /// Spiel.
    pub gefuehrt: wgpu::Buffer,
    /// Storage mit [`GEFUEHRT_MAX`] Einträgen [`Rueckkraft`] der Steine.
    /// Schreiber: Physik.
    pub rueckkraft: wgpu::Buffer,
    /// Dasselbe von den Kieseln im leichten Verfahren. Schreiber: Fels.
    pub rueckkraft_kiesel: wgpu::Buffer,
    /// Druck, Gleiten und Unterseite der Steine auf Sand, Form `Auflagen` in
    /// `physik/src/wgsl/auflage.wgsl`. Gefüllt erst nach
    /// `Physik::auflage_einschalten`. Schreiber: Physik.
    pub auflage: wgpu::Buffer,
    /// Land ausserhalb des Gebiets, leer bei der alten Bucht.
    pub ringe: Ringe,
    /// `feld_ring` im Shader, für Bausteine mit eigener Bindung.
    pub ring: wgpu::Sampler,
    /// Ufer und Schutz rund um das Blatt, Platzhalter bei der alten Bucht.
    pub uferfeld: Uferfeld,
    /// Kronendeckung, ohne Wald überall 0.
    pub kronen: Kronenfeld,
    pub waldboden: Waldfeld,
    /// Verbrannter Boden. Schreiber: Feuer.
    pub brand: Brandfeld,
    /// Gras und Kraut als Körper. Schreiber: Wiese.
    pub wiese: Wiesenfeld,
    /// Ausgetretene Pfade. Schreiber: Spiel.
    pub pfade: Pfadfeld,
    pub layout: wgpu::BindGroupLayout,
    /// Alle Felder lesend, passend zu [`FELDER_WGSL`].
    pub gruppe: wgpu::BindGroup,
    koerperzahl: AtomicU32,
}

/// Masse des Gebiets für Shader, die [`crate::GEMEINSAM_WGSL`] nicht brauchen. Dort
/// sind sie schon dabei.
pub const MASSE_WGSL: &str = include_str!("masse.wgsl");

/// Lesender Zugriff auf alle Felder als Gruppe 1. Ein Baustein, der ein Feld
/// beschreibt, darf diese Gruppe im selben Durchlauf nicht binden.
pub const FELDER_WGSL: &str = concat!(
    include_str!("ringe.wgsl"),
    include_str!("felder.wgsl"),
    include_str!("uferfeld.wgsl"),
    include_str!("kronen.wgsl"),
    include_str!("landwind.wgsl"),
    include_str!("bachstrom.wgsl"),
    include_str!("brandfeld.wgsl"),
    include_str!("wiesenfeld.wgsl"),
    include_str!("pfadfeld.wgsl"),
    include_str!("waldboden.wgsl")
);

#[expect(clippy::cast_precision_loss)]
fn ufer_abtasten(bucht: &Landschaft) -> Vec<f32> {
    (0..257)
        .map(|i| {
            let x = -512.0 + 4.0 * i as f32;
            let nass = |z: f32| bucht.sandhoehe(Vec2::new(x, z)) < 0.0;
            // Vom Land her die erste nasse Stelle, danach auf 1 cm genau.
            let mut z = 60.0;
            while !nass(z) && z > -900.0 {
                z -= 1.0;
            }
            let (mut a, mut b) = (z, z + 1.0);
            for _ in 0..7 {
                let m = 0.5 * (a + b);
                if nass(m) { a = m } else { b = m }
            }
            0.5 * (a + b)
        })
        .collect()
}

/// Tastet `f` auf n × n Zellmitten im Quadrat um den Nullpunkt ab, `kante` in m.
pub fn abtasten(n: u32, kante: f32, f: impl Fn(Vec2) -> f32 + Sync) -> Vec<f32> {
    raster([n, n], |uv| f((uv - 0.5) * kante))
}

/// Dasselbe für ein Feld des gerechneten Bereichs, jede Zelle an ihrem Platz.
pub fn im_bereich(n: u32, bereich: &Bereich, f: impl Fn(Vec2) -> f32 + Sync) -> Vec<f32> {
    #[expect(clippy::cast_precision_loss)]
    raster([n, n], |uv| {
        // `uv` nennt genau die Mitte einer Zelle.
        let platz = (uv * n as f32).floor().as_ivec2();
        f(Bereich::zellort(bereich.zelle_am_platz(platz, n), n))
    })
}

/// Ruft `f` für jede Zellmitte auf, Orte als Anteil 0..1. Verteilt die Zeilen
/// auf alle Kerne.
#[expect(clippy::cast_precision_loss)]
#[expect(clippy::disallowed_methods, reason = "Laden: Felder der Welt")]
fn raster([n, m]: [u32; 2], f: impl Fn(Vec2) -> f32 + Sync) -> Vec<f32> {
    let mut werte = vec![0.0; (n * m) as usize];
    let teile = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let zeilen = (m as usize).div_ceil(teile);
    std::thread::scope(|s| {
        for (t, block) in werte.chunks_mut(zeilen * n as usize).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (k, w) in block.iter_mut().enumerate() {
                    let (i, j) = (k % n as usize, t * zeilen + k / n as usize);
                    *w =
                        f(Vec2::new(i as f32 + 0.5, j as f32 + 0.5)
                            / Vec2::new(n as f32, m as f32));
                }
            });
        }
    });
    werte
}

fn hochladen(g: &Geraet, t: &Textur, werte: &[f32]) {
    g.textur_schreiben(
        t.textur.as_image_copy(),
        bytemuck::cast_slice(werte),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((werte.len() / t.textur.height() as usize * 4) as u32),
            rows_per_image: None,
        },
        t.textur.size(),
    );
}

/// Startwerte der Felder, ohne Grafikkarte gerechnet.
pub struct Hoehen {
    /// `grund`, `sand`, `ferne` und `duenen` hintereinander.
    felder: Vec<f32>,
    /// Das ganze Blatt mit Ufern und Ringen, die alte Bucht hat keines.
    land: Option<Landwerte>,
    /// Die Ringe um den Ort, an dem das Spiel beginnt, vom feinsten an, ohne das Blatt.
    ringe: Vec<crate::ringe::Stueck>,
    kronen: Option<Kronenwerte>,
}

impl Hoehen {
    /// Von der Platte, wenn sie dort liegen. Sonst rechnet es alle und legt sie ab.
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "Laden: Felder der Welt")]
    pub fn holen(bucht: &Landschaft) -> Self {
        let form = &**bucht.gelaende();
        let (land, ringe) = std::thread::scope(|s| {
            // Legt sich in der Landschaft ab.
            s.spawn(|| bucht.landwind().is_some());
            let ringe = s.spawn(|| crate::landablage::ringe_holen(form, bucht.anfang()));
            let land = Landwerte::holen(form);
            (land, ringe.join().expect("Anfangsringe rechnen durch"))
        });
        Self {
            felder: Self::felder_holen(bucht),
            land,
            ringe,
            kronen: Kronenwerte::neu(form, bucht.kronen().map(|k| &**k)),
        }
    }

    fn felder_holen(bucht: &Landschaft) -> Vec<f32> {
        let kennung = bucht.gelaende().kennung().0.to_le_bytes();
        let schluessel = Pruefsumme::von(
            0,
            &[
                &kennung[..],
                bytemuck::bytes_of(&bucht.bereich.ecke()),
                &[u8::from(bucht.erde_im_gebiet())],
                gelaende::rechenwerk(),
                include_bytes!("felder.rs"),
                include_bytes!("landschaft.rs"),
                include_bytes!("bewuchs.rs"),
            ]
            .concat(),
        );
        let speicher = Zwischenspeicher::oeffnen();
        let laenge =
            (2 * BODEN_N * BODEN_N + FERNE_N * FERNE_N + 2 * DUENEN_N[0] * DUENEN_N[1]) as usize;
        if let Some(bytes) = speicher
            .as_ref()
            .and_then(|s| s.holen("hoehen", schluessel))
            && bytes.len() == 4 * laenge
        {
            return bytemuck::pod_collect_to_vec(&bytes);
        }
        let hoehen = Self::rechnen(bucht);
        if let Some(s) = speicher
            && let Err(e) = s.ablegen("hoehen", schluessel, bytemuck::cast_slice(&hoehen))
        {
            eprintln!("Strandhöhen bleiben nicht gespeichert: {e}");
        }
        hoehen
    }

    fn rechnen(bucht: &Landschaft) -> Vec<f32> {
        let grund = im_bereich(BODEN_N, &bucht.bereich, |p| bucht.grundhoehe(p));
        let mut sand = im_bereich(BODEN_N, &bucht.bereich, |p| bucht.sandhoehe(p));
        for (d, u) in sand.iter_mut().zip(&grund) {
            *d = (*d - u).max(0.0);
        }
        let oberste = |p| bucht.sandhoehe(p).max(bucht.grundhoehe(p));
        let ferne = abtasten(FERNE_N, FERNE, oberste);
        let duenen = |wert: &(dyn Fn(Vec2) -> f32 + Sync)| {
            raster(DUENEN_N, |uv| wert(DUENEN_ECKE + uv * DUENEN))
        };
        let karte = Huegelkarte::neu(&bucht.bueschel);
        let wind = duenen(&|p| karte.wind(p));
        let duenen = duenen(&oberste).into_iter().zip(wind);
        let duenen = duenen.flat_map(|(h, w)| [h, w]).collect();
        [grund, sand, ferne, duenen].concat()
    }
}

pub(crate) fn layout(g: &Geraet) -> wgpu::BindGroupLayout {
    g.layout(
        "Felder",
        &[
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Uniform,
            Art::Lesen,
            Art::Uniform,
            Art::Filter,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Uniform,
            Art::Uniform,
            Art::Textur,
            Art::TexturStapel,
            Art::TexturStapel,
            Art::Uniform,
            Art::Textur,
            Art::Textur,
            Art::TexturStapel,
            Art::Textur,
            Art::TexturStapel,
            Art::Textur,
            Art::TexturStapel,
            Art::Filter,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::Textur,
            Art::TexturStapel,
            Art::Textur,
            Art::Textur,
            Art::Textur,
        ],
    )
}

impl Felder {
    #[must_use]
    pub fn neu(g: &Geraet, bucht: &Landschaft, hoehen: &Hoehen) -> Self {
        let feld = |name, n, format| Textur::feld(g, name, n, n, format);
        let grund_t = feld("Grund", BODEN_N, TextureFormat::R32Float);
        let sand_t = feld("Sand", BODEN_N, TextureFormat::R32Float);
        let feuchte = feld("Feuchte", BODEN_N, TextureFormat::Rgba16Float);
        let hindernis = feld("Hindernis", BODEN_N, TextureFormat::R32Float);
        let steinhoch = feld("Steinhöhe", BODEN_N, TextureFormat::R32Float);
        let sohle = feld("Sohle", BODEN_N, TextureFormat::Rg32Float);
        let wasser = feld("Wasser", WASSER_N, TextureFormat::Rgba32Float);
        let meer = feld("Meerwasser", WASSER_N, TextureFormat::Rgba32Float);
        let schaum = feld("Schaum", WASSER_N, TextureFormat::Rgba16Float);
        let schwebstoff = feld("Trübung", WASSER_N, TextureFormat::R32Float);
        let wasser_fern = feld("Wasser fern", FERN_N, TextureFormat::Rgba32Float);
        let schaum_fern = feld("Schaum fern", FERN_N, TextureFormat::Rgba16Float);
        // Vorerst ein Stück, vom Steilstück bis in die Lagune der Ankerbucht. Liegt dort kein
        // Süsswasser, gibt es keines.
        let bachecke = Some(BACH_ECKE).filter(|e| {
            let mitte = (*e + 0.5 * BACH_KANTE).as_dvec2();
            bucht.gelaende().suesswasser(mitte).is_some()
        });
        let bach_n = if bachecke.is_some() { BACH_N } else { 1 };
        let bach = feld("Bachwasser", bach_n, TextureFormat::Rgba32Float);
        let bachschaum = feld("Bachschaum", bach_n, TextureFormat::Rgba16Float);
        let bachneigung = feld("Bachneigung", bach_n, TextureFormat::Rgba16Float);
        let kacheln = u64::from(bach_n.div_ceil(16)).pow(2);
        let bachkacheln = g.speicher("Bachkacheln", 4 * (3 * kacheln + 1));
        let bachauftrag = g.speicher("Bachkacheln Auftrag", 128);
        let bachsohle = feld("Bachsohle", 2 * bach_n, TextureFormat::Rg32Float);
        let bachsteinhoch = feld("Bachsteinhöhe", 2 * bach_n, TextureFormat::R32Float);
        let lage = bachecke.map_or(Vec4::ZERO, |e| Vec4::new(e.x, e.y, BACH_KANTE, 0.0));
        let mut ufer_werte = ufer_abtasten(bucht);
        ufer_werte.resize(260, 0.0);
        ufer_werte.extend(lage.to_array());
        let mitte = bucht.bereich.mitte();
        let gilt = f32::from(u8::from(bucht.alte_bucht()));
        ufer_werte.extend([mitte.x, mitte.y, gilt, 1.0]);
        // Wo das Meer wandert, setzt `wasser` seine Lage selbst.
        let halb = 0.5 * GEBIET;
        ufer_werte.extend([0.0, 0.0, gilt, 0.0, -halb, -halb, halb, halb]);
        // Das Bachstück ist ganz da, siehe `bach_erscheint_schreiben`.
        ufer_werte.extend([1.0, 0.0, 0.0, 0.0]);
        let uferlinie = g.uniform::<[f32; 280]>("Uferlinie");
        g.schreiben(&uferlinie, &ufer_werte);
        let ferne_t = feld("Ferne", FERNE_N, TextureFormat::R32Float);
        let duenen = Textur::feld(
            g,
            "Dünen",
            DUENEN_N[0],
            DUENEN_N[1],
            TextureFormat::Rg32Float,
        );
        let nah_hoehe = feld("Nahfeld Höhe", NAH_N, TextureFormat::R32Float);
        let nah_feuchte = feld("Nahfeld Feuchte", NAH_N, TextureFormat::Rgba16Float);
        let nah_lage = g.uniform::<NahLage>("Nahfeld Lage");
        let koerper = g.speicher("Körper", (KOERPER_FELD * size_of::<Koerper>()) as u64);
        let eingriff = g.uniform::<Eingriff>("Eingriff");
        let gefuehrt = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Geführte Körper"),
            size: (GEFUEHRT_MAX * size_of::<Gefuehrt>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        g.eintragen("Geführte Körper", &gefuehrt);
        // Die ersten zwei Plätze schreibt der Sand auf der Karte.
        let leer = [Gefuehrt::LEER; 2]
            .into_iter()
            .chain(std::iter::repeat(Gefuehrt::ENDE));
        let anfang: Vec<_> = leer
            .take(GEFUEHRT_MAX)
            .map(|art| Gefuehrt {
                ort: Vec4::W * art,
                ..Default::default()
            })
            .collect();
        g.schreiben(&gefuehrt, &anfang);
        let rueck = |name| g.speicher(name, (GEFUEHRT_MAX * size_of::<Rueckkraft>()) as u64);
        let (rueckkraft, rueckkraft_kiesel) = (rueck("Rückkraft"), rueck("Rückkraft Kiesel"));
        let auflage = g.speicher("Auflage", AUFLAGE_BYTES);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Felder"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let ring = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Felder im Ring"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let land = hoehen.land.as_ref();
        let ringe = Ringe::neu(
            g,
            bucht.gelaende(),
            land.map(|l| &l.blatt),
            &hoehen.ringe,
            bucht
                .waldboden()
                .map_or(Vec2::ZERO, |w| w.mitte().as_vec2()),
        );
        let uferfeld = Uferfeld::neu(g, land.map(|l| &l.ufer));
        let kronen = Kronenfeld::neu(g, hoehen.kronen.as_ref());
        let landwind = crate::landwind::hochladen(g, bucht.landwind());
        let brand = Brandfeld::neu(g);
        let wiese = Wiesenfeld::neu(g);
        let pfade = Pfadfeld::neu(g);
        let merkt = if bachecke.is_some() { WASSER_N } else { 1 };
        let bachgemerkt = feld("Bach gemerkt", merkt, TextureFormat::Rgba32Float);
        let bachgemerkt_bett = feld("Bach gemerkt Bett", merkt, TextureFormat::Rg32Float);
        let bachstrom = crate::bachstrom::hochladen(g, &bucht.gelaende().bachstrom());
        let waldboden = Waldfeld::neu(g, bucht.waldboden().map(|w| &**w));
        let layout = layout(g);
        let gruppe = g.gruppe(
            "Felder",
            &layout,
            &[
                (&grund_t).into(),
                (&sand_t).into(),
                (&feuchte).into(),
                (&hindernis).into(),
                (&wasser).into(),
                (&schaum).into(),
                (&ferne_t).into(),
                (&nah_hoehe).into(),
                (&nah_feuchte).into(),
                nah_lage.as_entire_binding(),
                koerper.as_entire_binding(),
                eingriff.as_entire_binding(),
                wgpu::BindingResource::Sampler(&filter),
                (&sohle).into(),
                (&wasser_fern).into(),
                (&schaum_fern).into(),
                uferlinie.as_entire_binding(),
                gefuehrt.as_entire_binding(),
                (&duenen).into(),
                wgpu::BindingResource::TextureView(&ringe.sicht_hoehen),
                wgpu::BindingResource::TextureView(&ringe.sicht_boden),
                ringe.lage.as_entire_binding(),
                wgpu::BindingResource::TextureView(&uferfeld.karte),
                wgpu::BindingResource::TextureView(&uferfeld.art),
                wgpu::BindingResource::TextureView(&uferfeld.schutz),
                wgpu::BindingResource::TextureView(&kronen.sicht),
                wgpu::BindingResource::TextureView(&landwind),
                (&brand.nah.textur).into(),
                wgpu::BindingResource::TextureView(&waldboden.sicht),
                wgpu::BindingResource::Sampler(&ring),
                (&bach).into(),
                (&bachschaum).into(),
                (&bachsohle).into(),
                (&bachneigung).into(),
                (&schwebstoff).into(),
                (&wiese.textur).into(),
                (&pfade.0.textur).into(),
                (&bachstrom).into(),
                wgpu::BindingResource::TextureView(&ringe.sicht_loses),
                (&bachgemerkt).into(),
                (&bachgemerkt_bett).into(),
                (&brand.fern.textur).into(),
            ],
        );
        let s = Self {
            grund: grund_t,
            sand: sand_t,
            feuchte,
            hindernis,
            sohle,
            steinhoch,
            wasser,
            meer,
            schaum,
            schwebstoff,
            wasser_fern,
            schaum_fern,
            bach,
            bachschaum,
            bachneigung,
            bachkacheln,
            bachauftrag,
            bachsohle,
            bachsteinhoch,
            bachgemerkt,
            bachgemerkt_bett,
            bachecke,
            uferlinie,
            ferne: ferne_t,
            duenen,
            nah_hoehe,
            nah_feuchte,
            nah_lage,
            koerper,
            eingriff,
            gefuehrt,
            rueckkraft,
            rueckkraft_kiesel,
            auflage,
            ringe,
            uferfeld,
            kronen,
            waldboden,
            brand,
            wiese,
            pfade,
            layout,
            gruppe,
            ring,
            koerperzahl: AtomicU32::new(0),
        };
        let (boden, ferne) = hoehen.felder.split_at(2 * (BODEN_N * BODEN_N) as usize);
        let (ferne, duenen) = ferne.split_at((FERNE_N * FERNE_N) as usize);
        let (grund, sand) = boden.split_at((BODEN_N * BODEN_N) as usize);
        hochladen(g, &s.grund, grund);
        hochladen(g, &s.sand, sand);
        for feld in [&s.hindernis, &s.steinhoch] {
            hochladen(g, feld, &vec![-1000.0; (BODEN_N * BODEN_N) as usize]);
        }
        hochladen(
            g,
            &s.sohle,
            &[-1000.0, 1000.0].repeat((BODEN_N * BODEN_N) as usize),
        );
        hochladen(g, &s.ferne, ferne);
        hochladen(g, &s.duenen, duenen);
        s
    }

    /// Hinter so vielen Einträgen von [`Self::koerper`] steht kein Körper mehr. Davor dürfen
    /// Lücken sein, dort ist der Radius 0. Im Shader `koerper_zahl()`.
    #[must_use]
    pub fn koerperzahl(&self) -> u32 {
        self.koerperzahl.load(Ordering::Relaxed)
    }

    /// So viele Körper stehen ab dem nächsten Schritt da. Gehört vor alles, was gleichzeitig
    /// Schritte aufnimmt, sonst hinge vom Takt der Fäden ab, welche Zahl sie sehen.
    pub fn koerper_zaehlen(&self, zahl: u32) {
        self.koerperzahl.store(zahl, Ordering::Relaxed);
    }

    /// Ab hier im Befehlspuffer: Anteil des gerechneten Meers im Bild, seine Mitte in m und was
    /// das Bild davon zeigt, kleinstes x und z, grösstes x und z. `gilt` nennt den Anteil und wie
    /// weit seine Wellen den Strand schon genetzt haben. Siehe `meer_gilt`, `meer_genetzt`,
    /// `meermitte` und `meerrand` im Shader.
    pub fn meer_setzen(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        [gilt, genetzt]: [f32; 2],
        mitte: Vec2,
        [x0, z0, x1, z1]: [f32; 4],
    ) {
        let ab = 66 * 16 + 8;
        g.im_ablauf_schreiben(befehle, &self.uferlinie, ab, bytemuck::bytes_of(&gilt));
        let lage = [mitte.x, mitte.y, genetzt, 0.0, x0, z0, x1, z1];
        g.im_ablauf_schreiben(befehle, &self.uferlinie, 67 * 16, bytemuck::bytes_of(&lage));
    }

    /// Vielfaches des gewöhnlichen Abflusses, dem die Bäche ausserhalb des gerechneten Stücks
    /// folgen, siehe `bach_zufluss` im Shader.
    pub fn bachzufluss_schreiben(&self, g: &Geraet, befehle: &mut wgpu::CommandEncoder, x: f32) {
        let ab = 66 * 16 + 12;
        g.im_ablauf_schreiben(befehle, &self.uferlinie, ab, bytemuck::bytes_of(&x));
    }

    /// Wie weit das gerechnete Bachstück im Bild schon gilt, 0 bis 1. Erscheint es nach dem
    /// Laden oder einem Sprung, steigt der Wert langsam, sonst spränge der Pegel.
    pub fn bach_erscheint_schreiben(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        anteil: f32,
    ) {
        g.im_ablauf_schreiben(
            befehle,
            &self.uferlinie,
            69 * 16,
            bytemuck::bytes_of(&anteil),
        );
    }

    /// Das gerechnete Bachstück liegt ab hier im Befehlspuffer an der neuen Ecke.
    ///
    /// Ohne `zeigen` gilt dort noch die Landkarte, für Bild, Kiesel und Physik: Das Stück läuft
    /// erst ein, und sein Schwall risse alles mit.
    pub fn bach_versetzen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        ecke: Vec2,
        zeigen: bool,
    ) {
        self.bachecke = Some(ecke);
        // Ab dem ersten Umzug gibt es Gemerktes.
        let kante = if zeigen { BACH_KANTE } else { 0.0 };
        let lage = [ecke.x, ecke.y, kante, 1.0];
        g.im_ablauf_schreiben(befehle, &self.uferlinie, 65 * 16, bytemuck::bytes_of(&lage));
    }

    /// Schreibt [`Self::koerperzahl`] für die Shader. Nur für die Physik.
    pub fn koerperzahl_ablegen(&self, g: &Geraet, befehle: &mut wgpu::CommandEncoder) {
        let ab = ((KOERPER_FELD - 1) * size_of::<Koerper>()) as u64;
        let letzter = zahl_als_koerper(self.koerperzahl());
        g.im_ablauf_schreiben(befehle, &self.koerper, ab, bytemuck::bytes_of(&letzter));
    }

    /// Ausgangsstand der Körper, auch für Prüfungen ohne Physik.
    pub fn koerper_setzen(&self, g: &Geraet, koerper: &[Koerper]) {
        g.schreiben(&self.koerper, koerper);
        #[expect(clippy::cast_possible_truncation)]
        let zahl = koerper.len() as u32;
        let ab = ((KOERPER_FELD - 1) * size_of::<Koerper>()) as u64;
        let letzter = zahl_als_koerper(zahl);
        g.schreiben_ab(&self.koerper, ab, &[letzter]);
        self.koerperzahl.store(zahl, Ordering::Relaxed);
    }
}

#[expect(clippy::cast_precision_loss)]
fn zahl_als_koerper(zahl: u32) -> Koerper {
    Koerper {
        ort_radius: Vec4::X * zahl as f32,
        ..Default::default()
    }
}
