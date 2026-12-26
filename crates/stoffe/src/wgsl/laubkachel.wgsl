// Fuellt die Laubkachel. Lage 0 fehlt: Die obersten Blaetter liegen bis 18 m als
// Koerper da, dahinter deckt der Rest genug.

@group(0) @binding(0) var ziel_farbe: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(1) var ziel_form: texture_storage_2d<rgba8unorm, write>;
@group(2) @binding(0) var fein_farbe: texture_2d<f32>;
@group(2) @binding(1) var fein_form: texture_2d<f32>;

// Farbe als Wurzel, damit dunkle Toene genug Stufen haben. Form: Hoehe, Licht
// zwischen den Blaettern, Schwelle der Menge, Deckung in der Hoehe.
fn backen(i: vec2u, menge: f32) {
    var farbe = vec4f(0.0);
    var form = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = (vec2f(i) + 0.25 + 0.5 * vec2f(vec2u(k & 1u, k >> 1u))) * TEXEL;
        let l = stoff_blattlagen(q, menge, 0.3, 0.0, vec2f(0.0), 0, WEITE, 0.5 * TEXEL);
        farbe += 0.25 * vec4f(l.farbe, 1.0 - l.frei);
        form += 0.25 * vec4f((l.hoehe - HOEHE.x) / (HOEHE.y - HOEHE.x), l.licht, l.schwelle, 1.0 - l.frei_h);
    }
    textureStore(ziel_farbe, i, vec4f(sqrt(farbe.rgb), farbe.a));
    textureStore(ziel_form, i, form);
}
@compute @workgroup_size(8, 8) fn backen_duenn(@builtin(global_invocation_id) i: vec3u) { backen(i.xy, MENGEN[0]); }
@compute @workgroup_size(8, 8) fn backen_mittel(@builtin(global_invocation_id) i: vec3u) { backen(i.xy, MENGEN[1]); }
@compute @workgroup_size(8, 8) fn backen_dicht(@builtin(global_invocation_id) i: vec3u) { backen(i.xy, MENGEN[2]); }

// Gras: Helligkeit als Wurzel, Trockenheit, ab der es Stroh ist, Kraut, Deckung.
@compute @workgroup_size(8, 8) fn backen_gras(@builtin(global_invocation_id) i: vec3u) {
    var bild = vec4f(0.0);
    var form = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = (vec2f(i.xy) + 0.25 + 0.5 * vec2f(vec2u(k & 1u, k >> 1u))) * TEXEL;
        let l = stoff_halmlagen(q, 1.0, 0.5, 0.35, vec2f(0.0), WEITE, 0.5 * TEXEL);
        bild += 0.25 * vec4f(l.hell / 1.5, l.welkt, l.kraut, 1.0 - l.frei);
        form += 0.25 * vec4f((l.hoehe - STOFF_HALMHOEHE.x) / (STOFF_HALMHOEHE.y - STOFF_HALMHOEHE.x), l.licht, l.schwelle, 1.0 - l.frei_h);
    }
    textureStore(ziel_farbe, i.xy, vec4f(sqrt(bild.r), bild.gba));
    textureStore(ziel_form, i.xy, form);
}
@compute @workgroup_size(8, 8) fn gras_halbieren(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(ziel_farbe)) { return; }
    var bild = vec4f(0.0);
    var form = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = i.xy * 2u + vec2u(k & 1u, k >> 1u);
        let f = textureLoad(fein_farbe, q, 0);
        bild += 0.25 * vec4f(f.r * f.r, f.gba);
        form += 0.25 * textureLoad(fein_form, q, 0);
    }
    textureStore(ziel_farbe, i.xy, vec4f(sqrt(bild.r), bild.gba));
    textureStore(ziel_form, i.xy, form);
}

@compute @workgroup_size(8, 8) fn laub_halbieren(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(ziel_farbe)) { return; }
    var farbe = vec4f(0.0);
    var form = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = i.xy * 2u + vec2u(k & 1u, k >> 1u);
        let f = textureLoad(fein_farbe, q, 0);
        farbe += 0.25 * vec4f(f.rgb * f.rgb, f.a);
        form += 0.25 * textureLoad(fein_form, q, 0);
    }
    textureStore(ziel_farbe, i.xy, vec4f(sqrt(farbe.rgb), farbe.a));
    textureStore(ziel_form, i.xy, form);
}
