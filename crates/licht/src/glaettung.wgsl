// Zeitliche Glaettung. Ist das fertige Bild groesser als das gerechnete, sammelt der
// Verlauf aus den versetzten Bildern die fehlenden Punkte (Hochrechnung).

// --- Dunst vor dem Wasser ----------------------------------------------------
// Das Wasser entsteht nach dem Licht. Seine Flaeche bekommt den Dunst hier.

@group(3) @binding(1) var t_fern: texture_3d<f32>;
@group(3) @binding(2) var t_filter: sampler;
@group(3) @binding(3) var w_tiefe: texture_depth_2d;
@group(3) @binding(4) var w_fest: texture_depth_2d;
@group(3) @binding(5) var w_hell: texture_storage_2d<rgba16float, read_write>;
@group(3) @binding(6) var w_luftschein: texture_2d<f32>;

@compute @workgroup_size(8, 8) fn wasser_dunst(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy;
    if any(vec2f(p) >= bild.aufloesung.xy) { return; }
    let t = textureLoad(w_tiefe, p, 0);
    if t <= 0.0 || t == textureLoad(w_fest, p, 0) { return; }
    let ort = bild.auge_zeit.xyz + blick_strahl((vec2f(p) + 0.5) * bild.aufloesung.zw) * achsentiefe(t);
    let l = textureLoad(w_hell, p);
    textureStore(w_hell, p, vec4f(dunst_auftragen(l.rgb, ort) + feuer_in_der_luft(w_luftschein, p), l.a));
}

// --- Verlauf --------------------------------------------------------------------

@group(3) @binding(1) var e_hell: texture_2d<f32>;
@group(3) @binding(2) var e_verlauf: texture_2d<f32>;
@group(3) @binding(3) var e_bewegung: texture_2d<f32>;
@group(3) @binding(4) var e_tiefe: texture_depth_2d;
@group(3) @binding(5) var aus_verlauf: texture_storage_2d<rgba16float, write>;
@group(3) @binding(6) var e_maske: texture_2d<f32>;
@group(3) @binding(7) var e_maske_alt: texture_2d<f32>;
@group(3) @binding(8) var e_bewegung_fest: texture_2d<f32>;

// Kleinster, groesster und mittlerer Wert der Sonnenmaske ohne den kurzen Strahl ueber 4 x 4 Bildpunkte.
fn maske_bei(t: texture_2d<f32>, uv: vec2f) -> vec3f {
    let d = bild.aufloesung.zw;
    let a = textureGather(1, t, licht_filter, uv - d);
    let b = textureGather(1, t, licht_filter, uv + d);
    let c = textureGather(1, t, licht_filter, uv + vec2f(d.x, -d.y));
    let e = textureGather(1, t, licht_filter, uv + vec2f(-d.x, d.y));
    let klein = min(min(a, b), min(c, e));
    let gross = max(max(a, b), max(c, e));
    return vec3f(min(min(klein.x, klein.y), min(klein.z, klein.w)),
        max(max(gross.x, gross.y), max(gross.z, gross.w)), dot(a + b + c + e, vec4f(0.0625)));
}
// Anteil, um den ein wandernder Schatten den Verlauf entwertet. Rauschen und der
// Bildversatz aendern die Maske an jeder Kante. Als Wechsel zaehlt deshalb nur, was
// ausserhalb der Spanne liegt, die das andere Bild an dieser Stelle zeigt.
fn schattenwechsel(a: vec3f, uv_alt: vec2f) -> f32 {
    let b = maske_bei(e_maske_alt, uv_alt);
    let d = max(max(a.z - b.y, b.x - a.z), max(b.z - a.y, a.x - b.z));
    return max(0.5 * smoothstep(0.03, 0.15, d), smoothstep(0.25, 0.5, d));
}

// Wie breit der Halbschatten bei uv ist, 0 bis 1. Siehe `maske_rechnen`.
fn halbschatten_bei(art: vec4f) -> f32 {
    let breit = select(1.0 - art, art - 0.5, art < vec4f(0.75)) * 5.0;
    return smoothstep(0.25, 0.75, dot(breit, vec4f(0.25)));
}
// So viel der Schwankung der Sonnenmaske darf der Verlauf neben seiner Umgebung liegen.
const HALBSCHATTEN_SPIEL = 1.0;

