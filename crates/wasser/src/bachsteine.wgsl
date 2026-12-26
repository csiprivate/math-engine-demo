// Die Draufsicht der Steine zieht mit dem Bachstueck um. Der Fels zeichnet sie erst im naechsten
// Schritt neu, und schon ein einziger Schritt mit Steinen am alten Ort wirft Wellen im ganzen
// Stueck. Was neu dazukommt, steht im gerechneten Bereich, ausserhalb liegt bis dahin nichts.

@group(0) @binding(0) var alt: texture_2d<f32>;
@group(0) @binding(1) var alt_hoch: texture_2d<f32>;
@group(0) @binding(2) var bereich: texture_2d<f32>;
@group(0) @binding(3) var bereich_hoch: texture_2d<f32>;
@group(0) @binding(4) var neu: texture_storage_2d<rg32float, write>;
@group(0) @binding(5) var neu_hoch: texture_storage_2d<r32float, write>;
// Alles in Zellen der Draufsicht: `ab` erste Zelle des Stuecks in der Welt, `weg` von der alten
// zur neuen Ecke, `im_bereich` erste Zelle des Stuecks, gezaehlt ab der Ecke des Bereichs. Die
// letzten beiden je 16 Bit.
struct Direkt { ab: vec2i, weg: i32, im_bereich: i32 }
var<immediate> direkt: Direkt;

fn paar(w: i32) -> vec2i { return vec2i(extractBits(w, 0u, 16u), extractBits(w, 16u, 16u)); }
fn darin(p: vec2i, n: i32) -> bool { return all(p >= vec2i(0)) && all(p < vec2i(n)); }

@compute @workgroup_size(8, 8) fn steine_ziehen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let q = p + paar(direkt.weg);
    let n = i32(textureDimensions(bereich).x);
    var s = vec2f(-1000.0, 1000.0);
    var hoch = -1000.0;
    if darin(q, i32(textureDimensions(alt).x)) {
        s = textureLoad(alt, q, 0).xy;
        hoch = textureLoad(alt_hoch, q, 0).x;
    } else if darin(p + paar(direkt.im_bereich), n) {
        // Die Felder des Bereichs laufen um, ihre Kante ist eine Zweierpotenz.
        let platz = (direkt.ab + p) & vec2i(n - 1);
        s = textureLoad(bereich, platz, 0).xy;
        hoch = textureLoad(bereich_hoch, platz, 0).x;
    }
    textureStore(neu, p, vec4f(s, 0.0, 0.0));
    textureStore(neu_hoch, p, vec4f(hoch, 0.0, 0.0, 0.0));
}
