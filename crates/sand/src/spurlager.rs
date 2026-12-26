//! Gespeicherte Spuren. Auf der Karte liegt ein grobes Bild des Bereichs und
//! ein Zwischenspeicher mit den feinen Seiten um den Spieler. Alle anderen Seiten
//! ruhen gepackt in einer Datei, verloren geht keine. [`crate::spurablage`] legt sie dort auf
//! einem Nebenfaden ab und holt sie zurück, wenn der Spieler näher kommt.
//!
//! Die Karte vergibt Plätze nur aus einer Liste, die die CPU ihr je Umzug vorlegt.
//! Vor dem nächsten Umzug muss bekannt sein, was sie davon genommen hat. Darum liegen
//! zwischen zwei Umzügen mindestens [`PAUSE`] Schritte. Ist das Ergebnis dann noch
//! unterwegs, wird der Umzug vertagt, denn im Spiel wartet nichts auf die Karte. Mit altem
//! Wissen umzuziehen ginge nicht, das überschriebe frische Spuren. Wann er stattfindet,
//! hängt so davon ab, wie schnell die Karte antwortet. Gleiche Läufe gibt es darum nur mit
//! derselben aufgezeichneten Ankunft, siehe [`grafik::ankunft`].
//!
//! Seiten zählen nach [`Weltseite`]. Zieht der Bereich um, bleibt eine Seite, die hinausfällt,
//! hier liegen, samt ihrem Stück des groben Bilds. Kommt der Bereich zurück, steht beides wieder
//! an seinem Platz. Regen, der inzwischen fiel, holt sie danach nach.
//!
//! Regen verwischt auch, was hier liegt. Jede Seite merkt sich, bis zu welcher Summe an
//! Glättung sie nachgeführt ist. Nach dem ersten Durchgang auf dem groben Bild steht dort
//! alles, was noch zu sehen ist, dann kommt sie von dort zurück und nicht aus ihrer Kopie. Die
//! hält nur noch der Spielstand. Ist auch das grobe Bild fast eben, verschwindet sie ganz.

use crate::{
    nah::HALB_MM,
    rechnen::Kern,
    spurablage::{Ablage, Kopie},
    spurpack,
    spurregen::{FEIN_JE, FEIN_SCHRITT, GROB_JE, GROB_SCHRITT, LEEREN, Spurregen},
    weltseite::Weltseite,
};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::{
    kodierung::{Entpacker, Gelesen, Packer},
    waechter::{Angabe, Folge, Stelle},
};
use spielstand::Stueck;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use szene::bereich::{Bereich, MITTIG};
use umzug::{Auszug, Vorlauf};

mod umzug;

/// Feine Seiten nebeneinander und untereinander, je 128 x 128 Punkte zu 2 mm.
const FEIN: [u32; 2] = [64, 32];
pub const PUNKTE: u32 = 128;
pub const PLAETZE: u32 = FEIN[0] * FEIN[1];
/// Speicher einer feinen Seite in Bytes.
const JE_SEITE: usize = 32 << 10;
/// Kante des groben Bilds, 32 Punkte zu 8 mm je Seite.
///
/// Es hat für jede der 65 536 Seiten des Bereichs ihren festen Ort und braucht
/// dafür 2 KiB je Seite, zusammen 128 MiB. Darum kann es nie voll werden. Es wandert mit dem
/// Bereich. Weiter weg als 32 m ist ein Fussabdruck kleiner als ein Bildpunkt.
const GROB: u32 = 8192;
/// Seiten im Fenster eines Umzugs, je Kante und zusammen.
const FENSTER: i32 = 11;
pub const JE_UMZUG: usize = 121;
/// Seiten im Bereich, je Kante und zusammen.
const KANTE: i32 = 256;
const TAFEL: usize = 65_536;
/// Seiten je Umzugsschritt des Bereichs.
const JE_SCHRITT: i32 = KANTE / 16;
/// Punkte des groben Bilds je Seite und Kante.
const GROB_PUNKTE: u32 = GROB / 256;
const GROB_ZAHL: usize = (GROB_PUNKTE * GROB_PUNKTE) as usize;
/// Eine Zeile des groben Bilds einer Seite im Puffer, und die ganze Seite. Die Karte verlangt
/// Vielfache von 256 Bytes.
const GROB_ZEILE: usize = 256;
const JE_GROB: usize = GROB_ZEILE * GROB_PUNKTE as usize;
/// Eine Seite nimmt höchstens zwei Plätze, den zweiten für Sand auf Steinen.
const VORRAT: usize = 2 * JE_UMZUG;
/// Im Umkreis von 7 m zeigt das Bild feine Spuren, als [`abstand`].
const NAHE: i32 = 56 * 56;
/// Im Umkreis von 10 m liegen Kopien offen, damit der Umzug sie nur noch kopiert. Bis zur
/// Grenze darüber hat der Nebenfaden im Rennen drei Umzüge Zeit.
const BALD: i32 = 80 * 80;
/// Erst ab hier werden sie wieder gepackt, sonst ginge es an der Grenze hin und her.
const FERN: i32 = 88 * 88;
/// Schritte vom Beginn eines Umzugs bis zum nächsten, 0,13 s. Bei 60 Bildern je Sekunde
/// hat die Karte acht Bilder Zeit für ihre Antwort. Im Rennen folgt das Nahfeld ohnehin
/// erst nach rund 16 Schritten wieder.
const PAUSE: u32 = 16;
/// Schritte von einem Versuch umzuziehen bis zum nächsten.
const VERSUCH: u32 = 4;
/// Um so viele Schritte, 0,1 s, darf sich ein Umzug verschieben, bis die Karte den vorigen
/// gemeldet hat. Danach fehlen im Rennen aussen feine Spuren, und das steht im Protokoll.
const VERTAGT_MAX: u32 = 12;
/// So viel Regen holt eine Seite höchstens nach, die nur fein vorliegt, in m².
const RUECKSTAND: f64 = 64.0 * FEIN_SCHRITT;
/// Mehr Regen als so viel ändert am groben Bild einer Seite kaum noch etwas, in m².
const GROB_RUECKSTAND: f64 = 256.0 * GROB_SCHRITT;
/// Ab dieser Abweichung im groben Bild in 1/10 µm gilt eine Seite als eben.
const EBEN: u32 = 5_000;
/// Kante eines Blocks beim Packen, in Punkten.
const BLOCK: usize = 8;

/// Welche Seiten neu ins grobe Bild gehen.
pub enum Auswahl {
    /// Die Aufträge eines Umzugs, dazu die erste Seite seines Fensters.
    Fenster(Weltseite),
    /// So viele Einträge zu vier Worten, das erste nennt die Seite.
    Liste(u32),
}

/// Eine feine Seite ohne ihre leeren Blöcke, für den Spielstand.
#[derive(Clone, Debug, Default, PartialEq)]
struct Gepackt {
    belegt: [u32; 8],
    punkte: Box<[u16]>,
}

/// Punkte des Blocks `b` als Nummern in der Seite.
fn block(b: usize) -> impl Iterator<Item = usize> {
    let je = PUNKTE as usize / BLOCK;
    let (x, y) = (b % je * BLOCK, b / je * BLOCK);
    (0..BLOCK * BLOCK).map(move |k| (y + k / BLOCK) * PUNKTE as usize + x + k % BLOCK)
}

impl Gepackt {
    fn neu(roh: &[u16]) -> Self {
        let (mut belegt, mut punkte) = ([0; 8], Vec::new());
        for b in 0..256 {
            if block(b).any(|k| roh[k] != 0) {
                belegt[b / 32] |= 1 << (b % 32);
                punkte.extend(block(b).map(|k| roh[k]));
            }
        }
        Self {
            belegt,
            punkte: punkte.into(),
        }
    }

