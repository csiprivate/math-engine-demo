// Verkleinerte Hoehen und Neigungen des Nahfelds fuer das Bild.

@group(0) @binding(0) var<storage, read_write> kacheln: array<atomic<u32>>;
@group(0) @binding(1) var hoehe: texture_2d<f32>;
@group(0) @binding(2) var h0: texture_storage_2d<r32float, write>;
@group(0) @binding(3) var h1: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var h2: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var h3: texture_storage_2d<r32float, write>;
@group(0) @binding(6) var n0: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var n1: texture_storage_2d<rgba16float, write>;
@group(0) @binding(8) var n2: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var n3: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var<storage, read> korn: array<u32>;
@group(0) @binding(0) var quelle_h: texture_2d<f32>;
@group(0) @binding(1) var quelle_n: texture_2d<f32>;
@group(0) @binding(2) var ziel_h: texture_storage_2d<r32float, write>;
@group(0) @binding(3) var ziel_n: texture_storage_2d<rgba16float, write>;

const BILD = 128000u;
var<workgroup> w_an: u32;
var<workgroup> w_h: array<f32, 64>;
var<workgroup> w_n: array<vec4f, 64>;

fn h(p: vec2i) -> f32 { return textureLoad(hoehe, clamp(p, vec2i(0), vec2i(2559)), 0).x; }
// Abweichung von der Grundform. Deren Neigung kennt der Bildshader genau, so
// sieht unberuehrter Sand innen und aussen gleich aus.
fn ab(p: vec2i) -> f32 {
    let q = clamp(p, vec2i(0), vec2i(2559));
    var d = h(q) - f32(bitcast<i32>(korn[26214400u + u32(q.y * 2560 + q.x)])) * 1e-9;
    // Die Grundform steht in Nanometern und laeuft alle 4,29 m um.
    d -= 4.294967296 * round(d / 4.294967296);
    // Die Hoehe in f32 traegt rund 100 nm Rauschen.
    return select(d, 0.0, abs(d) < 1e-6);
}

@compute @workgroup_size(8, 8) fn stufen_kachel(
    @builtin(workgroup_id) g: vec3u, @builtin(local_invocation_id) l: vec3u,
    @builtin(local_invocation_index) li: u32) {
    if li == 0u {
        // Die Neigung am Rand haengt an der Nachbarkachel.
        var an = 0u;
        for (var k = 0; k < 9; k++) {
            let t = vec2i(g.xy) + vec2i(k % 3, k / 3) - 1;
            if any(t < vec2i(0)) || any(t >= vec2i(160)) { continue; }
            an |= atomicLoad(&kacheln[BILD + u32(t.y * 160 + t.x)]) & 1u;
        }
        w_an = an;
    }
    if workgroupUniformLoad(&w_an) == 0u { return; }
    let t = g.xy * 8u + l.xy;
    let p = vec2i(t) * 2;
    var hoch = 0.0;
    var neigung = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let q = p + vec2i(k & 1, k >> 1);
        let d = vec2f(ab(q + vec2i(1, 0)) - ab(q - vec2i(1, 0)), ab(q + vec2i(0, 1)) - ab(q - vec2i(0, 1))) * 500.0;
        hoch += 0.25 * h(q);
        neigung += 0.25 * vec4f(d, dot(d, d), abs(ab(q)));
    }
    textureStore(h0, t, vec4f(hoch, 0.0, 0.0, 0.0));
    textureStore(n0, t, neigung);
    w_h[li] = hoch;
    w_n[li] = neigung;
    for (var s = 1u; s <= 3u; s++) {
        workgroupBarrier();
        let schritt = 1u << s;
        if any(l.xy % schritt != vec2u(0u)) { continue; }
        let e = schritt / 2u;
        let a = li; let b = li + e; let c = li + e * 8u; let d = c + e;
        let mh = 0.25 * (w_h[a] + w_h[b] + w_h[c] + w_h[d]);
        let mn = 0.25 * (w_n[a] + w_n[b] + w_n[c] + w_n[d]);
        w_h[li] = mh;
        w_n[li] = mn;
        let z = t / schritt;
        if s == 1u { textureStore(h1, z, vec4f(mh)); textureStore(n1, z, mn); }
        else if s == 2u { textureStore(h2, z, vec4f(mh)); textureStore(n2, z, mn); }
        else { textureStore(h3, z, vec4f(mh)); textureStore(n3, z, mn); }
    }
}

@compute @workgroup_size(8, 8) fn stufen_erledigt(@builtin(global_invocation_id) i: vec3u) {
    atomicAnd(&kacheln[BILD + i.y * 160u + i.x], ~1u);
}

@compute @workgroup_size(8, 8) fn stufen_grob(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(ziel_h)) { return; }
    var mh = 0.0;
    var mn = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = i.xy * 2u + vec2u(k & 1u, k >> 1u);
        mh += 0.25 * textureLoad(quelle_h, q, 0).x;
        mn += 0.25 * textureLoad(quelle_n, q, 0);
    }
    textureStore(ziel_h, i.xy, vec4f(mh));
    textureStore(ziel_n, i.xy, mn);
}
