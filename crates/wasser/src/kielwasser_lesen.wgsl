// Kielwasser an der Wasserflaeche, siehe kielwasser.wgsl.

struct Kielwasserfenster { mitte: vec2f, kante: f32, schiffe: u32, orte: array<vec4f, 4>, lee: array<vec4f, 4> }
@group(3) @binding(27) var kielwasser_feld: texture_2d<f32>;
@group(3) @binding(28) var<uniform> kielwasser_fenster: Kielwasserfenster;

@group(3) @binding(29) var kielwasser_luft: texture_2d<f32>;

// Laeuft ein Strahl von `p` in Richtung `r` naeher als eine Schiffslaenge an einem
// Schiff vorbei? So weit reichen auch Klueverbaum und Mast bei Kraengung.
fn schiff_im_weg(p: vec2f, r: vec2f) -> bool {
    let d = r / max(length(r), 1e-4);
    for (var i = 0u; i < kielwasser_fenster.schiffe; i++) {
        let s = kielwasser_fenster.orte[i];
        let hin = s.xy - p;
        if dot(hin, d) > -s.z && abs(hin.x * d.y - hin.y * d.x) < s.z { return true; }
    }
    return false;
}

// Was vom Wind hinter den Schiffen bleibt, 0..1. `wind` zeigt, wohin er weht. Segel
// und Mast sind etwa so hoch wie das Schiff lang ist, ihr Windschatten reicht einige
// Laengen weit und wird dabei breiter und schwaecher. Geschaetzt, gerefft gilt dasselbe.
fn schiff_lee(p: vec2f, wind: vec2f) -> f32 {
    var rest = 1.0;
    for (var i = 0u; i < 4u; i++) {
        let s = kielwasser_fenster.lee[i];
        if s.z <= 0.0 { break; }
        let laenge = s.z;
        let d = p - s.xy;
        let hin = dot(d, wind) / laenge;
        if hin < -0.5 || hin > 8.0 { continue; }
        let quer = abs(dot(d, vec2f(-wind.y, wind.x))) / laenge;
        let breit = 0.45 + 0.10 * max(hin, 0.0);
        rest *= 1.0 - 0.75 * smoothstep(-0.3, 0.6, hin) * (1.0 - smoothstep(4.0, 8.0, hin))
            * (1.0 - smoothstep(0.5 * breit, breit, quer));
    }
    return rest;
}

// Truebung durch Luftblasen und die brechende Welle am Bug, je 0..1.
fn kielwasser_luft_bei(xz: vec2f) -> vec2f {
    if kielwasser_fenster.schiffe == 0u { return vec2f(0.0); }
    let uv = (xz - kielwasser_fenster.mitte) / kielwasser_fenster.kante + 0.5;
    if any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) { return vec2f(0.0); }
    return textureSampleLevel(kielwasser_luft, licht_filter, uv, 0.0).xy;
}

// Hoehe, Gefaelle in x und z, dazu Glaettung und Schaum in w.
fn kielwasser_bei(xz: vec2f) -> vec4f {
    if kielwasser_fenster.schiffe == 0u { return vec4f(0.0); }
    let uv = (xz - kielwasser_fenster.mitte) / kielwasser_fenster.kante + 0.5;
    if any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) { return vec4f(0.0); }
    return textureSampleLevel(kielwasser_feld, licht_filter, uv, 0.0);
}
fn kielwasser_glatt(k: vec4f) -> f32 { return min(4.0 * k.w, 1.0); }
fn kielwasser_schaum(k: vec4f) -> f32 { return max(k.w - 0.25, 0.0) / 0.75; }
