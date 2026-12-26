//! Feld mit 32 mm: Feuchte, Verdichtung und Abtrag ausserhalb des Nahfelds.

use crate::{
    abtrag::{Abtrag, Boden},
    rechnen::{Kern, gruppen},
};
use glam::{IVec2, UVec2, Vec4};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use std::sync::{Mutex, PoisonError};
use szene::{
    Landschaft, Szene,
    bereich::{Bereich, Streifen, Umzug},
    felder::{BODEN_N, KOERPER_FELD},
};

const KACHELN: u32 = BODEN_N / 8;
/// Kacheln je Kante in [`Grob::eigen`].
pub const EIGEN_N: u32 = BODEN_N / 32;

pub struct Grob {
    /// Oberfläche aus Untergrund und Sand in m.
    pub flaeche: Textur,
    /// Deckkraft von Windrippeln, Wellenrippeln, Spuren und Grus.
    pub zone: Textur,
    pub korn: wgpu::Buffer,
    pub nass: wgpu::Buffer,
    /// Höhe der unberührten Oberfläche in m.
    pub ruhe: wgpu::Buffer,
    /// Anteil Erde, Humus, Eisen und Laub der Bodenart, für das Bild.
    pub erde: Textur,
    /// Anteil dunkler Sand, Krümelgrösse in 2 cm, Lage zu Bach oder Lagune und Nähe zum
    /// Meer, siehe `sandart_bei` in erde_bild.wgsl.
    pub sandart: Textur,
    /// Anteil Fels im festen Grund, auch unter Losem. Die übrigen Kanäle sind frei.
    pub fels: Textur,
    /// Je Platz, ob dort Fels vorkommt.
    felsplaetze: Mutex<Vec<bool>>,
    /// Anteil Erde, Humus, Feuchte ohne Regen und Laub, das wirklich liegt, zum Rechnen.
    pub grund: Textur,
    pub hat_erde: bool,
    /// Nicht das ganze Gebiet ist reine Erde.
    pub hat_sand: bool,
    /// Ein Teil liegt nahe am Meer.
    pub hat_meer: bool,
    /// Umgegrabene Erde, siehe `misch_packen` in `zone.wgsl`.
    pub misch: wgpu::Buffer,
    /// Je Kachel aus 32 x 32 Zellen, ob dort mehr geschah, als Wind und Brandung von selbst
    /// wieder formen. Nur solche kommen in den Spielstand.
    pub eigen: wgpu::Buffer,
    /// Wache Kacheln, siehe `LISTENZEILE` in `zone.wgsl`.
    liste: wgpu::Buffer,
    argumente: wgpu::Buffer,
    /// Leere Liste. Danach trägt der Shader Gruppen und Zeilen ein, die letzte Zahl zählt.
    leer: wgpu::Buffer,
    gruppe: wgpu::BindGroup,
    zaehler: wgpu::BindGroup,
    auswahl: Kern,
    feuchte: Kern,
    fluss: Kern,
    anwenden: Kern,
    laden: Kern,
    streifen: Kern,
    fortsetzen: Kern,
    streifen_gruppe: wgpu::BindGroup,
    lager_layout: wgpu::BindGroupLayout,
    hinaus: Kern,
    hinein: Kern,
    koerper: Kern,
    koerper_gruppe: wgpu::BindGroup,
    pub abtrag: Abtrag,
    saat: u32,
}

/// Ecke des Bereichs für die Direktwerte.
fn ecke(szene: &Szene) -> [u32; 2] {
    szene.bereich.ecke().to_array().map(i32::cast_unsigned)
}

