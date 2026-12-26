// Felder, die mit dem gerechneten Meer umziehen. Was bleibt, wandert unveraendert mit. In den
// neuen Streifen setzt sich die letzte Zelle daneben fort. FORMAT setzt der Aufrufer davor.

@group(0) @binding(0) var alt: texture_2d<f32>;
@group(0) @binding(1) var neu: texture_storage_2d<FORMAT, write>;
struct Direkt { weg: vec2i, art: u32 }
var<immediate> direkt: Direkt;

// Muster und Spiegel: die Nachbarzelle, wie sie ist.
// Schaum: nach aussen immer weniger.
const SCHAUM = 1u;
// Wellenfronten: je Spalte vom Rand weg schwaecher, wie AUSLAUF in brecher.wgsl. Nur die
// ersten acht Zeilen tragen die Staerke.
const FRONTEN = 2u;

@compute @workgroup_size(8, 8) fn umziehen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let n = vec2i(textureDimensions(alt));
    if any(p >= n) { return; }
    let q = p + direkt.weg;
    let r = clamp(q, vec2i(0), n - 1);
    var c = textureLoad(alt, r, 0);
    // So weit weg gibt es kein Daneben, dort beginnt alles leer.
    if any(abs(direkt.weg) >= vec2i(n.x)) { c = vec4f(0.0); }
    else if any(q != r) {
        let weit = vec2f(abs(q - r)) / vec2f(max(abs(direkt.weg), vec2i(1)));
        if direkt.art == SCHAUM { c *= 1.0 - smoothstep(0.0, 1.0, max(weit.x, weit.y)); }
        if direkt.art == FRONTEN && p.y < 8 { c.y = max(c.y - 0.07 * f32(abs(q.x - r.x)), 0.0); }
    }
    textureStore(neu, p, c);
}