    fn auspacken(&self, roh: &mut [u16]) {
        roh.fill(0);
        let belegt = (0..256).filter(|b| self.belegt[b / 32] >> (b % 32) & 1 != 0);
        for (b, punkte) in belegt.zip(self.punkte.chunks(BLOCK * BLOCK)) {
            for (k, p) in block(b).zip(punkte) {
                roh[k] = *p;
            }
        }
    }
}

/// Aus einer Kopie für den Spielstand. Läuft im Schreibfaden.
fn fuer_den_stand(k: &Kopie) -> Gepackt {
    match k.punkte() {
        Ok((punkte, _)) => Gepackt::neu(&punkte),
        // Der Faden meldet das und schreibt nichts mehr, der letzte Stand bleibt gültig.
        Err(e) => panic!("Ausgelagerte Spuren sind nicht lesbar: {e}"),
    }
}

#[derive(Default)]
struct Seite {
    /// Platz der Form und, falls Sand auf Steinen liegt, der seiner Dicke.
    plaetze: Option<[Option<u32>; 2]>,
    /// Gilt, seit die Seite zuletzt geschrieben wurde.
    kopie: Option<[Option<Arc<Kopie>>; 2]>,
    /// Der Spielstand kennt diese Kopie.
    gesichert: bool,
    /// Sie liegt in einer Kachel von `Grob::eigen` und gehört in den Spielstand.
    eigen: bool,
    /// Die Kopie ist bestellt.
    bestellt: bool,
    /// Stand von [`Spurlager::regen`], als das Nahfeld sie zuletzt schrieb.
    geschrieben: f64,
    /// Der Schritt dazu. Den Regen seither holt sie nach, anderes noch nicht.
    gilt_bis: u64,
    /// Bis zu diesem Stand sind ihr feines Bild, ihre Kopie und ihr grobes Bild verwischt.
    fein: f64,
    kopiert: f64,
    grob: f64,
    /// Ihr Stück des groben Bilds, solange sie ausserhalb des Bereichs liegt. Fehlt es, kommt
    /// sie aus dem Spielstand und wird aus ihrer Kopie gemittelt.
    grobbild: Option<Box<[u16]>>,
}

impl Seite {
    /// Sand auf Steinen steht nur in der feinen Seite.
    fn auf_stein(&self) -> bool {
        let platz = self.plaetze.is_some_and(|p| p[1].is_some());
        platz || self.kopie.as_ref().is_some_and(|k| k[1].is_some())
    }

    /// Ob das grobe Bild alles zeigt, was der Regen von ihr übrig liess.
    fn grob_genuegt(&self) -> bool {
        self.grob > self.geschrieben && !self.auf_stein()
    }

    fn wort(&self) -> u32 {
        let [form, dicke] = self.plaetze.unwrap_or_default();
        let teil = |p: Option<u32>| p.map_or(0, |p| p + 1);
        teil(form) | teil(dicke) << 16
    }
}

/// Was ein Umzug bei der Karte bestellt hat.
struct Bestellung {
    erste: Weltseite,
    /// Fehlt, wenn kein Umzug läuft und nur Kopien kommen.
    auftraege: Option<wgpu::Buffer>,
    /// Seite und welche ihrer beiden Hälften, in der Reihenfolge der Kopien.
    kopien: Vec<(Weltseite, usize)>,
    regen: f64,
    /// Schritt, in dem der Umzug begann.
    schritt: u64,
    inhalt: Option<wgpu::Buffer>,
    fehlt: Arc<AtomicBool>,
}

/// Was ein Durchgang auf dem groben Bild von den Seiten übrig liess.
struct Reste {
    /// Einträge davor in `hoechst` gehören zu geleerten Seiten.
    ab: usize,
    seiten: Vec<Weltseite>,
    hoechst: wgpu::Buffer,
    fehlt: Arc<AtomicBool>,
}

/// Was das Nahfeld beim Umziehen aufhielt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Warten {
    pub umzuege: u32,
    /// Versuche ohne Umzug, weil das Ergebnis des vorigen noch fehlte. Der nächste folgt
    /// vier Schritte später.
    pub vertagt: u32,
    /// Um so viele Schritte verschob sich ein Umzug höchstens, siehe [`VERTAGT_MAX`].
    pub laengstens: u32,
    /// Seiten, die noch gepackt waren, als der Umzug sie brauchte, und die Zeit dafür.
    pub entpackt: u32,
    pub entpacken: Duration,
    /// Seiten, die sich nicht zurückholen liessen. Sie zeigen nur noch das grobe Bild.
    pub verloren: u32,
}

pub struct Spurlager {
    /// Alle Spuren des Bereichs gemittelt. Für ferne Stellen genügt das.
    pub grob: Textur,
    grob_layout: wgpu::BindGroupLayout,
    grob_fenster: Kern,
    grob_liste: Kern,
    pub bild: Textur,
    /// Je Seite ihre Plätze, dahinter die Zahl der freien, deren Liste und die erste Seite des
    /// Bereichs.
    pub tafel: wgpu::Buffer,
    /// Zwei Worte je Seite im Fenster des laufenden Umzugs.
    pub auftraege: wgpu::Buffer,
    /// Erste Seite des Bereichs.
    ecke: Weltseite,
    seiten: BTreeMap<Weltseite, Seite>,
    ablage: Ablage,
    /// Seiten, die der Nebenfaden offen halten soll.
    offen: BTreeSet<Weltseite>,
    frei: BTreeSet<u32>,
    bestellung: Option<Bestellung>,
    /// Stücke des groben Bilds, die der letzte Umzug des Bereichs von der Karte holt.
    auszug: Option<Auszug>,
    /// Was der angekündigte Umzug des Bereichs vorher braucht.
    vorlauf: Option<Vorlauf>,
    /// Schritt, in dem der letzte Umzug begann.
    begonnen: Option<u32>,
    stelle: Stelle,
    stelle_grob: Stelle,
    gepackt: Stelle,
    unlesbar: Stelle,
    spaet: Stelle,
    vertagt: Stelle,
    vertagung: Vertagung,
    verwischen: Spurregen,
    /// Glättung durch Regen in m², aufsummiert seit Beginn.
    regen: f64,
    /// Vorher hat keine Seite etwas nachzuholen.
    faellig: f64,
    reste: Option<Reste>,
    pub warten: Warten,
    pub(crate) faecher: Faecher,
    /// Seiten, die der Spielstand als Stück hat, nach ihrer Nummer dort.
    im_stand: BTreeSet<u32>,
    zu_weit: Stelle,
}

/// Erste Seite im Fenster eines Felds mit dieser Ecke in mm.
pub fn erste_seite(ecke: [i32; 2]) -> Weltseite {
    let [x, z] = ecke.map(|x| (x + HALB_MM).div_euclid(256));
    Weltseite::neu(x, z)
}

/// Erste Seite des Bereichs.
fn bereichsecke(b: &Bereich) -> Weltseite {
    let [x, z] = ((b.ecke() - MITTIG) * JE_SCHRITT).to_array();
    Weltseite::neu(x, z)
}

/// Wie lange ein Umzug schon aufgeschoben ist.
#[derive(Default)]
struct Vertagung {
    /// Letzter vergeblicher Versuch.
    zuletzt: Option<u32>,
    schritte: u32,
}

impl Vertagung {
    /// Verschiebt den Umzug im Schritt `nr` um einen Versuch und liefert, um wie viele
    /// Schritte er damit im Ganzen zu spät kommt. Kehrte der Spieler inzwischen um, war
    /// kein Umzug mehr nötig, und es zählt von vorn.
    fn vertagen(&mut self, nr: u32, stelle: &Stelle) -> u32 {
        let folgt = (self.zuletzt).is_some_and(|z| nr.wrapping_sub(z) == VERSUCH);
        self.schritte = if folgt { self.schritte } else { 0 } + VERSUCH;
        self.zuletzt = Some(nr);
        stelle.belegt(self.schritte.into());
        if self.schritte > VERTAGT_MAX {
            stelle.entgangen(VERSUCH.into());
        }
        self.schritte
    }
}

