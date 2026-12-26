// Mittelt gespeicherte Spuren auf ein grobes Bild des ganzen Gebiets. Setzt
// gemeinsam.wgsl und spur.wgsl voraus.

@group(0) @binding(0) var<storage, read> spur_tafel: array<u32>;
@group(0) @binding(1) var spur_bild: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> liste: array<u32>;
@group(0) @binding(3) var aus_grob: texture_storage_2d<r16float, write>;

struct Direkt { erste: vec2i }
var<immediate> direkt: Direkt;

// Punkte je Seite und Kante, 8 mm weit. Jeder mittelt 4 x 4 feine.
const GROB = 32;
fn spur_ersatz(t: vec2i) -> f32 { return 0.0; }

fn mitteln(seite: vec2i, gruppe: u32, lokal: vec2u) {
    let c = seite * GROB + vec2i(vec2u(gruppe % 4u, gruppe / 4u) * 8u + lokal);
    // Was auf Steinen liegt, zaehlt nicht zur Form des Bodens.
    var h = vec2f(0.0);
    for (var k = 0; k < 16; k++) {
        let v = spur_lesen(c * 4 + vec2i(k & 3, k >> 2u));
        if v.y <= 0.0 { h += vec2f(v.x, 1.0); }
    }
    textureStore(aus_grob, c & vec2i(8191), vec4f(h.x / max(h.y, 1.0), 0.0, 0.0, 0.0));
}

// `liste` sind die Auftraege eines Umzugs, `direkt.erste` ist die Ecke seines Fensters.
@compute @workgroup_size(8, 8) fn grob_fenster(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    if liste[gruppe.y * 2u] == 0u { return; }
    mitteln(direkt.erste + vec2i(vec2u(gruppe.y % 11u, gruppe.y / 11u)), gruppe.x, lokal.xy);
}
// `liste` nennt je vier Worte die Stelle einer Seite in der Tafel.
@compute @workgroup_size(8, 8) fn grob_liste(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    mitteln(spur_seite(liste[gruppe.y * 4u]), gruppe.x, lokal.xy);
}
