// Bach, Lagune und ruhendes Meer der Landkarte in Zellen des Wassers. x Tiefe, yz Fluss, w Boden samt Stein.

@group(2) @binding(0) var ziel: texture_storage_2d<rgba32float, write>;
// Ecke des Bereichs in Umzugsschritten
var<immediate> direkt: vec4i;

@compute @workgroup_size(8, 8) fn ringsum_fuellen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let xz = ort_im_bereich(i.xy, 1024u, direkt.xy);
    var sand = 0.0;
    var stein = -1000.0;
    for (var k = 0; k < 4; k++) {
        let q = 2 * p + vec2i(k & 1, k >> 1);
        sand += 0.25 * (textureLoad(feld_grund, q, 0).x + textureLoad(feld_sand, q, 0).x);
        stein = max(stein, textureLoad(feld_sohle, q, 0).x);
    }
    let spiegel = land_hoehe(xz) + land_wasserlage(xz);
    // Weitab vom Ufer sagt die Landkarte nichts ueber den Spiegel, auch nicht in einer Grube.
    let nahe = land_wasserlage(xz) > -0.45;
    let boden = max(sand, stein);
    var tief = select(0.0, max(spiegel - boden, 0.0), nahe);
    // Vor den uebrigen Straenden steht das Meer still. Wo es gerechnet wird, kommt es danach.
    if land_hoehe(xz) < 0.0 { tief = max(tief, max(-boden, 0.0)); }
    let strom = land_strom(xz, max(land_wasserlage(xz), 0.0));
    textureStore(ziel, p, vec4f(tief, strom * tief, boden));
}

// Der Bach samt dem Meer an seiner Muendung. Sein Loeser kennt nur Suesswasser, ohne das hier
// laege der Meeresgrund ueberall trocken, wo das Stueck gerade steht.
@compute @workgroup_size(8, 8) fn bach_einsetzen(@builtin(global_invocation_id) i: vec3u) {
    var w = textureLoad(feld_bach, i.xy, 0);
    let lage = bachlage();
    if w.w < 0.0 && w.x < -w.w {
        let xz = lage.xy + (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(feld_bach)) * lage.z;
        if land_hoehe(xz) < 0.0 { w = vec4f(-w.w, w.yz, w.w); }
    }
    textureStore(ziel, i.xy, w);
}
