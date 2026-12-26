// Grobes Feld mit 32 mm: Kornmenge, Feuchte, Verdichtung und Abtrag durch
// Stroemung. Setzt gemeinsam.wgsl und zone.wgsl voraus.

// `nah` ist die Ecke des Nahfelds in Plaetzen, beim Starten eines Streifens dessen erster
// Platz. `nah_an` nennt dann den Weg des Umzugs, siehe `umzugsweg`. `bereich` ist die Ecke des Bereichs in Umzugsschritten, `wandert` 1, wenn er folgt.
struct Direkt { nr: u32, saat: u32, nah: vec2i, nah_an: u32, wandert: u32, bereich: vec2i }
var<immediate> direkt: Direkt;

@group(0) @binding(0) var f_grund: texture_2d<f32>;
@group(0) @binding(1) var f_wasser: texture_2d<f32>;
@group(0) @binding(2) var f_filter: sampler;
@group(0) @binding(3) var f_sand: texture_storage_2d<r32float, read_write>;
@group(0) @binding(4) var f_feuchte: texture_storage_2d<rgba16float, read_write>;
@group(0) @binding(5) var f_flaeche: texture_storage_2d<r32float, read_write>;
@group(0) @binding(6) var f_zone: texture_storage_2d<rgba8unorm, read_write>;
// Schichtdicke in Nanometern, je Zelle.
@group(0) @binding(7) var<storage, read_write> korn: array<u32>;
// Porenwasser in Mikrometern (15 Bit), Film in 10 Mikrometern (9 Bit), Verdichtung (8 Bit).
@group(0) @binding(8) var<storage, read_write> nass: array<u32>;
// Kornfluss ueber die Kante nach +x und +z, siehe `fluss_packen`.
@group(0) @binding(9) var<storage, read_write> fluss: array<u32>;
// Ausgangsform, zu der die Brandung den Strand zurueckarbeitet.
@group(0) @binding(10) var<storage, read_write> ruhe: array<f32>;
// Je Kachel aus 8 x 8 Zellen: Bit 0 aktiv, Bit 1 hat sich zuletzt geaendert.
@group(0) @binding(11) var<storage, read_write> wach: array<atomic<u32>>;
@group(0) @binding(12) var<storage, read_write> liste: array<u32>;
@group(0) @binding(13) var f_duenen: texture_2d<f32>;
@group(0) @binding(14) var f_erde: texture_2d<f32>;
@group(1) @binding(0) var<storage, read_write> argumente: array<atomic<u32>, 4>;
// Nur beim Umzug.
@group(1) @binding(0) var<storage, read_write> misch: array<u32>;
@group(1) @binding(1) var<storage, read_write> eigen: array<u32>;
// Wie `uferlinie` in felder.wgsl: 67.z wie weit das gerechnete Meer den Strand
// genetzt hat, 68 sein sichtbarer Rand.
@group(1) @binding(2) var<uniform> meerlage: array<vec4f, 69>;

const N = 2048;
const K = 256;
const DT = 1.0 / 30.0;

// Zellen zaehlen hier ab der Ecke des Bereichs, siehe zone.wgsl.
fn platz(p: vec2i) -> vec2i { return platz_von(p, N, direkt.bereich); }
fn stelle(p: vec2i) -> u32 { let q = platz(p); return u32(q.y * N + q.x); }
fn kachelstelle(p: vec2i) -> i32 { let k = platz(p) / 8; return k.y * K + k.x; }
fn ort(p: vec2i) -> vec2f { return ((vec2f(weltzelle(p, N, direkt.bereich)) + 0.5) / 2048.0 - 0.5) * GEBIET; }

