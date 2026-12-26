// Waehlt die Netzstuecke aus, unter denen Sand auf einem Stein liegen kann.

struct Direkt { anzahl: u32, bereich: vec2i }
var<immediate> direkt: Direkt;

@group(0) @binding(0) var<storage, read> stuecke: array<vec4f>;
@group(0) @binding(1) var<storage, read> kacheln: array<u32>;
@group(0) @binding(2) var<storage, read_write> decken: array<atomic<u32>>;

const DECKSEITE = 230400u;

@compute @workgroup_size(64) fn decke_waehlen(@builtin(global_invocation_id) i: vec3u) {
    if i.x >= direkt.anzahl { return; }
    let s = stuecke[i.x];
    let kante = s.z * 16.0;
    // Weiter weg als rund 15 m ist die Lage kleiner als ein Bildpunkt.
    if kante > 2.5 { return; }
    let ab = (direkt.bereich - MITTIG) * 16;
    let a = clamp(vec2i(floor((s.xy / GEBIET + 0.5) * 256.0)) - ab, vec2i(0), vec2i(255));
    let b = clamp(vec2i(floor(((s.xy + kante) / GEBIET + 0.5) * 256.0)) - ab, vec2i(0), vec2i(255));
    for (var y = a.y; y <= b.y; y++) {
        for (var x = a.x; x <= b.x; x++) {
            let seite = (vec2i(x, y) + ab) & vec2i(255);
            if kacheln[DECKSEITE + u32(seite.y * 256 + seite.x)] != 0u {
                atomicStore(&decken[9u + atomicAdd(&decken[1], 1u)], i.x);
                // Der zweite Zug fuellt das Bild einmal, sobald es etwas zu zeichnen gibt.
                atomicStore(&decken[6], 1u);
                return;
            }
        }
    }
}
