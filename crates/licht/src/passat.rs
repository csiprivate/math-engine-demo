//! Haufenwolken im Passat als Körper, durch die je Bildpunkt ein Strahl läuft.
//!
//! Aus derselben Dichte entstehen das Bild, der Schatten auf Land und Meer und ein
//! Rundbild, aus dem Himmelslicht und Spiegelung lesen. Verfahren und Messwerte
//! stehen in `docs/recherche/wolken.md`.

use crate::haufenfeld::{Koerper, Lage, MEHRFACH, Ordnung, sanft};
use crate::haufenform;
use crate::haufenkachel::{self, Lebend, aufreihen, im_bild, im_rund};
use crate::werk::{HALB, Kern, Werk, Zugriff, blick, kacheln};
use bytemuck::{Pod, Zeroable};
use glam::{I64Vec2, Mat4, UVec2, Vec2, Vec3};
use grafik::{Art, Geraet, textur::Textur, wgpu};
use kern::nebenbei::Reihe;
use szene::{Bildziele, Szene, licht::WOLKENSCHATTEN_N};
use wgpu::TextureFormat as F;

/// Lichtfeld je Form und Vierteldrehung, sie liegen entlang z hintereinander. Es sind
/// gleich viele wie [`TEILE`], je Bild kommt eines dran.
const LICHT: [u32; 3] = [48, 24, 48];
/// Schatten und Rundbild entstehen in so vielen Teilen. Wie in `passat.wgsl`.
pub(crate) const TEILE: u32 = 32;
const _: () = assert!(haufenform::FORMEN * 4 == TEILE as usize);
/// Fenster um das Auge aus so vielen Zellen von 1 km. Wie in `passat.wgsl`.
const ZELLEN: usize = 128;
/// Kante der Schattenkarte in m, danach beginnt sie von vorn.
const KACHEL: f32 = 16_384.0;
/// So weit reichen die Körper darin in m, samt Vorrat bis zum nächsten Fenster.
const UMKREIS: f32 = 62_500.0;
/// Nach so vielen km Weg entsteht im Hintergrund das nächste Fenster.
const VORRAT: i64 = 2;
/// Zwischen diesen Entfernungen in m gehen die Wolken ins ferne Rundbild über.
const FERN_AB: [f32; 2] = [16_000.0, 19_000.0];
/// Zeilen des fernen Rundbilds. Wie in `passat.wgsl`.
const FERN_ZEILEN: u32 = 64;
/// Schattenfläche bei gewöhnlicher Menge, gemessen mit `deckung_messen` in
/// `tests/licht.rs`. Lichte Ränder und vergehende Wolken zählen darin nicht. Auf den Karten
/// neben den Satellitenbildern sind es samt ihnen 5 bis 8 %.
const GEWOEHNLICH: f32 = 0.032;

/// Zustand der Haufenwolken über dem ganzen Blatt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haufen {
    /// Anteil der Fläche unter dichten Wolken, 0..1, bei hoher Sonne im Schatten. Ein
    /// gewöhnlicher Passattag hat rund 0,04. Schräg gesehen wirkt es viel mehr. Ab 0,1
    /// kommt eine geschlossene Decke dazu.
    pub bedeckung: f32,
    /// Unterseite in m, für alle gleich.
    pub basis: f32,
    /// Oberkante der höchsten in m.
    pub decke: f32,
    /// Wie die Wolken sich verteilen.
    pub ordnung: Ordnung,
    /// Weg der Luft in m seit Beginn der Welt.
    pub weg: [f64; 2],
    /// Läuft in rund 20 Minuten einmal von 0 bis 1.
    pub wandel: f32,
    /// Neigung aller Wolken: m zur Seite je m Höhe, entlang x und z. Ab 0,25 ragen
    /// hohe Türme über ihre Zelle hinaus.
    pub neigung: [f32; 2],
}