/// Ob die Karte geantwortet hat. Nur im Vorlauf wartet das.
#[expect(
    clippy::disallowed_methods,
    reason = "Altbestand, Schritt 3d: nur der Warteposten der Karte fragt nach"
)]
fn angekommen(g: &Geraet, kanal: &str, fehlt: &AtomicBool) -> bool {
    let _ = g.nachsehen();
    (g.ankunft).gilt_im_vorlauf_sicher(kanal, || !fehlt.load(Ordering::Acquire))
}

fn im_fenster(s: Weltseite, erste: Weltseite) -> bool {
    let innen = 0..FENSTER;
    innen.contains(&(s.x - erste.x)) && innen.contains(&(s.z - erste.z))
}

/// Alle Seiten im Fenster, Zeile für Zeile wie auf der Karte.
fn fensterseiten(erste: Weltseite) -> impl Iterator<Item = Weltseite> {
    let zeile = move |z| (0..FENSTER).map(move |x| Weltseite::neu(erste.x + x, erste.z + z));
    (0..FENSTER).flat_map(zeile)
}

/// Quadrat des Abstands zur Mitte des Fensters, in halben Seiten.
fn abstand(s: Weltseite, erste: Weltseite) -> i32 {
    let weit = |s: i32, erste: i32| i64::from(2 * (s - erste) + 1 - FENSTER).pow(2);
    let summe = weit(s.x, erste.x) + weit(s.z, erste.z);
    i32::try_from(summe).unwrap_or(i32::MAX)
}

fn stelle_im_bild(bild: &Textur, platz: u32) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        origin: wgpu::Origin3d {
            x: platz % FEIN[0] * PUNKTE,
            y: platz / FEIN[0] * PUNKTE,
            z: 0,
        },
        ..bild.textur.as_image_copy()
    }
}

fn stelle_im_puffer(buffer: &wgpu::Buffer, nr: usize) -> wgpu::TexelCopyBufferInfo<'_> {
    wgpu::TexelCopyBufferInfo {
        buffer,
        layout: wgpu::TexelCopyBufferLayout {
            offset: (nr * JE_SEITE) as u64,
            bytes_per_row: Some(PUNKTE * 2),
            rows_per_image: None,
        },
    }
}

const UMFANG: wgpu::Extent3d = wgpu::Extent3d {
    width: PUNKTE,
    height: PUNKTE,
    depth_or_array_layers: 1,
};

fn puffer(g: &Geraet, bytes: usize, lesen: bool) -> wgpu::Buffer {
    use wgpu::BufferUsages as B;
    g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Spurseiten unterwegs"),
        size: bytes as u64,
        usage: if lesen {
            B::MAP_READ | B::COPY_DST
        } else {
            B::MAP_WRITE | B::COPY_SRC
        },
        mapped_at_creation: !lesen,
    })
}

/// Ein Puffer mit diesem Inhalt. Anders als über die Warteschlange gilt er genau dort
/// im Ablauf, wo die Befehle ihn kopieren.
fn gefuellt(g: &Geraet, bytes: &[u8]) -> wgpu::Buffer {
    let p = puffer(g, bytes.len(), false);
    if let Ok(mut sicht) = p.slice(..).get_mapped_range_mut() {
        sicht.copy_from_slice(bytes);
    }
    p.unmap();
    p
}

fn gelesen<T: bytemuck::Pod>(p: &wgpu::Buffer) -> Vec<T> {
    let inhalt = p.slice(..).get_mapped_range();
    inhalt.map_or_else(|_| Vec::new(), |s| bytemuck::pod_collect_to_vec(&s))
}

impl Spurlager {
    pub fn neu(g: &Geraet, bereich: &Bereich) -> Self {
        let r16 = TextureFormat::R16Float;
        let grob_layout = g.layout(
            "Spuren vergröbern",
            &[Art::Lesen, Art::Textur, Art::Lesen, Art::Feld(r16)],
        );
        let m = g.shader(
            "Spuren vergröbern",
            &[
                szene::GEMEINSAM_WGSL,
                include_str!("spur.wgsl"),
                include_str!("spurgrob.wgsl"),
            ],
        );
        let grob = Textur::feld(g, "Spuren grob", GROB, GROB, r16);
        let bild = Textur::feld(g, "Spuren", FEIN[0] * PUNKTE, FEIN[1] * PUNKTE, r16);
        let angabe = |name, folge, fest_weil| Angabe {
            name,
            einheit: "Seiten",
            folge,
            fest_weil,
        };
        Self {
            verwischen: Spurregen::neu(g, &bild, &grob),
            grob,
            grob_fenster: Kern::neu(g, &m, "grob_fenster", &[&grob_layout]),
            grob_liste: Kern::neu(g, &m, "grob_liste", &[&grob_layout]),
            grob_layout,
            bild,
            tafel: g.speicher("Spurtafel", ((TAFEL + 1 + VORRAT + 2) * 4) as u64),
            auftraege: g.speicher("Spuraufträge", (VORRAT * 4) as u64),
            ecke: bereichsecke(bereich),
            seiten: BTreeMap::new(),
            ablage: Ablage::neu(),
            offen: BTreeSet::new(),
            frei: (0..PLAETZE).collect(),
            bestellung: None,
            auszug: None,
            vorlauf: None,
            begonnen: None,
            stelle: g.waechter.stelle(
                angabe(
                    "sand/spuren fein",
                    Folge::Groeber,
                    Some("Zwischenspeicher, alles andere ruht gepackt in einer Datei"),
                ),
                PLAETZE.into(),
                u64::from(PLAETZE) * JE_SEITE as u64,
            ),
            stelle_grob: g.waechter.stelle(
                angabe(
                    "sand/spuren grob",
                    Folge::Verloren,
                    Some("hat für jede Seite des Gebiets einen Ort"),
                ),
                TAFEL as u64,
                2 * u64::from(GROB * GROB),
            ),
            gepackt: g.waechter.stelle(
                angabe("sand/spuren gepackt", Folge::Verloren, None),
                TAFEL as u64,
                0,
            ),
            unlesbar: g.waechter.stelle(
                angabe(
                    "sand/spuren unlesbar",
                    Folge::Verloren,
                    Some("die Auslagerungsdatei liess sich nicht lesen"),
                ),
                0,
                0,
            ),
            spaet: g.waechter.stelle(
                angabe(
                    "sand/spuren spät entpackt",
                    Folge::Vertagt,
                    Some("der Nebenfaden kam nicht nach, der Umzug packt selbst aus"),
                ),
                0,
                0,
            ),
            vertagt: g.waechter.stelle(
                Angabe {
                    name: "sand/umzug vertagt",
                    einheit: "Schritte",
                    folge: Folge::Vertagt,
                    fest_weil: Some("danach fehlen im Rennen aussen feine Spuren"),
                },
                VERTAGT_MAX.into(),
                0,
            ),
            regen: 0.0,
            faellig: 0.0,
            reste: None,
            vertagung: Vertagung::default(),
            warten: Warten::default(),
            faecher: Faecher::neu(g),
            im_stand: BTreeSet::new(),
            zu_weit: g.waechter.stelle(
                angabe(
                    "sand/spuren zu weit",
                    Folge::Verloren,
                    Some("weiter als 8,4 km vom Nullpunkt hat der Spielstand keine Nummern"),
                ),
                0,
                0,
            ),
        }
    }

    /// Übernimmt Seiten, die schon im Bild stehen: Platz und Stelle in der Tafel.
    pub fn eintragen(&mut self, g: &Geraet, alle: impl Iterator<Item = (u32, u32)>) {
        for (platz, stelle) in alle {
            self.frei.remove(&platz);
            let seite = Weltseite::an_der_stelle(stelle, self.ecke);
            let s = self.seiten.entry(seite).or_default();
            s.plaetze = Some([Some(platz), None]);
        }
        g.schreiben(&self.tafel, &self.worte());
    }

