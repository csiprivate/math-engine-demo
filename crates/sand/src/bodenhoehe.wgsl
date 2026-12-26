// Hoehe des Bodens auf einem Raster um das Auge, fuer die CPU. Setzt gemeinsam.wgsl
// und felder.wgsl voraus.

@group(2) @binding(0) var<storage, read_write> aus: array<f32>;
// Ecke des Rasters in Schritten, siehe bodenhoehe.rs.
var<immediate> ecke: vec4i;

@compute @workgroup_size(8, 8) fn bodenhoehe(@builtin(global_invocation_id) i: vec3u) {
    aus[i.y * RASTER_N + i.x] = boden_hoehe(vec2f(ecke.xy + vec2i(i.xy)) * RASTER) + 0.0 * bild.auge_zeit.x;
}
