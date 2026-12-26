// Bindungen fuer den Schritt im Nahfeld.

const NAH = 2.56;
struct Koerper {
    ort_radius: vec4f,
    vorher_masse: vec4f,
    lage: vec4f,
    groesse_id: vec4f,
    tempo: vec4f,
    drehung: vec4f,
}
struct Eingriff { ort_radius: vec4f, weg_art: vec4f }
struct Leib {
    ort: vec4f,
    vorher: vec4f,
    // Quadratische Form: xx, yy, zz, xy und xz, yz; dann Kontonummer und wie weit sich
    // seine Enden im Schritt drehen, in m.
    a: vec4f,
    b: vec4f,
    // Siehe `laengsachse`.
    achse: vec4f,
    // In m/s. Ueber `vorher` allein ist es nicht bekannt, Holz wirkt nicht in jedem Schritt.
    tempo: vec4f,
}
// Ein ruhender Stein, wie er im Nahfeld eingetragen ist. Radius 0 heisst keiner.
struct Ruhe { ort: vec4f, lage: vec4f, halb: vec4f }
// `leib` gilt fuer den n-ten wirkenden Koerper, das uebrige fuer den mit dieser Nummer.
// `wem.x`: Kennung des Koerpers, dem das Konto gehoert, `wem.yz` ob und als wievielter er
// in diesem Schritt wirkt. In der ersten Reihe ist `wem.w` die groesste bisherige Zahl der
// Koerper: Nach dem Laden sind es oft weniger, was hinten noch steht, muss abfliessen.
// `wechsel`: ob er in diesem Schritt neu einzutragen ist, wie viele Kreise das braucht, der
// erste davon oder -1, wenn keiner mehr frei ist, und ihre Zugabe in m.
struct JeKoerper { leib: Leib, ruhe: Ruhe, wem: vec4f, wechsel: vec4f,
    // Wo es zuletzt gewirkt hat, und seit wie vielen Durchgaengen es nur noch Sand ablegt.
    // Nur fuer laengliche Koerper.
    stelle: vec4f }
// Je Koerper 64 Worte, die erste Reihe gehoert dem Werkzeug: 16 Gewichte der Faecher,
// ihr Guthaben zu Beginn des Schritts als Kommazahl und die 16 Konten zu 64 Bit. Wer im
// Schritt den laufenden Stand laese, bekaeme je nach Reihenfolge der Kacheln etwas anderes.
// Gewichte und Anfang gelten wie `leib` fuer den n-ten wirkenden.
const GEWICHTE = 0u;
const ANFANG = 16u;
const SEKTOREN = 32u;
fn reihe(k: u32) -> u32 { return select(k + 1u, 0u, k == WERKZEUG) * 64u; }
const WECHSEL = 256u;
struct Zustand {
    anzahl: u32,
    art: u32,
    alter: u32,
    seite: u32,
    ort: vec4f,
    // xy Blickrichtung, zw wo der geschuettete Strahl aufprallt.
    richtung: vec4f,
    // Ebene des Bodens unter dem Werkzeug: Hoehe, Neigung x und z, Feuchte.
    ebene: vec4f,
    // x das letzte Werkzeug, yz der letzte Tritt, w 1 nach dem Schuetten.
    neben: vec4f,
    // Der laufende Tritt: Tiefe, Nicken, Rollen, Drehung der Sohle.
    tritt: vec4f,
    // Tempo in m/s, Rutschweg und Schleifspur in mm, Schritte seit dem Aufsetzen.
    gang: vec4f,
    // Staerkster Aufprall der letzten Schritte, nur fuer die Spritzer im Bild: Ort
    // und Radius, Tempo in m/s und die Schritte, die er noch gilt.
    prall_ort: vec4f,
    prall_tempo: vec4f,
    // Gegrabener Boden im Vorrat: Menge in nm, Feuchte
    // des obersten 0..1, davon feuchte Menge in nm, Anteil Humus.
    aushub: vec4f,
    // Brett: Mitte der Unterseite und halbe Laenge, 0 heisst nicht da.
    brett_ort: vec4f,
    // xy quer zum Brett, vom Spieler weg, dazu die Neigung laengs und quer.
    brett_lage: vec4f,
    // Tempo in m/s, Naesse des Holzes, Hoehe ohne Stein darunter.
    brett_weg: vec4f,
    // Oberkante eines Steins im Weg, ein Zustand, letzter Anstieg in m, Kippen durch
    // den Stein. Zustand 1: hebt sich ueber ihn, 2: ist hoch genug, 3: ohne Druck
    // noch nicht ueber dem, was im Weg liegt, -1: eben erst da.
    brett_stein: vec4f,
    // Spitze des Stocks und halbe Breite der Rille, 0 heisst nicht da.
    stock_ort: vec4f,
    // Spitze im Schritt davor und wie weit sie im Sand steckt, 0..1.
    stock_alt: vec4f,
    // Geglaettetes Tempo in m/s, Boden an alter und neuer Spitze.
    stock_weg: vec4f,
    // Strecke, auf der er im Schritt davor geschnitten hat.
    stock_vor: vec4f,
    // x wie tief der Boden beim Aufsetzen des Fusses schon festgetreten war, in m, y 1 auf
    // umgegrabenem. z Hoehe der Mitte beim Schuetten,
    // w wie weit es dabei hoechstens fiel.
    betreten: vec4f,
    // Kreise, in denen Steine neu einzutragen sind.
    wechsel: array<vec4f, WECHSEL>,
}

