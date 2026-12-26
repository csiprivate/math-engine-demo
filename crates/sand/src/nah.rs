//! Nahfeld mit 1 mm: bewegliche Kornmenge, Spuren und Werkzeuge.
//!
//! Die Kornmenge steht ganzzahlig in Nanometern. Gerechnet werden nur Kacheln
//! mit einem Ereignis und deren Nachbarn. Das 31-mm-Feld rechnet überall
//! weiter, das Nahfeld übernimmt dessen Änderungen als glatte Form und gibt
//! örtliche Eingriffe restlos zurück. Deshalb hat es keinen sichtbaren Rand.
//! Zieht es weiter, bleibt das Feinrelief berührter Stellen als Spur mit 2 mm.

use crate::{
    aussehen::Relief,
    grob::Grob,
    klang::Melder,
    rechnen::{Kern, StufenTextur},
    sohle::{PUNKTE, Sohle},
    spurlager::{self, Auswahl, Spurlager},
    spurpack::zu_halb,
    verwittern::Verwittern,
};
use glam::Vec2;
use grafik::{
    Art, Geraet,
    teile::rechenteil,
    textur::Textur,
    wgpu,
    wgpu::TextureFormat,
    zaehler::{Zaehlart, Zaehlung},
};
use kern::waechter::{Angabe, Folge};
use spielstand::{Maske, Quelle};
use szene::{
    Felder, GEMEINSAM_WGSL, NahLage, Szene,
    bereich::{Bereich, Umzug},
    felder::{Eingriff, KOERPER_FELD, NAH, NAH_N},
    regen::Klasse,
};

/// Verkleinerungsstufen ab 2 mm bis 64 mm.
const STUFEN: u32 = 6;
const ZELLEN: u64 = (NAH_N * NAH_N) as u64;
/// Kacheln je Kante, 16 × 16 Zellen.
const KACHELN: u32 = NAH_N / 16;
const KACHELZAHL: u64 = (KACHELN * KACHELN) as u64;
/// Grobe Zellen je Kante unter dem Nahfeld.
const GROB_ZELLEN: u32 = 80;
/// Schrittweite des Wanderns in mm: vier grobe Zellen oder acht Kacheln.
const RASTER_MM: i32 = 128;
/// Halbe Kante des Gebiets in mm, wie `HALB_MM` in `nah_feld.wgsl`.
pub const HALB_MM: i32 = 32_768;

/// Platz der Ecke des Nahfelds in den Feldern, in mm. Es liegt immer ganz im Bereich, kann
/// aber über das Ende der Felder reichen. Entspricht `platzecke` in `nah_feld.wgsl`.
pub fn platzecke(ecke: [i32; 2]) -> [i32; 2] {
    ecke.map(|x| (x + HALB_MM).rem_euclid(2 * HALB_MM))
}
/// Hält eine Ecke in mm so im Bereich, dass ringsum eine Kachel frei bleibt.
#[expect(clippy::cast_possible_truncation)]
fn klemmen(bereich: &Bereich, ecke: [i32; 2]) -> [i32; 2] {
    let mitte = (bereich.mitte() * 1000.0).round().to_array();
    let [von, bis] = [
        RASTER_MM - HALB_MM,
        HALB_MM - NAH_N.cast_signed() - RASTER_MM,
    ];
    std::array::from_fn(|i| ecke[i].clamp(mitte[i] as i32 + von, mitte[i] as i32 + bis))
}

/// Beginn von `DECKSEITE` aus `nah_feld.wgsl` in Bytes.
const DECKSEITE: u64 = 230_400 * 4;

/// So weit darf der Wunschort von der Mitte abweichen, bevor das Feld folgt.
const SPIEL: f32 = 0.55;

/// Bit 0 im Schalter: alle Kacheln rechnen.
const ALLE: u32 = 1;
/// Bit 1: Es gibt keinen gültigen Vorgänger.
const NEU: u32 = 2;
/// Bit 2: Nur die Bezugsform folgt dem groben Feld, kein Sand bewegt sich.
const NUR_BEZUG: u32 = 4;
/// Die Nässe des Regens zählt eine Schicht, die rund 30 mm Wasser fasst. Unter dem Fuss
/// liegt nur die oberste Handbreite, sie ist schon nach 12 mm durchweicht.
const AUFGEWEICHT: f32 = 2.4;
/// Abzug des groben Felds mit Rand, in Arbeitsgruppen zu 8 × 8.
const ABZUG: [u32; 2] = [11; 2];

/// Einträge im Puffer der Konten, Abschnitte in `nah_feld.wgsl`.
const KONTEN: u64 = BRETTBODEN + 34;
/// Worte des Puffers `spaten`: die Zahlen am Anfang der Konten, darunter der Vorrat, dann
/// `aushub` aus `Zustand`.
pub const SPATEN_WORTE: u32 = 20;
/// Bytes der Zahlen, Ort und Bytes von `aushub`.
const ZAHLEN: u64 = 64;
const AUSHUB: [u64; 2] = [144, 16];
/// Höchster Boden unter dem Brett in Abschnitten längs.
const BRETTBODEN: u64 = 55_608;
/// Zähler für den Klang.
const KLANG: u64 = 32_048 + 3 * 88 * 88;

/// Darin die zuletzt abgeglichenen Summen je grober Zelle, wie in nah_feld.wgsl.
const EINTRITT: usize = 48;
/// Darin die Zahl der Körper, die im letzten Schritt wirkten.
const WIRKENDE: u64 = KLANG + 327;
/// So viele davon merkt sich eine Kachel vor, `MERKBAR` in nah_lauf.wgsl.
const MERKBAR: u64 = 4096;
/// Bytes von `JeKoerper` und einer Reihe von `faecher`, beide in nah_bindung.wgsl.
const JE_KOERPER: u64 = 192;
const FAECHER: u64 = 64 * 4;

/// Was das Aussehen vom Nahfeld liest.
pub struct NahBild {
    pub stufen_h: StufenTextur,
    pub stufen_n: StufenTextur,
    pub spuren: Spurlager,
    /// Abweichung des Films vom groben Feld und der Höhe von der Grundform.
    pub zusatz: Textur,
    /// Korn, Auflage, Bezugsform und Steine, Abschnitte in `nah_feld.wgsl`.
    pub korn: wgpu::Buffer,
    pub stand: wgpu::Buffer,
    pub kacheln: wgpu::Buffer,
    /// `Felder::steinhoch`
    pub steinhoch: wgpu::TextureView,
}

impl NahBild {
    pub fn neu(g: &Geraet, bereich: &Bereich, steinhoch: &Textur) -> Self {
        let h = TextureFormat::R32Float;
        let n = TextureFormat::Rgba16Float;
        Self {
            stufen_h: StufenTextur::neu(g, "Nahfeld Höhenstufen", NAH_N / 2, 1, STUFEN, h),
            stufen_n: StufenTextur::neu(g, "Nahfeld Neigungsstufen", NAH_N / 2, 1, STUFEN, n),
            spuren: Spurlager::neu(g, bereich),
            zusatz: Textur::feld(g, "Nahfeld Zusatz", NAH_N, NAH_N, TextureFormat::Rg16Float),
            korn: g.speicher("Korn nah", ZELLEN * 4 * 6),
            stand: g.speicher("Stand nah", ZELLEN * 8),
            kacheln: g.speicher("Kacheln nah", (KACHELZAHL * 9 + 65_536) * 4),
            steinhoch: steinhoch.sicht.clone(),
        }
    }
}