struct Nass { poren: f32, film: f32, dicht: f32 }
fn nass_lesen(u: u32) -> Nass {
    return Nass(f32(u & 0x7fffu), f32((u >> 15u) & 0x1ffu) * 1e-5, f32(u >> 24u) / 255.0);
}
// `z` rundet zufaellig, damit auch sehr langsame Aenderungen im Mittel ankommen.
fn nass_packen(n: Nass, z: f32) -> u32 {
    // Der kleine Zuschlag haelt ganze Zahlen fest, sonst wandern ruhende Werte.
    let r = 0.004 + 0.992 * z;
    return u32(clamp(floor(n.poren + r), 0.0, PORENRAUM))
        | (u32(clamp(floor(n.film * 1e5 + r), 0.0, 511.0)) << 15u)
        | (u32(clamp(floor(n.dicht * 255.0 + r), 0.0, 255.0)) << 24u);
}
fn bueschelwind(xz: vec2f) -> f32 {
    return duenen_anteil(xz) * textureSampleLevel(f_duenen, f_filter, duenen_uv(xz), 0.0).y;
}
fn erde_bei(xz: vec2f) -> f32 { return textureSampleLevel(f_erde, f_filter, feld_uv_fest(xz, 256.0, direkt.bereich), 0.0).x; }
// Anteil Erde und deren Feuchte ohne Regen.
fn grund_bei(xz: vec2f) -> vec2f { return textureSampleLevel(f_erde, f_filter, feld_uv_fest(xz, 256.0, direkt.bereich), 0.0).xz; }
fn wasser_bei(xz: vec2f) -> vec4f { return textureSampleLevel(f_wasser, f_filter, feld_uv_fest(xz, 1024.0, direkt.bereich), 0.0); }
fn hoehe(p: vec2i) -> f32 { return textureLoad(f_flaeche, platz(p)).x; }

// Weg des Umzugs in Zellen, 0, wenn er weiter als einen Schritt ging.
fn umzugsweg() -> vec2i {
    if direkt.nah_an == 0u { return vec2i(0); }
    let k = i32(direkt.nah_an) - 1;
    return (vec2i(k % 3, k / 3) - 1) * (N / 16);
}
// Naesse, die sich aus dem Strand daneben in eine neue Zelle fortsetzt: Zelle dort auf gleicher
// Hoehe und Anteil.
// Eine Welle kann hoeher gelaufen sein, als `startfeuchte` annimmt, und ihr nasser Sand endete
// sonst an einer geraden Linie. Gesucht wird die Stelle auf gleicher Hoehe, denn das Ufer
// laeuft schraeg durch den Bereich. Nach aussen klingt es ungleichmaessig ab.
const NASSWEITE = 10.0;
struct Daneben { zelle: vec2i, anteil: f32 }
fn naesse_daneben(p: vec2i, y: f32, xz: vec2f) -> Daneben {
    let weg = umzugsweg();
    let von = max(-weg, vec2i(0));
    let bis = min(vec2i(N) - weg, vec2i(N)) - 1;
    let am = clamp(p, von, bis);
    if all(weg == vec2i(0)) || all(am == p) { return Daneben(p, 0.0); }
    var r = am;
    for (var i = 0; i < 4; i++) {
        let a = clamp(r - vec2i(0, 8), von, bis);
        let b = clamp(r + vec2i(0, 8), von, bis);
        let hang = (hoehe(b) - hoehe(a)) / (f32(max(b.y - a.y, 1)) * BODEN_ZELLE);
        if abs(hang) < 0.02 { break; }
        r.y = clamp(r.y + clamp(i32((y - hoehe(r)) / hang / BODEN_ZELLE), -64, 64), von.y, bis.y);
    }
    let passt = 1.0 - smoothstep(0.04, 0.10, abs(hoehe(r) - y));
    let weit = length(vec2f(p - am)) * BODEN_ZELLE + 2.0 * max(rausch2(xz / 1.7, 8u).z, 0.0);
    return Daneben(r, passt * exp(-weit / NASSWEITE));
}

// `saum` siehe `auflaufsaum`.
fn anfangen(q: vec2i, saum: f32) {
    let p = ab_ecke(q, N, direkt.bereich);
    let k = stelle(p);
    let grund = textureLoad(f_grund, q, 0).x;
    let sand = textureLoad(f_sand, q).x;
    let y = grund + sand;
    let xz = ort(p);
    let erde = erde_bei(xz);
    let s = startfeuchte(y, xz, grund_bei(xz));
    let dicht = mix(0.15, 0.7, smoothstep(0.25, 0.8, s));
    korn[k] = u32((sand + dicht * SETZUNG) * 1e9);
    // Den Saum frueherer Auflaeufe gibt es in der alten Bucht ueberall. Auf der Insel kaeme er
    // sonst mit jedem Umzug neu und laege als nasses Rechteck im laengst getrockneten Strand.
    // Dort gibt es ihn nur neben dem gerechneten Meer. Die Menge haengt nicht davon ab.
    var feucht = s;
    if direkt.wandert == 1u {
        feucht = randfeuchte(y, xz, grund_bei(xz), saum);
    }
    nass[k] = nass_packen(Nass(feucht * PORENRAUM, grundwasserfilm(y), dicht), 0.5);
    ruhe[k] = y;
    fluss[k] = 0u;
    textureStore(f_flaeche, q, vec4f(y, 0.0, 0.0, 0.0));
    textureStore(f_zone, q, ruhezone(y, xz, bueschelwind(xz), erde));
    textureStore(f_feuchte, q, vec4f(feucht, grundwasserfilm(y), dicht, 0.0));
}
@compute @workgroup_size(8, 8) fn grob_start(@builtin(global_invocation_id) i: vec3u) { anfangen(vec2i(i.xy), 0.0); }