// Kornmenge je Zelle als lockere Schichthoehe in Nanometern, zwei Seiten. Dahinter
// Auflage auf Steinen, Bezugsform und Steine, siehe nah_feld.wgsl.
@group(0) @binding(0) var<storage, read_write> korn: array<u32>;
// Porenwasser (13 Bit, 4 Mikrometer), Film (9 Bit, 10 Mikrometer),
// Verdichtung (7 Bit), Beweglichkeit (3 Bit), zwei Seiten.
@group(0) @binding(1) var<storage, read_write> stand: array<u32>;
// Je Kachel, in Abschnitten: Seite, Uhr, Weckgrund, Auswahl, beruehrt, Bild.
@group(0) @binding(2) var<storage, read_write> kacheln: array<atomic<u32>>;
// Vier Listen: bewegte, nasse, von Werkzeug oder Koerper beruehrte und
// ueberstroemte Kacheln. Vorn die Zaehler fuer indirekte Aufrufe.
@group(0) @binding(3) var<storage, read_write> liste: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> konten: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> zustand: Zustand;
// Je Block zu 8 mm: mittlere Hoehe, Haftung, Bruch, Zahl beweglicher Zellen,
// kleinste Menge.
@group(0) @binding(6) var<storage, read_write> block: array<u32>;
// Im letzten Eintrag steht die Zahl der Koerper.
@group(0) @binding(7) var<storage, read> leiber: array<Koerper>;
fn koerper_zahl() -> u32 { return u32(leiber[arrayLength(&leiber) - 1u].ort_radius.x); }
@group(0) @binding(22) var<storage, read_write> je_koerper: array<JeKoerper>;
@group(0) @binding(23) var<storage, read_write> faecher: array<atomic<u32>>;
@group(0) @binding(8) var<uniform> griff: Eingriff;
@group(0) @binding(9) var f_grund: texture_2d<f32>;
@group(0) @binding(10) var f_wasser: texture_2d<f32>;
@group(0) @binding(11) var f_flaeche: texture_2d<f32>;
@group(0) @binding(12) var f_filter: sampler;
@group(0) @binding(13) var aus_hoehe: texture_storage_2d<r32float, write>;
@group(0) @binding(14) var aus_feuchte: texture_storage_2d<rgba16float, write>;
// Abweichung des Films vom groben Feld und der Hoehe von der Grundform, in m.
@group(0) @binding(15) var aus_zusatz: texture_storage_2d<rg16float, write>;
@group(0) @binding(16) var f_hindernis: texture_2d<f32>;
// Wie `f_hindernis`, dazu die Steine, die auf anderen liegen.
@group(0) @binding(25) var f_steinhoch: texture_2d<f32>;

struct WasserProbe { tiefe: f32, spiegel: f32, tempo: vec2f }
fn wasser_bei(xz: vec2f) -> WasserProbe {
    let uv = feld_uv(xz);
    let w = textureSampleLevel(f_wasser, f_filter, uv, 0.0);
    let h = textureSampleLevel(f_flaeche, f_filter, uv, 0.0).x;
    return WasserProbe(w.x, h + w.x, w.yz / max(w.x, 0.02));
}
// Wassertiefe der Zelle am Ort, ohne die Nachbarn. An einer Felsstufe gaebe der
// Spiegel der oberen Stufe sonst auch der unteren Wasser.
fn wasser_hier(xz: vec2f) -> f32 {
    return textureLoad(f_wasser, feld_platz(xz, 1024u), 0).x;
}
// Was der Spieler haelt, auch ohne damit zu arbeiten.
@group(0) @binding(17) var<uniform> halter: Eingriff;
// x Anteil Erde, y Humus der obersten Lage, siehe grob.rs.
@group(0) @binding(18) var f_erde: texture_2d<f32>;
// Tiefste Grabung und Humus der Schuettung, siehe umgraben.wgsl.
@group(0) @binding(19) var<storage, read> misch: array<u32>;
// Hoehe der unberuehrten Oberflaeche je grober Zelle.
@group(0) @binding(20) var<storage, read> ruhe: array<f32>;
// Baumstaemme und anderes, woran auch Steine stossen, siehe `szene::Gefuehrt`.
struct Gefuehrt { ort: vec4f, lage: vec4f, halb: vec4f, tempo: vec4f, drehung: vec4f }
@group(0) @binding(21) var<storage, read> gefuehrt: array<Gefuehrt, 32>;
// Karte der Sohle, siehe sohle.rs.
@group(0) @binding(24) var f_sohle: texture_2d<f32>;

fn erde_bei(xz: vec2f) -> f32 { return textureSampleLevel(f_erde, f_filter, feld_uv(xz), 0.0).x; }
// Anteil Erde und deren Feuchte ohne Regen.
fn grund_bei(xz: vec2f) -> vec2f { return textureSampleLevel(f_erde, f_filter, feld_uv(xz), 0.0).xz; }