struct Schrittkerne {
    wahl: Kern,
    wecken: Kern,
    auswahl: Kern,
    messen: Kern,
    anwenden: Kern,
    abschluss: Kern,
    block: Kern,
    block_alle: Kern,
    bruch: Kern,
    schub: Kern,
    rutschen: Kern,
    umschalten: Kern,
    runden: Kern,
    unterfluss: Kern,
    umschalten_unten: Kern,
    steine: Kern,
    steine_alle: Kern,
    ruhe_laden: Kern,
    spuelen: Kern,
    umschalten_nass: Kern,
    feuchte: Kern,
    zeigen_bewegt: Kern,
    zeigen_nass: Kern,
    /// Alle Kacheln mit veraltetem Bild.
    zeigen_folgt: Kern,
    zeigen_alles: Kern,
}

struct Wanderkerne {
    folgen: Kern,
    abzug: Kern,
    genau: Kern,
    bezug: Kern,
    abgleich: Kern,
    erledigt: Kern,
    rest: Kern,
    eintritt: Kern,
    platz: Kern,
    ablegen: Kern,
    zone: Kern,
    ordnen: Kern,
    geordnet: Kern,
    schieben: Kern,
    merken: Kern,
    kacheln: Kern,
    fach_waehlen: Kern,
    fach_fuellen: Kern,
    fach_zone: Kern,
}

/// Bindungen in der Reihenfolge der Gruppen im Shader.
struct Wandergruppen {
    zustand: wgpu::BindGroup,
    laden: wgpu::BindGroup,
    ablegen: wgpu::BindGroup,
    spur: wgpu::BindGroup,
    /// Zum Sichern der Spuren: wie `laden`, aber ohne das Spurbild.
    laden_ohne_spur: wgpu::BindGroup,
    leer: wgpu::BindGroup,
    faecher: wgpu::BindGroup,
}

/// Was der Spielstand neben den Feldern vom Nahfeld weiss.
pub struct Geladene {
    pub ecke: Option<[i32; 2]>,
    pub spuren: spurlager::Geladen,
    /// Nummer und Bytes je Seite.
    pub seiten: Vec<(u32, Vec<u8>)>,
    /// Dasselbe aus Ständen, in denen die Seiten noch nicht verdichtet waren.
    pub alte_seiten: Vec<(u32, Vec<u8>)>,
}

pub struct Nah {
    /// Ecke in mm, sobald das Feld einmal gesetzt wurde.
    ecke: Option<[i32; 2]>,
    wunsch: Option<Vec2>,
    /// Ziel eines begonnenen Umzugs.
    umzug: Option<[i32; 2]>,
    /// Ecke aus dem Spielstand, bis [`Nah::aufbauen`] das Feld dort anlegt, und ob die
    /// veränderten Kacheln genau im Puffer liegen
    geladen: Option<([i32; 2], bool)>,
    pub alle: bool,
    /// Rutscht viel auf einmal, rechnen die Felder reihum. Ohne nur für den Vergleich.
    pub reihum: bool,
    /// Lässt Bruch, bewegte Schicht und Feuchte weg, für den Vergleich mit der CPU.
    pub nur_fein: bool,
    /// Nässe der Erde durch Regen, wie `erdnass` im Shader.
    erdnass: u32,
    pub bild: NahBild,
    pub liste: wgpu::Buffer,
    argumente: wgpu::Buffer,
    leere_liste: wgpu::Buffer,
    konten: wgpu::Buffer,
    /// Was der Spaten trägt, für den Spielstand.
    pub spaten: wgpu::Buffer,
    pub melder: Melder,
    /// Werkzeug und Körper des laufenden Schritts.
    pub zustand: wgpu::Buffer,
    /// Was der Spieler hält, auch ohne damit zu arbeiten.
    pub halter: wgpu::Buffer,
    sohle: wgpu::Texture,
    schritt_gruppe: wgpu::BindGroup,
    /// Verdrängter Sand je Körper, der noch nicht abgelegt ist.
    faecher: wgpu::Buffer,
    _wirkende: Zaehlung,
    kerne: Schrittkerne,
    verwittern: Verwittern,
    umgraben: (Kern, wgpu::BindGroup),
    wandern: Wanderkerne,
    wander: Wandergruppen,
    stufen_kachel: Kern,
    stufen_erledigt: Kern,
    stufen_grob: Kern,
    stufen_gruppe: wgpu::BindGroup,
    grob_gruppen: Vec<wgpu::BindGroup>,
}

