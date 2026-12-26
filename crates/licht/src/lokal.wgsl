// Grobe Helligkeit fuer die oertliche Belichtung. Ein Film- oder Sensorbild wird
// beim Entwickeln in den Lichtern zurueckgeholt, hier macht das ein gefuehrter
// Filter (He u. a. 2010) auf der Helligkeit in Blendenstufen. Er folgt starken
// Kanten, deshalb entstehen um Steine keine hellen Hoefe.

@group(3) @binding(1) var e_bild: texture_2d<f32>;
@group(3) @binding(2) var aus_paar: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8) fn lokal_messen(@builtin(global_invocation_id) i: vec3u) {
    let n = vec2f(textureDimensions(aus_paar));
    if any(vec2f(i.xy) >= n) { return; }
    var m = 0.0;
    var m2 = 0.0;
    for (var k = 0u; k < 16u; k++) {
        let uv = (vec2f(i.xy) + (vec2f(f32(k & 3u), f32(k >> 2u)) + 0.5) * 0.25) / n;
        let c = textureSampleLevel(e_bild, licht_filter, uv, 0.0).rgb;
        let l = log2(clamp(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 1e-6, 200.0));
        m += l;
        m2 += l * l;
    }
    textureStore(aus_paar, i.xy, vec4f(m / 16.0, m2 / 16.0, 0.0, 0.0));
}

fn verwischen(p: vec2i, achse: vec2i) -> vec4f {
    let ende = vec2i(textureDimensions(e_bild)) - 1;
    var summe = vec4f(0.0);
    var gewicht = 0.0;
    for (var k = -16; k <= 16; k++) {
        let w = exp(-f32(k * k) / 110.0);
        summe += textureLoad(e_bild, clamp(p + achse * k, vec2i(0), ende), 0) * w;
        gewicht += w;
    }
    return summe / gewicht;
}
@compute @workgroup_size(8, 8) fn lokal_quer(@builtin(global_invocation_id) i: vec3u) {
    textureStore(aus_paar, i.xy, verwischen(vec2i(i.xy), vec2i(1, 0)));
}
@compute @workgroup_size(8, 8) fn lokal_hoch(@builtin(global_invocation_id) i: vec3u) {
    textureStore(aus_paar, i.xy, verwischen(vec2i(i.xy), vec2i(0, 1)));
}

// Streuung in Blendenstufen im Quadrat, ab der ein Verlauf als Kante gilt.
const KANTE = 0.55;

@compute @workgroup_size(8, 8) fn lokal_gerade(@builtin(global_invocation_id) i: vec3u) {
    let m = textureLoad(e_bild, i.xy, 0);
    let streuung = max(m.y - m.x * m.x, 0.0);
    let a = streuung / (streuung + KANTE);
    textureStore(aus_paar, i.xy, vec4f(a, m.x * (1.0 - a), 0.0, 0.0));
}