impl Grob {
    pub fn neu(g: &Geraet, szene: &Szene, saat: u32) -> Self {
        let f = &szene.felder;
        let flaeche = Textur::feld(g, "Sandfläche", BODEN_N, BODEN_N, TextureFormat::R32Float);
        let zone = Textur::feld(g, "Strandzone", BODEN_N, BODEN_N, TextureFormat::Rgba8Unorm);
        let zellen = |name| g.speicher(name, u64::from(BODEN_N * BODEN_N) * 4);
        let korn = zellen("Korn grob");
        let nass = zellen("Nässe grob");
        let fluss = zellen("Kornfluss grob");
        let ruhe = zellen("Ausgangsform");
        let misch = zellen("Umgegrabene Erde");
        let eigen = g.speicher("Eigene Kacheln", u64::from(EIGEN_N * EIGEN_N) * 4);
        let ([erde, grund, sandart, fels], felsplaetze, [hat_erde, hat_sand, hat_meer]) =
            erde_eintragen(g, szene);
        let wach = g.speicher("Kacheln grob", u64::from(KACHELN * KACHELN) * 4);
        let liste = g.speicher("Kachelliste grob", u64::from(KACHELN * KACHELN) * 4);
        let argumente = g.speicher("Argumente grob", 16);
        let leer = g.speicher("Argumente leer", 16);
        g.schreiben(&leer, &[0_u32, 1, 1, 0]);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Der Bereich liegt umlaufend im Feld. Die Dünen liest niemand bis zum Rand.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let layout = g.layout(
            "Sand grob",
            &[
                Art::Textur,
                Art::Textur,
                Art::Filter,
                Art::FeldBeides(TextureFormat::R32Float),
                Art::FeldBeides(TextureFormat::Rgba16Float),
                Art::FeldBeides(TextureFormat::R32Float),
                Art::FeldBeides(TextureFormat::Rgba8Unorm),
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Textur,
                Art::Textur,
            ],
        );
        let gruppe = g.gruppe(
            "Sand grob",
            &layout,
            &[
                (&f.grund).into(),
                (&f.wasser).into(),
                wgpu::BindingResource::Sampler(&filter),
                (&f.sand).into(),
                (&f.feuchte).into(),
                (&flaeche).into(),
                (&zone).into(),
                korn.as_entire_binding(),
                nass.as_entire_binding(),
                fluss.as_entire_binding(),
                ruhe.as_entire_binding(),
                wach.as_entire_binding(),
                liste.as_entire_binding(),
                (&f.duenen).into(),
                (&grund).into(),
            ],
        );
        let zaehl_layout = g.layout("Zähler grob", &[Art::Schreiben]);
        let zaehler = g.gruppe(
            "Zähler grob",
            &zaehl_layout,
            &[argumente.as_entire_binding()],
        );
        let streifen_layout = g.layout(
            "Streifen grob",
            &[Art::Schreiben, Art::Schreiben, Art::Uniform],
        );
        let streifen_gruppe = g.gruppe(
            "Streifen grob",
            &streifen_layout,
            &[
                misch.as_entire_binding(),
                eigen.as_entire_binding(),
                f.uferlinie.as_entire_binding(),
            ],
        );
        let m = g.shader(
            "Sand grob",
            &crate::nah::quelle_nah(&[include_str!("grob.wgsl")]),
        );
        let kern = |name| Kern::neu(g, &m, name, &[&layout]);
        let lager_layout = g.layout("Bodenkacheln", &[Art::Schreiben]);
        let lager = |name| Kern::neu(g, &m, name, &[&layout, &streifen_layout, &lager_layout]);
        let koerper_layout = g.layout(
            "Abdruck grob",
            &[
                Art::Textur,
                Art::Schreiben,
                Art::Lesen,
                Art::Schreiben,
                Art::Lesen,
            ],
        );
        let koerper_gruppe = g.gruppe(
            "Abdruck grob",
            &koerper_layout,
            &[
                (&f.grund).into(),
                korn.as_entire_binding(),
                nass.as_entire_binding(),
                wach.as_entire_binding(),
                f.koerper.as_entire_binding(),
            ],
        );
        let abdruck = g.shader(
            "Abdruck grob",
            &crate::nah::quelle_nah(&[include_str!("grob_koerper.wgsl")]),
        );
        let abtrag = Abtrag::neu(
            g,
            f,
            &Boden {
                puffer: [&korn, &nass, &ruhe, &misch, &wach, &liste, &eigen],
                erde: &grund,
                flaeche: &flaeche,
                filter: &filter,
            },
        );
        let start = kern("grob_start");
        let [x, z] = ecke(szene);
        // Auf der Insel beginnt der Strand getrocknet, auch wo der Bereich stehen bleibt.
        let insel = u32::from(!szene.bucht.alte_bucht());
        let direkt = [0, 0, 0, 0, 0, insel, x, z];
        let mut b = g.device.create_command_encoder(&Default::default());
        start.starten(
            &mut b.begin_compute_pass(&Default::default()),
            &[&gruppe],
            direkt,
            [gruppen(BODEN_N, 8); 2],
        );
        g.sofort_einreichen([b.finish()]);
        Self {
            auswahl: Kern::neu(g, &m, "grob_auswahl", &[&layout, &zaehl_layout]),
            feuchte: kern("grob_feuchte"),
            fluss: kern("grob_fluss"),
            anwenden: kern("grob_anwenden"),
            laden: kern("grob_laden"),
            streifen: Kern::neu(g, &m, "grob_streifen", &[&layout, &streifen_layout]),
            fortsetzen: Kern::neu(g, &m, "grob_fortsetzen", &[&layout, &streifen_layout]),
            streifen_gruppe,
            hinaus: lager("grob_auslagern"),
            hinein: lager("grob_einlagern"),
            lager_layout,
            koerper: Kern::neu(g, &abdruck, "grob_koerper", &[&koerper_layout]),
            koerper_gruppe,
            flaeche,
            zone,
            korn,
            nass,
            ruhe,
            erde,
            sandart,
            fels,
            felsplaetze: Mutex::new(felsplaetze),
            grund,
            hat_erde,
            hat_sand,
            hat_meer,
            misch,
            eigen,
            liste,
            argumente,
            leer,
            gruppe,
            zaehler,
            abtrag,
            saat,
        }
    }

