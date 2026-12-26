// Steine, die ueber dem Bett haengen, je Zelle des Wassers. x Unterseite, y hoechste Oberseite,
// beide in m, z Anteil der Zelle, den sie bedecken. Mehrere uebereinander gelten als einer,
// frei bleibt nur die unterste Luecke.

@group(0) @binding(0) var sohle: texture_2d<f32>;
@group(0) @binding(1) var hoechste: texture_2d<f32>;
@group(0) @binding(2) var ziel: texture_storage_2d<rgba32float, write>;

@compute @workgroup_size(8, 8) fn ueberhang_holen(@builtin(global_invocation_id) i: vec3u) {
    var s = vec3f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = 2u * i.xy + vec2u(k & 1u, k >> 1u);
        let unten = textureLoad(sohle, q, 0).y;
        let oben = textureLoad(hoechste, q, 0).x;
        if unten < 900.0 && oben > unten { s += vec3f(unten, oben, 1.0); }
    }
    textureStore(ziel, i.xy, vec4f(s.xy / max(s.z, 1.0), 0.25 * s.z, 0.0));
}
