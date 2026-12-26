// Sonnenmaske in voller Aufloesung.

@group(3) @binding(1) var p_tiefe: texture_depth_2d;
@group(3) @binding(2) var p_normale: texture_2d<f32>;
@group(3) @binding(3) var aus_maske: texture_storage_2d<rgba8unorm, write>;
@group(3) @binding(4) var p_stoff: texture_2d<f32>;

// Blatt oder Halm: laesst Licht durch und ist hoechstens Millimeter dick. Bei blankem
// Metall, Kennung 5, bedeutet derselbe Kanal etwas anderes.
fn duenn_bei(p: vec2i) -> bool {
    let s = textureLoad(p_stoff, clamp(p, vec2i(0), vec2i(bild.aufloesung.xy) - 1), 0);
    return s.b > 0.002 && u32(s.a * 255.0 + 0.5) != 5u;
}

fn tiefe_bei(p: vec2i) -> f32 {
    return achsentiefe(textureLoad(p_tiefe, clamp(p, vec2i(0), vec2i(bild.aufloesung.xy) - 1), 0));
}
fn ort_bei(p: vec2i, z: f32) -> vec3f {
    return blick_strahl((vec2f(p) + 0.5) * bild.aufloesung.zw) * z;
}
// Normale der gezeichneten Dreiecke. Je Achse gilt der Nachbar mit dem kleineren
// Tiefensprung, damit Kanten sauber bleiben.
fn flaechennormale(p: vec2i, z: f32) -> vec3f {
    let l = tiefe_bei(p - vec2i(1, 0)); let r = tiefe_bei(p + vec2i(1, 0));
    let o = tiefe_bei(p - vec2i(0, 1)); let u = tiefe_bei(p + vec2i(0, 1));
    let hier = ort_bei(p, z);
    var x = ort_bei(p + vec2i(1, 0), r) - hier;
    if abs(l - z) < abs(r - z) { x = hier - ort_bei(p - vec2i(1, 0), l); }
    var y = ort_bei(p + vec2i(0, 1), u) - hier;
    if abs(o - z) < abs(u - z) { y = hier - ort_bei(p - vec2i(0, 1), o); }
    return normalize(cross(y, x));
}

// Kurzer Strahl im Tiefenbild. Er fasst, was in keiner Schattenstufe steht.
fn kontakt_sicht(p: vec3f, n: vec3f, z: f32, zufall: f32) -> f32 {
    if eigen.pruefen.x > 0.0 { return 1.0; }
    let laenge = clamp(0.045 * z, 0.03, 0.3);
    let start = p + n * (0.0015 * z);
    let ende = start + bild.sonne_dt.xyz * laenge;
    let a = bild.proj_sicht * vec4f(start, 1.0);
    let b = bild.proj_sicht * vec4f(ende, 1.0);
    if b.w < 0.02 { return 1.0; }
    var frei = 1.0;
    for (var k = 0; k < 10; k++) {
        let x = (f32(k) + zufall) / 10.0;
        let c = mix(a, b, x * x);
        let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
        if any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) { break; }
        let q = vec2i(uv * bild.aufloesung.xy);
        let tief = c.w - tiefe_bei(q);
        let dick = 0.02 + laenge * 0.35;
        // Hinter einem Halm geht der Strahl vorbei, hinter einem Stein nicht.
        if tief > 0.0012 * z && tief < dick && (tief < 0.008 || !duenn_bei(q)) {
            frei = min(frei, smoothstep(0.7, 1.0, x));
        }
    }
    return frei;
}

@compute @workgroup_size(8, 8) fn maske_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    if any(vec2f(p) >= bild.aufloesung.xy) { return; }
    let t = textureLoad(p_tiefe, p, 0);
    if t <= 0.0 {
        textureStore(aus_maske, p, vec4f(1.0, 1.0, 0.0, 0.0));
        return;
    }
    let z = achsentiefe(t);
    let g = flaechennormale(p, z);
    let n = okta_lesen(textureLoad(p_normale, p, 0).xy);
    let ort = bild.auge_zeit.xyz + ort_bei(p, z);
    // Im goldenen Schnitt von Bild zu Bild. Die Folge von `bildrauschen` steht nach fuenf Bildern
    // fast wieder am selben Platz, davon blieb nach der Glaettung ein Gitter stehen.
    let zufall = fract(bildrauschen(i.xy, 0.0) + (bild.versatz_nr_schnitt.z % 1024.0) * 0.61803399);
    let wolken = wolken_sonne(ort);
    var frei = 0.0;
    var karten = 0.0;
    var breit = 0.0;
    // Ein duennes Blatt leuchtet auch, wenn die Sonne auf seine Rueckseite faellt.
    // Dann gilt die Sicht von dort. Alles andere ist auf der Rueckseite dunkel.
    let duenn = duenn_bei(p);
    //
    // Die gemalte Normale allein darf nicht entscheiden: Auf Laub und Kies kippt sie von
    // Bildpunkt zu Bildpunkt weg von der Sonne und zurueck. Die Glaettung hielte das fuer
    // einen wandernden Schatten und mittelte nicht mehr. Dunkel wird es dort ohnehin, denn
    // die Beleuchtung rechnet mit derselben Normale.
    var hin = max(dot(n, bild.sonne_dt.xyz), dot(g, bild.sonne_dt.xyz));
    if eigen.pruefen.w > 0.0 { hin = dot(n, bild.sonne_dt.xyz); }
    if bild.sonne_dt.y > -0.01 && wolken > 0.004 && (duenn || hin > 0.0) {
        // Auch in gewoelbtem Tuch schaut manches Dreieck von der Sonne weg, waehrend
        // die weiche Normale schon zu ihr zeigt. Es beschattete sich sonst selbst.
        let zur_sonne = select(g, -g, duenn && dot(g, bild.sonne_dt.xyz) < 0.0);
        // Streift die Sonne eine Kante, haelt die Karte viel Abstand gegen Selbstschatten,
        // mehr, als eine Planke dick ist. Im Freien faellt das nicht auf. Unter Deck leuchtet
        // sonst jeder Spant, wo er die Bordwand beruehrt.
        let spiel = select(1e3, 0.02, lichtraum_bei(ort, g).drin > 0.5);
        frei = 1.0;
        if eigen.pruefen.y <= 0.0 {
            let weich = sonne_sicht_weich(ort, zur_sonne, zufall, duenn, spiel);
            frei = weich.x;
            breit = min(weich.y / (pixelmass() * z * 16.0), 1.0);
        }
        let fein = !tief_unter_wasser(ort);
        if fein && frei > 0.0 { frei = min(frei, nahfeld_sicht(ort, zufall)); }
        karten = frei * wolken;
        if fein && frei > 0.0 { frei = min(frei, kontakt_sicht(ort, zur_sonne, z, zufall)); }
        frei *= wolken;
    }
    // Blau ist der Anteil der Sonne unter den Wolken.
    //
    // Gruen ist die Sicht ohne den kurzen Strahl. Er rauscht von Bild zu Bild, die Glaettung
    // soll das mitteln und nicht fuer einen wandernden Schatten halten. Alpha sagt ihr, wo
    // Halme und Tuch stehen, 0,5 bis 0,7 statt 0,8 bis 1. Darin steckt auch, wie breit der
    // Halbschatten ist, siehe `maske_beruhigt`.
    textureStore(aus_maske, p, vec4f(frei, karten, wolken, select(1.0 - 0.2 * breit, 0.5 + 0.2 * breit, duenn)));
}