    /// Leitet nach dem Laden ab, was nicht im Spielstand steht.
    pub fn geladen(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder) {
        let [x, z] = ecke(szene);
        let direkt = [0, 0, 0, 0, 0, 0, x, z];
        self.laden.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&self.gruppe],
            direkt,
            [gruppen(BODEN_N, 8); 2],
        );
    }

    /// Verteilt einen Takt von 1/30 s auf vier Schritte, damit kein Bild die
    /// ganze Arbeit trägt. `nah` ist die Ecke des Nahfelds in groben Zellen,
    /// dort formen Körper den Sand auf 1 mm.
    pub fn schritt(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        nah: Option<[i32; 2]>,
    ) {
        let bereich = ecke(szene);
        let wandert = u32::from(szene.bucht.wandert());
        let ecke = nah.unwrap_or([0; 2]);
        let direkt = [
            nr,
            self.saat,
            ecke[0].cast_unsigned(),
            ecke[1].cast_unsigned(),
            u32::from(nah.is_some()),
            wandert,
            bereich[0],
            bereich[1],
        ];
        if nr.is_multiple_of(4) {
            befehle.copy_buffer_to_buffer(&self.leer, 0, &self.argumente, 0, 16);
            befehle.clear_buffer(&self.liste, 0, None);
        }
        let mut d = befehle.begin_compute_pass(&Default::default());
        let koerper = |d: &mut wgpu::ComputePass<'_>| {
            self.koerper.starten(
                d,
                &[&self.koerper_gruppe],
                direkt,
                [KOERPER_FELD as u32 / 64, 1],
            );
        };
        // Zwischen Fluss und Anwenden nimmt niemand sonst etwas weg, sonst liefe eine dünne
        // Schicht unter null um.
        let anwenden = nr % 4 == 2;
        if !anwenden {
            koerper(&mut d);
        }
        // Abtrag und Feuchte enden im selben Schritt, in dem das Nahfeld folgt.
        let kerne: &[&Kern] = match nr % 4 {
            0 => {
                self.auswahl.starten(
                    &mut d,
                    &[&self.gruppe, &self.zaehler],
                    direkt,
                    [gruppen(KACHELN, 8); 2],
                );
                &[]
            }
            1 => &[&self.fluss],
            2 => &[&self.feuchte, &self.anwenden],
            _ => &[],
        };
        for kern in kerne {
            kern.starten_nach(&mut d, &[&self.gruppe], direkt, &self.argumente, 0);
        }
        if anwenden {
            koerper(&mut d);
        }
        if ABTRAG {
            let lage = (wandert, bereich);
            #[expect(clippy::cast_possible_truncation)]
            let schwere = szene.bucht.schwere().laenge() as f32;
            self.abtrag
                .schritt(&mut d, nr, lage, schwere, &self.argumente);
        }
    }

    /// Ob irgendwo im Bereich Fels ansteht.
    pub fn hat_fels(&self) -> bool {
        let plaetze = self
            .felsplaetze
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        plaetze.contains(&true)
    }

    /// Vor einem Umzug: leert das Wasser über dem wegfallenden Streifen.
    pub fn absinken(&self, befehle: &mut wgpu::CommandEncoder, umzug: &Umzug) {
        let mut d = befehle.begin_compute_pass(&Default::default());
        for s in umzug.wegfallend(BODEN_N) {
            self.abtrag.absinken(&mut d, &s);
        }
    }

    /// Schreibt die Kacheln ganzer Streifen in den Puffer, siehe [`crate::bodenlager`]. Jeder
    /// Streifen zählt in Kacheln und nennt, die wievielte im Puffer seine erste ist.
    pub fn auslagern(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nach: &wgpu::Buffer,
        streifen: impl Iterator<Item = (u32, Streifen)>,
    ) {
        let gruppe = g.gruppe(
            "Bodenkacheln hinaus",
            &self.lager_layout,
            &[nach.as_entire_binding()],
        );
        let gruppen = [&self.gruppe, &self.streifen_gruppe, &gruppe];
        let mut d = befehle.begin_compute_pass(&Default::default());
        for (ab, s) in streifen {
            let p = s.platz * 32;
            let direkt = [ab, s.groesse.x, p.x, p.y, 0, 0, 0, 0];
            let zahl = (s.groesse * 4).to_array();
            self.hinaus.starten(&mut d, &gruppen, direkt, zahl);
        }
    }

    /// Setzt so viele Kacheln aus dem Puffer an ihren Platz und weckt sie.
    #[expect(clippy::cast_possible_truncation)]
    pub fn einlagern(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        von: &wgpu::Buffer,
        zahl: usize,
        bereich: IVec2,
    ) {
        let gruppe = g.gruppe(
            "Bodenkacheln hinein",
            &self.lager_layout,
            &[von.as_entire_binding()],
        );
        let gruppen = [&self.gruppe, &self.streifen_gruppe, &gruppe];
        let mut d = befehle.begin_compute_pass(&Default::default());
        let [x, z] = bereich.to_array().map(i32::cast_unsigned);
        let direkt = [0, 0, 0, 0, 0, 0, x, z];
        self.hinein
            .starten(&mut d, &gruppen, direkt, [16, zahl as u32]);
    }

    /// Beginnt den neuen Streifen. `erde` nennt seine Bodenart, siehe [`erdpunkt`].
    pub fn umziehen(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
        erde: &[(Streifen, Vec<Erdpunkte>)],
    ) {
        for (s, punkte) in erde {
            let mut plaetze = self
                .felsplaetze
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for (k, p) in punkte.iter().enumerate() {
                let k = k as u32;
                let platz = s.platz + UVec2::new(k % s.groesse.x, k / s.groesse.x);
                plaetze[(platz.y * ERDE_N + platz.x) as usize] = p[3][0] > 0;
            }
            drop(plaetze);
            for (i, ziel) in [&self.erde, &self.grund, &self.sandart, &self.fels]
                .iter()
                .enumerate()
            {
                erde_kopieren(g, befehle, ziel, s, punkte.iter().map(|p| p[i]));
            }
        }
        self.je_streifen(szene, befehle, umzug, &self.streifen);
    }

    /// Setzt die Nässe des Strands in den neuen Streifen fort, nachdem dort auch das Lager
    /// eingetragen hat.
    pub fn naesse_fortsetzen(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        self.je_streifen(szene, befehle, umzug, &self.fortsetzen);
    }

    fn je_streifen(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
        kern: &Kern,
    ) {
        let [x, z] = ecke(szene);
        let mut d = befehle.begin_compute_pass(&Default::default());
        let schritt = umzug.nach - umzug.von;
        let weg = if schritt.abs().max_element() <= 1 {
            (1 + schritt.x + 1 + 3 * (schritt.y + 1)).cast_unsigned()
        } else {
            0
        };
        for s in umzug.streifen(BODEN_N) {
            let direkt = [0, self.saat, s.platz.x, s.platz.y, weg, 1, x, z];
            kern.starten(
                &mut d,
                &[&self.gruppe, &self.streifen_gruppe],
                direkt,
                s.groesse.to_array().map(|n| n.div_ceil(8)),
            );
        }
    }
}