// Gestauchte Helligkeit, damit ein einzelner greller Punkt nicht das Mittel traegt.
//
// Gestaucht wird, was das Auge zuletzt sah. Unter Baeumen ist der Himmel dort ein Mehrfaches
// von Weiss. Ohne die Belichtung waere ein Blattrand schon bei einem Zehntel Himmel weiss, und
// alle Raender gegen den Himmel staenden als Treppe da.
@group(3) @binding(9) var<storage, read> e_belichtung: array<f32, 12>;
var<private> auge_offen: f32 = 1.0;
// Bis zum halben Weiss bleibt alles, wie es ist, sonst wuerde das Mittel eines verrauschten
// Halbschattens zu dunkel. Darueber naehert es sich 1.
fn stauchen(c: vec3f) -> vec3f {
    let m = auge_offen * max(c.r, max(c.g, c.b));
    if m <= 0.5 { return c * auge_offen; }
    let u = 2.0 * m - 1.0;
    return c * auge_offen * (0.5 + 0.5 * u / (1.0 + u)) / m;
}
fn strecken(c: vec3f) -> vec3f {
    let m = max(c.r, max(c.g, c.b));
    if m <= 0.5 { return c / auge_offen; }
    let v = 2.0 * m - 1.0;
    return c * (0.5 + 0.5 * v / max(1.0 - v, 1.5e-5)) / (m * auge_offen);
}
fn nach_y(c: vec3f) -> vec3f {
    return vec3f(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * (c.r - c.b), 0.5 * c.g - 0.25 * (c.r + c.b));
}
fn von_y(y: vec3f) -> vec3f {
    let t = y.x - y.z;
    return vec3f(t + y.y, y.x + y.z, t - y.y);
}

// Der Verlauf traegt die Grundbelichtung des vorigen Bilds.
fn alt_bei(uv: vec2f) -> vec3f {
    return textureSampleLevel(e_verlauf, licht_filter, uv, 0.0).rgb / eigen.ende.x;
}
// Kubische Abtastung nach Catmull und Rom mit fuenf Zugriffen. Die Ecken tragen
// weniger als ein Prozent und entfallen.
fn verlauf_lesen(uv: vec2f) -> vec3f {
    let mass = vec2f(textureDimensions(e_verlauf));
    let p = uv * mass - 0.5;
    let i = floor(p);
    let f = p - i;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (1.5 * f - 2.5);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (0.5 * f - 0.5);
    let w12 = w1 + w2;
    let a = (i - 0.5) / mass;
    let b = (i + 0.5 + w2 / w12) / mass;
    let c = (i + 2.5) / mass;
    var summe = vec4f(stauchen(alt_bei(b)), 1.0) * w12.x * w12.y;
    summe += vec4f(stauchen(alt_bei(vec2f(a.x, b.y))), 1.0) * w0.x * w12.y;
    summe += vec4f(stauchen(alt_bei(vec2f(c.x, b.y))), 1.0) * w3.x * w12.y;
    summe += vec4f(stauchen(alt_bei(vec2f(b.x, a.y))), 1.0) * w12.x * w0.y;
    summe += vec4f(stauchen(alt_bei(vec2f(b.x, c.y))), 1.0) * w12.x * w3.y;
    return max(summe.rgb / summe.a, vec3f(0.0));
}

// Tiefe im Verlauf, die unter 3 x 3 Bildpunkten am naechsten bei `soll` liegt.
fn passende_tiefe(uv: vec2f, soll: f32) -> f32 {
    let d = 0.5 / vec2f(textureDimensions(e_verlauf));
    var best = 1e9;
    for (var k = 0; k < 4; k++) {
        let t = textureGather(3, e_verlauf, licht_filter, uv + d * vec2f(f32(k & 1) * 2.0 - 1.0, f32(k >> 1) * 2.0 - 1.0));
        for (var i = 0; i < 4; i++) {
            if abs(t[i] - soll) < abs(best - soll) { best = t[i]; }
        }
    }
    return best;
}

// Abstand zur Umgebung in Vielfachen der erlaubten Spanne.
fn daneben(c: vec3f, mitte: vec3f, spanne: vec3f) -> f32 {
    let d = abs(c - mitte) / spanne;
    return max(d.x, max(d.y, d.z));
}