    /// Seiten, die gerade eine Stelle auf der Karte haben.
    fn im_bereich(&self) -> impl Iterator<Item = (Weltseite, &Seite)> {
        let ecke = self.ecke;
        // Zeilen ausserhalb gar nicht erst ansehen, es können viele sein.
        let von = Weltseite::neu(i32::MIN, ecke.z);
        let bis = Weltseite::neu(i32::MIN, ecke.z + KANTE);
        let zeilen = self.seiten.range(von..bis).map(|(nr, s)| (*nr, s));
        zeilen.filter(move |(nr, _)| nr.im_bereich(ecke))
    }

    /// Die Tafel, wie die Karte sie sieht.
    fn worte(&self) -> Vec<u32> {
        let mut worte = vec![0; TAFEL];
        for (nr, s) in self.im_bereich() {
            worte[nr.stelle() as usize] = s.wort();
        }
        let vorrat: Vec<u32> = self.frei.iter().copied().take(VORRAT).collect();
        #[expect(clippy::cast_possible_truncation)]
        worte.push(vorrat.len() as u32);
        worte.extend(vorrat);
        worte.resize(TAFEL + 1 + VORRAT, 0);
        worte.extend([self.ecke.x, self.ecke.z].map(i32::cast_unsigned));
        worte
    }

    /// Ob im Schritt `nr` ein Umzug beginnen darf.
    pub fn frei_ab(&self, nr: u32) -> bool {
        self.begonnen.is_none_or(|b| nr.wrapping_sub(b) >= PAUSE)
    }

    /// Vor jedem Umzug des Nahfelds von der Ecke `alt` nach `neu`, im Schritt `nr`.
    /// Falsch, wenn der vorige noch nicht eingereicht ist, dann geht es erst einen Takt
    /// später.
    pub fn vorbereiten(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        [alt, neu]: [[i32; 2]; 2],
    ) -> bool {
        if !self.abholen(g) {
            // Ein Umzug mit altem Wissen überschriebe frische Spuren.
            self.warten.vertagt += 1;
            let schritte = self.vertagung.vertagen(nr, &self.vertagt);
            self.warten.laengstens = self.warten.laengstens.max(schritte);
            return false;
        }
        self.vertagung = Vertagung::default();
        self.bereitstellen(g, befehle, nr, [alt, neu]);
        true
    }