// Ein neuer Streifen nach einem Umzug. Nur hier wacht der Boden auf.
@compute @workgroup_size(8, 8) fn grob_streifen(@builtin(global_invocation_id) i: vec3u) {
    let q = direkt.nah + vec2i(i.xy);
    anfangen(q, auflaufsaum(ort(ab_ecke(q, N, direkt.bereich)), meerlage[67].z, meerlage[68]));
    misch[q.y * N + q.x] = 0u;
    if all((q & vec2i(31)) == vec2i(0)) { eigen[(q.y / 32) * 64 + q.x / 32] = 0u; }
    if all((q & vec2i(7)) == vec2i(0)) { atomicStore(&wach[(q.y / 8) * K + q.x / 8], 2u); }
}

// Danach und nach dem Lager: Eine schon besuchte Kachel kommt so trocken zurueck, wie sie ging,
// auch wenn die Wellen daneben den Strand laengst wieder genetzt haben. Poren und Film setzen
// sich darum aus dem Strand daneben fort, nur am gerechneten Meer und nur im Sand. An der
// Menge des Bodens aendert das nichts.
@compute @workgroup_size(8, 8) fn grob_fortsetzen(@builtin(global_invocation_id) i: vec3u) {
    let q = direkt.nah + vec2i(i.xy);
    let p = ab_ecke(q, N, direkt.bereich);
    let xz = ort(p);
    let am_meer = min(8.0 * auflaufsaum(xz, meerlage[67].z, meerlage[68]), 1.0) * (1.0 - erde_bei(xz));
    if am_meer <= 0.0 { return; }
    let d = naesse_daneben(p, hoehe(p), xz);
    let t = am_meer * d.anteil;
    if t <= 0.0 { return; }
    let k = stelle(p);
    var n = nass_lesen(nass[k]);
    let dort = nass_lesen(nass[stelle(d.zelle)]);
    n.poren = max(n.poren, mix(n.poren, dort.poren, t));
    n.film = max(n.film, mix(n.film, dort.film, t));
    nass[k] = nass_packen(n, 0.5);
    textureStore(f_feuchte, q, vec4f(n.poren / PORENRAUM, n.film, n.dicht, 0.0));
}

// Nach dem Laden stehen nur Korn, Naesse und Zone da, der Rest folgt daraus. Alles ist
// wach und findet seine Ruhe selbst.
// Dicker als 4 m wird keine Schicht. Was in einem alten Stand darueber steht, war duenn und ist
// unter null umgelaufen.
fn schicht_aus_stand(nm: u32) -> u32 { return select(nm, 0u, nm > 4000000000u); }

@compute @workgroup_size(8, 8) fn grob_laden(@builtin(global_invocation_id) i: vec3u) {
    let q = vec2i(i.xy);
    let p = ab_ecke(q, N, direkt.bereich);
    let k = stelle(p);
    korn[k] = schicht_aus_stand(korn[k]);
    let n = nass_lesen(nass[k]);
    let sand = f32(korn[k]) * 1e-9 - n.dicht * SETZUNG;
    fluss[k] = 0u;
    textureStore(f_sand, q, vec4f(sand, 0.0, 0.0, 0.0));
    textureStore(f_flaeche, q, vec4f(textureLoad(f_grund, q, 0).x + sand, 0.0, 0.0, 0.0));
    textureStore(f_feuchte, q, vec4f(n.poren / PORENRAUM, n.film, n.dicht, 0.0));
    if all((i.xy & vec2u(7u)) == vec2u(0u)) { atomicOr(&wach[kachelstelle(p)], 2u); }
}