pub(crate) fn quelle_nah(teile: &[&'static str]) -> Vec<&'static str> {
    let quelle = [&[GEMEINSAM_WGSL, include_str!("zone.wgsl")], teile].concat();
    quelle
}

impl Nah {
    pub fn neu(g: &Geraet, szene: &Szene, grob: &Grob, relief: &Relief) -> Self {
        let f = &szene.felder;
        let bild = NahBild::neu(g, &szene.bereich, &f.steinhoch);
        let (korn, stand, kacheln) = (&bild.korn, &bild.stand, &bild.kacheln);
        let liste = g.speicher("Kachelliste nah", (16 + KACHELZAHL * 4) * 4);
        let argumente = g.speicher("Argumente nah", 64);
        let leere_liste = g.speicher("Leere Liste", 64);
        g.schreiben(&leere_liste, &[[0_u32, 1, 1, 0]; 4]);
        let konten = g.speicher("Konten", KONTEN * 4);
        let zustand = g.speicher("Werkzeug und Körper", 16 + 18 * 16 + 256 * 16);
        let koerper = KOERPER_FELD as u64;
        let je_koerper = g.speicher("Einträge je Körper", koerper * JE_KOERPER);
        let faecher = g.speicher("Fächer je Körper", (koerper + 1) * FAECHER);
        let wirkende = Angabe {
            name: "sand/wirkende körper",
            einheit: "Körper",
            folge: Folge::Verloren,
            fest_weil: Some("mehr haben auf dem Nahfeld nicht Platz"),
        };
        let ab = WIRKENDE * 4;
        let wirkende = g.zaehlstelle(wirkende, [MERKBAR, 0], &konten, ab, Zaehlart::Bedarf);
        let halter = g.uniform::<Eingriff>("Gehaltenes Werkzeug");
        let sohle = Textur::feld(g, "Sohle", PUNKTE.x, PUNKTE.y, TextureFormat::Rg16Float);
        let block = g.speicher("Wandprüfung", 6 * 320 * 320 * 4);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Die Felder laufen um. An der Karte der Sohle endet jeder Abruf vor dem Rand.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let layout = g.layout(
            "Nahfeld",
            &[
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Lesen,
                Art::Uniform,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Filter,
                Art::Feld(TextureFormat::R32Float),
                Art::Feld(TextureFormat::Rgba16Float),
                Art::Feld(TextureFormat::Rg16Float),
                Art::Textur,
                Art::Uniform,
                Art::Textur,
                Art::Lesen,
                Art::Lesen,
                Art::Lesen,
                Art::Schreiben,
                Art::Schreiben,
                Art::Textur,
                Art::Textur,
            ],
        );
        let schritt_gruppe = g.gruppe(
            "Nahfeld",
            &layout,
            &[
                korn.as_entire_binding(),
                stand.as_entire_binding(),
                kacheln.as_entire_binding(),
                liste.as_entire_binding(),
                konten.as_entire_binding(),
                zustand.as_entire_binding(),
                block.as_entire_binding(),
                f.koerper.as_entire_binding(),
                f.eingriff.as_entire_binding(),
                (&f.grund).into(),
                (&f.wasser).into(),
                (&grob.flaeche).into(),
                wgpu::BindingResource::Sampler(&filter),
                (&f.nah_hoehe).into(),
                (&f.nah_feuchte).into(),
                (&bild.zusatz).into(),
                (&f.hindernis).into(),
                halter.as_entire_binding(),
                (&grob.grund).into(),
                grob.misch.as_entire_binding(),
                grob.ruhe.as_entire_binding(),
                f.gefuehrt.as_entire_binding(),
                je_koerper.as_entire_binding(),
                faecher.as_entire_binding(),
                (&sohle).into(),
                (&f.steinhoch).into(),
            ],
        );
        let dichte = crate::sanddichte_wgsl();
        let mut quelle = quelle_nah(&[
            include_str!("nah_bindung.wgsl"),
            include_str!("nah_feld.wgsl"),
            include_str!("nah_rutschen.wgsl"),
            include_str!("nah_lauf.wgsl"),
            include_str!("geraet.wgsl"),
        ]);
        quelle.push(&dichte);
        let m = g.shader("Nahfeld", &quelle);
        let kern = |name| Kern::neu(g, &m, name, &[&layout]);
        let kerne = Schrittkerne {
            wahl: kern("nah_wahl"),
            wecken: kern("nah_wecken"),
            auswahl: kern("nah_auswahl"),
            messen: kern("nah_messen"),
            anwenden: kern("nah_anwenden"),
            abschluss: kern("nah_abschluss"),
            block: kern("nah_block"),
            block_alle: kern("nah_block_alle"),
            bruch: kern("nah_bruch"),
            schub: kern("nah_schub"),
            rutschen: kern("nah_rutschen"),
            umschalten: kern("nah_umschalten"),
            runden: kern("nah_runden"),
            unterfluss: kern("nah_unterfluss"),
            umschalten_unten: kern("nah_umschalten_unten"),
            steine: kern("nah_steine"),
            steine_alle: kern("nah_steine_alle"),
            ruhe_laden: kern("nah_ruhe_laden"),
            spuelen: kern("nah_spuelen"),
            umschalten_nass: kern("nah_umschalten_nass"),
            feuchte: kern("nah_feuchte"),
            zeigen_bewegt: kern("nah_zeigen_bewegt"),
            zeigen_nass: kern("nah_zeigen_nass"),
            zeigen_folgt: kern("nah_zeigen_folgt"),
            zeigen_alles: kern("nah_zeigen_alles"),
        };

        let verwittern = Verwittern::neu(
            g,
            &quelle_nah(&[
                include_str!("nah_bindung.wgsl"),
                include_str!("nah_feld.wgsl"),
            ]),
            &layout,
        );
        let umgraben = {
            let layout = g.layout(
                "Umgraben",
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Filter,
                    Art::Lesen,
                    Art::Schreiben,
                    Art::Lesen,
                ],
            );
            let gruppe = g.gruppe(
                "Umgraben",
                &layout,
                &[
                    (&grob.flaeche).into(),
                    (&grob.grund).into(),
                    wgpu::BindingResource::Sampler(&filter),
                    grob.ruhe.as_entire_binding(),
                    grob.misch.as_entire_binding(),
                    zustand.as_entire_binding(),
                ],
            );
            let m = g.shader("Umgraben", &quelle_nah(&[include_str!("umgraben.wgsl")]));
            (Kern::neu(g, &m, "umgraben", &[&layout]), gruppe)
        };
        let (wandern, wander) = Self::wanderung(
            g,
            f,
            grob,
            relief,
            &bild,
            [korn, stand, kacheln, &konten],
            &filter,
        );

        let h = Art::Feld(TextureFormat::R32Float);
        let n = Art::Feld(TextureFormat::Rgba16Float);
        let kachel_layout = g.layout(
            "Nahfeld Stufen",
            &[
                Art::Schreiben,
                Art::Textur,
                h,
                h,
                h,
                h,
                n,
                n,
                n,
                n,
                Art::Lesen,
            ],
        );
        let grob_layout = g.layout("Nahfeld Stufen grob", &[Art::Textur, Art::Textur, h, n]);
        let m = g.shader("Nahfeld Stufen", &[include_str!("nah_stufen.wgsl")]);
        let (sh, sn) = (&bild.stufen_h, &bild.stufen_n);
        let stufen_gruppe = g.gruppe(
            "Nahfeld Stufen",
            &kachel_layout,
            &[
                kacheln.as_entire_binding(),
                (&f.nah_hoehe).into(),
                sh.stufe(0, 0),
                sh.stufe(0, 1),
                sh.stufe(0, 2),
                sh.stufe(0, 3),
                sn.stufe(0, 0),
                sn.stufe(0, 1),
                sn.stufe(0, 2),
                sn.stufe(0, 3),
                korn.as_entire_binding(),
            ],
        );
        let grob_gruppen = (4..STUFEN)
            .map(|s| {
                g.gruppe(
                    "Nahfeld Stufen grob",
                    &grob_layout,
                    &[
                        sh.stufe(0, s - 1),
                        sn.stufe(0, s - 1),
                        sh.stufe(0, s),
                        sn.stufe(0, s),
                    ],
                )
            })
            .collect();
        Self {
            ecke: None,
            wunsch: None,
            umzug: None,
            geladen: None,
            alle: false,
            reihum: true,
            nur_fein: false,
            erdnass: 0,
            stufen_kachel: Kern::neu(g, &m, "stufen_kachel", &[&kachel_layout]),
            stufen_erledigt: Kern::neu(g, &m, "stufen_erledigt", &[&kachel_layout]),
            stufen_grob: Kern::neu(g, &m, "stufen_grob", &[&grob_layout]),
            bild,
            liste,
            argumente,
            leere_liste,
            konten,
            spaten: g.speicher("Spaten", u64::from(SPATEN_WORTE) * 4),
            melder: Melder::neu(g),
            zustand,
            halter,
            sohle: sohle.textur,
            schritt_gruppe,
            faecher,
            _wirkende: wirkende,
            kerne,
            verwittern,
            umgraben,
            wandern,
            wander,
            stufen_gruppe,
            grob_gruppen,
        }
    }

    fn wanderung(
        g: &Geraet,
        f: &Felder,
        grob: &Grob,
        relief: &Relief,
        bild: &NahBild,
        [korn, stand, kacheln, konten]: [&wgpu::Buffer; 4],
        filter: &wgpu::Sampler,
    ) -> (Wanderkerne, Wandergruppen) {
        let zustand = g.layout(
            "Wandern",
            &[
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Textur,
                Art::Schreiben,
            ],
        );
        let laden = g.layout(
            "Laden",
            &[
                Art::Textur,
                Art::Textur,
                Art::TexturStapel,
                Art::Filter,
                Art::Textur,
                Art::Filter,
                Art::Textur,
            ],
        );
        let ablegen = g.layout(
            "Ablegen",
            &[
                Art::Feld(TextureFormat::R32Float),
                Art::FeldBeides(TextureFormat::Rgba16Float),
                Art::Feld(TextureFormat::R32Float),
                Art::FeldBeides(TextureFormat::Rgba8Unorm),
            ],
        );
        let spur = g.layout("Spur", &[Art::Feld(TextureFormat::R16Float)]);
        let leer = g.layout("Leer", &[]);
        let faecher = g.layout("Spurfächer", &[Art::Schreiben, Art::Schreiben]);
        let ersatz = Textur::feld(g, "Leer", 1, 1, TextureFormat::Rg16Float);
        let laden_mit = |name, t: &Textur| {
            g.gruppe(
                name,
                &laden,
                &[
                    (&grob.flaeche).into(),
                    (&grob.zone).into(),
                    relief.bild.alles(),
                    wgpu::BindingResource::Sampler(&relief.filter),
                    t.into(),
                    wgpu::BindingResource::Sampler(filter),
                    (&grob.grund).into(),
                ],
            )
        };
        let gruppen = Wandergruppen {
            zustand: g.gruppe(
                "Wandern",
                &zustand,
                &[
                    korn.as_entire_binding(),
                    stand.as_entire_binding(),
                    kacheln.as_entire_binding(),
                    konten.as_entire_binding(),
                    grob.korn.as_entire_binding(),
                    grob.nass.as_entire_binding(),
                    bild.spuren.auftraege.as_entire_binding(),
                    bild.spuren.tafel.as_entire_binding(),
                    (&f.grund).into(),
                    grob.eigen.as_entire_binding(),
                ],
            ),
            laden: laden_mit("Laden", &bild.spuren.bild),
            ablegen: g.gruppe(
                "Ablegen",
                &ablegen,
                &[
                    (&f.sand).into(),
                    (&f.feuchte).into(),
                    (&grob.flaeche).into(),
                    (&grob.zone).into(),
                ],
            ),
            spur: g.gruppe("Spur", &spur, &[(&bild.spuren.bild).into()]),
            laden_ohne_spur: laden_mit("Laden ohne Spur", &ersatz),
            leer: g.gruppe("Leer", &leer, &[]),
            faecher: g.gruppe(
                "Spurfächer",
                &faecher,
                &[
                    bild.spuren.faecher.punkte.as_entire_binding(),
                    bild.spuren.faecher.liste.as_entire_binding(),
                ],
            ),
        };
        let m = g.shader(
            "Wandern",
            &quelle_nah(&[
                include_str!("nah_feld.wgsl"),
                include_str!("nah_wandern.wgsl"),
                include_str!("relief.wgsl"),
                include_str!("form.wgsl"),
                include_str!("spur.wgsl"),
            ]),
        );
        let nur = |name| Kern::neu(g, &m, name, &[&zustand]);
        let mit = |name| Kern::neu(g, &m, name, &[&zustand, &leer, &ablegen]);
        let kerne = Wanderkerne {
            folgen: Kern::neu(g, &m, "nah_folgen", &[&zustand, &laden]),
            abzug: Kern::neu(g, &m, "nah_abzug", &[&zustand, &laden]),
            bezug: nur("wandern_bezug"),
            genau: nur("wandern_genau"),
            abgleich: mit("wandern_abgleich"),
            erledigt: nur("wandern_erledigt"),
            rest: nur("wandern_rest"),
            eintritt: nur("wandern_eintritt"),
            platz: nur("spur_platz"),
            ablegen: Kern::neu(g, &m, "spur_ablegen", &[&zustand, &laden, &leer, &spur]),
            zone: mit("spur_zone"),
            ordnen: nur("wandern_ordnen"),
            geordnet: nur("wandern_geordnet"),
            schieben: Kern::neu(g, &m, "wandern_schieben", &[&zustand, &laden]),
            merken: nur("wandern_merken"),
            kacheln: nur("wandern_kacheln"),
            fach_waehlen: Kern::neu(g, &m, "fach_waehlen", &[&zustand, &leer, &leer, &faecher]),
            fach_fuellen: Kern::neu(g, &m, "fach_fuellen", &[&zustand, &laden, &leer, &faecher]),
            fach_zone: Kern::neu(g, &m, "fach_zone", &[&zustand, &leer, &ablegen, &faecher]),
        };
        (kerne, gruppen)
    }

    pub fn setzen(&mut self, mitte: Vec2) {
        self.wunsch = Some(mitte);
    }

    /// Ecke in Metern, sobald das Feld gilt.
    pub fn ecke(&self) -> Option<Vec2> {
        #[expect(clippy::cast_precision_loss)]
        self.ecke
            .map(|[x, z]| Vec2::new(x as f32, z as f32) * 0.001)
    }

    /// Platz der Ecke im groben Feld.
    pub fn grobe_ecke(&self) -> Option<[i32; 2]> {
        self.ecke.map(|e| platzecke(e).map(|x| x / 32))
    }

    #[expect(clippy::cast_possible_truncation)]
    fn neue_ecke(&self, bereich: &Bereich) -> Option<[i32; 2]> {
        let w = self.wunsch?;
        if let Some(e) = self.ecke() {
            let d = (e + NAH * 0.5 - w).abs();
            if d.max_element() < SPIEL {
                return None;
            }
        }
        let e = ((w - NAH * 0.5) * 1000.0 / RASTER_MM as f32).round();
        let mut neu = [e.x as i32 * RASTER_MM, e.y as i32 * RASTER_MM];
        // Steht ein Umzug an, bleibt es auch im künftigen Bereich, soweit das geht.
        if let Some(u) = bereich.angekuendigt() {
            neu = klemmen(&Bereich::bei(u.nach), neu);
        }
        let neu = klemmen(bereich, neu);
        (self.ecke != Some(neu)).then_some(neu)
    }

    /// Die feinen Zellen folgen der groben Form.
    fn folgen(&self, d: &mut wgpu::ComputePass<'_>, nr: u32, ecke: [i32; 2]) {
        let (w, z) = (&self.wandern, &self.wander);
        let laden = [&z.zustand, &z.laden];
        let direkt = self.direkt(nr, ecke, 0, [0; 2]);
        w.folgen.starten(d, &laden, direkt, [KACHELN; 2]);
        w.abzug.starten(d, &laden, direkt, ABZUG);
    }

    /// Örtliche Änderungen gehen zurück ins grobe Feld.
    fn melden(&self, d: &mut wgpu::ComputePass<'_>, nr: u32, ecke: [i32; 2]) {
        let (w, z) = (&self.wandern, &self.wander);
        let laden = [&z.zustand, &z.laden];
        let direkt = self.direkt(nr, ecke, 0, [0; 2]);
        w.abgleich.starten(
            d,
            &[&z.zustand, &z.leer, &z.ablegen],
            direkt,
            [GROB_ZELLEN; 2],
        );
        w.erledigt
            .starten(d, &[&z.zustand], direkt, [KACHELN / 8; 2]);
        let bezug = self.direkt(nr, ecke, NUR_BEZUG, [0; 2]);
        w.folgen.starten(d, &laden, bezug, [KACHELN; 2]);
        w.abzug.starten(d, &laden, direkt, ABZUG);
    }

    /// Führt nach, wo umgegraben ist. Das grobe Feld muss den Stand kennen.
    fn umgraben(&self, d: &mut wgpu::ComputePass<'_>, bereich: &Bereich, nr: u32, ecke: [i32; 2]) {
        let (kern, gruppe) = &self.umgraben;
        let c = platzecke(ecke).map(|x| (x / 32).cast_unsigned());
        let [x, z] = bereich.ecke().to_array().map(i32::cast_unsigned);
        let direkt = [nr, 0, c[0], c[1], x, z, 0, 0];
        kern.starten(d, &[gruppe], direkt, [GROB_ZELLEN.div_ceil(8); 2]);
    }

    /// Bringt vor einem Schnitt alles aus dem Nahfeld ins grobe Feld und in die Fächer.
    /// Falsch, solange ein Umzug läuft.
    pub fn abgleichen(
        &mut self,
        g: &Geraet,
        bereich: &Bereich,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
    ) -> bool {
        if self.umzug.is_some() || !self.bild.spuren.faecher_stellen(g, befehle, self.ecke) {
            return false;
        }
        let (w, z) = (&self.wandern, &self.wander);
        befehle.copy_buffer_to_buffer(&self.konten, 0, &self.spaten, 0, ZAHLEN);
        let [ort, bytes] = AUSHUB;
        befehle.copy_buffer_to_buffer(&self.zustand, ort, &self.spaten, ZAHLEN, bytes);
        let mut d = befehle.begin_compute_pass(&Default::default());
        // Ohne Nahfeld gibt es kein Fenster, gelesen wird dann nur aus dem Bild.
        let ecke = self.ecke.unwrap_or_default();
        if self.ecke.is_some() {
            self.folgen(&mut d, nr, ecke);
            self.melden(&mut d, nr, ecke);
            self.umgraben(&mut d, bereich, nr, ecke);
        }
        let direkt = self.direkt(nr, ecke, 0, [0; 2]);
        let gruppen = [&z.zustand, &z.leer, &z.leer, &z.faecher];
        let zahl = spurlager::FAECHER as u32;
        w.fach_waehlen.starten(&mut d, &gruppen, direkt, [zahl, 1]);
        if self.ecke.is_some() {
            let gruppen = [&z.zustand, &z.leer, &z.ablegen, &z.faecher];
            w.fach_zone.starten(&mut d, &gruppen, direkt, [zahl, 1]);
        }
        let gruppen = [&z.zustand, &z.laden, &z.leer, &z.faecher];
        w.fach_fuellen
            .starten(&mut d, &gruppen, direkt, [256, zahl]);
        true
    }

    /// Ecke in mm, für den Spielstand.
    pub const fn ecke_mm(&self) -> Option<[i32; 2]> {
        self.ecke
    }

    /// Vor dem Einspielen: Der Spielstand schreibt jede Kachel auf Seite 0. Ein Nahfeld aus
    /// dem Vorlauf läse sonst noch von der anderen.
    pub fn laden_beginnen(&self, g: &Geraet) {
        let mut b = g.device.create_command_encoder(&Default::default());
        let seiten = u64::from(KACHELN * KACHELN) * 4;
        b.clear_buffer(&self.bild.kacheln, 0, Some(seiten));
        g.sofort_einreichen([b.finish()]);
    }

    /// Nimmt nach dem Laden grobes Feld und Spuren auf. Das Nahfeld entsteht daraus erst mit
    /// [`Self::aufbauen`].
    ///
    /// # Errors
    /// Wenn die Karte versagt.
    pub fn herstellen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        grob: &Grob,
        nr: u32,
        geladen: Option<Geladene>,
        genau: bool,
    ) -> Result<(), String> {
        let mut ecke = self.ecke;
        let mut b = g.device.create_command_encoder(&Default::default());
        grob.geladen(szene, &mut b);
        let gibt_es = geladen.is_some();
        if let Some(geladen) = geladen {
            ecke = geladen.ecke.or(ecke);
            let ort = ecke.unwrap_or_default();
            (self.bild.spuren).herstellen(
                g,
                &geladen.spuren,
                nr.into(),
                [&geladen.seiten, &geladen.alte_seiten],
            )?;
            self.bild.spuren.fenster_laden(g, &mut b, ort);
        }
        (self.ecke, self.umzug) = (None, None);
        if gibt_es {
            b.copy_buffer_to_buffer(&self.spaten, 0, &self.konten, 0, ZAHLEN);
            let [ort, bytes] = AUSHUB;
            b.copy_buffer_to_buffer(&self.spaten, ZAHLEN, &self.zustand, ort, bytes);
        }
        self.geladen = ecke.map(|e| (e, genau));
        g.sofort_einreichen([b.finish()]);
        Ok(())
    }

    /// Was der Spielstand von den veränderten Kacheln genau behält, mit diesen Kennungen.
    pub fn quellen(&self, [korn, auflage, stand, uhr, beruehrt]: [u16; 5]) -> [Quelle<'_>; 5] {
        // Abschnitte wie in `nah_feld.wgsl`
        let k = &self.bild.kacheln;
        let maske = |abschnitt: u32| Maske {
            puffer: k,
            ab: abschnitt * KACHELN * KACHELN,
            kante: 16,
        };
        #[expect(clippy::cast_possible_truncation)]
        let zellen = ZELLEN as u32;
        let feld = |name, kennung, puffer, ab| {
            Quelle::raster(name, kennung, puffer, ab, [NAH_N; 2])
                .mit_geltung(maske(4))
                .mit_seiten(maske(0), zellen)
        };
        let je_kachel = |name, kennung, abschnitt: u32| {
            let ab = abschnitt * KACHELN * KACHELN;
            Quelle::raster(name, kennung, k, ab, [KACHELN; 2])
        };
        [
            feld("Sand vor den Füssen", korn, &self.bild.korn, 0),
            feld("Sand auf Steinen", auflage, &self.bild.korn, 2 * zellen),
            feld("Nässe vor den Füssen", stand, &self.bild.stand, 0),
            je_kachel("Rutschende Kacheln", uhr, 1),
            je_kachel("Veränderte Kacheln", beruehrt, 4),
        ]
        .map(Quelle::verfeinert)
    }

    #[expect(clippy::cast_precision_loss)]
    pub fn geladene_ecke(&self) -> Option<Vec2> {
        self.geladen
            .map(|(e, _)| Vec2::from(e.map(|x| x as f32)) * 0.001)
    }

    /// Legt das geladene Nahfeld an. Die Steine müssen schon im Hindernisfeld stehen, sonst
    /// fände der Sand auf ihnen keinen Halt und fiele herunter. Liefert, ob es entstand.
    pub fn aufbauen(
        &mut self,
        g: &Geraet,
        f: &Felder,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
    ) -> bool {
        let Some(ziel) = self.geladen.take() else {
            return false;
        };
        self.umziehen(g, f, befehle, nr, ziel);
        true
    }

    fn direkt(&self, nr: u32, ecke: [i32; 2], schalter: u32, versatz: [i32; 2]) -> [u32; 8] {
        let alle = if self.alle { ALLE } else { 0 };
        [
            nr,
            self.erdnass,
            ecke[0].cast_unsigned(),
            ecke[1].cast_unsigned(),
            schalter | alle | if self.reihum { 0 } else { 8 },
            0,
            versatz[0].cast_unsigned(),
            versatz[1].cast_unsigned(),
        ]
    }

    /// Erste Hälfte des Umzugs: Die Form geht in die Spuren. Das Nahfeld rechnet
    /// bis zur zweiten weiter, sonst stünden Brett, Stock und Sand still. Was in den
    /// vier Schritten dazwischen am Rand noch rutscht, fehlt nur im Relief der
    /// Spur, die Menge übergibt erst die zweite Hälfte.
    fn umzug_beginnen(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        alt: [i32; 2],
        neu: [i32; 2],
    ) {
        let (w, z) = (&self.wandern, &self.wander);
        let mut d = befehle.begin_compute_pass(&Default::default());
        let direkt = self.direkt(nr, alt, 0, [neu[0] - alt[0], neu[1] - alt[1]]);
        // Die Spur hält die Abweichung vom groben Feld. Kennt es die jüngsten Änderungen noch
        // nicht, stünden sie danach doppelt da, in der Spur und im groben Feld.
        rechenteil(&mut d, "sand: beginn abgleichen", |d| {
            self.folgen(d, nr, alt);
            self.melden(d, nr, alt);
        });
        w.platz.starten(&mut d, &[&z.zustand], direkt, [1, 1]);
        rechenteil(&mut d, "sand: beginn ablegen", |d| {
            w.ablegen.starten(
                d,
                &[&z.zustand, &z.laden_ohne_spur, &z.leer, &z.spur],
                direkt,
                [256, spurlager::JE_UMZUG as u32],
            );
        });
        let spuren = &self.bild.spuren;
        let fenster = Auswahl::Fenster(spurlager::erste_seite(alt));
        rechenteil(&mut d, "sand: beginn vergröbern", |d| {
            spuren.vergroebern(g, d, &spuren.auftraege, fenster);
        });
        let ablegen = [&z.zustand, &z.leer, &z.ablegen];
        w.zone
            .starten(&mut d, &ablegen, direkt, [GROB_ZELLEN.div_ceil(8); 2]);
        drop(d);
        spuren.abschicken(befehle);
    }

    /// Ob gerade kein Umzug des Nahfelds läuft.
    pub const fn steht(&self) -> bool {
        self.umzug.is_none()
    }

    /// Liegt das Nahfeld nach dem Umzug des Bereichs nicht mehr in ihm, übergibt es vorher
    /// seine Menge und gilt danach nicht mehr. Es entsteht im neuen Bereich wieder. Das
    /// geschieht nur, wenn der Bereich weit springt. Seine Form geht wie vor einem eigenen
    /// Umzug in die Spuren.
    pub fn einziehen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        umzug: &Umzug,
    ) {
        let Some(ecke) = self.ecke else { return };
        let nach = Bereich::bei(umzug.nach);
        if klemmen(&nach, ecke) == ecke {
            return;
        }
        (self.bild.spuren).vor_dem_einziehen(g, befehle, nr, ecke);
        self.umzug_beginnen(g, befehle, nr, ecke, ecke);
        let mut d = befehle.begin_compute_pass(&Default::default());
        self.folgen(&mut d, nr, ecke);
        self.melden(&mut d, nr, ecke);
        self.umgraben(&mut d, &Bereich::bei(umzug.von), nr, ecke);
        let direkt = self.direkt(nr, ecke, 0, [0; 2]);
        self.wandern
            .rest
            .starten(&mut d, &[&self.wander.zustand], direkt, [GROB_ZELLEN; 2]);
        drop(d);
        self.ecke = None;
        self.lage_schreiben(g, &szene.felder, befehle, 0.0);
    }

    /// Vor dem Umzug des Bereichs, nach [`Self::einziehen`].
    pub fn spuren_vor_umzug(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
        vorher: Option<[i32; 2]>,
    ) {
        let eingezogen = vorher.filter(|_| self.ecke.is_none());
        let nach = Bereich::bei(umzug.nach);
        (self.bild.spuren).vor_umzug(g, befehle, &nach, eingezogen);
    }

    /// Nach dem Umzug des Bereichs: Tafel, grobes Bild und die Marken für Sand auf Steinen
    /// gelten für den neuen Streifen.
    pub fn spuren_nach_umzug(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        for s in umzug.streifen(256) {
            for z in s.platz.y..s.platz.y + s.groesse.y {
                let ab = DECKSEITE + u64::from(z * 256 + s.platz.x) * 4;
                let bytes = u64::from(s.groesse.x) * 4;
                befehle.clear_buffer(&self.bild.kacheln, ab, Some(bytes));
            }
        }
        let nach = Bereich::bei(umzug.nach);
        let auf_stein = self.bild.spuren.nach_umzug(g, befehle, &nach);
        for stelle in auf_stein {
            let ab = DECKSEITE + u64::from(stelle) * 4;
            g.im_ablauf_schreiben(befehle, &self.bild.kacheln, ab, &1_u32.to_ne_bytes());
        }
    }

    /// Zweite Hälfte: Die Menge geht ans grobe Feld, dann gilt das Feld am neuen Ort.
    fn umziehen(
        &mut self,
        g: &Geraet,
        f: &Felder,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        (neu, genau): ([i32; 2], bool),
    ) {
        let (w, z) = (&self.wandern, &self.wander);
        let grob = [GROB_ZELLEN; 2];
        let kacheln = [KACHELN; 2];
        let achtel = [KACHELN / 8; 2];
        let mut versatz = [0; 2];
        let mut schalter = NEU;
        let mut d = befehle.begin_compute_pass(&Default::default());
        if let Some(alt) = self.ecke {
            schalter = 0;
            versatz = [neu[0] - alt[0], neu[1] - alt[1]];
            rechenteil(&mut d, "sand: umzug abgleichen", |d| {
                self.folgen(d, nr, alt);
                self.melden(d, nr, alt);
            });
            let direkt = self.direkt(nr, alt, 0, versatz);
            rechenteil(&mut d, "sand: umzug ordnen", |d| {
                w.rest.starten(d, &[&z.zustand], direkt, grob);
                w.ordnen.starten(d, &[&z.zustand], direkt, kacheln);
                w.geordnet.starten(d, &[&z.zustand], direkt, achtel);
            });
        }
        let direkt = self.direkt(nr, neu, schalter, versatz);
        w.merken.starten(&mut d, &[&z.zustand], direkt, achtel);
        w.kacheln.starten(&mut d, &[&z.zustand], direkt, achtel);
        rechenteil(&mut d, "sand: umzug schieben", |d| {
            w.schieben
                .starten(d, &[&z.zustand, &z.laden], direkt, kacheln);
        });
        rechenteil(&mut d, "sand: umzug bezug", |d| {
            w.bezug.starten(d, &[&z.zustand], direkt, kacheln);
        });
        w.abzug
            .starten(&mut d, &[&z.zustand, &z.laden], direkt, ABZUG);
        if genau {
            w.genau.starten(&mut d, &[&z.zustand], direkt, kacheln);
        }
        let schritt = [&self.schritt_gruppe];
        rechenteil(&mut d, "sand: umzug steine", |d| {
            if schalter == NEU {
                self.kerne.ruhe_laden.starten(d, &schritt, direkt, [1, 1]);
            }
            self.kerne.steine_alle.starten(d, &schritt, direkt, kacheln);
        });
        w.eintritt.starten(&mut d, &[&z.zustand], direkt, grob);
        rechenteil(&mut d, "sand: umzug block", |d| {
            self.kerne.block_alle.starten(d, &schritt, direkt, kacheln);
        });
        rechenteil(&mut d, "sand: umzug zeigen", |d| {
            self.kerne
                .zeigen_alles
                .starten(d, &schritt, direkt, kacheln);
        });
        drop(d);
        self.ecke = Some(neu);

        self.lage_schreiben(g, f, befehle, 1.0);
    }

    /// Die Lage muss genau hier im Ablauf wechseln: Andere Bausteine haben im selben
    /// Befehlspuffer noch mit dem alten Ort gerechnet.
    fn lage_schreiben(
        &self,
        g: &Geraet,
        f: &Felder,
        befehle: &mut wgpu::CommandEncoder,
        gueltig: f32,
    ) {
        let lage = NahLage {
            ecke: self.ecke().unwrap_or_default(),
            gueltig,
            frei: 0.0,
        };
        let quelle = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Neue Lage"),
            size: size_of::<NahLage>() as u64,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        g.schreiben(&quelle, &[lage]);
        befehle.copy_buffer_to_buffer(&quelle, 0, &f.nah_lage, 0, quelle.size());
    }

    /// Ein Schritt. Liefert, ob das Feld gewandert ist.
    pub fn schritt(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
    ) -> bool {
        // Zwischen Fluss und Anwendung des groben Felds darf die Aussparung
        // nicht wandern, sonst fehlt einer Kante die Gegenbuchung.
        // Der Umzug verteilt sich auf zwei Schritte in verschiedenen Bildern.
        let mut gewandert = self.aufbauen(g, &szene.felder, befehle, nr);
        if nr % 4 == 3 && !gewandert {
            if let Some(neu) = self.umzug.take() {
                self.umziehen(g, &szene.felder, befehle, nr, (neu, false));
                gewandert = true;
            } else if self.bild.spuren.frei_ab(nr)
                && let Some(neu) = self.neue_ecke(&szene.bereich)
            {
                let alt = self.ecke;
                let spuren = &mut self.bild.spuren;
                let geht = match alt {
                    Some(alt) => spuren.vorbereiten(g, befehle, nr, [alt, neu]),
                    None => spuren.neu_beginnen(g, befehle, neu),
                };
                if geht {
                    self.umzug = Some(neu);
                    if let Some(alt) = alt {
                        self.umzug_beginnen(g, befehle, nr, alt, neu);
                    }
                }
            }
        }
        let schritt = kern::zeit::Schritt(nr.into());
        let nass = szene.regen.bei(schritt);
        let [nackt, bedeckt] = [Klasse::Erde, Klasse::Humus]
            .map(|k| ((nass[k as usize].x * AUFGEWEICHT).clamp(0.0, 1.0) * 65_535.0) as u32);
        self.erdnass = nackt | bedeckt << 16;
        let regen = szene.regen.glaettung(schritt);
        self.verwittern.regnen(regen);
        self.bild.spuren.regnen(regen);
        if nr % 16 == 10 {
            self.bild.spuren.verwischen(g, befehle, nr);
        }
        let Some(ecke) = self.ecke else {
            return false;
        };
        let direkt = self.direkt(nr, ecke, 0, [0; 2]);
        let gruppe = [&self.schritt_gruppe];
        let k = &self.kerne;
        let achtel = [KACHELN / 8; 2];
        befehle.copy_buffer_to_buffer(&self.leere_liste, 0, &self.liste, 0, 64);
        {
            let mut d = befehle.begin_compute_pass(&Default::default());
            rechenteil(&mut d, "sand: auswahl", |d| {
                k.wahl.starten(d, &gruppe, direkt, [1, 1]);
                k.wecken.starten(d, &gruppe, direkt, achtel);
                k.auswahl.starten(d, &gruppe, direkt, achtel);
            });
        }
        befehle.copy_buffer_to_buffer(&self.liste, 0, &self.argumente, 0, 64);
        let mut d = befehle.begin_compute_pass(&Default::default());
        rechenteil(&mut d, "sand: werkzeug", |d| {
            for kern in [&k.steine, &k.messen, &k.anwenden] {
                kern.starten_nach(d, &gruppe, direkt, &self.argumente, 32);
            }
        });
        // Im selben Takt wählt der Shader die überströmten Kacheln aus.
        if nr % 4 == 2 {
            rechenteil(&mut d, "sand: spülen", |d| {
                for kern in [&k.spuelen, &k.umschalten_nass] {
                    kern.starten_nach(d, &gruppe, direkt, &self.argumente, 48);
                }
            });
        }
        let mut bewegt = |name, kerne: &[&Kern]| {
            rechenteil(&mut d, name, |d| {
                for kern in kerne {
                    kern.starten_nach(d, &gruppe, direkt, &self.argumente, 0);
                }
            });
        };
        if !self.nur_fein {
            bewegt("sand: bruch", &[&k.block, &k.bruch, &k.schub]);
        }
        bewegt("sand: rutschen", &[&k.rutschen, &k.umschalten]);
        if !self.nur_fein && nr.is_multiple_of(2) {
            bewegt("sand: runden", &[&k.runden, &k.umschalten]);
        }
        bewegt("sand: unter steinen", &[&k.unterfluss, &k.umschalten_unten]);
        bewegt("sand: zeigen", &[&k.zeigen_bewegt]);
        k.abschluss.starten(&mut d, &gruppe, direkt, [1, 1]);
        if !self.nur_fein {
            rechenteil(&mut d, "sand: feuchte", |d| {
                for kern in [&k.feuchte, &k.zeigen_nass] {
                    kern.starten_nach(d, &gruppe, direkt, &self.argumente, 16);
                }
            });
        }
        // Beides läuft mit 15 Hz und in verschiedenen Bildern. Was sich dazwischen
        // im groben Feld ändert, sind Mikrometer.
        if nr % 8 == 2 {
            // Schlafende Kacheln zeigt erst `zeigen_folgt`. Dazwischen löschte ein
            // Bild die Marke, und die Änderung bliebe unsichtbar.
            rechenteil(&mut d, "sand: verwittern", |d| {
                self.verwittern.schritt(d, &self.schritt_gruppe, direkt);
            });
            rechenteil(&mut d, "sand: folgen", |d| self.folgen(d, nr, ecke));
            rechenteil(&mut d, "sand: zeigen folgt", |d| {
                k.zeigen_folgt.starten(d, &gruppe, direkt, [KACHELN; 2]);
            });
        }
        // Nicht zwischen Fluss und Anwenden des groben Felds, siehe `Grob::schritt`. Und bevor es
        // das nächste Mal anwendet: `melden` setzt den Bezug neu, was das Nahfeld bis dahin nicht
        // übernommen hat, holte es nie nach.
        if nr % 8 == 3 {
            rechenteil(&mut d, "sand: melden", |d| {
                self.melden(d, nr, ecke);
                self.umgraben(d, &szene.bereich, nr, ecke);
            });
        }
        drop(d);
        if nr.is_multiple_of(4) {
            self.melder.vormerken(befehle, &self.konten, KLANG * 4);
        }
        gewandert
    }

    pub fn sohle_setzen(&self, g: &Geraet, sohle: &Sohle) {
        let punkte: Vec<[u16; 2]> = sohle.punkte.iter().map(|p| p.map(zu_halb)).collect();
        g.textur_schreiben(
            self.sohle.as_image_copy(),
            bytemuck::cast_slice(&punkte),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(PUNKTE.x * 4),
                rows_per_image: None,
            },
            self.sohle.size(),
        );
    }

    /// Einmal je Bild: verkleinerte Höhen und Neigungen geänderter Kacheln.
    pub fn vorbereiten(&self, befehle: &mut wgpu::CommandEncoder) {
        if self.ecke.is_none() {
            return;
        }
        let mut d = befehle.begin_compute_pass(&Default::default());
        let direkt = [0; 8];
        self.stufen_kachel
            .starten(&mut d, &[&self.stufen_gruppe], direkt, [KACHELN; 2]);
        self.stufen_erledigt
            .starten(&mut d, &[&self.stufen_gruppe], direkt, [KACHELN / 8; 2]);
        for (gruppe, n) in self.grob_gruppen.iter().zip([10, 5]) {
            self.stufen_grob.starten(&mut d, &[gruppe], direkt, [n; 2]);
        }
    }

    /// Liest Bestand und Konten zurück. Wartet auf die Grafikkarte, nur für
    /// Prüfungen.
    pub fn bilanz(&self, g: &Geraet) -> Result<Bilanz, String> {
        let korn: Vec<u32> = g.zuruecklesen(&self.bild.korn)?;
        let stand: Vec<u32> = g.zuruecklesen(&self.bild.stand)?;
        let kacheln: Vec<u32> = g.zuruecklesen(&self.bild.kacheln)?;
        let konten: Vec<u32> = g.zuruecklesen(&self.konten)?;
        let liste: Vec<u32> = g.zuruecklesen(&self.liste)?;
        let reihen: Vec<u32> = g.zuruecklesen(&self.faecher)?;
        // Je Reihe hinten sechzehn Konten zu 64 Bit.
        let faecher = (reihen.as_chunks::<64>().0.iter())
            .flat_map(|r| r[32..].as_chunks::<2>().0)
            .map(|k| (i64::from(k[1].cast_signed()) << 32) + i64::from(k[0]))
            .sum();
        let n = NAH_N as usize;
        let (mut feld, mut auflage, mut wasser) = (0_i64, 0_i64, 0_i64);
        for j in 0..n {
            for i in 0..n {
                let seite = kacheln[j / 16 * KACHELN as usize + i / 16] as usize;
                let z = j * n + i + seite * n * n;
                feld += i64::from(korn[z]);
                auflage += i64::from(korn[z + 2 * n * n]);
                wasser += i64::from(stand[z] & 0x1fff);
            }
        }
        let konto =
            |k: usize| (i64::from(konten[k + 1].cast_signed()) << 32) + i64::from(konten[k]);
        // Je grober Zelle zwei Worte, siehe `EINTRITT` in nah_feld.wgsl. Der Fehlbetrag einer
        // dünnen Schicht steckt im tiefen und darf es unter null ziehen.
        let zellen = (NAH_N / 32).pow(2) as usize;
        let gemeldet: i64 = (konten[EINTRITT..][..5 * zellen].as_chunks::<5>().0.iter())
            .map(|k| (i64::from(k[0].cast_signed()) << 16) + i64::from(k[1].cast_signed()))
            .sum();
        Ok(Bilanz {
            feld,
            auflage,
            offen: feld + auflage - gemeldet,
            uebertrag: konto(14),
            vorrat: konto(0),
            faecher,
            zugang: konto(2),
            wasser,
            wasser_zu: konto(4),
            wasser_ab: konto(6),
            reste: konto(10),
            kacheln_bewegt: liste[0],
            kacheln_nass: liste[4],
        })
    }
}

