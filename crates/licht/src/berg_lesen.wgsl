// Fernes Licht einer Landschaft lesen. Bindungen und Gruppe setzt `berg::wgsl` ein.

@group(BERG_GRUPPE) @binding(BERG_0) var<uniform> berg_lage: vec4f; // Ecke, Zelle, Kante
@group(BERG_GRUPPE) @binding(BERG_1) var berg_karte: texture_2d<f32>;
@group(BERG_GRUPPE) @binding(BERG_2) var berg_offen: texture_2d<f32>;

// Bilinear ohne Sampler, damit jeder Shader die Karten binden kann.
struct Bergstelle { ecke: vec2i, teil: vec2f }
fn berg_stelle(xz: vec2f) -> Bergstelle {
    let n = vec2f(textureDimensions(berg_karte));
    let q = clamp((xz - berg_lage.xy) / berg_lage.z - 0.5, vec2f(0.0), n - 1.001);
    return Bergstelle(vec2i(floor(q)), fract(q));
}

// Anteil der Sonne, der an fernem Gelaende und Wolken vorbei an diesen Ort kommt,
// 0..1. Nahe Verdecker kennen nur die Schattenstufen, es gilt das Minimum aus beiden.
fn berg_sonne(p: vec3f) -> f32 {
    let s = berg_stelle(p.xz);
    let c = mix(mix(textureLoad(berg_karte, s.ecke, 0), textureLoad(berg_karte, s.ecke + vec2i(1, 0), 0), s.teil.x),
        mix(textureLoad(berg_karte, s.ecke + vec2i(0, 1), 0), textureLoad(berg_karte, s.ecke + 1, 0), s.teil.x), s.teil.y);
    let sonne = bild.sonne_dt.xyz;
    // Halbe Hoehe des Halbschattens. Die Sonnenscheibe hat einen Halbmesser von 0,00465.
    let halb = max(c.y * 0.004651 / max(1.0 - sonne.y * sonne.y, 0.05), 0.05);
    return smoothstep(-halb, halb, p.y - c.w - c.x) * c.z;
}

// xyz Richtung zum offenen Himmel, w sein freier Anteil 0..1. Eine Flaeche nimmt ihr
// Himmelslicht aus `normalize(n + richtung)` und gewichtet es mit dem Anteil.
fn berg_himmel(xz: vec2f) -> vec4f {
    let s = berg_stelle(xz);
    let c = mix(mix(textureLoad(berg_offen, s.ecke, 0), textureLoad(berg_offen, s.ecke + vec2i(1, 0), 0), s.teil.x),
        mix(textureLoad(berg_offen, s.ecke + vec2i(0, 1), 0), textureLoad(berg_offen, s.ecke + 1, 0), s.teil.x), s.teil.y);
    return vec4f(normalize(c.xyz * 2.0 - 1.0), c.w);
}