/// Trägt strömendes Wasser geschütteten Boden ab? In der ersten Testversion am Bach aus,
/// bis eine Rechnung über zehn Minuten zeigt, dass sich das Bett nicht von selbst ausspült.
const ABTRAG: bool = false;

/// Punkte je Kante der Bodenarten, rund 25 cm.
pub const ERDE_N: u32 = 256;
/// Feuchte der Erde ohne Regen, wo kein Waldboden sie nennt, wie in zone.wgsl.
const ERDFEUCHTE: f32 = 0.45;

/// Ein Punkt der Bodenart, von [`Grob::grund`], von [`Grob::sandart`] und von
/// [`Grob::fels`].
pub type Erdpunkte = [[u8; 4]; 4];

/// Bodenart und oberste Lage einer Weltzelle. Arten, die nicht ganz aus Erde bestehen,
/// zählen vorerst als Sand. Loses auf Fels ist Erde.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn erdpunkt(land: &Landschaft, zelle: IVec2) -> Erdpunkte {
    let form = land.gelaende();
    let ort = Bereich::zellort(zelle, ERDE_N).as_dvec2();
    let b = form.boden(ort);
    let an = land.erde_im_gebiet();
    let mut summe = Vec4::ZERO;
    let mut sand = Vec4::ZERO;
    for (art, anteil) in [(b.art[0], 1.0 - b.mischung), (b.art[1], b.mischung)] {
        let [hell, dunkel, korn] = landbild::sand_und_korn(art);
        sand += anteil * Vec4::new(dunkel, korn / 0.02, hell, 0.0);
        if let Some([humus, eisen, _, laub]) = landbild::erde_auf_fels(art).filter(|_| an) {
            summe += anteil * Vec4::new(1.0, humus, eisen, laub);
        }
    }
    // Wie `erdfeuchte` in zone.wgsl.
    let (feucht, liegt) = land.waldboden().map_or((ERDFEUCHTE, 1.0), |w| {
        let lage = w.bei(ort);
        (0.08 + 0.90 * lage.feuchte, lage.blattdichte())
    });
    let grund = Vec4::new(summe.x, summe.y, feucht, summe.w * liegt);
    let nah_am_meer = 1.0 - (form.ufer(ort).abstand - 12.0) / 20.0;
    let sand = Vec4::new(
        sand.x / sand.z.max(0.01),
        sand.y,
        szene::ringe::wasserlage(form.as_ref(), ort) + 0.5,
        nah_am_meer,
    );
    let byte = |w: f32| (w.clamp(0.0, 1.0) * 255.0).round() as u8;
    let fels = if an { form.felsanteil(ort) } else { 0.0 };
    [summe, grund, sand, Vec4::X * fels].map(|v| v.to_array().map(byte))
}

