// Kachelbares Schaummuster. x: Netz um 17 cm fuer das Licht am Grund. y: Wolken,
// also wie dick der Schaum ist. z: Kuppeln der Blasen, 1 in der Mitte einer
// grossen. w: wie lange der Schaum einer Stelle haelt, gleich verteilt von 0 bis 1.

@group(0) @binding(0) var quelle: texture_2d<f32>;
@group(0) @binding(1) var ziel: texture_storage_2d<rgba8unorm, write>;

fn streuen(v: vec3u) -> vec3u {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return x;
}
fn zufall(p: vec2i, k: u32) -> vec3f {
    return vec3f(streuen(vec3u(bitcast<vec2u>(p), k)) >> vec3u(8u)) / 16777216.0;
}

// 0 in der Lochmitte, 1 auf dem Steg zwischen zwei Loechern. Der Steg ist
// ueberall gleich hoch, darum bleibt beim Zerfall ein Netz stehen und kein
// Haufen einzelner Flecken.
fn loecher(p: vec2f, n: i32, k: u32) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    var nah = 9.0;
    var zweit = 9.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let z = vec2i(x, y);
            let w = zufall(((i + z) % n + n) % n, k);
            let d = length(vec2f(z) + 0.08 + 0.84 * w.xy - f) / mix(0.50, 1.25, w.z * w.z);
            if d < nah { zweit = nah; nah = d; } else { zweit = min(zweit, d); }
        }
    }
    return 1.0 - (zweit - nah) / (zweit + nah + 1e-5);
}

// Kuppeln einzelner Blasen, die Mitte grosser reicht bis 1. `da` ist ihr Anteil.
fn blasen(p: vec2f, n: i32, k: u32, da: f32) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    var nah = 1.0;
    var best = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let z = vec2i(x, y);
            let c = ((i + z) % n + n) % n;
            let w = zufall(c, k);
            if zufall(c, k + 50u).x >= da { continue; }
            let r = length(vec2f(z) + 0.2 + 0.6 * w.xy - f) / (0.18 + 0.42 * w.z * w.z);
            if r < nah { nah = r; best = sqrt(1.0 - r * r) * mix(0.55, 1.0, w.z * w.z); }
        }
    }
    return best;
}

// Loecher einer Groesse, die nacheinander aufgehen und wachsen. Der Wert ist die
// Stelle in diesem Ablauf, an der das Wasser hier frei wird, als Summe fuer ein
// weiches Minimum: Wo sich zwei Loecher treffen, rundet die Oberflaechenspannung
// die Spitze ab.
const RUND = 0.13;
fn oeffnen(p: vec2f, n: i32, k: u32, spaeter: f32) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    var summe = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let z = vec2i(x, y);
            let c = ((i + z) % n + n) % n;
            let w = zufall(c, k);
            let u = zufall(c, k + 50u);
            let d = vec2f(z) + w.xy - f;
            let a = vec2f(cos(u.y - 0.5), sin(u.y - 0.5));
            let lang = 1.0 + 0.9 * u.z;
            let r = length(vec2f(dot(a, d) * lang, (a.x * d.y - a.y * d.x) / pow(lang, 0.3)));
            summe += exp(-(0.95 * u.x + spaeter + 0.42 * (r / (0.16 + 0.42 * pow(w.z, 1.5)) - 1.0)) / RUND);
        }
    }
    return summe;
}

// Loecher von 2 bis 25 cm. Alle gleich gross ergaeben Waben, ohne Haufen saehen
// sie gestanzt aus.
fn halt(uv: vec2f) -> f32 {
    let zug = 0.050 * (vec2f(rauschen(uv * 9.0, 9, 1u), rauschen(uv * 9.0, 9, 4u)) - 0.5)
        + 0.006 * (vec2f(rauschen(uv * 34.0, 34, 2u), rauschen(uv * 34.0, 34, 5u)) - 0.5)
        + 0.003 * (vec2f(rauschen(uv * 90.0, 90, 3u), rauschen(uv * 90.0, 90, 6u)) - 0.5)
        + 0.0012 * (vec2f(rauschen(uv * 210.0, 210, 21u), rauschen(uv * 210.0, 210, 22u)) - 0.5);
    let q = uv + zug;
    let dicht = 1.7 * (0.6 * rauschen(uv * 5.0, 5, 7u) + 0.4 * rauschen(uv * 12.0, 12, 8u) - 0.5);
    var h = oeffnen(q * 9.0, 9, 11u, 0.30);
    h += oeffnen(q * 18.0, 18, 12u, 0.16);
    h += oeffnen(q * 33.0, 33, 13u, 0.08);
    h += oeffnen(q * 62.0, 62, 14u, 0.10);
    h = -RUND * log(h + oeffnen(q * 120.0, 120, 15u, 0.16)) + dicht;
    // Gemessene Verteilung, damit die Dichte der bedeckten Flaeche entspricht.
    var wert = array(-0.935, -0.312, -0.200, -0.001, 0.229, 0.465, 0.671, 0.788, 1.099);
    var rang = array(0.0, 0.05, 0.10, 0.25, 0.50, 0.75, 0.90, 0.95, 1.0);
    var aus = 0.0;
    for (var k = 1; k < 9; k++) {
        if h > wert[k - 1] { aus = mix(rang[k - 1], rang[k], min((h - wert[k - 1]) / (wert[k] - wert[k - 1]), 1.0)); }
    }
    return aus;
}

fn rauschen(p: vec2f, n: i32, k: u32) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = zufall((i % n + n) % n, k).x;
    let b = zufall(((i + vec2i(1, 0)) % n + n) % n, k).x;
    let c = zufall(((i + vec2i(0, 1)) % n + n) % n, k).x;
    let d = zufall(((i + vec2i(1, 1)) % n + n) % n, k).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@compute @workgroup_size(8, 8) fn backen(@builtin(global_invocation_id) i: vec3u) {
    let uv = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(ziel));
    // Leicht verzogen, denn ganz runde Loecher wirken gestanzt.
    let zug = vec2f(rauschen(uv * 22.0, 22, 1u), rauschen(uv * 22.0, 22, 2u)) - 0.5
        + 0.4 * (vec2f(rauschen(uv * 60.0, 60, 3u), rauschen(uv * 60.0, 60, 4u)) - 0.5);
    let q = uv + zug * 0.022;
    let wolken = 0.6 * rauschen(uv * 9.0, 9, 40u) + 0.4 * rauschen(uv * 31.0, 31, 46u);
    // Grosse Blasen sitzen in Schwaermen beisammen.
    let schwarm = smoothstep(0.45, 0.75, 0.6 * rauschen(uv * 7.0, 7, 30u) + 0.4 * rauschen(uv * 17.0, 17, 31u));
    let blase = max(blasen(uv * 110.0, 110, 60u, 0.40 * schwarm * schwarm), 0.85 * blasen(uv * 210.0, 210, 61u, 0.10 + 0.65 * schwarm));
    textureStore(ziel, i.xy, vec4f(loecher(q * 13.0, 13, 5u), wolken, blase, halt(uv)));
}

@compute @workgroup_size(8, 8) fn verkleinern(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy * 2u;
    textureStore(ziel, i.xy, 0.25 * (textureLoad(quelle, p, 0) + textureLoad(quelle, p + vec2u(1, 0), 0)
        + textureLoad(quelle, p + vec2u(0, 1), 0) + textureLoad(quelle, p + vec2u(1, 1), 0)));
}
