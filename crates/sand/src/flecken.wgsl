// Rechnet die Flecken im Boden einmal fuer das ganze Gebiet, auf der gewachsenen
// Oberflaeche. Setzt gemeinsam, felder, stoffe und flecken aus landbild voraus.

@group(2) @binding(0) var flecken_aus_karte: texture_storage_2d<rgba16float, write>;

// Erster Platz des Rechtecks.
var<immediate> ab: vec2u;

@compute @workgroup_size(8, 8) fn flecken_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let n = textureDimensions(flecken_aus_karte).x;
    let platz = ab + i.xy;
    let uv = (vec2f(platz) + 0.5) / f32(n);
    let y = textureSampleLevel(feld_grund, feld_ring, uv, 0.0).x + textureSampleLevel(feld_sand, feld_ring, uv, 0.0).x;
    let xz = feld_ort(platz, n);
    textureStore(flecken_aus_karte, platz, flecken_lagen(vec3f(xz.x, y, xz.y), GEBIET / f32(n)));
}