/// Trägt einen Streifen an dieser Stelle der Befehle ein.
fn erde_kopieren(
    g: &Geraet,
    befehle: &mut wgpu::CommandEncoder,
    ziel: &Textur,
    s: &Streifen,
    punkte: impl Iterator<Item = [u8; 4]>,
) {
    // Ein Umzugsschritt ist hier schmaler, als die Karte Zeilen ausrichtet.
    let breit = s.groesse.x as usize;
    let je_zeile = (s.groesse.x * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let mut bytes = vec![[0_u8; 4]; (je_zeile / 4 * s.groesse.y) as usize];
    for (k, p) in punkte.enumerate() {
        bytes[k / breit * (je_zeile / 4) as usize + k % breit] = p;
    }
    let von = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Neue Bodenart"),
        size: u64::from(je_zeile * s.groesse.y),
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    g.schreiben(&von, &bytes);
    befehle.copy_buffer_to_texture(
        wgpu::TexelCopyBufferInfo {
            buffer: &von,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(je_zeile),
                rows_per_image: None,
            },
        },
        wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d {
                x: s.platz.x,
                y: s.platz.y,
                z: 0,
            },
            ..ziel.textur.as_image_copy()
        },
        wgpu::Extent3d {
            width: s.groesse.x,
            height: s.groesse.y,
            depth_or_array_layers: 1,
        },
    );
}

/// Die vier Felder der Bodenart im ganzen Bereich und wo Fels ansteht. Dazu, ob es Erde gibt, ob etwas anderes
/// und ob das Meer nahe ist.
fn erde_eintragen(g: &Geraet, szene: &Szene) -> ([Textur; 4], Vec<bool>, [bool; 3]) {
    type Punkte = Vec<[u8; 4]>;
    let ((arten, fels), (grund, sandart)): ((Punkte, Punkte), (Punkte, Punkte)) = (0..ERDE_N
        * ERDE_N)
        .map(|k| {
            let platz = UVec2::new(k % ERDE_N, k / ERDE_N).as_ivec2();
            let zelle = szene.bereich.zelle_am_platz(platz, ERDE_N);
            let [summe, grund, sand, fels] = erdpunkt(&szene.bucht, zelle);
            ((summe, fels), (grund, sand))
        })
        .unzip();
    let textur = |name, punkte: &[[u8; 4]]| {
        let t = Textur::feld(g, name, ERDE_N, ERDE_N, TextureFormat::Rgba8Unorm);
        g.textur_schreiben(
            t.textur.as_image_copy(),
            punkte.as_flattened(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ERDE_N * 4),
                rows_per_image: None,
            },
            t.textur.size(),
        );
        t
    };
    let gibt = [
        arten.iter().any(|p| p[0] > 0),
        arten.iter().any(|p| p[0] < 255),
        sandart.iter().any(|p| p[3] > 0),
    ];
    // Wer wandert, kommt überall hin.
    let gibt = gibt.map(|g| g || szene.bucht.wandert());
    (
        [
            textur("Bodenart", &arten),
            textur("Grund", &grund),
            textur("Sandart", &sandart),
            textur("Felsgrund", &fels),
        ],
        fels.iter().map(|p| p[0] > 0).collect(),
        gibt,
    )
}
