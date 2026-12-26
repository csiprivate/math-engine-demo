// Hebt den Stand des gerechneten Bachstuecks auf, bevor es umzieht. Gelesen wird er ueber
// `feld_bachgemerkt`, darum darf hier die Gruppe der Felder nicht gebunden sein.

@group(0) @binding(0) var stand: texture_2d<f32>;
@group(0) @binding(1) var gemerkt: texture_storage_2d<rgba32float, write>;
@group(0) @binding(2) var bett: texture_storage_2d<rg32float, write>;
// Erste Weltzelle des Stuecks, gezaehlt ab dem Nullpunkt, und der Zufluss von eben
struct Direkt { erste: vec2i, zufluss: f32, frei: u32 }
var<immediate> direkt: Direkt;

// Ebenso in `felder.wgsl`.
fn bachgebiet(z: vec2i) -> f32 {
    let g = (z >> vec2u(10u)) + 2048;
    return f32(1 + g.x + 4096 * g.y);
}

@compute @workgroup_size(8, 8) fn merken(@builtin(global_invocation_id) i: vec3u) {
    let z = direkt.erste + vec2i(i.xy);
    let c = textureLoad(stand, i.xy, 0);
    textureStore(gemerkt, z & vec2i(1023), vec4f(c.xyz, bachgebiet(z)));
    textureStore(bett, z & vec2i(1023), vec4f(c.w, direkt.zufluss, 0.0, 0.0));
}