// --- Auswahl ----------------------------------------------------------------

@compute @workgroup_size(8, 8) fn grob_auswahl(@builtin(global_invocation_id) i: vec3u) {
    let k = vec2i(i.xy);
    let ab = vec2f(ab_ecke(k, K, direkt.bereich));
    var an = (atomicLoad(&wach[k.y * K + k.x]) & 2u) != 0u;
    // Eine Kachel deckt 4 x 4 Wasserzellen, dazu eine Reihe Rand.
    for (var j = 0; j < 9 && !an; j++) {
        let o = vec2f(f32(j % 3), f32(j / 3)) - 1.0;
        let uv = platz_uv((ab + 0.5 + o * 0.625) / f32(K), 1024.0, direkt.bereich);
        an = textureSampleLevel(f_wasser, f_filter, uv, 0.0).x > 1e-4;
    }
    atomicStore(&wach[k.y * K + k.x], u32(an));
    if !an { return; }
    // Eine Achse fasst hoechstens 65535 Gruppen. Liegt der ganze Bereich unter Wasser, sind
    // es mehr Kacheln, darum liegt die Liste in Zeilen.
    let nr = atomicAdd(&argumente[3], 1u);
    liste[nr] = kachel_packen(vec2u(k));
    atomicMax(&argumente[0], min(nr + 1u, LISTENZEILE));
    atomicMax(&argumente[1], nr / LISTENZEILE + 1u);
}

fn kachelzelle(gruppe: vec3u, lokal: vec3u) -> vec2i {
    return ab_ecke(vec2i(kachel_lesen(liste[listenplatz(gruppe)]) * 8u + lokal.xy), N, direkt.bereich);
}
fn kachel_an(p: vec2i) -> bool {
    if any(p < vec2i(0)) || any(p >= vec2i(N)) { return false; }
    return (atomicLoad(&wach[kachelstelle(p)]) & 1u) != 0u;
}

// --- Feuchte ----------------------------------------------------------------

// Wassertiefe ueber der groben Zelle. Nur nasse Wasserzellen geben den Spiegel
// vor, damit der Rand dem Boden folgt und nicht dem Raster des Wassers.
fn wassertiefe(p: vec2i, y: f32) -> f32 {
    let g = vec2f(p) * 0.5 - 0.25;
    let c = vec2i(floor(g));
    let f = fract(g);
    var summe = 0.0;
    var gewicht = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let q = clamp(c + o, vec2i(0), vec2i(1023));
        let t = textureLoad(f_wasser, platz_von(q, 1024, direkt.bereich), 0).x;
        if t < 2e-4 { continue; }
        let b = 0.25 * (hoehe(q * 2) + hoehe(q * 2 + vec2i(1, 0)) + hoehe(q * 2 + vec2i(0, 1)) + hoehe(q * 2 + 1));
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        summe += w * (t + b);
        gewicht += w;
    }
    if gewicht < 0.02 { return 0.0; }
    return max(summe / gewicht - y, 0.0);
}

