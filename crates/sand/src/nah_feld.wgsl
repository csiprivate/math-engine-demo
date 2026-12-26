// Zustand des 1-mm-Nahfelds und gemeinsame Zugriffe. Setzt gemeinsam.wgsl,
// zone.wgsl und eine der beiden Bindungsdateien voraus.

const NK = 2560;
const ZELLEN = 6553600u;
// Kacheln je Kante, 16 x 16 Zellen.
const T = 160;
const KACHELN = 25600u;

struct Direkt {
    nr: u32,
    // Naesse der obersten Erde durch Regen, 0..1 in je 16 Bit: nackt und unter Laub.
    erdnass: u32,
    // Ecke des Feldes in ganzen Millimetern der Welt.
    ecke: vec2i,
    // Bit 0: alle Kacheln rechnen (nur Pruefung).
    schalter: u32,
    versatz: vec2i,
}
var<immediate> direkt: Direkt;

const SEITE = 0u;
const UHR = 25600u;
const GRUND = 51200u;
const WACH = 76800u;
const BERUEHRT = 102400u;
// Bit 0: Bildstufen veraltet, Bit 1: grobes Feld veraltet.
const BILD = 128000u;
// Zwischenstand beim Verschieben.
const ALT = 153600u;
// 1, wo in der Kachel ein ruhender Stein ueber dem Sand liegt.
const STEINIG = 179200u;
// 1, wenn die Steine der Kachel neu einzutragen sind.
const SCHMUTZ = 204800u;
// Je Seite zu 0,256 m im ganzen Gebiet: 1, wo Sand auf Stein liegen kann.
const DECKSEITE = 230400u;

// Abschnitte im Puffer `korn`, je ZELLEN lang. Korn und Auflage haben zwei Seiten.
const AUFLAGE = 13107200u;
const BASIS = 26214400u;
const STEIN = 32768000u;

const LISTE_A = 16u;
const LISTE_B = 25616u;
const LISTE_C = 51216u;
const LISTE_D = 76816u;

// Konten: je 64 Bit als zwei Zahlen.
const VORRAT = 0u;
const ZUGANG = 2u;
const WASSER_ZU = 4u;
const WASSER_AB = 6u;
const GESCHUETTET = 8u;
// Reste unter einem Nanometer je grober Zelle, in 1/1024.
const REST = 10u;
const MESS = 16u;
// Von aussen uebernommene Aenderung der Form in nm, 64 Bit mit Vorzeichen.
const UEBERTRAG = 14u;
// Zahl der Stellen, an denen ein ruhender Stein kam, ging oder sich verschob.
const STEINWECHSEL = 32u;
// Je grober Zelle unter dem Nahfeld die zuletzt abgeglichenen Summen: Menge
// hoch und tief, Wasser, Film, Verdichtung.
const EINTRITT = 48u;
// Stand des groben Felds beim letzten Folgen, 88 x 88 Zellen: Hoehe, Naesse, Zone.
const ABZUG = 32048u;
const ABZUG_N = 88;
const ABZUG_Z = 7744u;
// Fuer den Klang, laufend weitergezaehlt: 8 x 8 Felder zu je fuenf Zahlen, dann
// Geschuettetes, Ecke und Schritt. Siehe klang.rs.
const KLANG = 55280u;
// Hoechster Boden unter dem Brett in 32 Abschnitten laengs, siehe geraet.wgsl.
const BRETTBODEN = 55608u;
// Wache Kacheln, gezaehlt in diesem Schritt und im letzten.
const WACHE = BRETTBODEN + 32u;
// Steht in der Folge der wirkenden Koerper nach allen anderen.
const WERKZEUG = 0x7fffffffu;

struct Stand { wasser: u32, film: u32, dicht: u32, mobil: u32 }
fn stand_lesen(u: u32) -> Stand {
    return Stand(u & 0x1fffu, (u >> 13u) & 0x1ffu, (u >> 22u) & 0x7fu, u >> 29u);
}
fn stand_packen(s: Stand) -> u32 {
    return min(s.wasser, 0x1fffu) | (min(s.film, 0x1ffu) << 13u) | (min(s.dicht, 0x7fu) << 22u) | (min(s.mobil, 7u) << 29u);
}
// Volle Poren: 21 mm Wasser in 50 mm Sand.
const SATT = 5250u;
const SETZUNG_NM = 37000;

