// Grund fuers Meer, wo noch kein Bereich lag: das Land der Ringe, ohne Steine.
// Setzt gemeinsam und felder voraus.

@group(2) @binding(0) var grund: texture_storage_2d<r32float, write>;
@group(2) @binding(1) var sand: texture_storage_2d<r32float, write>;
@group(2) @binding(2) var sohle: texture_storage_2d<rg32float, write>;

// Ein Rechteck ab `platz`, dessen erste Zelle in der Welt bei `zelle` liegt, zaehlend ab
// -32,768 m wie im Bereich.
struct Direkt { platz: vec2i, zelle: vec2i }
var<immediate> direkt: Direkt;

@compute @workgroup_size(8, 8) fn meergrund_legen(@builtin(global_invocation_id) i: vec3u) {
    let p = direkt.platz + vec2i(i.xy);
    let xz = ((vec2f(direkt.zelle + vec2i(i.xy)) + 0.5) / 2048.0 - 0.5) * GEBIET;
    let fest = land_fest(xz);
    textureStore(grund, p, vec4f(fest, 0.0, 0.0, 0.0));
    textureStore(sand, p, vec4f(max(land_hoehe(xz) - fest, 0.0), 0.0, 0.0, 0.0));
    textureStore(sohle, p, vec4f(-1000.0, 1000.0, 0.0, 0.0));
}
