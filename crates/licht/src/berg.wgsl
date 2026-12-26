// Schattengrenze einer Landschaft durch Verdoppeln der Strecke, siehe berg.rs.

struct Gang {
    strahl: vec4f, // Richtung zur Sonne in xz, Tangens ihrer Hoehe, Strecke in m
    lage: vec4f,   // Ecke in xz, Kante einer Zelle, Kante des Blatts
}
@group(3) @binding(1) var<uniform> gang: Gang;
@group(3) @binding(2) var berg_filter: sampler;
@group(3) @binding(3) var ein: texture_2d<f32>;
@group(3) @binding(4) var aus_grenze: texture_storage_2d<rg32float, write>;

const NICHTS = -1.0e4;

// Lage im Blatt nach der Strecke dieses Durchgangs. Der Filter laeuft am Rand um,
// deshalb zaehlt nur, was samt Nachbarn innen liegt.
fn versetzt(p: vec2u) -> vec2f {
    return (vec2f(p) + 0.5 + gang.strahl.xy * (gang.strahl.w / gang.lage.z)) / vec2f(textureDimensions(ein));
}
fn innen(uv: vec2f) -> bool {
    let rand = 0.5 / vec2f(textureDimensions(ein));
    return all(uv >= rand) && all(uv < 1.0 - rand);
}

@compute @workgroup_size(8, 8) fn berg_erster(@builtin(global_invocation_id) i: vec3u) {
    let uv = versetzt(i.xy);
    var grenze = vec2f(NICHTS, 0.0);
    if innen(uv) {
        grenze = vec2f(textureSampleLevel(ein, berg_filter, uv, 0.0).r - gang.strahl.w * gang.strahl.z, gang.strahl.w);
    }
    textureStore(aus_grenze, i.xy, vec4f(grenze, 0.0, 0.0));
}

@compute @workgroup_size(8, 8) fn berg_doppeln(@builtin(global_invocation_id) i: vec3u) {
    var grenze = textureLoad(ein, i.xy, 0).xy;
    let uv = versetzt(i.xy);
    if innen(uv) {
        let dort = textureSampleLevel(ein, berg_filter, uv, 0.0).xy + vec2f(-gang.strahl.z, 1.0) * gang.strahl.w;
        if dort.x > grenze.x { grenze = dort; }
    }
    textureStore(aus_grenze, i.xy, vec4f(grenze, 0.0, 0.0));
}

@group(3) @binding(4) var ein_hoehe: texture_2d<f32>;
@group(3) @binding(5) var ein_wolken: texture_2d<f32>;
@group(3) @binding(6) var aus_sicht: texture_storage_2d<rgba16float, write>;

// Eiskristalle streuen rund die Haelfte des Lichts fast geradeaus weiter. Es kommt
// aus der Umgebung der Sonne und beleuchtet den Boden wie sie.
const WOLKE_GERADEAUS = 0.5;

@compute @workgroup_size(8, 8) fn berg_ablegen(@builtin(global_invocation_id) i: vec3u) {
    let hoehe = textureLoad(ein_hoehe, i.xy, 0).r;
    let grenze = textureLoad(ein, i.xy, 0).xy;
    let sonne = normalize(vec3f(gang.strahl.x, gang.strahl.z, gang.strahl.y));
    let xz = gang.lage.xy + (vec2f(i.xy) + 0.5) * gang.lage.z;
    // Hoch am Berg trifft der Strahl die Wolken frueher.
    let ort = (xz - gang.strahl.xy * (hoehe / gang.strahl.z)) * 0.001;
    let tau = wolken_dichte_ab(ein_wolken, berg_filter, sonne, 0.0093, ort);
    let wolke = exp(-(1.0 - WOLKE_GERADEAUS) * tau);
    // Weit unter dem Boden zaehlt nur noch, dass dort nichts verdeckt.
    textureStore(aus_sicht, i.xy, vec4f(max(grenze.x - hoehe, -5000.0), grenze.y, wolke, hoehe));
}