fn zelle(p: vec2i) -> u32 { return u32(p.y * NK + p.x); }
fn kachel(p: vec2i) -> u32 { return u32((p.y >> 4u) * T + (p.x >> 4u)); }
fn seite_von(k: u32) -> u32 { return atomicLoad(&kacheln[SEITE + k]) * ZELLEN; }
fn welt(p: vec2i) -> vec2f { return (vec2f(direkt.ecke + p) + 0.5) * 0.001; }

// Halbe Kante des Gebiets in mm. Alles darunter teilt sich in ganze Millimeter:
// grobe Zellen zu 32, Seiten der Spuren zu 256.
const HALB_MM = 32768;
// Platz der Ecke des Nahfelds in mm, wie `platzecke` in nah.rs. Das Nahfeld liegt immer ganz
// im Bereich, kann aber ueber das Ende der Felder reichen. Zellen und Seiten zaehlen darum ab
// hier ohne Umlauf weiter, erst der Zugriff nimmt mit `im_feld` den Platz.
fn platzecke() -> vec2i { return (direkt.ecke + HALB_MM) & vec2i(2 * HALB_MM - 1); }
fn im_feld(c: vec2i) -> vec2i { return c & vec2i(2047); }
fn feldstelle(c: vec2i) -> u32 { let q = im_feld(c); return u32(q.y * 2048 + q.x); }

// Meter in Nanometer, bei Ueberlauf umlaufend. Der Weg ueber 1/1024 m bleibt in
// f32 exakt, damit jeder Durchlauf und die CPU auf dieselbe Zahl kommen.
fn nm(h: f32) -> i32 {
    let q = floor(h * 1024.0);
    let k = i32(q);
    return k * 976562 + (k >> 1u) + i32(floor((h * 1024.0 - q) * 976562.5));
}
// Stuetzpunkte des Untergrunds liegen alle 32 mm in der Mitte ihrer Zelle. Gerechnet
// wird in halben Millimetern und ganzen Nanometern, damit beide Seiten einer
// Kachelkante dieselbe Hoehe sehen.
fn grund_stelle(p: vec2i) -> vec2i { return (platzecke() + p) * 2 + 1 - 32; }
fn grund_nm(c: vec2i) -> i32 {
    return nm(textureLoad(f_grund, im_feld(c), 0).x);
}
fn anteil(a: i32, b: i32, f: i32) -> i32 {
    let d = b - a;
    return a + (d / 64) * f + ((d % 64) * f) / 64;
}
fn sohle(p: vec2i) -> i32 {
    let q = grund_stelle(p);
    let c = q >> vec2u(6u);
    let f = q & vec2i(63);
    return anteil(anteil(grund_nm(c), grund_nm(c + vec2i(1, 0)), f.x),
        anteil(grund_nm(c + vec2i(0, 1)), grund_nm(c + vec2i(1, 1)), f.x), f.y);
}
// Schichten zaehlen in Nanometern ohne Vorzeichen bis 4,29 m, Unterschiede mit
// Vorzeichen nur bis 2,147 m. Hier bleibt eine dicke Schicht dick, und eine
// duenne endet bei null.
fn schicht_plus(s: u32, d: i32) -> u32 {
    if d < 0 { return s - min(s, u32(-d)); }
    return s + min(u32(d), 0xffffffffu - s);
}
// Eine Hoehendifferenz in m, der ganze Umlaeufe der Nanometer fehlen. Gilt, solange
// der wahre Wert unter 2,147 m liegt.
fn ohne_umlauf(d: f32) -> f32 { return d - 4.294967296 * round(d / 4.294967296); }

// Hoehe in Metern aus Schicht und Setzung ueber dem Untergrund.
fn hoehe_m(p: vec2i, s: u32, dicht: u32) -> f32 {
    let q = grund_stelle(p);
    let c = q >> vec2u(6u);
    let f = vec2f(q & vec2i(63)) / 64.0;
    let a = textureLoad(f_grund, im_feld(c), 0).x;
    let b = textureLoad(f_grund, im_feld(c + vec2i(1, 0)), 0).x;
    let d = textureLoad(f_grund, im_feld(c + vec2i(0, 1)), 0).x;
    let e = textureLoad(f_grund, im_feld(c + vec2i(1, 1)), 0).x;
    let setzung = dicht * u32(SETZUNG_NM);
    let schicht = select(-f32(setzung - s), f32(s - setzung), s >= setzung);
    return mix(mix(a, b, f.x), mix(d, e, f.x), f.y) + schicht * 1e-9;
}