@compute @workgroup_size(8, 8) fn grob_feuchte(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    if liste[listenplatz(gruppe)] == 0u { return; }
    let p = kachelzelle(gruppe, lokal);
    let k = stelle(p);
    let xz = ort(p);
    let y = hoehe(p);
    var n = nass_lesen(nass[k]);
    let alt = nass[k];
    let w = wasser_bei(xz);
    let tiefe = wassertiefe(p, y);

    let z = zufall3(vec3i(weltzelle(p, N, direkt.bereich), i32(direkt.nr)));
    let ziel = ruhefeuchte(y, xz, grund_bei(xz)) * PORENRAUM;
    let s = n.poren / PORENRAUM;

    // Versickern nach Green-Ampt: schnell in trockenen Sand, langsam in vollen.
    let vorrat = max(tiefe, n.film);
    let rate = 1.2e-3 * (1.0 + (0.06 + vorrat) / (0.006 + 0.05 * s));
    let rein = min(min(rate * DT, vorrat), (PORENRAUM - n.poren) * 1e-6);
    n.poren += rein * 1e6;
    if tiefe > 4e-4 {
        n.film = min(tiefe, 0.005);
        n.dicht = mix(n.dicht, 0.7, 0.01);
    } else {
        // Der Rest laeuft ab: dicke Filme schnell, duenne bleiben liegen.
        n.film = max(n.film - rein - film_abfluss(n.film) * DT, 0.0);
    }
    n.film = max(n.film, grundwasserfilm(y));
    // Freies Porenwasser sinkt in Sekunden ab, der Rest verdunstet langsam.
    let haltbar = max(ziel, 0.62 * PORENRAUM);
    if n.poren > haltbar && tiefe < 4e-4 { n.poren -= (n.poren - haltbar) * DT / 14.0; }
    n.poren += clamp(ziel - n.poren, -32.0 * DT, 20.0 * DT);

    let neu = nass_packen(n, z.x);
    nass[k] = neu;
    if neu != alt || abs(ziel - n.poren) > 40.0 { atomicOr(&wach[kachelstelle(p)], 2u); }

    // Stroemung raeumt Rippeln und Spuren ab, im tieferen Wasser entstehen neue.
    let tempo = length(w.yz) / max(tiefe, 0.02);
    let kraft = smoothstep(0.15, 1.2, tempo) * smoothstep(1e-3, 0.02, tiefe) * DT;
    var o = textureLoad(f_zone, platz(p));
    // Hier zaehlt nur das Bett unter Wasser, dort steht kein Bueschel.
    let ruhig = ruhezone(ruhe[k], xz, 0.0, erde_bei(xz));
    o.x *= 1.0 - min(kraft * 1.6, 1.0);
    o.z *= 1.0 - min(kraft * 0.5, 1.0);
    let bett = ruhig.y * smoothstep(0.08, 0.25, tiefe);
    o.y += (bett - o.y) * min(kraft * 0.25, 1.0);
    // Am hoechsten Stand eines Auflaufs bleibt leichtes Material liegen.
    let saum = smoothstep(3e-3, 6e-4, tiefe) * step(1e-4, tiefe) * (1.0 - smoothstep(0.02, 0.15, tempo));
    o.w += saum * DT * 0.10 * (1.0 - o.w) - o.w * min(kraft * 0.35, 1.0);
    textureStore(f_zone, platz(p), clamp(floor(o * 255.0 + 0.004 + 0.992 * z.y) / 255.0, vec4f(0.0), vec4f(1.0)));

    textureStore(f_feuchte, platz(p), vec4f(n.poren / PORENRAUM, n.film, n.dicht, 0.0));
}

// --- Abtrag -----------------------------------------------------------------

// Schubspannung ueber der Bewegungsschwelle, geteilt durch die Schwelle, und Richtung.
fn schub(p: vec2i) -> vec3f {
    let w = wasser_bei(ort(p));
    if w.x < 2e-3 { return vec3f(0.0); }
    let u = w.yz / max(w.x, 0.03);
    // tau = rho Cf u^2 mit Cf 0,004; Schwelle 0,22 Pa bei 0,3 mm Korn.
    let mehr = clamp(4.0 * dot(u, u) / 0.22 - 1.0, 0.0, 40.0);
    return vec3f(u / max(length(u), 1e-4) * sqrt(mehr), mehr);
}

// 15 Bit mit Vorzeichen, das unterste Bit waehlt 8 oder 512 nm. Nur rutschender Boden
// braucht die groben.
fn fluss_packen(nm: i32) -> u32 {
    if abs(nm) < 131000 { return (u32(nm / 8) << 1u) & 0xffffu; }
    return ((u32(clamp(nm, -8000000, 8000000) / 512) << 1u) & 0xffffu) | 1u;
}
fn fluss_lesen(u: u32, ab: u32) -> i32 {
    return extractBits(bitcast<i32>(u), ab + 1u, 15u) * select(8, 512, extractBits(u, ab, 1u) == 1u);
}

// Geschuetteter Boden, der im Wasser steht, haelt keine Wand. Im Nahfeld rutscht er auf 1 mm.
fn nachrutschen(p: vec2i, q: vec2i) -> i32 {
    let a = hoehe(p);
    let b = hoehe(q);
    let oben = select(q, p, a > b);
    if max(a, b) - ruhe[stelle(oben)] < 0.005 || in_nah(p) || in_nah(q) { return 0; }
    let tief = max(wasser_bei(ort(p)).x, wasser_bei(ort(q)).x);
    if tief < 0.002 { return 0; }
    // Unter Wasser 33 Grad, feucht darueber gut 50. Erde haelt steiler.
    let unter = wasser_bei(ort(oben)).x > 0.002;
    let halt = select(1.3, 0.65, unter) * (1.0 + 0.6 * erde_bei(ort(oben)));
    let mehr = abs(a - b) - halt * BODEN_ZELLE;
    if mehr <= 0.0 { return 0; }
    let da = min(0.15 * mehr, f32(korn[stelle(oben)]) * 0.2e-9);
    return i32(da * 1e9) * select(-1, 1, a > b);
}
fn in_nah(p: vec2i) -> bool {
    let nah = ab_ecke(direkt.nah, N, direkt.bereich);
    return direkt.nah_an == 1u && all(p >= nah) && all(p < nah + 80);
}