impl Nah {
    pub fn zustand_lesen(&self, g: &Geraet) -> Result<[Vec<u32>; 2], String> {
        let kacheln: Vec<u32> = g.zuruecklesen(&self.bild.kacheln)?;
        let n = NAH_N as usize;
        let auswahl = |puffer| -> Result<Vec<u32>, String> {
            let v: Vec<u32> = g.zuruecklesen(puffer)?;
            Ok((0..n * n)
                .map(|k| {
                    let t = k / n / 16 * KACHELN as usize + k % n / 16;
                    v[k + kacheln[t] as usize * n * n]
                })
                .collect())
        };
        Ok([auswahl(&self.bild.korn)?, auswahl(&self.bild.stand)?])
    }

    /// Siehe `Sand::oberflaeche_lesen`.
    #[expect(clippy::cast_precision_loss)]
    pub fn oberflaeche_lesen(
        &self,
        g: &Geraet,
        boden: &wgpu::Texture,
    ) -> Result<Vec<[f32; 4]>, String> {
        let n = NAH_N as usize;
        let [_, stand] = self.zustand_lesen(g)?;
        let kacheln: Vec<u32> = g.zuruecklesen(&self.bild.kacheln)?;
        let korn: Vec<u32> = g.zuruecklesen(&self.bild.korn)?;
        let puffer = g.speicher("Boden lesen", ZELLEN * 4);
        let mut b = g.device.create_command_encoder(&Default::default());
        b.copy_texture_to_buffer(
            boden.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &puffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(NAH_N * 4),
                    rows_per_image: None,
                },
            },
            boden.size(),
        );
        g.sofort_einreichen([b.finish()]);
        let boden: Vec<f32> = g.zuruecklesen(&puffer)?;
        // Abschnitte wie in `nah_feld.wgsl`.
        let zellen = n * n;
        Ok((0..zellen)
            .map(|k| {
                let t = k / n / 16 * KACHELN as usize + k % n / 16;
                let stein = korn[5 * zellen + k];
                let auf = korn[2 * zellen + k + kacheln[t] as usize * zellen];
                let h = if stein == 0 {
                    boden[k]
                } else if auf == 0 {
                    f32::NAN
                } else {
                    (stein >> 10) as f32 * 1e-5 - 12.0 + auf as f32 * 1e-9
                };
                [
                    h,
                    (stand[k] & 0x1fff) as f32 / 5250.0,
                    boden[k],
                    if stein == 0 { 0.0 } else { auf as f32 * 1e-9 },
                ]
            })
            .collect())
    }
}

