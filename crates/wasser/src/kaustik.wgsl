// Lichtnetz am Grund. Ein Gitter der Wasserflaeche wird an der Oberflaeche
// gebrochen und auf den Boden geworfen. Die Helligkeit ist das Verhaeltnis der
// Flaechen vorher und nachher, die Lichtmenge bleibt dadurch erhalten.

// `meer` ist die Mitte des gerechneten Meers.
struct Kaustik { mitte: vec2f, kante: f32, zellen: u32, meer: vec2f, frei: vec2f }
@group(3) @binding(0) var<uniform> kaustik: Kaustik;
@group(3) @binding(1) var flaeche: texture_2d<f32>;
@group(3) @binding(2) var gefaelle: texture_2d<f32>;
@group(3) @binding(3) var wellen_neigung: texture_2d_array<f32>;
@group(3) @binding(4) var wellen_filter: sampler;
@group(3) @binding(5) var kaustik_filter: sampler;

struct KaustikAus { @builtin(position) pos: vec4f, @location(0) herkunft: vec2f }

@vertex fn kaustik_ecken(@builtin(vertex_index) i: u32) -> KaustikAus {
    let n = kaustik.zellen;
    // Ueber den Kartenrand hinaus, denn Licht faellt schraeg herein.
    let s = (vec2f(vec2u(i % (n + 1u), i / (n + 1u))) / f32(n) - 0.5) * kaustik.kante * 1.12;
    let xz = kaustik.mitte + s;
    let uv = (xz - kaustik.meer) / GEBIET + 0.5;
    let f = textureSampleLevel(flaeche, kaustik_filter, uv, 0.0);
    var g = textureSampleLevel(gefaelle, kaustik_filter, uv, 0.0).xy;
    // Im Flachen ist eine Front des Loesers eine makellos glatte Linse. Sie zoege
    // eine schnurgerade Lichtlinie ueber den Sand, wo echtes Wasser laengst
    // zerknittert ist. Dort brechen nur noch die kleinen Wellen.
    let ruhig = smoothstep(0.18, 0.65, f.y);
    g *= ruhig;
    let anteil = wellen_anteil(f.y);
    for (var k = 0; k < KACHELN; k++) {
        let stufe = max(log2(1.12 * kaustik.kante / f32(n) * 256.0 / KACHEL[k]), 0.0);
        g += kachel_zurueck(textureSampleLevel(wellen_neigung, wellen_filter, kachel_uv(xz, k), k, stufe).xy, k) * anteil[k];
    }
    // Schaumfronten sind steiler, als ein Hoehenfeld brechen kann.
    g *= min(1.0, 0.6 / max(length(g), 1e-4));
    let unruhe = 0.45 * (1.0 - anteil.z) * smoothstep(0.002, 0.03, f.y);
    for (var k = 0; k < 2 && unruhe > 0.01; k++) {
        let mass = select(1.0, 2.7, k == 1);
        let stufe = max(log2(1.12 * kaustik.kante / f32(n) * 256.0 * mass / KACHEL[2]), 0.0);
        g += kachel_zurueck(textureSampleLevel(wellen_neigung, wellen_filter, kachel_uv(xz * mass, 2), 2, stufe).xy, 2) * unruhe;
    }
    let l = -refract(-bild.sonne_dt.xyz, normalize(vec3f(-g.x, 1.0, -g.y)), 1.0 / 1.34);
    // Auch der Versatz bei glattem Spiegel aendert sich mit der Tiefe.
    let glatt = -refract(-bild.sonne_dt.xyz, vec3f(0.0, 1.0, 0.0), 1.0 / 1.34);
    let versatz = l.xz / max(l.y, 0.2) - glatt.xz / glatt.y * (1.0 - ruhig);
    let ziel = s - versatz * f.y * step(0.5, f.w);
    return KaustikAus(vec4f(ziel * vec2f(2.0, -2.0) / kaustik.kante, 0.5, 1.0), xz);
}

@fragment fn kaustik_farbe(e: KaustikAus) -> @location(0) vec4f {
    let dx = dpdx(e.herkunft);
    let dy = dpdy(e.herkunft);
    let vorher = abs(dx.x * dy.y - dx.y * dy.x);
    let punkt = kaustik.kante / 1024.0;
    return vec4f(min(vorher / (punkt * punkt), 40.0), 0.0, 0.0, 0.0);
}
