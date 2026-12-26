// Windwellen: Spektrum zur Zeit `takt` und Ruecktransformation. Eine
// Arbeitsgruppe rechnet eine Zeile oder Spalte mit vier Stufen zu je vier
// Werten nach Stockham, ohne Umordnen.

struct Eintrag { hin: vec2f, her: vec2f, k: vec2f, umlaeufe: u32, frei: u32 }
// Zwei reelle Felder stecken je in einer komplexen Zahl: Hoehe und Schub x,
// Schub z und Neigung x, Neigung z und Stauchung.
struct Werte { a: vec4f, b: vec4f }

@group(0) @binding(0) var<storage, read> spektrum: array<Eintrag>;
@group(0) @binding(1) var<storage, read_write> zwischen: array<Werte>;
@group(0) @binding(2) var hoehe: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(3) var neigung: texture_storage_2d_array<rgba16float, write>;
// Das Spektrum zur naechsten Stufe des Seewinds, siehe `Windfolge`.
@group(0) @binding(4) var<storage, read> spektrum_neu: array<Eintrag>;
// x Takt, y Anteil des neuen Spektrums als Bits einer Gleitkommazahl.
var<immediate> takt: vec4u;

const N = 256u;
const UMLAUF = 262144u;
var<workgroup> xa: array<vec4f, 256>;
var<workgroup> xb: array<vec2f, 256>;
var<workgroup> ya: array<vec4f, 256>;
var<workgroup> yb: array<vec2f, 256>;

fn mal(a: vec2f, b: vec2f) -> vec2f { return vec2f(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x); }
fn mal2(a: vec4f, b: vec2f) -> vec4f { return vec4f(mal(a.xy, b), mal(a.zw, b)); }

fn umformen(j: u32) {
    var breit = 1u;
    for (var stufe = 0u; stufe < 4u; stufe++) {
        let rest = j % breit;
        let w = 6.28318530718 * f32(rest) / f32(breit * 4u);
        var a: array<vec4f, 4>;
        var b: array<vec2f, 4>;
        for (var r = 0u; r < 4u; r++) {
            let d = vec2f(cos(w * f32(r)), sin(w * f32(r)));
            if stufe % 2u == 0u {
                a[r] = mal2(xa[j + r * 64u], d);
                b[r] = mal(xb[j + r * 64u], d);
            } else {
                a[r] = mal2(ya[j + r * 64u], d);
                b[r] = mal(yb[j + r * 64u], d);
            }
        }
        let a0 = a[0] + a[2]; let a1 = a[0] - a[2]; let a2 = a[1] + a[3];
        let a3 = (a[1] - a[3]).yxwz * vec4f(-1.0, 1.0, -1.0, 1.0);
        let b0 = b[0] + b[2]; let b1 = b[0] - b[2]; let b2 = b[1] + b[3];
        let b3 = (b[1] - b[3]).yx * vec2f(-1.0, 1.0);
        let o = (j / breit) * breit * 4u + rest;
        if stufe % 2u == 0u {
            ya[o] = a0 + a2; ya[o + breit] = a1 + a3;
            ya[o + 2u * breit] = a0 - a2; ya[o + 3u * breit] = a1 - a3;
            yb[o] = b0 + b2; yb[o + breit] = b1 + b3;
            yb[o + 2u * breit] = b0 - b2; yb[o + 3u * breit] = b1 - b3;
        } else {
            xa[o] = a0 + a2; xa[o + breit] = a1 + a3;
            xa[o + 2u * breit] = a0 - a2; xa[o + 3u * breit] = a1 - a3;
            xb[o] = b0 + b2; xb[o + breit] = b1 + b3;
            xb[o + 2u * breit] = b0 - b2; xb[o + 3u * breit] = b1 - b3;
        }
        breit *= 4u;
        workgroupBarrier();
    }
}

@compute @workgroup_size(64)
fn zeilen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    let basis = g.y * N * N + g.x * N;
    for (var i = nr; i < N; i += 64u) {
        let e = spektrum[basis + i];
        let p = 6.28318530718 * f32((e.umlaeufe * takt.x) % UMLAUF) / f32(UMLAUF);
        let d = vec2f(cos(p), sin(p));
        var hin = e.hin;
        var her = e.her;
        // Beide Spektren haben dieselben Phasen, die Mitte ist wieder eine Welle.
        if takt.y != 0u {
            let neu = spektrum_neu[basis + i];
            hin = mix(hin, neu.hin, bitcast<f32>(takt.y));
            her = mix(her, neu.her, bitcast<f32>(takt.y));
        }
        let h = mal(hin, vec2f(d.x, -d.y)) + mal(her, d);
        let ih = vec2f(-h.y, h.x);
        let kb = max(length(e.k), 1e-6);
        let r = e.k / kb;
        // Erstes Feld plus i mal zweites Feld.
        let i_mal = vec2f(-ih.y, ih.x);
        xa[i] = vec4f(h + i_mal * r.x, ih * r.y + i_mal * e.k.x);
        xb[i] = ih * e.k.y + vec2f(h.y, -h.x) * kb;
    }
    workgroupBarrier();
    umformen(nr);
    for (var i = nr; i < N; i += 64u) {
        zwischen[basis + i] = Werte(xa[i], vec4f(xb[i], 0.0, 0.0));
    }
}

@compute @workgroup_size(64)
fn spalten(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    for (var i = nr; i < N; i += 64u) {
        let w = zwischen[g.y * N * N + i * N + g.x];
        xa[i] = w.a;
        xb[i] = w.b.xy;
    }
    workgroupBarrier();
    umformen(nr);
    for (var i = nr; i < N; i += 64u) {
        let a = xa[i];
        let b = xb[i];
        textureStore(hoehe, vec2u(g.x, i), g.y, vec4f(a.xyz, b.y));
        textureStore(neigung, vec2u(g.x, i), g.y, vec4f(a.w, b.x, a.w * a.w, b.x * b.x));
    }
}
