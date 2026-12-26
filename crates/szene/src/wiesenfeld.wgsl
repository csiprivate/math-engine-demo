// Was an Gras und Kraut als Koerper steht. Gefuellt von szene::wiesenfeld.

@group(1) @binding(35) var wiese_karte: texture_2d<f32>;

const WIESE_N = 1024;
const WIESE_KANTE = 0.256;
const WIESE_REICHT = 120.0;

// x Deckung von oben, y mittlere Hoehe in m, z Anteil duerrer Halme, w wie weit das Feld
// gilt. Zwischen 100 und 120 m um `auge` laeuft w auf 0 aus. Was verbrannte, steht nicht
// mehr da. Zwischen den Zellen gemischt.
fn wiese_bei(xz: vec2f, auge: vec2f) -> vec4f {
    let nah = 1.0 - smoothstep(WIESE_REICHT - 20.0, WIESE_REICHT, distance(xz, auge));
    if nah <= 0.0 { return vec4f(0.0); }
    let q = xz / WIESE_KANTE - 0.5;
    // Die Karte laeuft in sich um, `feld_ring` auch.
    let summe = textureSampleLevel(wiese_karte, feld_ring, (q + 0.5) / f32(WIESE_N), 0.0);
    let steht = 1.0 - 0.9 * brand_bei(xz, auge).x;
    // Nach Regenwochen steht alles hoeher und gruener, wie `wuchs_bei` in gras.wgsl.
    let f = frische();
    return vec4f(summe.x * steht, summe.y * steht * (1.0 + 0.40 * f), summe.z * (1.0 - 0.75 * f), summe.w * nah);
}
