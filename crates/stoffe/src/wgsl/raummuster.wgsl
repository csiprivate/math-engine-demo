// Kachelbares Rauschen: r 8, g 16, b 32 Zellen je Kachel, a Abstand zum
// naechsten Zellpunkt bei 8 Zellen, quadriert. Die zweite Textur haelt das Gefaelle
// von r je Zelle: Ein Feld aus Gefaellen verbiegt, ohne zu verwirbeln.

@group(0) @binding(0) var ziel: texture_storage_3d<rgba16float, write>;
@group(1) @binding(0) var fein: texture_3d<f32>;

fn umlauf(p: vec3i, n: i32) -> vec3i { return ((p % n) + n) % n; }

// Gewichte wie rauschen3 in gemeinsam.wgsl, damit die Streuung gleich bleibt.
fn kachelrauschen(uv: vec3f, n: i32, saat: i32) -> vec4f {
    let p = uv * f32(n);
    let i = vec3i(floor(p));
    let f = p - floor(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    var wert = 0.0;
    var ab = vec3f(0.0);
    for (var k = 0; k < 8; k++) {
        let e = vec3i(k & 1, (k >> 1) & 1, (k >> 2) & 1);
        let r = zufall3(umlauf(i + e, n) + saat * 131) * 2.0 - 1.0;
        let g = mix(1.0 - u, u, vec3f(e));
        let dg = mix(-du, du, vec3f(e));
        let v = dot(r, f - vec3f(e));
        wert += g.x * g.y * g.z * v;
        ab += g.x * g.y * g.z * r + v * vec3f(dg.x * g.y * g.z, g.x * dg.y * g.z, g.x * g.y * dg.z);
    }
    return vec4f(ab, wert);
}

fn naepfe(uv: vec3f, n: i32) -> f32 {
    let p = uv * f32(n);
    let i = vec3i(floor(p));
    var nah = 1e9;
    for (var k = 0; k < 27; k++) {
        let z = i + vec3i(k % 3, (k / 3) % 3, k / 9) - 1;
        let v = vec3f(z) + 0.1 + 0.8 * zufall3(umlauf(z, n) + 7001) - p;
        nah = min(nah, dot(v, v));
    }
    return nah;
}

@compute @workgroup_size(4, 4, 4) fn fuellen(@builtin(global_invocation_id) i: vec3u) {
    let uv = (vec3f(i) + 0.5) / vec3f(textureDimensions(ziel));
    textureStore(ziel, i, vec4f(kachelrauschen(uv, 8, 1).w, kachelrauschen(uv, 16, 2).w, kachelrauschen(uv, 32, 3).w, naepfe(uv, 8)));
}

@compute @workgroup_size(4, 4, 4) fn gefaelle(@builtin(global_invocation_id) i: vec3u) {
    let uv = (vec3f(i) + 0.5) / vec3f(textureDimensions(ziel));
    textureStore(ziel, i, kachelrauschen(uv, 8, 1));
}

@compute @workgroup_size(4, 4, 4) fn halbieren(@builtin(global_invocation_id) i: vec3u) {
    if any(i >= textureDimensions(ziel)) { return; }
    var summe = vec4f(0.0);
    for (var k = 0u; k < 8u; k++) {
        summe += textureLoad(fein, i * 2u + vec3u(k & 1u, (k >> 1u) & 1u, k >> 2u), 0);
    }
    textureStore(ziel, i, summe * 0.125);
}