// --- Steine -------------------------------------------------------------------

// Ruhender Stein ueber einer Zelle: 22 Bit Oberkante in 10 Mikrometern ab
// -12 m, das reicht bis 29,9 m,
// 10 Bit Dicke in mm. 0 heisst frei, 1023 reicht bis in den Grund.
const STEIN_TIEF = 1023u;
fn stein_packen(oben: f32, dicke: f32) -> u32 {
    return (u32(clamp((oben + 12.0) * 100000.0, 1.0, 4194303.0)) << 10u) | u32(clamp(dicke * 1000.0, 0.0, 1023.0));
}
fn stein_oben(u: u32) -> f32 { return f32(u >> 10u) * 1e-5 - 12.0; }
fn stein_oben_nm(u: u32) -> i32 { return bitcast<i32>((u >> 10u) * 10000u - 3410065408u); }

// Sand liegt auf festem Fels, der bis an die Oberflaeche in ihm steckt. Bei losen
// Steinen gilt nach aussen der Sand unter ihnen, sonst drueckt die Physik einen
// bedeckten Stein aus dem Boden. Sand auf hohen Bloecken zeigt nur die Decke.
fn liegt_auf_fels(p: vec2i, z: u32) -> bool {
    let st = korn[zelle(p) + STEIN];
    if (st & STEIN_TIEF) != STEIN_TIEF || korn[z + AUFLAGE] == 0u { return false; }
    // Hoehen in Nanometern laufen bei 2,1 m um. Den grossen Abstand entscheiden
    // darum Meter, die feine Grenze ganze Zahlen.
    if stein_oben(st) - hoehe_m(p, korn[z], 0u) > 1.0 { return false; }
    return stein_oben_nm(st) - sohle(p) - bitcast<i32>(korn[z]) < 40000000;
}
// Hoehe nach aussen, in nm und in m.
fn boden_nm(p: vec2i, z: u32, dicht: u32) -> i32 {
    if liegt_auf_fels(p, z) { return stein_oben_nm(korn[zelle(p) + STEIN]) + bitcast<i32>(korn[z + AUFLAGE]); }
    return sohle(p) + bitcast<i32>(korn[z]) - i32(dicht) * SETZUNG_NM;
}
fn boden_m(p: vec2i, z: u32, dicht: u32) -> f32 {
    if liegt_auf_fels(p, z) { return oberflaeche_m(p, z, dicht); }
    return hoehe_m(p, korn[z], dicht);
}
// Oberste Flaeche einer Zelle in m: freier Sand oder die Decke auf dem Stein.
fn oberflaeche_m(p: vec2i, z: u32, dicht: u32) -> f32 {
    let st = korn[zelle(p) + STEIN];
    if st != 0u { return stein_oben(st) + f32(korn[z + AUFLAGE]) * 1e-9; }
    return hoehe_m(p, korn[z], dicht);
}
fn deckseite(p: vec2i) -> u32 {
    let s = ((platzecke() + p) >> vec2u(8u)) & vec2i(255);
    return DECKSEITE + u32(s.y * 256 + s.x);
}

// --- Stand des groben Felds unter dem Nahfeld ---------------------------------

