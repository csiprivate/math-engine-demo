// Flammen im Wasser. Sie haben keine Tiefe, an der ein Strahl haengen bliebe, darum liegen
// sie an der See gespiegelt in einem eigenen kleinen Bild, siehe `feuerbild::Zungenbild`.
// Setzt `gemeinsam` und `licht` voraus.

@group(3) @binding(32) var flammen_gespiegelt: texture_2d<f32>;

// Legt die Flammen ueber das Spiegelbild `oben` am Ort `p`. `v` zeigt zum Auge, `r` ist der
// Strahl, den die Welle zurueckwirft. Ohne Feuer kostet sie nur die erste Abfrage.
fn flammen_im_spiegel(oben: vec3f, p: vec3f, v: vec3f, r: vec3f) -> vec3f {
    if lampen.zahl == 0u { return oben; }
    // Das kleine Bild zeigt, was glattes Wasser zeigte. Eine Welle blickt daneben. Wie weit,
    // haengt am Abstand der Flamme, hier gilt der eines Schiffs in der Naehe.
    let WEIT = 14.0;
    let glatt = bild.proj_sicht * vec4f(p + WEIT * reflect(-v, vec3f(0.0, 1.0, 0.0)), 1.0);
    let schief = bild.proj_sicht * vec4f(p + WEIT * r, 1.0);
    let hier = bild.proj_sicht * vec4f(p, 1.0);
    if min(glatt.w, schief.w) < 0.1 { return oben; }
    let mass = vec2f(0.5, -0.5);
    let weg = (schief.xy / schief.w - glatt.xy / glatt.w) * mass;
    let uv = hier.xy / hier.w * mass + 0.5;
    var summe = vec4f(0.0);
    // Feine Wellen in einem Bildpunkt streuen um die eine Richtung herum.
    for (var i = 0; i < 3; i++) {
        let q = uv + weg * (0.6 + 0.4 * f32(i));
        if all(q == saturate(q)) { summe += textureSampleLevel(flammen_gespiegelt, licht_filter, q, 0.0) / 3.0; }
    }
    return oben * (1.0 - summe.a) + summe.rgb;
}