fn kante(p: vec2i, q: vec2i, achse: i32) -> i32 {
    if any(q >= vec2i(N)) || !kachel_an(q) { return 0; }
    return geschiebe(p, q, achse) + nachrutschen(p, q);
}

// Am Rand eines wandernden Bereichs haelt der Sand an. Kaeme er dort auf einen Schlag zum
// Stehen, staute er sich in der letzten Zelle und stuende nach dem naechsten Umzug als Kante
// da. Darum treibt das Wasser ihn ueber den letzten Umzugsschritt hin immer weniger, und was
// liegen bleibt, verteilt sich. `l` ist die Zelle vor der Kante, quer zu ihr gezaehlt.
fn auslauf(l: i32) -> f32 {
    if direkt.wandert == 0u { return 1.0; }
    return clamp(f32(min(l + 1, N - 1 - l)) / f32(N / 16), 0.0, 1.0);
}

fn geschiebe(p: vec2i, q: vec2i, achse: i32) -> i32 {
    let a = schub(p);
    let b = schub(q);
    let mehr = 0.5 * (a.z + b.z);
    if mehr <= 0.0 { return 0; }
    let richtung = 0.5 * (a[achse] + b[achse]);
    // Geschiebe nach Meyer-Peter und Mueller, mit Schwelle 0,047 und 0,3 mm Korn.
    // Der Beiwert ist auf ein Viertel gesenkt: Ueber Stunden gerechnet soll die
    // Brandung den Strand formen und nicht abraeumen.
    let treiben = 4e-7 * mehr * richtung * auslauf(p[achse]);
    // Abweichungen von der Ausgangsform laufen auseinander, nicht der Strand selbst.
    let dh = (hoehe(p) - ruhe[stelle(p)]) - (hoehe(q) - ruhe[stelle(q)]);
    let ausgleich = 1.1e-3 * min(mehr, 12.0) * dh / 12.0;
    let q_nm = (treiben * DT / BODEN_ZELLE + ausgleich) * 1e9;
    // Vier Kanten mit hoechstens je einem Fuenftel aus `nachrutschen` und diesem Anteil nehmen
    // zusammen nie mehr, als da ist. Unter null liefe die Schicht um.
    let satt = f32(min(korn[stelle(p)], korn[stelle(q)])) * 0.045;
    return i32(clamp(q_nm, -min(satt, 200000.0), min(satt, 200000.0)));
}

@compute @workgroup_size(8, 8) fn grob_fluss(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    if liste[listenplatz(gruppe)] == 0u { return; }
    let p = kachelzelle(gruppe, lokal);
    fluss[stelle(p)] = fluss_packen(kante(p, p + vec2i(1, 0), 0)) | (fluss_packen(kante(p, p + vec2i(0, 1), 1)) << 16u);
}

fn fluss_x(p: vec2i) -> i32 {
    if !kachel_an(p) { return 0; }
    return fluss_lesen(fluss[stelle(p)], 0u);
}
fn fluss_z(p: vec2i) -> i32 {
    if !kachel_an(p) { return 0; }
    return fluss_lesen(fluss[stelle(p)], 16u);
}

@compute @workgroup_size(8, 8) fn grob_anwenden(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    if liste[listenplatz(gruppe)] == 0u { return; }
    let p = kachelzelle(gruppe, lokal);
    let d = fluss_x(p - vec2i(1, 0)) - fluss_x(p) + fluss_z(p - vec2i(0, 1)) - fluss_z(p);
    let k = stelle(p);
    let q = platz(p);
    if d != 0 { korn[k] = u32(i32(korn[k]) + d); }
    // Auch Wasser und Koerper aendern die Hoehe, darum immer neu.
    let sand = f32(korn[k]) * 1e-9 - nass_lesen(nass[k]).dicht * SETZUNG;
    textureStore(f_sand, q, vec4f(sand, 0.0, 0.0, 0.0));
    textureStore(f_flaeche, q, vec4f(textureLoad(f_grund, q, 0).x + sand, 0.0, 0.0, 0.0));
}