    /// Wie [`Self::vorbereiten`], wenn das Ergebnis des vorigen Umzugs schon übernommen ist.
    fn bereitstellen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        [alt, neu]: [[i32; 2]; 2],
    ) {
        self.begonnen = Some(nr);
        self.warten.umzuege += 1;
        let [alt, neu] = [alt, neu].map(erste_seite);
        self.platz_machen(neu, alt);
        let vorher = self.warten.entpackt;
        let aus_grob = self.laden(g, befehle, neu);
        self.spaet.entgangen((self.warten.entpackt - vorher).into());
        self.vorsorgen(neu);
        let tafel = gefuellt(g, bytemuck::cast_slice(&self.worte()));
        befehle.copy_buffer_to_buffer(&tafel, 0, &self.tafel, 0, tafel.size());
        self.verwischen.fuellen(g, befehle, &self.tafel, &aus_grob);
        self.kopien_bestellen(g, befehle, Some(alt), true);
    }

    /// Beauftragt den Nebenfaden: Was um `neu` nur als Kopie liegt, soll offen sein, alles
    /// andere gepackt.
    fn vorsorgen(&mut self, neu: Weltseite) {
        let gebraucht = |s: &Seite| s.plaetze.is_none() && !s.grob_genuegt();
        let kopien = |s: &'_ Seite| s.kopie.clone().into_iter().flatten().flatten();
        let seiten = &self.seiten;
        let (mut weg, mut holen) = (Vec::new(), Vec::new());
        self.offen.retain(|nr| {
            let Some(s) = seiten.get(nr) else {
                return false;
            };
            let bleibt = gebraucht(s) && abstand(*nr, neu) <= FERN;
            if !bleibt {
                weg.extend(kopien(s));
            }
            bleibt
        });
        let weit = BALD.isqrt() / 2;
        let [spalten, zeilen] = [neu.x, neu.z].map(|n| {
            let mitte = n + FENSTER / 2;
            [mitte - weit, mitte + weit]
        });
        for z in zeilen[0]..=zeilen[1] {
            let [von, bis] = spalten.map(|x| Weltseite::neu(x, z));
            for (nr, s) in seiten.range(von..=bis) {
                if gebraucht(s) && abstand(*nr, neu) <= BALD && self.offen.insert(*nr) {
                    holen.extend(kopien(s));
                }
            }
        }
        self.ablage.weglegen(&weg);
        self.ablage.holen(&holen);
    }

    /// Übernimmt das Ergebnis des vorigen Umzugs. Falsch, solange es fehlt.
    fn abholen(&mut self, g: &Geraet) -> bool {
        let Some(b) = &self.bestellung else {
            return true;
        };
        if !angekommen(g, "sand/umzug", &b.fehlt) {
            return false;
        }
        self.uebernehmen();
        true
    }

    /// Das Ergebnis des vorigen Umzugs muss da sein.
    fn uebernehmen(&mut self) {
        let Some(b) = self.bestellung.take() else {
            return;
        };
        let mut neue = Vec::with_capacity(b.kopien.len());
        for (k, (nr, teil)) in b.kopien.iter().enumerate() {
            if let (Some(s), Some(p)) = (self.seiten.get_mut(nr), &b.inhalt) {
                let kopie = self.ablage.aus_puffer(p, k);
                neue.push(kopie.clone());
                s.kopie.get_or_insert_default()[*teil] = Some(kopie);
                s.gesichert = false;
                s.bestellt = false;
            }
        }
        // Die Seiten selbst liegen ja noch auf der Karte.
        self.ablage.weglegen(&neue);
        let auftraege = b.auftraege.as_ref().map(gelesen::<u32>).unwrap_or_default();
        for (k, worte) in auftraege.chunks(2).enumerate() {
            let platz = |w: u32| (w & 0xffff).checked_sub(1);
            let Some(form) = platz(worte[0]) else {
                continue;
            };
            let dicke = platz(worte[1]);
            let eigen = worte[0] & EIGENBIT != 0;
            #[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let [x, z] = [k as i32 % FENSTER, k as i32 / FENSTER];
            let nr = Weltseite::neu(b.erste.x + x, b.erste.z + z);
            self.frei.remove(&form);
            if let Some(d) = dicke {
                self.frei.remove(&d);
            }
            self.seiten.insert(
                nr,
                Seite {
                    plaetze: Some([Some(form), dicke]),
                    eigen,
                    geschrieben: b.regen,
                    gilt_bis: b.schritt,
                    fein: b.regen,
                    grob: b.regen,
                    ..Seite::default()
                },
            );
        }
        self.faellig = 0.0;
        self.melden();
    }

    fn melden(&self) {
        self.stelle_grob.belegt(self.im_bereich().count() as u64);
        self.gepackt.belegt(self.seiten.len() as u64);
        let platz = TAFEL.max(self.seiten.len()) as u64;
        self.gepackt.gewachsen(platz, self.ablage.im_speicher());
    }

    /// Hält den Vorrat für den Umzug frei und dazu Platz für alles, was gleich geladen
    /// wird. Es weicht, was am weitesten weg ist und eine Kopie hat oder keine braucht. Aus dem Umkreis
    /// weicht nur etwas, wenn das Nahfeld den Platz braucht.
    fn platz_machen(&mut self, neu: Weltseite, alt: Weltseite) {
        let laden = self.zu_laden(neu);
        let summe = |nur_fenster: bool| -> usize {
            let zaehlt = |nr| !nur_fenster || im_fenster(nr, neu);
            laden.iter().filter(|l| zaehlt(l.0)).map(|l| l.1).sum()
        };
        let [muss, soll] = [summe(true), summe(false)].map(|n| VORRAT + n);
        let ruht = |nr: Weltseite, s: &Seite| {
            s.plaetze.is_some() && s.kopie.is_some() && !im_fenster(nr, neu) && !im_fenster(nr, alt)
        };
        if self.frei.len() >= soll {
            return;
        }
        let alle = self.seiten.iter().filter(|(nr, s)| ruht(**nr, s));
        let mut weichen: Vec<_> = alle.map(|(nr, _)| (abstand(*nr, neu), *nr)).collect();
        weichen.sort_unstable();
        while let Some((weit, nr)) = weichen.pop() {
            let ziel = if weit > NAHE { soll } else { muss };
            if self.frei.len() >= ziel {
                return;
            }
            let plaetze = self.seiten.get_mut(&nr).and_then(|s| s.plaetze.take());
            self.frei.extend(plaetze.into_iter().flatten().flatten());
        }
    }

    /// Ausgelagerte Seiten im Umkreis, die nächsten zuerst, mit der Zahl ihrer Plätze.
    fn zu_laden(&self, neu: Weltseite) -> Vec<(Weltseite, usize)> {
        let mut nahe: Vec<_> = self
            .seiten
            .iter()
            .filter(|(nr, s)| s.plaetze.is_none() && abstand(**nr, neu) <= NAHE)
            // Was am Rand des Bereichs nicht mehr darin liegt, hat keine Stelle.
            .filter(|(nr, _)| nr.im_bereich(self.ecke))
            .map(|(nr, s)| {
                let kopie = s.kopie.as_ref().filter(|_| !s.grob_genuegt());
                let plaetze = kopie.map_or(1, |k| k.iter().flatten().count());
                (!im_fenster(*nr, neu), abstand(*nr, neu), *nr, plaetze)
            })
            .collect();
        nahe.sort_unstable();
        nahe.into_iter().map(|(_, _, nr, n)| (nr, n)).collect()
    }

    /// Bringt Seiten zurück auf die Karte. Liefert die, deren Platz erst noch aus dem
    /// groben Bild zu füllen ist.
    fn laden(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        neu: Weltseite,
    ) -> Vec<u32> {
        self.faellig = 0.0;
        let mut aus_grob = Vec::new();
        let mut roh: Vec<u16> = Vec::new();
        let mut plaetze = Vec::new();
        for (nr, zahl) in self.zu_laden(neu) {
            // Das Fenster kommt zuerst. Der Vorrat für den Umzug bleibt unangetastet.
            if self.frei.len() < VORRAT + zahl {
                self.stelle.entgangen(1);
                continue;
            }
            let Some(s) = self.seiten.get_mut(&nr) else {
                continue;
            };
            if s.grob_genuegt() {
                s.plaetze = Some([self.frei.pop_last(), None]);
                s.fein = s.grob;
                aus_grob.push(nr.stelle());
                continue;
            }
            let beginn = Instant::now();
            let haelften = [0, 1].map(|teil| {
                let k = s.kopie.as_ref()?[teil].as_ref()?;
                Some(k.punkte())
            });
            if haelften
                .iter()
                .flatten()
                .any(|h| matches!(h, Ok((_, true))))
            {
                self.warten.entpackt += 1;
                self.warten.entpacken += beginn.elapsed();
            }
            if haelften.iter().flatten().any(Result::is_err) {
                // Das grobe Bild hat sie noch.
                self.warten.verloren += 1;
                self.unlesbar.entgangen(1);
                s.plaetze = Some([self.frei.pop_last(), None]);
                (s.kopie, s.fein) = (None, s.grob);
                aus_grob.push(nr.stelle());
                continue;
            }
            s.fein = s.kopiert;
            s.plaetze = Some(haelften.map(|h| {
                let (punkte, _) = h?.ok()?;
                let platz = self.frei.pop_last()?;
                roh.extend_from_slice(&punkte);
                plaetze.push(platz);
                Some(platz)
            }));
        }
        if !plaetze.is_empty() {
            let quelle = gefuellt(g, bytemuck::cast_slice(&roh));
            for (k, platz) in plaetze.iter().enumerate() {
                befehle.copy_buffer_to_texture(
                    stelle_im_puffer(&quelle, k),
                    stelle_im_bild(&self.bild, *platz),
                    UMFANG,
                );
            }
        }
        let fein = self
            .seiten
            .iter()
            .filter(|(nr, _)| abstand(**nr, neu) <= NAHE);
        let gebraucht = fein.map(|(_, s)| s.plaetze.iter().flatten().flatten().count());
        self.stelle.belegt(gebraucht.sum::<usize>() as u64);
        aus_grob
    }

    /// In jedem Schritt: So weit glättet der Regen darin losen Sand, in m².
    pub fn regnen(&mut self, glaettung: f64) {
        self.regen += glaettung;
    }

    /// Holt Regen nach, alle 16 Schritte. Ohne Regen ändert sich nichts.
    pub fn verwischen(&mut self, g: &Geraet, befehle: &mut wgpu::CommandEncoder, nr: u32) {
        if self.reste.is_none() && self.regen < self.faellig + FEIN_SCHRITT {
            return;
        }
        // Erst danach kennt die CPU die Seiten, die der letzte Umzug neu angelegt hat.
        if !self.frei_ab(nr) || !self.abholen(g) {
            return;
        }
        let Some(mut grob) = self.freigeben(g) else {
            return;
        };
        let regen = self.regen;
        let mut fein = Vec::new();
        let (mut alle, mut faellig) = (Vec::new(), regen);
        for (nr, s) in self.im_bereich() {
            faellig = faellig.min(s.grob + GROB_SCHRITT - FEIN_SCHRITT);
            if regen >= s.grob + GROB_SCHRITT {
                alle.push((s.grob, nr));
            }
            if s.plaetze.is_some() {
                faellig = faellig.min(s.fein);
                if regen >= s.fein + FEIN_SCHRITT {
                    fein.push((s.fein, nr));
                }
            }
        }
        self.faellig = faellig;
        // Wer am weitesten zurückliegt, kommt zuerst.
        let vorn = |mut alle: Vec<(f64, Weltseite)>, zahl| {
            alle.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            alle.truncate(zahl);
            alle.into_iter().map(|a| a.1).collect::<Vec<_>>()
        };
        let seiten = vorn(alle, GROB_JE - grob.len());
        grob.extend(seiten.iter().map(|nr| nr.stelle()));
        let (mut wischen, mut fuellen) = (Vec::new(), Vec::new());
        for nr in vorn(fein, FEIN_JE) {
            let Some(s) = self.seiten.get_mut(&nr) else {
                continue;
            };
            if s.grob_genuegt() && s.grob > s.fein + GROB_SCHRITT {
                s.fein = s.grob;
                fuellen.push(nr.stelle());
            } else {
                // Sand auf Steinen gibt es nur fein. Nach langem Regen genügt der letzte
                // Teil davon, sonst hielte eine Seite alle anderen auf.
                s.fein = (s.fein + FEIN_SCHRITT).max(regen - RUECKSTAND);
                wischen.push(nr.stelle());
            }
        }
        let r = &self.verwischen;
        r.fuellen(g, befehle, &self.tafel, &fuellen);
        r.verwischen_fein(g, befehle, &self.tafel, &wischen, nr);
        if grob.is_empty() {
            return;
        }
        let quelle = r.verwischen_grob(g, befehle, &self.tafel, &grob, nr);
        let hoechst = puffer(g, GROB_JE * 4, true);
        befehle.copy_buffer_to_buffer(quelle, 0, &hoechst, 0, hoechst.size());
        let fehlt = Arc::new(AtomicBool::new(true));
        let melder = fehlt.clone();
        befehle.map_buffer_on_submit(&hoechst, wgpu::MapMode::Read, .., move |_| {
            melder.store(false, Ordering::Release);
        });
        for nr in &seiten {
            if let Some(s) = self.seiten.get_mut(nr) {
                s.grob += GROB_SCHRITT;
            }
        }
        self.reste = Some(Reste {
            // Vorn in der Liste stehen die eben geleerten, von ihnen bleibt nichts zu fragen.
            ab: grob.len() - seiten.len(),
            seiten,
            hoechst,
            fehlt,
        });
    }

    /// Entlässt Seiten, die der letzte Durchgang eben fand. Liefert, was dafür im groben
    /// Bild zu leeren ist, oder nichts, solange dessen Ergebnis fehlt.
    fn freigeben(&mut self, g: &Geraet) -> Option<Vec<u32>> {
        let mut leeren = Vec::new();
        let Some(r) = &self.reste else {
            return Some(leeren);
        };
        if !angekommen(g, "sand/verwischen", &r.fehlt) {
            return None;
        }
        let r = self.reste.take()?;
        for (nr, rest) in (r.seiten.iter()).zip(gelesen::<u32>(&r.hoechst).into_iter().skip(r.ab)) {
            let eben = rest < EBEN && self.seiten.get(nr).is_some_and(Seite::grob_genuegt);
            if eben && let Some(s) = self.seiten.remove(nr) {
                self.frei.extend(s.plaetze.into_iter().flatten().flatten());
                // Zog der Bereich inzwischen weg, gibt es dort nichts mehr zu leeren.
                if nr.im_bereich(self.ecke) {
                    leeren.push(nr.stelle() | LEEREN);
                }
            }
        }
        if !leeren.is_empty() {
            self.melden();
        }
        Some(leeren)
    }

    /// Bestellt Kopien aller Seiten, die der Umzug aus dem Fenster `erste` nicht mehr
    /// beschreibt, ohne Fenster aller.
    fn kopien_bestellen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        erste: Option<Weltseite>,
        umzug: bool,
    ) {
        let mut kopien = Vec::new();
        let mut plaetze = Vec::new();
        for (nr, s) in &mut self.seiten {
            if s.kopie.is_some() || s.bestellt || erste.is_some_and(|e| im_fenster(*nr, e)) {
                continue;
            }
            s.kopiert = s.fein;
            for (teil, platz) in s.plaetze.unwrap_or_default().into_iter().enumerate() {
                if let Some(platz) = platz {
                    kopien.push((*nr, teil));
                    plaetze.push(platz);
                    s.bestellt = true;
                }
            }
        }
        let inhalt = (!plaetze.is_empty()).then(|| puffer(g, plaetze.len() * JE_SEITE, true));
        if let Some(ziel) = &inhalt {
            for (k, platz) in plaetze.iter().enumerate() {
                befehle.copy_texture_to_buffer(
                    stelle_im_bild(&self.bild, *platz),
                    stelle_im_puffer(ziel, k),
                    UMFANG,
                );
            }
        }
        self.bestellung = Some(Bestellung {
            erste: erste.unwrap_or_default(),
            regen: self.regen,
            schritt: self.begonnen.unwrap_or_default().into(),
            auftraege: umzug.then(|| puffer(g, VORRAT * 4, true)),
            kopien,
            inhalt,
            fehlt: Arc::new(AtomicBool::new(true)),
        });
    }

    /// Nach den Kernen des Umzugs: Was die Karte vergeben hat, kommt zurück.
    pub fn abschicken(&self, befehle: &mut wgpu::CommandEncoder) {
        let Some(b) = &self.bestellung else {
            return;
        };
        if let Some(ziel) = &b.auftraege {
            befehle.copy_buffer_to_buffer(&self.auftraege, 0, ziel, 0, ziel.size());
        }
        // Die Karte meldet in der Reihenfolge der Bestellung, es zählt die letzte.
        let mut lesen = b.inhalt.iter().chain(&b.auftraege).peekable();
        while let Some(p) = lesen.next() {
            let fehlt = lesen.peek().is_none().then(|| b.fehlt.clone());
            befehle.map_buffer_on_submit(p, wgpu::MapMode::Read, .., move |_| {
                if let Some(f) = fehlt {
                    f.store(false, Ordering::Release);
                }
            });
        }
    }

    pub fn vergroebern(
        &self,
        g: &Geraet,
        d: &mut wgpu::ComputePass<'_>,
        liste: &wgpu::Buffer,
        auswahl: Auswahl,
    ) {
        let gruppe = g.gruppe(
            "Spuren vergröbern",
            &self.grob_layout,
            &[
                self.tafel.as_entire_binding(),
                (&self.bild).into(),
                liste.as_entire_binding(),
                (&self.grob).into(),
            ],
        );
        #[expect(clippy::cast_possible_truncation)]
        let (kern, erste, zahl) = match auswahl {
            Auswahl::Fenster(erste) => (&self.grob_fenster, erste, JE_UMZUG as u32),
            Auswahl::Liste(zahl) => (&self.grob_liste, Weltseite::default(), zahl),
        };
        let [x, z] = [erste.x, erste.z].map(i32::cast_unsigned);
        kern.starten(d, &[&gruppe], [x, z, 0, 0, 0, 0, 0, 0], [16, zahl]);
    }
}