@compute @workgroup_size(8, 8) fn glaetten(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    // Bildpunkte des fertigen Bilds. `bild.aufloesung` zaehlt die gerechneten.
    let mass = vec2f(textureDimensions(aus_verlauf));
    if any(vec2f(p) >= mass) { return; }
    // Der erste Wert ist die Feinbelichtung des vorigen Bilds, im allerersten noch null.
    if e_belichtung[0] > 0.0 { auge_offen = e_belichtung[0] * eigen.ende.x; }
    let ende = vec2i(bild.aufloesung.xy) - 1;
    let versatz = bild.versatz_nr_schnitt.xy;
    let uv = (vec2f(p) + 0.5) / mass;
    let innen = uv * bild.aufloesung.xy;
    let mitte = clamp(vec2i(floor(innen)), vec2i(0), ende);
    // Fertige Bildpunkte je gerechnetem, ohne Hochrechnung 1.
    let dehnung = mass.x * bild.aufloesung.z;
    var jetzt = vec4f(0.0);
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    var tief = 0.0;
    var naechster = mitte;
    var treffer = 0.0;
    var gischt = 0.0;
    var blitz = 0.0;
    var oben = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(mitte + vec2i(x, y), vec2i(0), ende);
            let roh = textureLoad(e_hell, q, 0);
            let gestaucht = stauchen(roh.rgb);
            oben = max(oben, max(gestaucht.r, max(gestaucht.g, gestaucht.b)));
            let c = nach_y(gestaucht);
            gischt = max(gischt, 1.0 - roh.a);
            blitz = max(blitz, roh.a - 1.0);
            // Der Abtastpunkt liegt um den Bildversatz neben der Pixelmitte.
            let d = (vec2f(mitte + vec2i(x, y)) + 0.5 - versatz - innen) * dehnung;
            let w = exp(-2.3 * dot(d, d));
            jetzt += vec4f(c, 1.0) * w;
            treffer = max(treffer, w);
            m1 += c;
            m2 += c * c;
            let t = textureLoad(e_tiefe, q, 0);
            if t > tief { tief = t; naechster = q; }
        }
    }
    let neu = jetzt.rgb / max(jetzt.a, 1e-6);
    let uvn = (vec2f(naechster) + 0.5) * bild.aufloesung.zw;
    let strahl = blick_strahl(uvn);
    var weg = vec2f(0.0);
    var ruhend = vec2f(0.0);
    var fest = vec2f(0.0);
    var z = 60000.0;
    var soll = z;
    if tief > 0.0 {
        z = min(achsentiefe(tief), 60000.0);
        weg = textureLoad(e_bewegung, naechster, 0).xy;
        ruhend = bewegung_von(bild.auge_zeit.xyz + strahl * z, bild.auge_zeit.xyz + strahl * z);
        // Bewegung dessen, was fest ist, auch unter Wasser.
        fest = textureLoad(e_bewegung_fest, naechster, 0).xy;
        soll = (bild.proj_sicht_vorher * vec4f(bild.auge_zeit.xyz + strahl * z, 1.0)).w;
    } else {
        let a = bild.proj_sicht_ruhig * vec4f(strahl, 0.0);
        let b = bild.proj_sicht_vorher * vec4f(strahl, 0.0);
        weg = (a.xy / a.w - b.xy / b.w) * vec2f(0.5, -0.5);
        ruhend = weg;
    }
    var alt_uv = uv - weg;
    if eigen.lauf.x < 0.5 || any(alt_uv < vec2f(0.0)) || any(alt_uv > vec2f(1.0)) {
        textureStore(aus_verlauf, p, vec4f(strecken(von_y(neu)), z));
        return;
    }
    let tempo = length(weg * mass);
    let mittel = m1 / 9.0;
    let streuung = sqrt(max(m2 / 9.0 - mittel * mittel, vec3f(0.0)));
    let art = textureGather(3, e_maske, licht_filter, uv);
    var maske = vec3f(0.0);
    if tief > 0.0 { maske = maske_bei(e_maske, uv); }
    // Im Halbschatten wuerfelt jedes Bild die Sicht zur Sonne neu, und die Umgebung schwankt
    // mit. Danach gekappt finge der Verlauf dieses Rauschen immer wieder ein. Er darf dort so
    // weit abweichen, wie die Maske selbst schwankt. Wandert der Schatten, verwirft ihn
    // `schattenwechsel`.
    var spanne = streuung * mix(1.35, 1.0, clamp(tempo * 0.5, 0.0, 1.0)) + 1e-5;
    if tief > 0.0 { spanne += abs(mittel) * (HALBSCHATTEN_SPIEL * halbschatten_bei(art) * (maske.y - maske.x)); }
    var alt = nach_y(verlauf_lesen(alt_uv));
    var ueber = daneben(alt, mittel, spanne);
    // Fliessendes Wasser traegt Schaum mit, aber Schatten, Spiegelbilder und Steine
    // darunter stehen still. Es gilt der Verlauf, der besser zur Umgebung passt.
    if any(abs(weg - ruhend) * mass > vec2f(0.05)) {
        let still = nach_y(verlauf_lesen(uv - ruhend));
        let still_ueber = daneben(still, mittel, spanne);
        if still_ueber < ueber {
            alt = still;
            ueber = still_ueber;
            alt_uv = uv - ruhend;
        }
    }
    // Rollende Kiesel unter duennem Wasser folgen weder der Stroemung noch ruhen sie.
    if tief > 0.0 && min(length((weg - fest) * mass), length((ruhend - fest) * mass)) > 0.05 {
        let mit = nach_y(verlauf_lesen(uv - fest));
        let mit_ueber = daneben(mit, mittel, spanne);
        if mit_ueber < ueber {
            alt = mit;
            ueber = mit_ueber;
            alt_uv = uv - fest;
        }
    }
    // Zur Mitte hin kuerzen statt je Achse kappen, das haelt den Farbton.
    let gekappt = mittel + (alt - mittel) / max(ueber, 1.0);

    // Ein Halm von einem Bildpunkt liegt je nach Bildversatz darauf oder daneben.
    // Fremd ist der Verlauf erst, wenn auch ringsum keine Tiefe passt.
    // Fuer alles andere gaelte so ein Nachbar als eigener Verlauf und zoege nach.
    var z_alt = textureLoad(e_verlauf, clamp(vec2i(alt_uv * mass), vec2i(0), vec2i(mass) - 1), 0).a;
    if any(abs(art - 0.5) < vec4f(0.25)) { z_alt = passende_tiefe((floor(alt_uv * mass) + 0.5) / mass, soll); }
    // Am Horizont springt die Tiefe zwischen zwei Bildpunkten um Kilometer. Dort
    // verschiebt sich nichts gegeneinander, Verwerfen ergaebe nur eine flackernde Linie.
    let fern = smoothstep(60.0, 150.0, min(z_alt, soll));
    let fremd = smoothstep(0.05, 0.12, abs(z_alt - soll) / max(soll, 0.01)) * (1.0 - fern);
    var anteil = max(1.0 / (eigen.lauf.x + 1.0), mix(0.055, 0.1, clamp(tempo * 0.25, 0.0, 1.0)));
    // Beim Hochrechnen liegt nicht in jedem Bild ein Abtastpunkt nahe genug. Ein
    // ferner Punkt soll den schaerferen Verlauf nicht verwischen.
    // Gischt meldet keine Bewegung, ihr Verlauf zoege Schlieren. Dort zaehlt das neue
    // Bild mehr, auch wenn es groeber ist.
    if dehnung > 1.001 {
        anteil *= clamp(treffer * 1.6, 0.15, 1.0);
        anteil = max(anteil, 0.3 * smoothstep(0.05, 0.5, gischt));
    }
    anteil = max(anteil, fremd);
    // Funken stehen oft nur ein Bild lang da. Alpha ueber 1 nennt den Anteil des neuen
    // Bilds, den sie mindestens brauchen.
    anteil = max(anteil, min(blitz, 1.0));
    // Ein Schatten wandert ueber eine ruhende Flaeche, ohne dass Tiefe oder Bewegung
    // es verraten. Wechselt die Sicht zur Sonne ganz, gilt der Verlauf nicht mehr. Aendert
    // sie sich nur zum Teil, gilt er noch wenig. Verworfen staende dort das gewuerfelte Raster
    // des Halbschattens, und zwar dauernd, solange sich Laub bewegt.
    if tief > 0.0 && eigen.pruefen.z <= 0.0 && anteil < 1.0 { anteil = max(anteil, schattenwechsel(maske, uv - fest)); }
    // Wo ein Blatt den Grund eben erst freigibt, gibt es keinen Verlauf. Dort vertritt ihn
    // das Mittel der Nachbarn.
    let frisch = mix(neu, mittel, 0.7 * fremd * step(1.0, eigen.lauf.x));
    // Der gekappte Verlauf kann in einem Farbkanal ueber den hellsten Nachbarn geraten. Nahe
    // der 1 machte das Strecken daraus ein gluehendes Loch im Laub.
    let aus = max(von_y(mix(gekappt, frisch, anteil)), vec3f(0.0));
    let kleiner = min(oben / max(max(aus.r, max(aus.g, aus.b)), 1e-6), 1.0);
    textureStore(aus_verlauf, p, vec4f(min(strecken(aus * kleiner), vec3f(60000.0)), z));
}
