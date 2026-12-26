// Einfacher Abdruck bewegter Koerper ausserhalb des Nahfelds, auf 32 mm. Setzt
// gemeinsam.wgsl und zone.wgsl voraus.

struct Direkt { nr: u32, saat: u32, nah: vec2i, nah_an: u32, wandert: u32, bereich: vec2i }
var<immediate> direkt: Direkt;

struct Koerper {
    ort_radius: vec4f,
    vorher_masse: vec4f,
    lage: vec4f,
    groesse_id: vec4f,
    tempo: vec4f,
    drehung: vec4f,
}
@group(0) @binding(0) var f_grund: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> korn: array<atomic<u32>>;
@group(0) @binding(2) var<storage, read> nass: array<u32>;
@group(0) @binding(3) var<storage, read_write> wach: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read> leiber: array<Koerper>;

const N = 2048;
const ZELLE = BODEN_ZELLE;
// Gerechnet wird in 256 nm, damit die Summe eines Koerpers in 32 Bit passt.
const SCHRITT = 256.0e-9;

fn drehen(q: vec4f, v: vec3f) -> vec3f { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
// Zellen zaehlen hier ab der Ecke des Bereichs, siehe zone.wgsl.
fn platz(p: vec2i) -> vec2i { return platz_von(p, N, direkt.bereich); }
fn stelle(p: vec2i) -> u32 { let q = platz(p); return u32(q.y * N + q.x); }
fn kachelstelle(p: vec2i) -> i32 { let k = platz(p) / 8; return k.y * 256 + k.x; }
fn ort(p: vec2i) -> vec2f { return ((vec2f(weltzelle(p, N, direkt.bereich)) + 0.5) / 2048.0 - 0.5) * GEBIET; }
fn frei(p: vec2i) -> bool {
    if any(p < vec2i(1)) || any(p >= vec2i(N - 1)) { return false; }
    let nah = ab_ecke(direkt.nah, N, direkt.bereich);
    return direkt.nah_an == 0u || any(p < nah) || any(p >= nah + 82);
}
fn hoehe(p: vec2i) -> f32 {
    let k = stelle(p);
    return textureLoad(f_grund, platz(p), 0).x + f32(atomicLoad(&korn[k])) * 1e-9 - f32(nass[k] >> 24u) / 255.0 * SETZUNG;
}

// Quadratische Form des Koerpers: a.xyz Diagonale, b.xyz fuer xy, xz und yz.
struct Form { a: vec3f, b: vec3f }
fn spanne(f: Form, c: vec3f, xz: vec2f) -> vec2f {
    let r = xz - c.xz;
    let b = f.b.x * r.x + f.b.z * r.y;
    let q = f.a.x * r.x * r.x + 2.0 * f.b.y * r.x * r.y + f.a.z * r.y * r.y - 1.0;
    let w = b * b - f.a.y * q;
    if w <= 0.0 { return vec2f(1e9, -1e9); }
    return c.y + (-b + vec2f(-1.0, 1.0) * sqrt(w)) / f.a.y;
}

// Ein Aufruf je Platz. Wie viele davon gelten, weiss die Karte aus dem letzten: Auf der CPU
// zaehlt die Physik nebenher, das Ergebnis hinge am Takt der Faeden.
// Was ein Koerper verdraengt, landet restlos im Ring um ihn.
@compute @workgroup_size(64) fn grob_koerper(@builtin(global_invocation_id) i: vec3u) {
    if i.x >= u32(leiber[arrayLength(&leiber) - 1u].ort_radius.x) { return; }
    let k = leiber[i.x];
    let r = k.ort_radius.w;
    let jetzt = k.ort_radius.xyz;
    let vorher = k.vorher_masse.xyz;
    let weg = distance(jetzt, vorher);
    if r <= 0.0 || weg < 2e-5 || !im_bereich(jetzt.xz, direkt.bereich) { return; }
    // Ein einziger Aufruf rechnet ein Quadrat von der Laenge des Koerpers. Fuer einen Ast
    // von 3 m sind das Millisekunden, fuer einen Stamm Hunderte. Darum vorerst nur, was
    // rundlich oder kurz ist.
    let halb = k.groesse_id.xyz;
    let mittlere = halb.x + halb.y + halb.z - max(halb.x, max(halb.y, halb.z)) - min(halb.x, min(halb.y, halb.z));
    if r > LANGER_KOERPER || (r > 0.5 && r > 4.0 * mittlere) { return; }
    // Nur Einschlaege von oben (ab 0.5 m/s). Steine, die eine Welle rollt, zoegen
    // auf 32 mm breite Rinnen durch den nassen Sand.
    if (vorher.y - jetzt.y) * 120.0 < 0.5 { return; }
    let mitte = ab_ecke(vec2i(floor(grob_zelle(jetzt.xz) + 0.5)), N, direkt.bereich);
    if any(mitte < vec2i(1)) || any(mitte >= vec2i(N - 1)) || jetzt.y - r > hoehe(mitte) + r { return; }
    let x = drehen(k.lage, vec3f(1.0, 0.0, 0.0)) / max(k.groesse_id.x, 1e-3);
    let y = drehen(k.lage, vec3f(0.0, 1.0, 0.0)) / max(k.groesse_id.y, 1e-3);
    let z = drehen(k.lage, vec3f(0.0, 0.0, 1.0)) / max(k.groesse_id.z, 1e-3);
    let f = Form(x * x + y * y + z * z, vec3f(x.x * x.y + y.x * y.y + z.x * z.y,
        x.x * x.z + y.x * y.z + z.x * z.z, x.y * x.z + y.y * y.z + z.y * z.z));

    let innen = i32(ceil(r / ZELLE)) + 1;
    var summe = 0u;
    for (var j = -innen; j <= innen; j++) {
        for (var e = -innen; e <= innen; e++) {
            let p = mitte + vec2i(e, j);
            if !frei(p) { continue; }
            let xz = ort(p);
            let s = spanne(f, jetzt, xz);
            let h = hoehe(p);
            if s.x >= h { continue; }
            let a = spanne(f, vorher, xz);
            var neu = min(s.y, h) - s.x;
            if a.x < a.y { neu -= max(min(a.y, h) - max(a.x, s.x), 0.0); }
            let q = stelle(p);
            let m = min(u32(clamp(neu, 0.0, 0.5) / SCHRITT), atomicLoad(&korn[q]) >> 8u);
            if m == 0u { continue; }
            atomicSub(&korn[q], m << 8u);
            atomicOr(&wach[kachelstelle(p)], 2u);
            summe += m;
        }
    }
    if summe == 0u { return; }

    let v = (jetzt.xz - vorher.xz) / max(weg, 1e-6);
    let wurf = clamp((weg * 120.0 - 0.7) / 4.0, 0.0, 1.0);
    let aussen = i32(ceil(r * (1.8 + 1.7 * wurf) / ZELLE)) + 1;
    var gewicht = 0.0;
    var rest = summe;
    var beste = mitte;
    var hoechstes = -1.0;
    for (var lauf = 0; lauf < 2; lauf++) {
        for (var j = -aussen; j <= aussen; j++) {
            for (var e = -aussen; e <= aussen; e++) {
                let p = mitte + vec2i(e, j);
                if !frei(p) { continue; }
                let xz = ort(p);
                if spanne(f, jetzt, xz).x < hoehe(p) + 0.004 { continue; }
                let d = xz - jetzt.xz;
                let weit = max(length(d) - 0.75 * r, 0.0);
                let vorn = max(dot(d / max(length(d), 1e-4), v), 0.0);
                let laut = zufall3(vec3i(weltzelle(p, N, direkt.bereich), i32(i.x))).x;
                let w = mix(exp(-weit / (0.02 + 0.22 * r)), exp(-weit / (0.03 + 0.8 * r)) * (0.2 + 1.2 * vorn * vorn), wurf) * (0.4 + 1.2 * laut);
                if w < 0.004 { continue; }
                if lauf == 0 {
                    gewicht += w;
                    if w > hoechstes { hoechstes = w; beste = p; }
                    continue;
                }
                let m = min(u32(f32(summe) * w / gewicht), rest);
                rest -= m;
                atomicAdd(&korn[stelle(p)], m << 8u);
                atomicOr(&wach[kachelstelle(p)], 2u);
            }
        }
        if gewicht <= 0.0 { break; }
    }
    atomicAdd(&korn[stelle(beste)], rest << 8u);
}
