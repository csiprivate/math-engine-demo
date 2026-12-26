// Gekachelte Dichte der Schleierwolken, einmal beim Start gerechnet.

@group(3) @binding(1) var aus: texture_storage_2d<r16float, write>;
@group(3) @binding(2) var ein: texture_2d<f32>;

fn zelle(p: vec2i, n: i32, saat: i32) -> vec2f {
    let q = vec2i(((p.x % n) + n) % n, ((p.y % n) + n) % n);
    let z = zufall3(vec3i(q, saat)).x * 2.0 * PI;
    return vec2f(cos(z), sin(z));
}
// Gradientenrauschen, das sich nach n Zellen wiederholt.
fn kachel(p: vec2f, n: i32, saat: i32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let q = vec2i(i);
    return mix(
        mix(dot(zelle(q, n, saat), f), dot(zelle(q + vec2i(1, 0), n, saat), f - vec2f(1.0, 0.0)), u.x),
        mix(dot(zelle(q + vec2i(0, 1), n, saat), f - vec2f(0.0, 1.0)),
            dot(zelle(q + vec2i(1, 1), n, saat), f - vec2f(1.0, 1.0)), u.x), u.y) * 1.4;
}
fn lagen(p: vec2f, n: i32, stufen: i32, saat: i32) -> f32 {
    var summe = 0.0;
    var staerke = 0.5;
    var m = 1;
    for (var k = 0; k < stufen; k++) {
        summe += staerke * kachel(p * f32(n * m), n * m, saat + k);
        staerke *= 0.52;
        m *= 2;
    }
    return summe;
}
// Schmale Kaemme aus dem Nulldurchgang des Rauschens, das ergibt Fasern statt Flecken.
fn faser(p: vec2f, n: i32, saat: i32) -> f32 {
    var summe = 0.0;
    var staerke = 0.5;
    var m = 1;
    for (var k = 0; k < 6; k++) {
        summe += staerke * (1.0 - smoothstep(0.0, 0.55, abs(kachel(p * vec2f(f32(n * m)), n * m, saat + k))));
        staerke *= 0.6;
        m *= 2;
    }
    return summe / 1.19;
}
@compute @workgroup_size(8, 8) fn wolken_backen(@builtin(global_invocation_id) i: vec3u) {
    let p = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(aus));
    // Fallstreifen: der Hoehenwind streckt die Dichte entlang x, die Scherung
    // biegt die Fasern zu Haken.
    let zug = vec2f(lagen(p, 2, 6, 11), lagen(p, 3, 6, 23));
    let wirbel = vec2f(lagen(p, 9, 4, 13), lagen(p, 9, 4, 29));
    let q = p + zug * vec2f(0.15, 0.13) + wirbel * vec2f(0.030, 0.022);
    let lang = faser(vec2f(q.x, q.y * 3.0), 3, 37);
    let fein = faser(vec2f(q.x + zug.y * 0.04, q.y * 4.0), 7, 53);
    let decke = smoothstep(-0.10, 0.40, lagen(p + zug * 0.08, 3, 5, 71));
    let flaum = 0.5 + 0.5 * lagen(q, 11, 6, 91);
    let d = decke * (0.45 * lang * lang + 0.65 * fein * fein) * (0.35 + 1.25 * flaum);
    textureStore(aus, i.xy, vec4f(d, 0.0, 0.0, 0.0));
}
@compute @workgroup_size(8, 8) fn wolken_verkleinern(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy * 2u;
    let s = textureLoad(ein, p, 0).r + textureLoad(ein, p + vec2u(1, 0), 0).r
        + textureLoad(ein, p + vec2u(0, 1), 0).r + textureLoad(ein, p + vec2u(1, 1), 0).r;
    textureStore(aus, i.xy, vec4f(s * 0.25, 0.0, 0.0, 0.0));
}
