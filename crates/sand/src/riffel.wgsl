// Backt kachelbare Reliefs: 0 Windrippeln, 1 Wellenrippeln, 2 Mulden und Buckel.
// Ausgabe je Texel: Hoehe 0..1, Ableitung nach x und z je Meter, deren Quadratsumme.
// Die Verkleinerungsstufen mitteln alle vier Werte. Aus ihnen folgt die Streuung
// der weggefilterten Neigungen.

struct Direkt { schicht: u32, saat: u32 }
var<immediate> direkt: Direkt;

@group(0) @binding(0) var roh_aus: texture_storage_2d<r32float, write>;
@group(0) @binding(1) var ziel: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var quelle: texture_2d<f32>;

const N = 1024;
const KACHEL = 3.072;
const TAU = 6.28318530718;

fn streuen3(v: vec3u) -> vec3u {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return x;
}
fn zufall(p: vec2i, periode: i32, s: u32) -> vec3f {
    let q = ((p % periode) + periode) % periode;
    return vec3f(streuen3(vec3u(vec2u(q), s * 977u + direkt.saat)) >> vec3u(8u)) / 16777216.0;
}
// Glattes, kachelbares Rauschen in -1..1 mit `periode` Wellen je Kachel.
fn wellen(uv: vec2f, periode: i32, s: u32) -> f32 {
    let p = uv * f32(periode);
    let i = vec2i(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var w: array<f32, 4>;
    for (var k = 0; k < 4; k++) {
        let e = vec2i(k & 1, k >> 1);
        let a = zufall(i + e, periode, s).x * TAU;
        w[k] = dot(vec2f(cos(a), sin(a)), f - vec2f(e));
    }
    return 1.414 * mix(mix(w[0], w[1], u.x), mix(w[2], w[3], u.x), u.y);
}

// Ueberlagert Wellenpakete zu einer Phase mit wenigen Fehlstellen. Dort gabeln
// sich die Kaemme wie bei echten Rippeln.
fn phase(uv: vec2f, anzahl: f32, unruhe: f32, krumm: f32) -> vec2f {
    let zellen = 24;
    let p = uv * f32(zellen);
    let mitte = vec2i(floor(p));
    var summe = vec2f(0.0);
    var gewicht = 0.0;
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            let c = mitte + vec2i(i, j);
            let z = zufall(c, zellen, 11u);
            let d = (vec2f(c) + z.xy - p) / f32(zellen);
            let ort = uv + d;
            let g = exp(-dot(d, d) * f32(zellen * zellen) / 2.6);
            let winkel = krumm * wellen(ort, 3, 21u) + 0.10 * (z.z - 0.5);
            let k = anzahl * (1.0 + 0.10 * wellen(ort, 4, 22u)) * vec2f(cos(winkel), sin(winkel));
            let start = anzahl * ort.x + unruhe * (wellen(ort, 5, 23u) + 0.7 * wellen(ort, 9, 24u));
            let a = TAU * (start - dot(k, d));
            summe += g * vec2f(cos(a), sin(a));
            gewicht += g;
        }
    }
    return summe / gewicht;
}

fn hoehe(uv: vec2f) -> f32 {
    if direkt.schicht == 0u {
        // Wind kommt aus -x: flacher Anstieg, steiler Abfall, runder Kamm.
        let z = phase(uv, 30.0, 0.60, 0.20);
        let a = atan2(z.y, z.x);
        let kraft = smoothstep(0.05, 0.75, length(z));
        let w = sin(a - 0.62 * cos(a) - 0.12 * sin(2.0 * a));
        let breite = 0.78 + 0.22 * wellen(uv, 6, 31u);
        return 0.5 + 0.5 * w * kraft * breite + 0.05 * wellen(uv, 40, 32u);
    }
    if direkt.schicht == 1u {
        // Hin und her stroemendes Wasser: gleichmaessig, schmale Kaemme.
        let z = phase(uv, 40.0, 0.55, 0.28);
        let a = atan2(z.y, z.x);
        let kraft = smoothstep(0.05, 0.7, length(z));
        let kamm = 1.0 - sqrt(sin(a * 0.5) * sin(a * 0.5) + 0.012);
        return mix(0.36, kamm, kraft) * (0.85 + 0.15 * wellen(uv, 7, 33u));
    }
    // Lockerer, vertretener Sand: weiche Mulden, dazwischen Buckel.
    var h = 0.5 + 0.30 * wellen(uv, 7, 41u) + 0.20 * wellen(uv, 15, 42u)
        + 0.10 * wellen(uv, 31, 43u) + 0.05 * wellen(uv, 67, 44u);
    let p = uv * 9.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = vec2i(floor(p)) + vec2i(i, j);
            let z = zufall(c, 9, 45u);
            let d = length((vec2f(c) + z.xy - p) * vec2f(1.0, 0.8 + 0.6 * z.z));
            let r = 0.28 + 0.3 * z.z;
            h -= 0.34 * z.y * (1.0 - smoothstep(0.0, r, d)) - 0.10 * z.y * exp(-pow((d - r) * 9.0, 2.0));
        }
    }
    return h;
}

@compute @workgroup_size(8, 8) fn relief_backen(@builtin(global_invocation_id) i: vec3u) {
    textureStore(roh_aus, i.xy, vec4f(hoehe((vec2f(i.xy) + 0.5) / f32(N)), 0.0, 0.0, 0.0));
}

fn roh(p: vec2i) -> f32 { return textureLoad(quelle, (p + N) % N, 0).x; }

@compute @workgroup_size(8, 8) fn relief_ableiten(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let d = vec2f(roh(p + vec2i(1, 0)) - roh(p - vec2i(1, 0)), roh(p + vec2i(0, 1)) - roh(p - vec2i(0, 1)))
        * f32(N) / (2.0 * KACHEL);
    textureStore(ziel, i.xy, vec4f(roh(p), d, dot(d, d)));
}

@compute @workgroup_size(8, 8) fn relief_verkleinern(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(ziel)) { return; }
    let p = i.xy * 2u;
    textureStore(ziel, i.xy, 0.25 * (textureLoad(quelle, p, 0) + textureLoad(quelle, p + vec2u(1, 0), 0)
        + textureLoad(quelle, p + vec2u(0, 1), 0) + textureLoad(quelle, p + vec2u(1, 1), 0)));
}