// --- Lager der Bodenkacheln, siehe bodenlager.rs ----------------------------

// Je Kachel aus 32 x 32 Zellen Korn, Naesse, Umgegrabenes und Zone. Dahinter steht hinaus die
// Marke aus `eigen`, hinein der Platz und die Marke.
@group(2) @binding(0) var<storage, read_write> lager: array<u32>;
const LAGERKACHEL = 4098u;

// `nah` ist der erste Platz des Streifens, `nr` seine erste Kachel im Puffer und `saat` seine
// Breite in Kacheln.
@compute @workgroup_size(8, 8) fn grob_auslagern(@builtin(global_invocation_id) i: vec3u) {
    let q = direkt.nah + vec2i(i.xy);
    let k = u32(q.y * N + q.x);
    let ab = (direkt.nr + (i.y >> 5u) * direkt.saat + (i.x >> 5u)) * LAGERKACHEL;
    let l = (i.y & 31u) * 32u + (i.x & 31u);
    lager[ab + l] = korn[k];
    lager[ab + 1024u + l] = nass[k];
    lager[ab + 2048u + l] = misch[k];
    lager[ab + 3072u + l] = pack4x8unorm(textureLoad(f_zone, q));
    if l == 0u { lager[ab + 4096u] = eigen[(q.y / 32) * 64 + q.x / 32]; }
}

// Je Zeile der Gruppen eine Kachel. Was die Physik der Koerner daraus ableitet, folgt wie nach
// dem Laden.
@compute @workgroup_size(8, 8) fn grob_einlagern(
    @builtin(workgroup_id) w: vec3u, @builtin(local_invocation_id) o: vec3u) {
    let ab = w.y * LAGERKACHEL;
    let c = vec2u(lager[ab + 4096u] & 0xffffu, lager[ab + 4096u] >> 16u);
    let z = vec2u(w.x & 3u, w.x >> 2u) * 8u + o.xy;
    let l = z.y * 32u + z.x;
    let q = vec2i(c * 32u + z);
    let k = u32(q.y * N + q.x);
    korn[k] = schicht_aus_stand(lager[ab + l]);
    // Am gerechneten Meer haben die Wellen den Strand seither getrocknet und genetzt, dort zaehlt
    // die Naesse, mit der der Streifen begann. Sonst laege eine Kachel mit Spuren nass zwischen
    // trockenen. Die Verdichtung bleibt, an ihr haengt die Hoehe.
    let hier = nass_lesen(nass[k]);
    var kam = nass_lesen(lager[ab + 1024u + l]);
    let am_meer = auflaufsaum(ort(ab_ecke(q, N, direkt.bereich)), meerlage[67].z, meerlage[68]);
    if am_meer > 0.0 {
        kam.poren = mix(kam.poren, hier.poren, min(8.0 * am_meer, 1.0));
        kam.film = mix(kam.film, hier.film, min(8.0 * am_meer, 1.0));
        nass[k] = nass_packen(kam, 0.5);
    } else {
        nass[k] = lager[ab + 1024u + l];
    }
    misch[k] = lager[ab + 2048u + l];
    textureStore(f_zone, q, unpack4x8unorm(lager[ab + 3072u + l]));
    let n = nass_lesen(nass[k]);
    let sand = f32(korn[k]) * 1e-9 - n.dicht * SETZUNG;
    fluss[k] = 0u;
    textureStore(f_sand, q, vec4f(sand, 0.0, 0.0, 0.0));
    textureStore(f_flaeche, q, vec4f(textureLoad(f_grund, q, 0).x + sand, 0.0, 0.0, 0.0));
    textureStore(f_feuchte, q, vec4f(n.poren / PORENRAUM, n.film, n.dicht, 0.0));
    if l == 0u { eigen[c.y * 64u + c.x] = lager[ab + 4097u]; }
    if all((z & vec2u(7u)) == vec2u(0u)) { atomicStore(&wach[(q.y / 8) * K + q.x / 8], 2u); }
}
