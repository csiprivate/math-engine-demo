// Kennwerte fuer den Klang: 8 Plaetze zu je 8 Uferstuecken von 8 m, danach je
// Uferstueck der Ruecklauf an der Wasserlinie.

struct Abschnitt {
    ort: vec3f, breite: f32,
    energie: f32, schaum: f32, strom: f32, verlust: f32,
    bruch: f32,
}

@group(0) @binding(0) var stand: texture_2d<f32>;
@group(0) @binding(1) var wasser: texture_2d<f32>;
@group(0) @binding(2) var schaum: texture_2d<f32>;
@group(0) @binding(3) var<storage, read_write> abschnitte: array<Abschnitt, 72>;

// xy Mitte des Meers in m
var<immediate> meer: vec4f;

const STUECKE = 8u;
const SPALTEN = 32u;

var<workgroup> ort: array<vec4f, 32>;
var<workgroup> wert: array<vec4f, 32>;
var<workgroup> bruch: array<vec2f, 32>;

// Energieverlust eines Wassersprungs in W je Meter Kamm.
fn sprung(vorn: f32, hoehe: f32) -> f32 {
    let h2 = vorn + hoehe;
    // Vor der Front liegt oft fast nichts. Darunter gilt die Formel nicht mehr.
    let h1 = max(vorn, 0.15 * h2);
    let d = h2 - h1;
    return 9810.0 * d * d * d / (4.0 * h1 * h2) * sqrt(0.5 * 9.81 * h1 * h2 * (h1 + h2));
}

@compute @workgroup_size(32)
fn abschnitte_messen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    let k = i32(g.x / STUECKE);
    let c = i32(g.x % STUECKE * SPALTEN + nr);
    let x = (f32(c) + 0.5) * (4.0 * WASSER_ZELLE) - 0.5 * GEBIET + meer.x;
    let front = k < 8;
    var o = vec4f(0.0);
    var w = vec4f(0.0);
    var q = vec2f(0.0);
    if front {
        let a = textureLoad(stand, vec2i(c, k), 0);
        let b = textureLoad(stand, vec2i(c, k + 8), 0);
        // Eine noch glatte Duenung zaehlt nicht als Brandung.
        let laut = smoothstep(0.02, 0.05, a.w);
        if b.w > 0.0 && laut > 0.0 {
            let p = vec2i(c * 4 + 2, clamp(i32((a.x - meer.y + 0.5 * GEBIET) * WASSER_JE_M), 0, 1023));
            let s = textureLoad(wasser, p, 0);
            let vor = textureLoad(wasser, min(p + vec2i(0, 7), vec2i(1023)), 0);
            let f = textureLoad(schaum, max(p - vec2i(0, 4), vec2i(0)), 0);
            let weiss = max(a.y * smoothstep(0.7, 1.2, a.z), f.x);
            // Hoch und stark wiegt mehr, damit der Ort dort liegt, wo es rauscht.
            let gewicht = laut * (0.05 + a.y) * a.w;
            o = vec4f(x, b.x + 0.5 * a.w, a.x, 1.0) * gewicht;
            w = vec4f(laut, 9810.0 * a.w * a.w / 8.0 * laut, weiss * gewicht, s.z / max(s.x, 0.02) * gewicht);
            // Von der fallenden Lippe bis kurz nach dem Aufschlag.
            let faellt = smoothstep(0.35, 0.6, a.z) * (1.0 - smoothstep(1.3, 1.8, a.z)) * smoothstep(0.1, 0.3, a.y);
            q = vec2f(sprung(vor.x, a.w) * smoothstep(0.05, 0.5, a.y) * laut, faellt);
        }
    } else {
        // Vom Land her die erste Stelle, hinter der einen halben Meter weit Wasser
        // steht. Einzelne Lachen und Steine zaehlen so nicht.
        var folge = 0;
        for (var j = 1020; j > 24; j -= 4) {
            folge = select(0, folge + 1, textureLoad(wasser, vec2i(c * 4 + 2, j), 0).x > 0.004);
            if folge < 3 { continue; }
            let linie = j + 8;
            var h = 0.0;
            var fluss = 0.0;
            var weiss = 0.0;
            for (var i = 0; i < 24; i++) {
                let p = vec2i(c * 4 + 2, max(linie - i, 0));
                let s = textureLoad(wasser, p, 0);
                h += s.x;
                fluss += s.z;
                weiss += textureLoad(schaum, p, 0).x / 24.0;
            }
            let zurueck = -fluss / max(h, 0.01);
            let laeuft = smoothstep(0.05, 0.25, zurueck);
            let rand = textureLoad(wasser, vec2i(c * 4 + 2, linie), 0);
            // Nur Spalten, in denen Wasser zurueckfliesst, bestimmen Ort und Tempo.
            // Die uebrigen zaehlen fast nichts, geben aber die Lage der Linie vor,
            // wenn nirgends etwas laeuft.
            let g = laeuft + 1e-3;
            o = vec4f(x, rand.x + rand.w, (f32(linie) + 0.5) / WASSER_JE_M - 0.5 * GEBIET + meer.y, 1.0) * g;
            w = vec4f(laeuft, 0.0, weiss * g, max(zurueck, 0.0) * g);
            break;
        }
    }
    ort[nr] = o;
    wert[nr] = w;
    bruch[nr] = q;
    workgroupBarrier();
    if nr != 0u { return; }
    for (var i = 1; i < 32; i++) { o += ort[i]; w += wert[i]; q += bruch[i]; }
    var e = Abschnitt(vec3f(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    if o.w > 0.0 {
        e = Abschnitt(o.xyz / o.w, w.x * 0.25, w.y / max(w.x, 1e-3), w.z / o.w, w.w / o.w, q.x / max(w.x, 1e-3), q.y * 0.25);
    }
    abschnitte[g.x] = e;
}