/// Fächer im Puffer für den Spielstand. Ohne Kopie auf der CPU sind höchstens die Seiten
/// im Fenster und die, die der letzte Umzug verliess.
pub const FAECHER: usize = 256;
/// Bit in der Liste, wie in `nah_wandern.wgsl`.
const FENSTERBIT: u32 = 0x2_0000;
/// Bit im Auftrag, wie dort.
const EIGENBIT: u32 = 0x4_0000;
/// Halbe Kommazahl für 0,1 mm. Flacheres kommt nicht in den Spielstand.
const FLACH: u16 = 0x068e;

/// Eine Seite im Puffer für den Spielstand.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fach {
    seite: Weltseite,
    im_fenster: bool,
    /// Bis zu diesem Stand des Regens ist sie verwischt.
    stand: f64,
}

/// Seiten, die beim Schnitt nur auf der Karte liegen.
pub struct Faecher {
    pub punkte: wgpu::Buffer,
    pub liste: wgpu::Buffer,
    belegt: Vec<Option<Fach>>,
}

impl Faecher {
    fn neu(g: &Geraet) -> Self {
        Self {
            punkte: g.speicher("Spurfächer", (FAECHER * JE_SEITE * 2) as u64),
            liste: g.speicher("Spurfächer Liste", FAECHER as u64 * 4),
            belegt: vec![None; FAECHER],
        }
    }
}

impl Gepackt {
    /// Lässt Blöcke weg, in denen nichts zu sehen wäre. Wo `dicke` Sand auf Steinen hat,
    /// bleibt die Form dazu.
    fn ohne_flaches(&self, dicke: Option<&Self>) -> Self {
        let (mut belegt, mut punkte) = ([0; 8], Vec::new());
        let da = |g: &Self, b: usize| g.belegt[b / 32] >> (b % 32) & 1 != 0;
        let bloecke = self.punkte.chunks(BLOCK * BLOCK);
        for (b, p) in (0..256).filter(|b| da(self, *b)).zip(bloecke) {
            let auf = dicke.is_some_and(|d| da(d, b));
            if auf || p.iter().any(|h| h & 0x7fff > FLACH) {
                belegt[b / 32] |= 1 << (b % 32);
                punkte.extend_from_slice(p);
            }
        }
        Self {
            belegt,
            punkte: punkte.into(),
        }
    }

    fn packen(&self, p: &mut Packer) {
        let Self { belegt, punkte } = self;
        belegt.iter().for_each(|w| p.u32(*w));
        spurpack::packen(punkte, p);
    }

