// Verdraengtes Wasser sucht sich den Weg vom Stein herunter.
//
// Die Menge wandert je Durchlauf eine Zelle weit, bevorzugt bergab, und kommt
// dort zum Bestand, wo der Boden tiefer liegt als ihr frueherer Spiegel.

@group(0) @binding(0) var stand: texture_storage_2d<rgba32float, read_write>;
@group(0) @binding(1) var<storage, read> von: array<vec2f>;
@group(0) @binding(2) var<storage, read_write> nach: array<vec2f>;
@group(0) @binding(3) var<storage, read_write> rest: atomic<u32>;
@group(0) @binding(4) var<storage, read> gestiegen: array<u32>;
@group(1) @binding(0) var<storage, read_write> auftrag: array<u32, 3>;
@group(1) @binding(1) var<storage, read_write> offen: atomic<u32>;

var<immediate> takt: vec4u;

const SEITEN = array(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1));
// So hoch darf es sich beim Einfliessen ueber den frueheren Spiegel stauen, m.
const STAU = 0.01;

fn gefaelle(a: f32, q: vec2i, n: i32) -> f32 {
    if any(q < vec2i(0)) || any(q >= vec2i(n)) { return 0.0; }
    let c = textureLoad(stand, q);
    return 0.02 + 20.0 * max(a - c.x - c.w, 0.0);
}

@compute @workgroup_size(16, 16)
fn verdraengen(@builtin(global_invocation_id) i: vec3u) {
    let n = i32(textureDimensions(stand).x);
    let p = vec2i(i.xy);
    var menge = vec2f(0.0);
    for (var k = 0; k < 4; k++) {
        let q = p + SEITEN[k];
        if any(q < vec2i(0)) || any(q >= vec2i(n)) { continue; }
        let m = von[q.y * n + q.x];
        if m.x <= 0.0 { continue; }
        let c = textureLoad(stand, q);
        let a = c.x + c.w;
        var summe = 0.0;
        for (var j = 0; j < 4; j++) { summe += gefaelle(a, q + SEITEN[j], n); }
        menge += m * gefaelle(a, p, n) / summe;
    }
    nach[p.y * n + p.x] = menge;
    if menge.x > 0.0 { atomicStore(&rest, 1u); }
}

@compute @workgroup_size(16, 16)
fn aufnehmen(@builtin(global_invocation_id) i: vec3u) {
    let n = i32(textureDimensions(stand).x);
    let p = vec2i(i.xy);
    var menge = von[p.y * n + p.x];
    if menge.x > 0.0 {
        var c = textureLoad(stand, p);
        // Die Lage steigt langsam, damit auch in einer Mulde nichts haengen bleibt.
        let lage = menge.y / menge.x + 1e-3;
        var ein = clamp(lage + STAU - c.x - c.w, 0.0, menge.x);
        if menge.x < 1e-6 { ein = menge.x; }
        // Auf einem Stein, der gerade steigt, bliebe das Wasser wieder liegen.
        let zuletzt = gestiegen[p.y * n + p.x];
        if zuletzt > 0u && (takt.x + 1u - zuletzt) % 262144u < 16u { ein = 0.0; }
        c.x += ein;
        textureStore(stand, p, c);
        menge = (menge.x - ein) * vec2f(1.0, lage);
        if menge.x > 0.0 { atomicStore(&rest, 1u); }
    }
    nach[p.y * n + p.x] = menge;
}

@compute @workgroup_size(1) fn nachhalten() {
    if atomicExchange(&offen, 0u) == 0u { auftrag = array(0u, 0u, 1u); }
}
