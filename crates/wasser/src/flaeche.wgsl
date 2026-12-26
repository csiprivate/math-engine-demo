// Aus dem Stand des Loesers eine glatte Wasserflaeche fuers Bild.
//
// `flaeche`: Wasserspiegel, Tiefe, Spiegel im vorigen Bild, Naesse.
// `gefaelle`: Neigung in x und z, Stroemung in x und z.
//
// Nahe trockene Zellen fuehren den Wasserspiegel der Nachbarn waagrecht fort.
// Die Uferlinie entsteht dadurch erst im Bild, wo der Sand aus dieser Flaeche
// ragt, und zeigt keine Zellen.

@group(0) @binding(0) var wasser: texture_2d<f32>;
@group(0) @binding(1) var vorher: texture_2d<f32>;
@group(0) @binding(2) var flaeche: texture_storage_2d<rgba32float, write>;
@group(0) @binding(3) var gefaelle: texture_storage_2d<rgba16float, write>;

@group(0) @binding(4) var hindernis: texture_2d<f32>;

const KANTE = 16;
const SAUM = 5;
const BREITE = 26;
const FILM = 3e-4;

// Spiegel und Tiefe, danach fortgefuehrter Spiegel und Naesse.
var<workgroup> roh: array<vec2f, 676>;
var<workgroup> glatt: array<vec2f, 324>;

// Ein Film, der auf Stein ablaeuft, gehoert nicht zur Wasserflaeche, sie zoege
// sich sonst an jedem Stein hoch. Ihn zeichnet film.wgsl. Man erkennt ihn daran,
// dass sein Spiegel schraeg steht. Ueber einem knapp ueberspuelten Stein ist das
// Wasser ebenso duenn, aber eben, und gehoert dazu.
const FILM_STEIN = 0.06;
const SCHRAEG = 0.012;
fn traegt(p: vec2i) -> bool { return roh[p.y * BREITE + p.x].y >= FILM; }

fn wert(p: vec2i) -> vec2f { return glatt[(p.y + 1) * 18 + p.x + 1]; }

@compute @workgroup_size(16, 16)
fn aufbereiten(@builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
        @builtin(local_invocation_index) nr: u32) {
    let ecke = vec2i(gruppe.xy) * KANTE;
    let n = vec2i(textureDimensions(wasser));
    for (var i = i32(nr); i < BREITE * BREITE; i += 256) {
        let p = clamp(ecke + vec2i(i % BREITE, i / BREITE) - SAUM, vec2i(0), n - 1);
        let c = textureLoad(wasser, p, 0);
        var tief = c.x;
        if tief >= FILM && tief < FILM_STEIN && textureLoad(hindernis, p * 2, 0).x > c.w - 0.1 {
            let hier = c.x + c.w;
            var stufe = 0.0;
            for (var k = 0; k < 4; k++) {
                let q = p + vec2i(select(0, k * 2 - 1, k < 2), select(0, k * 2 - 5, k >= 2));
                let w = textureLoad(wasser, clamp(q, vec2i(0), n - 1), 0);
                if w.x >= FILM { stufe = max(stufe, abs(w.x + w.w - hier)); }
            }
            // Das Vorzeichen merkt den Stein, der Betrag die Tiefe.
            if stufe > SCHRAEG { tief = -tief; }
        }
        // Trockener Stein ragt heraus, die Flaeche laeuft waagrecht an ihn heran.
        if tief < FILM && tief >= 0.0 && textureLoad(hindernis, p * 2, 0).x > c.w - 0.1 { tief = -1e-6; }
        roh[i] = vec2f(c.x + c.w, tief);
    }
    workgroupBarrier();
    for (var i = i32(nr); i < 324; i += 256) {
        let p = vec2i(i % 18, i / 18) - 1 + SAUM;
        let c = roh[p.y * BREITE + p.x];
        var e = vec2f(c.x, 1.0);
        if !traegt(p) {
            var summe = 0.0;
            var gewicht = 0.0;
            // Eine Lache oben auf dem Stein sagt nichts ueber das Wasser an seinem
            // Fuss. Es zaehlt der niedrigste Stand ringsum.
            var tiefst = 1e9;
            if c.y < 0.0 {
                for (var y = -4; y <= 4; y++) {
                    for (var x = -4; x <= 4; x++) {
                        if traegt(p + vec2i(x, y)) { tiefst = min(tiefst, roh[(p.y + y) * BREITE + p.x + x].x); }
                    }
                }
            }
            for (var y = -4; y <= 4; y++) {
                for (var x = -4; x <= 4; x++) {
                    let q = roh[(p.y + y) * BREITE + p.x + x];
                    if traegt(p + vec2i(x, y)) && q.x < tiefst + 0.12 {
                        let w = 1.0 / pow(f32(x * x + y * y), 2.0);
                        summe += w * q.x;
                        gewicht += w;
                    }
                }
            }
            // Auf tiefer liegendem trockenem Sand steht kein fortgefuehrtes Wasser.
            // Vor einem Stein laeuft die Flaeche dagegen waagrecht bis an ihn heran.
            let boden = c.x - abs(c.y);
            if gewicht > 0.0 { e = vec2f(min(summe / gewicht, boden + select(0.004, 9.0, c.y < 0.0)), 0.5); }
            else { e = vec2f(boden - 0.02, 0.0); }
        }
        glatt[i] = e;
    }
    workgroupBarrier();

    let h = vec2i(lokal.xy);
    let a = wert(h + vec2i(-1, -1)); let b = wert(h + vec2i(0, -1)); let c = wert(h + vec2i(1, -1));
    let d = wert(h + vec2i(-1, 0)); let m = wert(h); let f = wert(h + vec2i(1, 0));
    let g = wert(h + vec2i(-1, 1)); let i = wert(h + vec2i(0, 1)); let j = wert(h + vec2i(1, 1));
    let spiegel = (a + c + g + j + 2.0 * (b + d + f + i) + 4.0 * m) / 16.0;
    let dx = GEBIET / f32(n.x);
    let neigung = vec2f(c.x + 2.0 * f.x + j.x - a.x - 2.0 * d.x - g.x,
        g.x + 2.0 * i.x + j.x - a.x - 2.0 * b.x - c.x) / (8.0 * dx);
    let ort = ecke + h;
    let fluss = textureLoad(wasser, ort, 0);
    let alt = textureLoad(vorher, ort, 0).x;
    textureStore(flaeche, ort, vec4f(spiegel.x, fluss.x, alt, spiegel.y));
    textureStore(gefaelle, ort, vec4f(neigung, fluss.yz / max(fluss.x, 0.004)));
}