    /// `roh`: aus einem älteren Stand, dort stehen die halben Zahlen selbst.
    fn lesen(e: &mut Entpacker<'_>, roh: bool) -> Gelesen<Self> {
        let mut belegt = [0; 8];
        for w in &mut belegt {
            *w = e.u32()?;
        }
        let punkte = if roh {
            bytemuck::pod_collect_to_vec(e.bytes()?)
        } else {
            let bloecke = belegt.iter().map(|w| w.count_ones() as usize).sum();
            spurpack::lesen(bloecke, e)?
        };
        Ok(Self {
            belegt,
            punkte: punkte.into(),
        })
    }
}

/// Was der Spielstand von den Spuren weiss.
#[derive(Default)]
pub struct Geladen {
    regen: f64,
    faecher: Vec<(usize, Fach)>,
}

impl Geladen {
    pub fn lesen(e: &mut Entpacker<'_>) -> Gelesen<Self> {
        let regen = e.f64()?;
        let mut faecher = Vec::new();
        for _ in 0..e.laenge(FAECHER)? {
            let k = e.laenge(FAECHER - 1)?;
            let fach = Fach {
                seite: Weltseite::von_nummer(e.u32()?),
                im_fenster: e.u8()? != 0,
                stand: e.f64()?,
            };
            faecher.push((k, fach));
        }
        Ok(Self { regen, faecher })
    }
}

/// Eine Seite aus dem Spielstand mit dem Stand des Regens, bis zu dem sie verwischt ist, und
/// dem Schritt, in dem sie entstand. Der fehlt in Seiten von vor dem 25. Dezember 2026.
fn seite_lesen(bytes: &[u8], roh: bool) -> Gelesen<(f64, Option<u64>, [Option<Gepackt>; 2])> {
    let mut e = Entpacker::neu(bytes);
    let stand = e.f64()?;
    let form = Gepackt::lesen(&mut e, roh)?;
    let dicke = if e.u8()? == 0 {
        None
    } else {
        Some(Gepackt::lesen(&mut e, roh)?)
    };
    let gilt_bis = (!e.rest().is_empty()).then(|| e.zahl()).transpose()?;
    e.fertig()?;
    Ok((stand, gilt_bis, [Some(form), dicke]))
}