fn grob_ecke() -> vec2i { return platzecke() / 32; }
// Wie `floor(grob_zelle(welt(p)))`, aber ohne Umlauf.
fn grobe_zelle(p: vec2i) -> vec2i { return (platzecke() + p - 16) >> vec2u(5u); }
fn abzug_stelle(c: vec2i) -> u32 {
    let q = clamp(c - grob_ecke() + 4, vec2i(0), vec2i(ABZUG_N - 1));
    return ABZUG + u32(q.y * ABZUG_N + q.x);
}
struct Grobnass { wasser: i32, film: i32, dicht: i32 }
// Vier Nachbarn mit ganzzahligen Gewichten, damit Zunahme und Abnahme sich genau
// aufheben. Einheiten wie in `stand`.
fn grobnass_mischen(p: vec2i, u: array<u32, 4>) -> Grobnass {
    let f = grund_stelle(p) & vec2i(63);
    var w = 0; var l = 0; var d = 0;
    for (var k = 0; k < 4; k++) {
        let g = select(64 - f.x, f.x, (k & 1) == 1) * select(64 - f.y, f.y, k > 1);
        w += i32(u[k] & 0x7fffu) * g;
        l += i32((u[k] >> 15u) & 0x1ffu) * g;
        d += i32(u[k] >> 24u) * g;
    }
    return Grobnass((w + 8192) / 16384, (l + 2048) / 4096, (d + 4112) / 8224);
}
fn abzug_nass(p: vec2i) -> Grobnass {
    let c = grund_stelle(p) >> vec2u(6u);
    var u: array<u32, 4>;
    for (var k = 0; k < 4; k++) { u[k] = atomicLoad(&konten[abzug_stelle(c + vec2i(k & 1, k >> 1)) + ABZUG_Z]); }
    return grobnass_mischen(p, u);
}

// --- Konten -------------------------------------------------------------------

fn buchen64(konto: u32, lo: u32, hi: i32) {
    let alt = atomicAdd(&konten[konto], lo);
    atomicAdd(&konten[konto + 1u], bitcast<u32>(hi) + u32(alt + lo < alt));
}
fn buchen(konto: u32, menge: u32) {
    let alt = atomicAdd(&konten[konto], menge);
    if alt + menge < alt { atomicAdd(&konten[konto + 1u], 1u); }
}
fn abbuchen(konto: u32, menge: u32) {
    let alt = atomicSub(&konten[konto], menge);
    if alt < menge { atomicSub(&konten[konto + 1u], 1u); }
}
fn guthaben(konto: u32) -> f32 {
    // Als Zahl mit Vorzeichen: Ein ueberzogenes Fach gibt nichts mehr her.
    let hoch = bitcast<i32>(atomicLoad(&konten[konto + 1u]));
    return max(f32(hoch) * 4294967296.0 + f32(atomicLoad(&konten[konto])), 0.0);
}

// Umsatz einer Kachel in 2^14 nm mm2 mm, dazu Feuchte 0..255 und Hoehe in m.
fn rutschen_melden(nr: u32, umsatz: u32, feuchte: u32, h: f32) {
    if umsatz == 0u { return; }
    let t = vec2u(nr % 160u, nr / 160u);
    let k = KLANG + (t.y / 20u * 8u + t.x / 20u) * 5u;
    atomicAdd(&konten[k], umsatz);
    let teil = array<u32, 4>(min(feuchte, 255u), u32(clamp((h + 6.0) * 16.0, 0.0, 255.0)), t.x, t.y);
    for (var i = 0u; i < 4u; i++) { atomicAdd(&konten[k + 1u + i], (umsatz * teil[i]) >> 8u); }
}

fn mischen(u: u32) -> u32 {
    var x = u * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return (x >> 22u) ^ x;
}
fn wuerfel(p: vec2i) -> u32 { return mischen(bitcast<u32>(p.x) ^ mischen(bitcast<u32>(p.y))); }

// Glattes Rauschen 0..1023 in Zellen von `mm`, ganzzahlig und damit auf der CPU
// gleich nachzurechnen. Um 37 Grad gedreht, sonst zeichnet sich das Raster ab.
fn koernung(w: vec2i, mm: i32) -> i32 {
    let m = mm * 5;
    let q = vec2i(w.x * 4 + w.y * 3, w.y * 4 - w.x * 3) + m * 8192;
    let c = q / m;
    let f = q % m;
    let a = i32(wuerfel(c) & 1023u); let b = i32(wuerfel(c + vec2i(1, 0)) & 1023u);
    let d = i32(wuerfel(c + vec2i(0, 1)) & 1023u); let e = i32(wuerfel(c + 1) & 1023u);
    return ((a * (m - f.x) + b * f.x) * (m - f.y) + (d * (m - f.x) + e * f.x) * f.y) / (m * m);
}
// Schollen: fester und lockerer Sand wechselt in Stuecken von ein bis drei cm.
fn scholle(w: vec2i) -> i32 { return (2 * koernung(w, 27) + koernung(w, 12)) / 3; }
