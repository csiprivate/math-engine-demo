// Ausgetretene Pfade. Gefuellt von szene::pfadfeld, gleiches Raster wie brandfeld.wgsl.

@group(1) @binding(36) var pfad_karte: texture_2d<f32>;

// x niedergetreten, y kahl gerieben, je 0 bis 1. zw Gehrichtung in der Ebene, so lang wie
// sich die Schritte einig sind. Zwischen den Zellen gemischt, ab `BRAND_REICHT` um `auge` 0.
fn pfad_bei(xz: vec2f, auge: vec2f) -> vec4f {
    let nah = 1.0 - smoothstep(BRAND_REICHT - 15.0, BRAND_REICHT, distance(xz, auge));
    if nah <= 0.0 { return vec4f(0.0); }
    let q = xz / BRAND_KANTE - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    var summe = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        let da = textureLoad(pfad_karte, (c + o) & vec2i(BRAND_N - 1), 0);
        // Unberuehrte Zellen stehen auf 0, dort gibt es keine Richtung.
        let hin = select(vec2f(0.0), (da.zw * 255.0 - 128.0) / 127.0, da.x + da.y > 0.0);
        summe += w * vec4f(da.xy, hin);
    }
    return summe * nah;
}