/// Spielstand.
impl Spurlager {
    /// Verteilt alle Seiten ohne Kopie auf die Fächer und schreibt deren Liste. Falsch,
    /// solange die CPU nicht weiss, welche das sind. Wartet nie auf die Karte.
    pub fn faecher_stellen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        ecke: Option<[i32; 2]>,
    ) -> bool {
        if !self.abholen(g) {
            return false;
        }
        let erste = ecke.map(erste_seite);
        let innen = |nr: Weltseite| erste.is_some_and(|e| im_fenster(nr, e));
        if (self.seiten.iter()).any(|(nr, s)| s.kopie.is_none() && !nr.im_bereich(self.ecke)) {
            // Sprang der Bereich weg, hat die Karte noch ihre feinen Punkte, aber keine Stelle.
            self.kopien_bestellen(g, befehle, erste, false);
            self.abschicken(befehle);
            return false;
        }
        let ecke_bereich = self.ecke;
        let mut faecher: BTreeMap<Weltseite, Fach> = (self.seiten.iter())
            .filter(|(nr, s)| s.kopie.is_none() && !innen(**nr))
            .map(|(nr, s)| (*nr, s.fein))
            .chain(erste.into_iter().flat_map(|e| {
                (fensterseiten(e).filter(move |s| s.im_bereich(ecke_bereich)))
                    .map(|s| (s, self.regen))
            }))
            .map(|(seite, stand)| {
                let im_fenster = innen(seite);
                let fach = Fach {
                    seite,
                    im_fenster,
                    stand,
                };
                (seite, fach)
            })
            .collect();
        if faecher.len() > FAECHER {
            // Am Anfang liegen mehr Seiten nur auf der Karte. Ihre Kopien kommen gleich.
            self.kopien_bestellen(g, befehle, erste, false);
            self.abschicken(befehle);
            return false;
        }
        // Wer schon ein Fach hat, behält es, dann ändern sich weniger Kacheln.
        for fach in &mut self.faecher.belegt {
            *fach = fach.and_then(|f| faecher.remove(&f.seite));
        }
        let mut offen = faecher.into_values();
        for fach in self.faecher.belegt.iter_mut().filter(|f| f.is_none()) {
            *fach = offen.next();
        }
        let worte: Vec<u32> = (self.faecher.belegt.iter())
            .map(|f| {
                f.map_or(0, |f| {
                    (f.seite.stelle() + 1) | (u32::from(f.im_fenster) * FENSTERBIT)
                })
            })
            .collect();
        let liste = gefuellt(g, bytemuck::cast_slice(&worte));
        befehle.copy_buffer_to_buffer(&liste, 0, &self.faecher.liste, 0, liste.size());
        true
    }

    pub fn packen(&self, p: &mut Packer) {
        p.f64(self.regen);
        let belegt = || {
            let alle = self.faecher.belegt.iter().enumerate();
            alle.filter_map(|(k, f)| Some((k, (*f)?, (*f)?.seite.nummer()?)))
        };
        p.zahl(belegt().count() as u64);
        for (k, f, nummer) in belegt() {
            let Fach {
                im_fenster, stand, ..
            } = f;
            p.zahl(k as u64);
            p.u32(nummer);
            p.u8(im_fenster.into());
            p.f64(stand);
        }
    }

    /// Kopien, die der Spielstand noch nicht hat, und Seiten, die er vergessen soll.
    pub fn stuecke(&mut self, kennung: u16) -> Vec<Stueck> {
        let mut alle = Vec::new();
        for (nr, s) in &mut self.seiten {
            let Some([Some(form), dicke]) = s.kopie.as_ref().filter(|_| s.eigen && !s.gesichert)
            else {
                continue;
            };
            let Some(nummer) = nr.nummer() else {
                s.gesichert = true;
                self.zu_weit.entgangen(1);
                continue;
            };
            let (stand, gilt_bis) = (s.kopiert, s.gilt_bis);
            let (form, dicke) = (form.clone(), dicke.clone());
            alle.push(Stueck::neu(kennung, nummer, move || {
                let mut p = Packer::default();
                p.f64(stand);
                let dicke = dicke.map(|d| fuer_den_stand(&d));
                let form = fuer_den_stand(&form);
                form.ohne_flaches(dicke.as_ref()).packen(&mut p);
                p.u8(dicke.is_some().into());
                if let Some(d) = dicke {
                    d.packen(&mut p);
                }
                p.zahl(gilt_bis);
                p.0
            }));
            s.gesichert = true;
            self.im_stand.insert(nummer);
        }
        let seiten = &self.seiten;
        self.im_stand.retain(|nr| {
            let seite = seiten.get(&Weltseite::von_nummer(*nr));
            let bleibt = seite.is_some_and(|s| s.kopie.is_some());
            if !bleibt {
                alle.push(Stueck::weg(kennung, *nr));
            }
            bleibt
        });
        alle
    }

    /// Stücke aus einem Stand, den dieses Programm nicht versteht.
    pub fn vergessen(&mut self, stuecke: impl Iterator<Item = u32>) {
        self.im_stand.extend(stuecke);
    }

    /// Legt die Seiten aus dem Spielstand über die heutigen. Das grobe Bild entsteht neu, auf
    /// der Karte liegt danach keine. Eine Seite, die ihren Schritt nicht nennt, gilt bis
    /// `schritt`. Wartet auf die Karte.
    ///
    /// # Errors
    /// Wenn die Karte versagt.
    #[expect(clippy::cast_possible_truncation)]
    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: Spuren aus dem Spielstand"
    )]
    pub fn herstellen(
        &mut self,
        g: &Geraet,
        geladen: &Geladen,
        schritt: u64,
        [stuecke, alte]: [&[(u32, Vec<u8>)]; 2],
    ) -> Result<(), String> {
        let warten = |g: &Geraet| {
            let ergebnis = g.abwarten();
            ergebnis.map(|_| ()).map_err(|e| e.to_string())
        };
        // Was schon da ist, kommt von der Karte, dann gehört jeder Platz wieder dem Vorrat.
        warten(g)?;
        self.abholen(g);
        let mut b = g.device.create_command_encoder(&Default::default());
        self.kopien_bestellen(g, &mut b, None, false);
        self.abschicken(&mut b);
        g.sofort_einreichen([b.finish()]);
        warten(g)?;
        self.abholen(g);
        (self.bestellung, self.reste, self.begonnen) = (None, None, None);
        (self.auszug, self.vorlauf) = (None, None);
        let vorher: Vec<u32> = (self.im_bereich())
            .map(|(nr, _)| nr.stelle() | LEEREN)
            .collect();
        self.seiten.retain(|_, s| s.kopie.is_some());
        for s in self.seiten.values_mut() {
            (s.plaetze, s.fein, s.grob) = (None, s.kopiert, s.kopiert);
            s.grobbild = None;
            s.geschrieben = s.geschrieben.min(s.kopiert);
        }
        self.frei = (0..PLAETZE).collect();
        self.im_stand = stuecke.iter().map(|s| s.0).collect();
        self.offen.clear();
        let ablage = &self.ablage;
        let mut punkte = vec![0; JE_SEITE / 2];
        let mut seite = |nr, (stand, gilt_bis), haelften: [Option<Gepackt>; 2], gesichert| {
            let kopie = haelften.map(|h| {
                h?.auspacken(&mut punkte);
                Some(ablage.gepackt(&punkte))
            });
            let neu = Seite {
                kopie: Some(kopie),
                gesichert,
                eigen: true,
                geschrieben: stand,
                gilt_bis,
                fein: stand,
                kopiert: stand,
                grob: stand,
                ..Seite::default()
            };
            self.seiten.insert(nr, neu);
        };
        for (liste, roh) in [(alte, true), (stuecke, false)] {
            for (nr, bytes) in liste {
                let gelesen = seite_lesen(bytes, roh);
                let gelesen = gelesen.map_err(|e| format!("Spurseite {nr}: {e}"))?;
                let (stand, gilt_bis, kopie) = gelesen;
                let zeit = (stand, gilt_bis.unwrap_or(schritt));
                seite(Weltseite::von_nummer(*nr), zeit, kopie, !roh);
            }
        }
        let roh: Vec<u32> = g.zuruecklesen(&self.faecher.punkte)?;
        self.faecher.belegt = vec![None; FAECHER];
        for (k, f) in &geladen.faecher {
            self.faecher.belegt[*k] = Some(*f);
            let punkte = &roh[k * JE_SEITE / 2..][..JE_SEITE / 2];
            let [form, dicke] = [0, 16].map(|weit| {
                let halb: Vec<u16> = punkte.iter().map(|w| (w >> weit) as u16).collect();
                let leer = halb.iter().all(|h| *h == 0);
                (!leer).then(|| Gepackt::neu(&halb))
            });
            if form.is_none() && dicke.is_none() {
                continue;
            }
            let form = form.unwrap_or_default();
            // In den Fächern liegt, was das Nahfeld beim Schnitt oder kurz davor noch schrieb.
            seite(f.seite, (f.stand, schritt), [Some(form), dicke], false);
        }
        self.regen = geladen.regen;
        self.faellig = 0.0;

        let r = &self.verwischen;
        for (k, teil) in (0..).zip(vorher.chunks(GROB_JE)) {
            let mut b = g.device.create_command_encoder(&Default::default());
            r.verwischen_grob(g, &mut b, &self.tafel, teil, k);
            g.sofort_einreichen([b.finish()]);
        }
        // Ausserhalb des Bereichs entsteht das grobe Stück erst, wenn er dorthin zieht.
        let nummern: Vec<_> = self.im_bereich().map(|(nr, _)| nr).collect();
        // Jede Seite steht kurz an ihrem Platz, das grobe Bild liest sie von dort.
        for teil in nummern.chunks(PLAETZE as usize / 2) {
            let (mut plaetze, mut punkte) = (Vec::new(), Vec::new());
            for nr in teil {
                let Some(s) = self.seiten.get_mut(nr) else {
                    continue;
                };
                let mut belegt = [None; 2];
                for (k, platz) in s.kopie.iter().flatten().zip(&mut belegt) {
                    let Some(k) = k else { continue };
                    let (p, _) = k.punkte().map_err(|e| format!("Spurseite {nr:?}: {e}"))?;
                    punkte.extend_from_slice(&p);
                    self.ablage.weglegen([k]);
                    *platz = Some(plaetze.len() as u32);
                    plaetze.push(plaetze.len() as u32);
                }
                s.plaetze = Some(belegt);
            }
            g.schreiben(&self.tafel, &self.worte());
            let quelle = gefuellt(g, bytemuck::cast_slice(&punkte));
            let liste: Vec<[u32; 4]> = teil.iter().map(|nr| [nr.stelle(), 0, 0, 0]).collect();
            let auswahl = g.speicher("Spuraufträge", size_of_val(&liste[..]) as u64);
            g.schreiben(&auswahl, &liste);
            let mut b = g.device.create_command_encoder(&Default::default());
            for platz in &plaetze {
                b.copy_buffer_to_texture(
                    stelle_im_puffer(&quelle, *platz as usize),
                    stelle_im_bild(&self.bild, *platz),
                    UMFANG,
                );
            }
            self.vergroebern(
                g,
                &mut b.begin_compute_pass(&Default::default()),
                &auswahl,
                Auswahl::Liste(teil.len() as u32),
            );
            g.sofort_einreichen([b.finish()]);
            warten(g)?;
            for nr in teil {
                if let Some(s) = self.seiten.get_mut(nr) {
                    s.plaetze = None;
                }
            }
        }
        self.nachholen(g);
        self.melden();
        warten(g)
    }

    /// Verwischt das grobe Bild aller Seiten auf den heutigen Stand des Regens.
    fn nachholen(&mut self, g: &Geraet) {
        for wurf in 0.. {
            let mut offen = Vec::new();
            let ecke = self.ecke;
            for (nr, s) in (self.seiten.iter_mut()).filter(|(nr, _)| nr.im_bereich(ecke)) {
                // Mehr ändert kaum noch etwas.
                s.grob = s.grob.max(self.regen - GROB_RUECKSTAND);
                if self.regen >= s.grob + GROB_SCHRITT {
                    s.grob += GROB_SCHRITT;
                    offen.push(nr.stelle());
                }
            }
            if offen.is_empty() {
                return;
            }
            for teil in offen.chunks(GROB_JE) {
                let mut b = g.device.create_command_encoder(&Default::default());
                let r = &self.verwischen;
                r.verwischen_grob(g, &mut b, &self.tafel, teil, wurf);
                g.sofort_einreichen([b.finish()]);
            }
        }
    }

    /// Bringt nach [`Self::herstellen`] die Seiten um `ecke` auf die Karte.
    pub fn fenster_laden(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        ecke: [i32; 2],
    ) {
        let aus_grob = self.laden(g, befehle, erste_seite(ecke));
        // Damit schon der erste Umzug offene Seiten vorfindet.
        self.vorsorgen(erste_seite(ecke));
        let tafel = gefuellt(g, bytemuck::cast_slice(&self.worte()));
        befehle.copy_buffer_to_buffer(&tafel, 0, &self.tafel, 0, tafel.size());
        self.verwischen.fuellen(g, befehle, &self.tafel, &aus_grob);
    }
}
