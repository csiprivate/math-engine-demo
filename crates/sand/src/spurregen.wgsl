// Regen verwischt gespeicherte Spuren. Setzt masse.wgsl und spur.wgsl voraus.
//
// Wie im Nahfeld breitet sich die Abweichung von der Grundform aus wie Waerme. Gerechnet
// wird getrennt auf dem feinen und dem groben Bild, jeder Durchgang holt eine feste Menge
// Regen nach. Hier geht es nur um das Relief, die Menge an Sand steht im groben Feld.

@group(0) @binding(0) var<storage, read> spur_tafel: array<u32>;
// Je Eintrag die Stelle einer Seite in der Tafel, mit Bit 16 wird sie geleert.
@group(0) @binding(1) var<storage, read> liste: array<u32>;
@group(0) @binding(2) var<storage, read_write> zwischen: array<f32>;
// Je Eintrag die groesste Abweichung im groben Bild in 1/10 Mikrometer.
@group(0) @binding(3) var<storage, read_write> hoechst: array<atomic<u32>>;
@group(1) @binding(0) var spur_grobbild: texture_2d<f32>;
@group(1) @binding(1) var spur_bild: texture_2d<f32>;
@group(2) @binding(0) var aus_spur: texture_storage_2d<r16float, write>;
@group(3) @binding(0) var aus_grob: texture_storage_2d<r16float, write>;

struct Direkt { wurf: u32 }
var<immediate> direkt: Direkt;

// Anteil des Unterschieds, der je Durchgang ueber eine Kante fliesst, wie in spurlager.rs.
const STAERKE = 0.2;
const LEEREN = 0x10000u;

fn grob_lesen(c: vec2i) -> f32 {
    if !spur_im_bereich(c >> vec2u(5u)) { return 0.0; }
    return textureLoad(spur_grobbild, c & vec2i(8191), 0).x;
}
fn spur_ersatz(t: vec2i) -> f32 { return grob_lesen(t >> vec2u(2u)); }
fn ort_der_seite(nr: u32) -> vec2i { return spur_seite(nr & 0xffffu); }

// Die Bilder runden auf rund ein Tausendstel. Flache Formen aendern sich je Durchgang um
// weniger und blieben stehen, darum entscheidet dort ein Wurf.
fn gerundet(h: f32, t: vec2i) -> f32 {
    if h == 0.0 { return 0.0; }
    var x = vec3u(bitcast<vec2u>(t), direkt.wurf) * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z;
    return h + (f32(x.x >> 8u) / 16777216.0 - 0.5) * exp2(floor(log2(abs(h))) - 10.0);
}

@compute @workgroup_size(8, 8) fn fein_rechnen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let innen = vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy;
    let t = ort_der_seite(liste[gruppe.y]) * 128 + vec2i(innen);
    let v = spur_lesen(t);
    var h = v.x;
    // Sand auf Steinen und Sand daneben liegen verschieden hoch und tauschen nichts.
    for (var k = 0; k < 4 && v.y <= 0.0; k++) {
        let n = spur_lesen(t + array<vec2i, 4>(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[k]);
        if n.y <= 0.0 { h += STAERKE * (n.x - v.x); }
    }
    zwischen[gruppe.y * 16384u + innen.y * 128u + innen.x] = h;
}
@compute @workgroup_size(8, 8) fn fein_schreiben(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let innen = vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy;
    let nr = liste[gruppe.y];
    let platz = spur_tafel[nr] & 0xffffu;
    if platz == 0u { return; }
    let h = zwischen[gruppe.y * 16384u + innen.y * 128u + innen.x];
    let t = ort_der_seite(nr) * 128 + vec2i(innen);
    textureStore(aus_spur, spur_ecke(platz - 1u) + innen, vec4f(gerundet(h, t), 0.0, 0.0, 0.0));
}

// Nach laengerem Regen steht im feinen Bild nichts mehr, was das grobe nicht zeigt.
@compute @workgroup_size(8, 8) fn fein_fuellen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let innen = vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy;
    let nr = liste[gruppe.y];
    let platz = spur_tafel[nr] & 0xffffu;
    if platz == 0u { return; }
    // Erst in der Seite rechnen: Weit weg vom Nullpunkt haetten Punkte sonst keine Viertel.
    let q = (vec2f(innen) + 0.5) * 0.25 - 0.5;
    let c = ort_der_seite(nr) * 32 + vec2i(floor(q));
    let f = fract(q);
    let h = mix(mix(grob_lesen(c), grob_lesen(c + vec2i(1, 0)), f.x),
        mix(grob_lesen(c + vec2i(0, 1)), grob_lesen(c + 1), f.x), f.y);
    textureStore(aus_spur, spur_ecke(platz - 1u) + innen, vec4f(h, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(8, 8) fn grob_rechnen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let innen = vec2u(gruppe.x % 4u, gruppe.x / 4u) * 8u + lokal.xy;
    let nr = liste[gruppe.y];
    let c = ort_der_seite(nr) * 32 + vec2i(innen);
    var h = 0.0;
    if (nr & LEEREN) == 0u {
        let v = grob_lesen(c);
        h = v + STAERKE * (grob_lesen(c + vec2i(1, 0)) + grob_lesen(c - vec2i(1, 0))
            + grob_lesen(c + vec2i(0, 1)) + grob_lesen(c - vec2i(0, 1)) - 4.0 * v);
        atomicMax(&hoechst[gruppe.y], u32(min(abs(h), 100.0) * 1e7));
    }
    zwischen[gruppe.y * 1024u + innen.y * 32u + innen.x] = h;
}
@compute @workgroup_size(8, 8) fn grob_schreiben(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let innen = vec2u(gruppe.x % 4u, gruppe.x / 4u) * 8u + lokal.xy;
    let c = ort_der_seite(liste[gruppe.y]) * 32 + vec2i(innen);
    textureStore(aus_grob, c & vec2i(8191), vec4f(gerundet(zwischen[gruppe.y * 1024u + innen.y * 32u + innen.x], c), 0.0, 0.0, 0.0));
}