impl Default for Haufen {
    fn default() -> Self {
        Self {
            bedeckung: 0.037,
            basis: 600.0,
            decke: 1700.0,
            ordnung: Ordnung::STRASSEN,
            weg: [0.0; 2],
            wandel: 0.0,
            // Mit dem Nordostpassat.
            neigung: [-0.09, 0.18],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Werte {
    lage: [f32; 4],
    weg: [f32; 4],
    lauf: [u32; 4],
    neigung: [f32; 4],
    feld: [f32; 4],
}

/// Körper in den Zellen rund um das Auge, wie `feld` in `passat.wgsl`.
struct Fenster {
    /// Ecke am Wolkenort in km.
    ecke: I64Vec2,
    ordnung: Ordnung,
    wind: Vec2,
    menge: f32,
    daten: Vec<[u32; 4]>,
    /// Alle Körper von innen nach aussen, Orte ab der Ecke.
    koerper: Vec<Koerper>,
}

/// Teile, die an der Bildgrösse hängen.
struct Bild {
    groesse: [u32; 2],
    neu: Textur,
    verlauf: [Textur; 2],
}

pub struct Passat {
    werte: wgpu::Buffer,
    /// Werte je Teil, der in diesem Bild an der Reihe ist.
    teile: wgpu::Buffer,
    rundum: wgpu::Sampler,
    /// Zellen und Körper des Fensters. Wächst mit dem Bedarf.
    feld: wgpu::Buffer,
    fenster: Option<Fenster>,
    /// Das nächste Fenster entsteht nebenher.
    kommt: Option<Reihe<Fenster>>,
    licht: Kern,
    /// Bindungen von Licht, Schatten und Rundbild, neu nach jedem Wachsen.
    gruppen: Option<[wgpu::BindGroup; 4]>,
    schatten: Kern,
    /// Schattenkarte des letzten Bilds, für das weiche Nachziehen am Auge.
    schatten_alt: Textur,
    rund: Kern,
    rundbild: wgpu::TextureView,
    fern: Kern,
    /// Wolken ab [`FERN_AB`] rund um das Auge.
    fernbild: Textur,
    /// Arbeitsgruppen für einen Teil des Rundbilds.
    rund_mass: [u32; 3],
    strahlen: Kern,
    glaetten: Kern,
    einsetzen: Kern,
    formen: wgpu::TextureView,
    rand: wgpu::TextureView,
    raumlicht: wgpu::TextureView,
    bild: Option<Bild>,
    vorher: Option<Haufen>,
    /// So viele Bilder zieht der Schatten am Auge noch nach.
    zieht_nach: u32,
    /// Ort des Auges und Abbildung in diesem Bild.
    pub(crate) auge: Vec3,
    pub(crate) sicht: Mat4,
    /// Körper in Kacheln, für das Bild und das Rundbild. Wachsen mit dem Bedarf.
    listen: [wgpu::Buffer; 3],
    /// Lebende Körper dieses Bilds bis [`FERN_AB`].
    lebend: Vec<Lebend>,
    nr: u32,
}

fn raum(g: &Geraet, name: &str, [b, h, t]: [u32; 3], format: F) -> wgpu::Texture {
    use wgpu::TextureUsages as V;
    g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size: wgpu::Extent3d {
            width: b,
            height: h,
            depth_or_array_layers: t,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format,
        usage: V::STORAGE_BINDING | V::TEXTURE_BINDING | V::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Raumtextur mit fertigem Inhalt.
fn geladen(g: &Geraet, name: &str, mass: [u32; 3], format: F, bytes: &[u8]) -> wgpu::TextureView {
    let t = raum(g, name, mass, format);
    let [_, h, tief] = mass;
    #[expect(clippy::cast_possible_truncation)]
    let zeile = bytes.len() as u32 / h / tief;
    g.textur_schreiben(
        t.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(zeile),
            rows_per_image: Some(h),
        },
        t.size(),
    );
    t.create_view(&Default::default())
}

fn mass3(zahl: [usize; 3]) -> [u32; 3] {
    zahl.map(|n| u32::try_from(n).unwrap_or(1))
}

/// Dicke der geschlossenen Decke, bei der sie mit den Haufen zusammen so viel bedeckt wie
/// verlangt. Gemessen an der Schattenkarte, Mittel aus 60 Orten (`deckung_messen` in
/// `tests/licht.rs`).
fn decke(bedeckung: f32) -> f32 {
    /// Bedeckung und Dicke. Bis zur ersten Zeile genügen die Haufen.
    const STUFEN: [[f32; 2]; 8] = [
        [0.10, 0.0],
        [0.12, 0.26],
        [0.155, 0.316],
        [0.28, 0.398],
        [0.465, 0.46],
        [0.75, 0.524],
        [0.87, 0.561],
        [1.0, 1.0],
    ];
    let b = bedeckung.clamp(STUFEN[0][0], 1.0);
    let nach = STUFEN.partition_point(|s| s[0] < b).max(1);
    let [[b0, d0], [b1, d1]] = [STUFEN[nach - 1], STUFEN[nach]];
    d0 + (d1 - d0) * (b - b0) / (b1 - b0)
}

impl Fenster {
    /// Würfelt die Körper rund um die Zelle `mitte` und reiht sie nach Zellen.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn neu(mitte: I64Vec2, ordnung: Ordnung, wind: Vec2, menge: f32) -> Self {
        let halb = ZELLEN as i64 / 2;
        let ecke = mitte - halb;
        let lage = Lage {
            km: mitte,
            rest: Vec2::splat(500.0),
        };
        let versatz = halb as f32 * 1000.0 + 500.0;
        let mut zellen = vec![Vec::new(); ZELLEN * ZELLEN];
        let mut koerper = ordnung.koerper(lage, UMKREIS, wind, menge);
        koerper.sort_by(|a, b| a.ort.length_squared().total_cmp(&b.ort.length_squared()));
        for k in &mut koerper {
            k.ort += versatz;
            let ort = k.ort;
            // Geneigt ragt der Kasten etwas weiter.
            let weit = k.kante * 0.6;
            let von = ((ort - weit) / 1000.0)
                .floor()
                .max(Vec2::ZERO)
                .as_usizevec2();
            let bis = ((ort + weit) / 1000.0).floor().as_ivec2();
            let bis = bis.min(glam::IVec2::splat(ZELLEN as i32 - 1));
            let wert: [f32; 4] = [
                ort.x,
                ort.y,
                k.kante.floor() + 0.99 * (k.rang / 4.0).min(0.999),
                f32::from(k.form) + haufenform::FORMEN as f32 * f32::from(k.viertel) + 0.99 * k.los,
            ];
            for z in von.y as i32..=bis.y {
                for x in von.x as i32..=bis.x {
                    zellen[z as usize * ZELLEN + x as usize].push(wert);
                }
            }
        }
        let kopf = ZELLEN * ZELLEN / 4;
        let mut daten = vec![[0_u32; 4]; kopf];
        for (nr, zelle) in zellen.into_iter().enumerate() {
            let zahl = zelle.len().min(1023);
            daten[nr / 4][nr % 4] = (daten.len() << 10 | zahl) as u32;
            daten.extend(zelle[..zahl].iter().map(|k| k.map(f32::to_bits)));
        }
        Self {
            ecke,
            ordnung,
            wind,
            menge,
            daten,
            koerper,
        }
    }
}

/// Die Hälfte mehr als nötig, in ganzen u32. Andere Grössen lassen sich nicht binden.
fn mit_vorrat(bytes: u64) -> u64 {
    (bytes + bytes / 2).next_multiple_of(4)
}

fn feld_puffer(g: &Geraet, plaetze: usize) -> wgpu::Buffer {
    g.speicher("Wolken", (plaetze * size_of::<[u32; 4]>()) as u64)
}

/// Ab dieser Änderung der Bedeckung je Bild zieht der Schatten am Auge sofort nach. Das
/// gewöhnliche Wetter ändert sich langsamer.
const WECHSELT: f32 = 1e-4;
/// Anteil des neuen Schattens je Bild am Auge. Zieht eine Wolke im Zeitraffer vor die
/// Sonne, geht das Licht in rund einer halben Sekunde statt in einem Bild.
const NACHZIEHEN: f32 = 0.1;
/// Bilder, bis davon nichts mehr zu sehen ist.
const NACHZUG: u32 = 60;

/// Namen der drei Listen von Körpern in Kacheln.
const LISTEN: [&str; 3] = ["Wolken im Bild", "Wolken rundum", "Ferne Wolken"];

/// Kopiert einen Streifen der Schattenkarte für das nächste Bild.
fn streifen_merken(
    b: &mut wgpu::CommandEncoder,
    von: &wgpu::Texture,
    nach: &wgpu::Texture,
    zeile: u32,
) {
    let ab = |textur| wgpu::TexelCopyTextureInfo {
        texture: textur,
        mip_level: 0,
        origin: wgpu::Origin3d {
            x: 0,
            y: zeile,
            z: 0,
        },
        aspect: wgpu::TextureAspect::All,
    };
    let mass = wgpu::Extent3d {
        width: WOLKENSCHATTEN_N,
        height: WOLKENSCHATTEN_N / TEILE,
        depth_or_array_layers: 1,
    };
    b.copy_texture_to_texture(ab(von), ab(nach), mass);
}

/// Die drei Streifen der Schattenkarte rund um das Auge, das bei `z` m im Muster steht.
fn streifen_am_auge(z: f64) -> [u32; 3] {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let mitte = (auf_kachel(z) / (KACHEL / TEILE as f32)) as u32;
    [TEILE - 1, 0, 1].map(|k| (mitte + k) % TEILE)
}

/// Rest auf der Kachel des Schattens und der Decke.
pub(crate) fn auf_kachel(m: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation)]
    let r = m.rem_euclid(f64::from(KACHEL)) as f32;
    r
}

impl Passat {
    pub(crate) fn neu(g: &Geraet, w: &Werk, s: &Szene, rundbild: &Textur) -> Self {
        let m = w.modul(
            g,
            "Passatwolken",
            &[include_str!("sicht.wgsl"), include_str!("passat.wgsl")],
        );
        let [x, y, z] = haufenform::FORM;
        let formen = geladen(
            g,
            "Wolkenformen",
            mass3([x, y, z * haufenform::FORMEN]),
            F::R8Unorm,
            &haufenform::formen(),
        );
        let rand = geladen(
            g,
            "Wolkenrand",
            mass3([haufenform::RAND; 3]),
            F::Rg8Unorm,
            haufenform::rand().as_flattened(),
        );
        let [x, y, z] = LICHT;
        let raumlicht =
            raum(g, "Wolkenlicht", [x, y, z * TEILE], F::R8Unorm).create_view(&Default::default());
        let feld = feld_puffer(g, 1 << 16);
        let werte = g.uniform::<Werte>("Passat");
        let linear = wgpu::FilterMode::Linear;
        let rundum = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Rundum"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: linear,
            min_filter: linear,
            ..Default::default()
        });
        let kern = |name, zugriff, arten: &[Art]| Kern::neu(g, w, s, &m, name, zugriff, arten);
        let dichte = [
            Art::Uniform,
            Art::TexturRaum,
            Art::TexturRaum,
            Art::Filter,
            Art::Lesen,
        ];
        let mit = |mehr: &[Art]| [&dichte[..], mehr].concat();
        let licht = kern(
            "licht_rechnen",
            Zugriff::Eigen,
            &mit(&[Art::FeldRaum(F::R8Unorm)]),
        );
        let schatten = kern(
            "schatten_rechnen",
            Zugriff::Eigen,
            &mit(&[Art::Feld(F::R8Unorm), Art::Textur]),
        );
        let rund = kern(
            "rund_rechnen",
            Zugriff::Alles,
            &mit(&[Art::TexturRaum, Art::Feld(HALB), Art::Textur]),
        );
        let fern = kern(
            "fern_rechnen",
            Zugriff::Eigen,
            &mit(&[Art::TexturRaum, Art::Feld(F::Rgba8Unorm)]),
        );
        let rund_groesse = rundbild.textur.size();
        Self {
            strahlen: kern(
                "strahlen",
                Zugriff::Eigen,
                &mit(&[
                    Art::TexturRaum,
                    Art::Tiefe,
                    Art::Feld(F::Rgba8Unorm),
                    Art::Textur,
                ]),
            ),
            glaetten: kern(
                "glaetten",
                Zugriff::Alles,
                &[
                    Art::Uniform,
                    Art::Textur,
                    Art::Textur,
                    Art::Feld(F::Rgba8Unorm),
                ],
            ),
            einsetzen: kern(
                "einsetzen",
                Zugriff::Alles,
                &[
                    Art::Uniform,
                    Art::Textur,
                    Art::Tiefe,
                    Art::FeldBeides(HALB),
                    Art::Textur,
                ],
            ),
            feld,
            fenster: None,
            kommt: None,
            werte,
            teile: g.speicher("Passat Teile", u64::from(TEILE) * size_of::<Werte>() as u64),
            rundum,
            licht,
            gruppen: None,
            schatten,
            schatten_alt: Textur::neu(
                g,
                "Wolkenschatten zuvor",
                [WOLKENSCHATTEN_N, WOLKENSCHATTEN_N, 1],
                F::R8Unorm,
                wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            ),
            rund,
            rundbild: rundbild.textur.create_view(&Default::default()),
            fern,
            fernbild: Textur::feld(
                g,
                "Ferne Haufenwolken",
                rund_groesse.width,
                FERN_ZEILEN,
                F::Rgba8Unorm,
            ),
            rund_mass: kacheln([rund_groesse.width / TEILE, rund_groesse.height]),
            formen,
            rand,
            raumlicht,
            bild: None,
            vorher: None,
            zieht_nach: 0,
            auge: Vec3::ZERO,
            sicht: Mat4::IDENTITY,
            listen: LISTEN.map(|n| g.speicher(n, 1 << 20)),
            lebend: Vec::new(),
            nr: 0,
        }
    }

    /// Bytes aller eigenen Texturen bei dieser Bildgrösse.
    #[must_use]
    pub fn speicher(groesse: [u32; 2]) -> u64 {
        let raum = |m: [u32; 3]| m.iter().map(|n| u64::from(*n)).product::<u64>();
        let [b, h] = groesse.map(|n| u64::from(n.div_ceil(4)));
        let formen = haufenform::FORMEN as u64;
        raum(mass3(haufenform::FORM)) * formen
            + raum(mass3([haufenform::RAND; 3])) * 2
            + raum(LICHT) * u64::from(TEILE)
            + u64::from(WOLKENSCHATTEN_N).pow(2)
            + u64::from(4096 * FERN_ZEILEN * 4)
            // Zellen und rund 60 000 Einträge an einem vollen Tag.
            + (1 << 20)
            + b * h * 4
            + 2 * (4 * b * h) * 4
    }

    /// Die nächsten Wolken beginnen neu, statt an die letzten anzuschliessen.
    pub(crate) fn vergessen(&mut self) {
        self.vorher = None;
    }

    /// Erneuert Licht in den Formen, Schatten und Rundbild, nach einem Schnitt
    /// mit [`TEILE`] ganz, sonst reihum so viele Teile je Bild. Gehört hinter das Himmelslicht dieses Bilds.
    pub(crate) fn vorbereiten(
        &mut self,
        g: &Geraet,
        w: &mut Werk,
        s: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        haufen: &Haufen,
        teile: u32,
    ) {
        let vorher = self.vorher.replace(*haufen);
        let ganz = teile >= TEILE || vorher.is_none();
        let vorher = vorher.unwrap_or(*haufen);
        self.nr = self.nr.wrapping_add(1);
        let menge = (haufen.bedeckung / GEWOEHNLICH).min(MEHRFACH);
        let ecke = self.fenster_fuehren(g, haufen, menge);
        // Das Auge zählt im Shader ab der Ecke des Fensters.
        let ab = ecke.as_dvec2() * 1000.0;
        #[expect(clippy::cast_possible_truncation)]
        let werte = |(teil, anteil): (u32, f32)| Werte {
            lage: [
                decke(haufen.bedeckung),
                haufen.basis,
                // Die Formen sind für 1100 m zwischen Unterseite und Decke gebaut.
                ((haufen.decke - haufen.basis) / 1100.0).clamp(0.5, 2.0),
                haufen.bedeckung,
            ],
            weg: [
                (haufen.weg[0] + ab.x) as f32,
                (haufen.weg[1] + ab.y) as f32,
                (haufen.weg[0] - vorher.weg[0]) as f32,
                (haufen.weg[1] - vorher.weg[1]) as f32,
            ],
            lauf: [self.nr, teil, teil, teil * (WOLKENSCHATTEN_N / TEILE)],
            neigung: [haufen.neigung[0], haufen.neigung[1], anteil, 0.0],
            feld: [menge, haufen.wandel, auf_kachel(ab.x), auf_kachel(ab.y)],
        };
        // Schatten und Rundbild wechseln sich ab. So erneuert sich beides in rund einer
        // Sekunde, in der die Wolken acht Meter ziehen.
        let ab = self.nr / 2 * teile % TEILE;
        let spalten = if ganz { 0..TEILE } else { ab..ab + teile };
        // Jeder Teil braucht eigene Werte im selben Auftrag.
        let reihum = u64::from(spalten.end - spalten.start);
        // Verstellt jemand Wolken oder Sonne, wechselte der Schatten um das Auge sonst nur
        // alle 16 bis 64 Bilder, die Sonne ginge in Rucken weg.
        let wechselt = teile > 1 || (haufen.bedeckung - vorher.bedeckung).abs() > WECHSELT;
        self.zieht_nach = if ganz {
            0
        } else if wechselt {
            NACHZUG
        } else {
            self.zieht_nach.saturating_sub(1)
        };
        let nah = if self.zieht_nach > 0 {
            streifen_am_auge(f64::from(self.auge.z) - haufen.weg[1]).to_vec()
        } else {
            Vec::new()
        };
        // Reihum entsteht ein Streifen ganz neu. Die am Auge überspringt das, solange sie
        // nachziehen.
        let reihe = (spalten.clone()).map(|k| (k, if nah.contains(&k) { 0.0 } else { 1.0 }));
        let alle: Vec<Werte> = reihe
            .chain(nah.iter().map(|&k| (k, NACHZIEHEN)))
            .map(werte)
            .collect();
        g.schreiben(&self.teile, &alle);
        self.lebend = self.beleben(haufen, menge, None);
        if ganz || self.nr.is_multiple_of(2) {
            self.rund_reihen(g, &spalten);
        }
        if ganz || !self.nr.is_multiple_of(2) {
            self.fern_reihen(g, haufen, menge, &spalten);
        }
        if self.gruppen.is_none() {
            self.gruppen = Some(self.gruppen_neu(g, w, s));
        }
        let Some([licht, schatten, rund, fern]) = &self.gruppen else {
            return;
        };
        let laeufe = [
            (
                &self.licht,
                licht,
                [LICHT[0] / 8, LICHT[1] / 8, LICHT[2] / 4],
            ),
            (
                &self.schatten,
                schatten,
                kacheln([WOLKENSCHATTEN_N, WOLKENSCHATTEN_N / TEILE]),
            ),
            // Vor dem Rundbild, denn dieses liest es.
            (&self.fern, fern, [self.rund_mass[0], FERN_ZEILEN / 8, 1]),
            (&self.rund, rund, self.rund_mass),
        ];
        w.abschnitt(befehle, "wolken_reihum", |w, b| {
            // Jede Rechnung liest das Ergebnis der vorigen, darum aussen die Rechnungen.
            for (nr, (kern, gruppe, mass)) in laeufe.into_iter().enumerate() {
                let dran = ganz || (nr == 3) == self.nr.is_multiple_of(2);
                let ab = if dran { 0 } else { reihum };
                let bis = if nr == 1 { alle.len() as u64 } else { reihum };
                for i in ab..bis {
                    let lang = size_of::<Werte>() as u64;
                    b.copy_buffer_to_buffer(&self.teile, i * lang, &self.werte, 0, lang);
                    kern.laufen(w, s, b, gruppe, mass);
                    if nr == 1 {
                        let zeile = alle[usize::try_from(i).unwrap_or(0)].lauf[3];
                        streifen_merken(
                            b,
                            &s.licht.wolken.textur,
                            &self.schatten_alt.textur,
                            zeile,
                        );
                    }
                }
            }
        });
    }

    /// Welche Körper gerade leben, wie gross sie sind und wo sie gegenüber dem Auge stehen:
    /// die nahen, oder die fernen in einem Ausschnitt rundum, gegeben als Richtung seiner
    /// Mitte und Kosinus seiner halben Breite.
    fn beleben(&self, haufen: &Haufen, menge: f32, fern: Option<(Vec2, f32)>) -> Vec<Lebend> {
        let Some(fenster) = &self.fenster else {
            return Vec::new();
        };
        let ab = fenster.ecke.as_dvec2() * 1000.0;
        #[expect(clippy::cast_possible_truncation)]
        let auge = Vec2::new(
            (f64::from(self.auge.x) - haufen.weg[0] - ab.x) as f32,
            (f64::from(self.auge.z) - haufen.weg[1] - ab.y) as f32,
        );
        let streckung = ((haufen.decke - haufen.basis) / 1100.0).clamp(0.5, 2.0);
        #[expect(clippy::cast_precision_loss)]
        let mitte = Vec2::splat(ZELLEN as f32 * 500.0 + 500.0);
        // Von innen nach aussen sortiert. Das Auge steht nicht genau in der Mitte.
        let bis = FERN_AB[1] + auge.distance(mitte);
        let grenze = fenster
            .koerper
            .partition_point(|k| k.ort.distance_squared(mitte) < bis * bis);
        let alle = if fern.is_some() {
            &fenster.koerper[..]
        } else {
            &fenster.koerper[..grenze]
        };
        let bringen = |k: &Koerper| {
            let ort = k.ort - auge;
            let weit = ort.length();
            if let Some((richtung, kosinus)) = fern
                && (weit < FERN_AB[0] || ort.dot(richtung) < kosinus * weit)
            {
                return None;
            }
            // Wie `kasten_bei` in `passat.wgsl`, dort für den Schatten.
            let alter = (k.los + haufen.wandel * if k.kante < 500.0 { 2.0 } else { 1.0 }).fract();
            let leben = sanft(0.0, 0.10, alter)
                * (1.0 - sanft(0.90, 1.0, alter))
                * sanft(0.0, 0.15, menge - k.rang);
            // Im Übergang stehen sie halb hier und halb dort.
            let drueben = sanft(FERN_AB[0], FERN_AB[1], weit);
            let sichtbar = leben
                * if fern.is_some() {
                    drueben
                } else {
                    1.0 - drueben
                };
            #[expect(clippy::cast_precision_loss)]
            (sichtbar > 0.01).then(|| Lebend {
                ort: Vec3::new(ort.x, haufen.basis - self.auge.y, ort.y),
                mass: k.kante * (0.55 + 0.45 * leben) / haufenform::GROSS,
                hoch: streckung * (0.62 + 0.38 * (k.los * 57.0).fract()),
                nummer: f32::from(k.form) + haufenform::FORMEN as f32 * f32::from(k.viertel),
                leben: sichtbar,
            })
        };
        alle.iter().filter_map(bringen).collect()
    }

    /// Reiht die Körper für die Spalten des Rundbilds, die in diesem Bild dran sind.
    fn rund_reihen(&mut self, g: &Geraet, teile: &std::ops::Range<u32>) {
        let groesse = self.rundbild.texture().size();
        let strahlen = UVec2::new(groesse.width, groesse.height);
        let raster = strahlen / haufenkachel::KACHEL;
        let je = raster.x / TEILE;
        let koerper: Vec<_> = self
            .lebend
            .iter()
            .filter_map(|k| k.verblasst(0.0025))
            .map(|k| (k, im_rund(&k, strahlen)))
            .collect();
        let liste = aufreihen(&koerper, raster, teile.start * je..teile.end * je);
        self.liste_schreiben(g, 1, &liste);
    }

    /// Dasselbe für die fernen Körper im untersten Streifen.
    fn fern_reihen(
        &mut self,
        g: &Geraet,
        haufen: &Haufen,
        menge: f32,
        teile: &std::ops::Range<u32>,
    ) {
        let strahlen = UVec2::new(self.fernbild.textur.size().width, FERN_ZEILEN);
        let raster = strahlen / haufenkachel::KACHEL;
        let je = raster.x / TEILE;
        #[expect(clippy::cast_precision_loss)]
        let [von, bis] = [teile.start, teile.end].map(|t| t as f32 / TEILE as f32);
        let mitte = ((von + bis) * 0.5 - 0.5) * std::f32::consts::TAU;
        // Etwas breiter, weil Körper über den Rand ragen: 1,5 km in 16 km Entfernung.
        let halb = (bis - von) * std::f32::consts::PI + 0.1;
        let kosinus = if halb >= std::f32::consts::PI {
            -1.1
        } else {
            halb.cos()
        };
        let richtung = Vec2::new(mitte.sin(), -mitte.cos());
        // Das Rundbild zählt seine Zeilen über die ganze Halbkugel.
        let ganz = UVec2::new(strahlen.x, self.rundbild.texture().size().height);
        let letzte = raster.y.cast_signed() - 1;
        let koerper: Vec<_> = self
            .beleben(haufen, menge, Some((richtung, kosinus)))
            .into_iter()
            .filter_map(|k| k.verblasst(0.0018))
            .filter_map(|k| {
                let [von, bis] = im_rund(&k, ganz);
                let bis = glam::IVec2::new(bis.x, bis.y.min(letzte));
                (von.y <= letzte).then_some((k, [von, bis]))
            })
            .collect();
        let liste = aufreihen(&koerper, raster, teile.start * je..teile.end * je);
        self.liste_schreiben(g, 2, &liste);
    }

    fn liste_schreiben(&mut self, g: &Geraet, nr: usize, liste: &[u32]) {
        let platz = size_of_val(liste) as u64;
        if self.listen[nr].size() < platz {
            self.listen[nr] = g.speicher(LISTEN[nr], mit_vorrat(platz));
            self.gruppen = None;
        }
        g.schreiben(&self.listen[nr], liste);
    }

    fn gruppen_neu(&self, g: &Geraet, w: &Werk, s: &Szene) -> [wgpu::BindGroup; 4] {
        let mit = |kern: &Kern, koerper: &wgpu::Buffer, mehr: &[wgpu::BindingResource<'_>]| {
            let mut teile = vec![
                self.werte.as_entire_binding(),
                blick(&self.formen),
                blick(&self.rand),
                wgpu::BindingResource::Sampler(&self.rundum),
                koerper.as_entire_binding(),
            ];
            teile.extend_from_slice(mehr);
            kern.gruppe(g, w, &teile)
        };
        [
            mit(&self.licht, &self.feld, &[blick(&self.raumlicht)]),
            mit(
                &self.schatten,
                &self.feld,
                &[(&s.licht.wolken).into(), (&self.schatten_alt).into()],
            ),
            mit(
                &self.rund,
                &self.listen[1],
                &[
                    blick(&self.raumlicht),
                    blick(&self.rundbild),
                    (&self.fernbild).into(),
                ],
            ),
            mit(
                &self.fern,
                &self.listen[2],
                &[blick(&self.raumlicht), (&self.fernbild).into()],
            ),
        ]
    }

    /// Hält das Fenster rund um das Auge und gibt seine Ecke in km.
    fn fenster_fuehren(&mut self, g: &Geraet, haufen: &Haufen, menge: f32) -> I64Vec2 {
        let lage = Lage::neu(
            f64::from(self.auge.x) - haufen.weg[0],
            f64::from(self.auge.z) - haufen.weg[1],
        );
        let mitte = lage.km;
        let wind = Vec2::from(haufen.neigung).normalize_or(Vec2::Y);
        // Etwas auf Vorrat, damit eine langsam wachsende Menge nicht dauernd neu würfelt.
        let bauen = (menge * 1.15).min(MEHRFACH);
        let ordnung = haufen.ordnung;
        let passt = |f: &Fenster, weit: i64| {
            let ab = (f.ecke + ZELLEN as i64 / 2 - mitte).abs();
            f.ordnung == ordnung && f.wind == wind && menge <= f.menge && ab.max_element() < weit
        };
        let neu = self.kommt.take_if(|k| k.fertig());
        let neu = neu.and_then(|k| k.nehmen().pop());
        // Steht das alte Fenster weit daneben, etwa nach einem Schnitt, wartet das Bild rund
        // 30 ms. Springt nur die Sonne, bleiben die Wolken, wo sie sind.
        let geht = |f: &Option<Fenster>| f.as_ref().is_some_and(|f| passt(f, 2 * VORRAT));
        let neu = if geht(&neu) || geht(&self.fenster) {
            neu
        } else {
            Some(Fenster::neu(mitte, ordnung, wind, bauen))
        };
        if let Some(neu) = neu {
            let platz = size_of_val(neu.daten.as_slice()) as u64;
            if self.feld.size() < platz {
                self.feld = feld_puffer(g, neu.daten.len() * 3 / 2);
                self.gruppen = None;
            }
            g.schreiben(&self.feld, &neu.daten);
            self.fenster = Some(neu);
        }
        if self.kommt.is_none() && !self.fenster.as_ref().is_some_and(|f| passt(f, VORRAT)) {
            self.kommt = Some(Reihe::starten(1, 1, 1, move |_| {
                Fenster::neu(mitte, ordnung, wind, bauen)
            }));
        }
        self.fenster.as_ref().map_or(mitte, |f| f.ecke)
    }

    /// Setzt die Wolken vor den Himmel in `ziele.hell`.
    pub(crate) fn zeichnen(
        &mut self,
        g: &Geraet,
        w: &mut Werk,
        s: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        luftschein: &wgpu::TextureView,
        ziele: &Bildziele,
    ) {
        let groesse = ziele.groesse.map(|n| n.div_ceil(4));
        if self.bild.as_ref().is_none_or(|b| b.groesse != groesse) {
            let feld =
                |name, n| Textur::feld(g, name, groesse[0] * n, groesse[1] * n, F::Rgba8Unorm);
            self.bild = Some(Bild {
                groesse,
                neu: feld("Wolkenstrahlen", 1),
                verlauf: [feld("Wolken A", 2), feld("Wolken B", 2)],
            });
        }
        let strahlen = UVec2::from(groesse);
        let sicht = self.sicht;
        // Winkel zwischen zwei Strahlen in der Bildmitte.
        let strahl = 2.0 / (sicht.row(1).truncate().length() * strahlen.as_vec2().y);
        let koerper: Vec<_> = self
            .lebend
            .iter()
            .filter_map(|k| Some((k.verblasst(strahl)?, im_bild(k, sicht, strahlen)?)))
            .collect();
        let raster = haufenkachel::raster(strahlen);
        let liste = aufreihen(&koerper, raster, 0..raster.x);
        self.liste_schreiben(g, 0, &liste);
        let Some(bild) = &self.bild else { return };
        let [jetzt, alt] = if self.nr.is_multiple_of(2) {
            [&bild.verlauf[0], &bild.verlauf[1]]
        } else {
            [&bild.verlauf[1], &bild.verlauf[0]]
        };
        let uniform = || self.werte.as_entire_binding();
        let gruppe = self.strahlen.gruppe(
            g,
            w,
            &[
                uniform(),
                blick(&self.formen),
                blick(&self.rand),
                wgpu::BindingResource::Sampler(&self.rundum),
                self.listen[0].as_entire_binding(),
                blick(&self.raumlicht),
                (&ziele.puffer.tiefe).into(),
                (&bild.neu).into(),
                (&self.fernbild).into(),
            ],
        );
        w.abschnitt(befehle, "wolken_strahlen", |w, b| {
            self.strahlen.laufen(w, s, b, &gruppe, kacheln(groesse));
        });
        let gruppe = self.glaetten.gruppe(
            g,
            w,
            &[uniform(), (&bild.neu).into(), alt.into(), jetzt.into()],
        );
        w.abschnitt(befehle, "wolken_glaetten", |w, b| {
            self.glaetten
                .laufen(w, s, b, &gruppe, kacheln(groesse.map(|n| n * 2)));
        });
        let gruppe = self.einsetzen.gruppe(
            g,
            w,
            &[
                uniform(),
                jetzt.into(),
                (&ziele.puffer.tiefe).into(),
                (&ziele.hell).into(),
                blick(luftschein),
            ],
        );
        w.abschnitt(befehle, "wolken_einsetzen", |w, b| {
            self.einsetzen
                .laufen(w, s, b, &gruppe, kacheln(ziele.groesse));
        });
    }
}