/// Bestand des Nahfelds in Nanometern mal Quadratmillimeter. Ohne Wandern gilt
/// stets: `feld + auflage - uebertrag + vorrat + faecher - zugang` bleibt gleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bilanz {
    pub feld: i64,
    /// Sand, der auf ruhenden Steinen liegt.
    pub auflage: i64,
    /// Was das Nahfeld dem groben noch nicht gemeldet hat, dazu, was dünnen groben Zellen fehlt.
    /// Überall gilt: grobes Feld, `offen`, `reste`, `vorrat` und `faecher` ohne `zugang` bleiben
    /// zusammen gleich, auch über einen Umzug.
    pub offen: i64,
    /// Formänderung, die das grobe Feld vorgab. Sie steht dort in der Bilanz.
    pub uebertrag: i64,
    /// Aushub in der Schaufel.
    pub vorrat: i64,
    /// Verdrängtes, das noch keinen Platz gefunden hat.
    pub faecher: i64,
    /// Geschüttetes, für das der Vorrat nicht reichte.
    pub zugang: i64,
    /// Porenwasser in 4 µm je Zelle.
    pub wasser: i64,
    pub wasser_zu: i64,
    pub wasser_ab: i64,
    /// Teilbeträge unter 1 nm je grober Zelle, in 1/1024.
    pub reste: i64,
    pub kacheln_bewegt: u32,
    pub kacheln_nass: u32,
}

impl Bilanz {
    /// Sand, der sich ohne Wandern nie ändern darf.
    #[must_use]
    pub fn sand(&self) -> i64 {
        self.feld + self.auflage - self.uebertrag + self.vorrat + self.faecher - self.zugang
    }

    /// Porenwasser, das sich ohne Wandern nie ändern darf.
    #[must_use]
    pub fn porenwasser(&self) -> i64 {
        self.wasser - self.wasser_zu + self.wasser_ab
    }
}
