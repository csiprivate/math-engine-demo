// Setzt das Licht auf festen Oberflaechen zusammen. Film, Dunst und Himmel folgen
// in glanz.wgsl.

@group(3) @binding(5) var p_farbe: texture_2d<f32>;
@group(3) @binding(6) var p_normale: texture_2d<f32>;
@group(3) @binding(7) var p_stoff: texture_2d<f32>;
@group(3) @binding(8) var p_tiefe: texture_depth_2d;
@group(3) @binding(9) var p_maske: texture_2d<f32>;
@group(3) @binding(10) var h_nah: texture_2d<f32>;
@group(3) @binding(11) var h_frei: texture_2d<f32>;
@group(3) @binding(12) var h_normale: texture_2d<f32>;
@group(3) @binding(13) var t_glanz: texture_2d<f32>;
@group(3) @binding(14) var aus_roh: texture_storage_2d<rgba16float, write>;
@group(3) @binding(15) var aus_offen: texture_storage_2d<rgba8unorm, write>;

@group(3) @binding(16) var h_hof: texture_2d<f32>;
@group(3) @binding(17) var h_flammen: texture_2d<f32>;
@group(3) @binding(18) var h_flammenort: texture_2d<f32>;

struct Nah { licht: vec3f, frei: f32, richtung: vec3f, hof: f32 }

// Hochrechnen mit voller Tiefe und Normale, sonst entstehen Saeume an Steinen.
fn nah_lesen(p: vec2i, hier: vec3f, n: vec3f, z: f32) -> Nah {
    let mass = vec2i(textureDimensions(h_nah));
    let f = vec2f(p) * 0.5;
    let ecke = vec2i(floor(f));
    let teil = fract(f);
    var nah = vec4f(0.0);
    var richtung = vec3f(0.0);
    var hof = 0.0;
    var summe = 0.0;
    let breit = pixelmass() * 2.0 * z;
    let ebene = halbe_ebene(n);
    let hoch = dot(hier, n);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let q = min(ecke + o, mass - 1);
        let r = textureLoad(h_frei, q, 0);
        if r.w <= 0.0 { continue; }
        let ab = dot(ebene, vec3f(vec2f(q), 1.0)) * r.w - hoch;
        let g = mix(1.0 - teil, teil, vec2f(o));
        let nq = okta_lesen(textureLoad(h_normale, q, 0).xy);
        let w = (g.x * g.y + 0.02) * (exp(-abs(ab) / (breit + 0.002)) * max(dot(n, nq), 0.05) + 1e-4);
        nah += textureLoad(h_nah, q, 0) * w;
        richtung += r.xyz * w;
        hof += textureLoad(h_hof, q, 0).r * w;
        summe += w;
    }
    if summe <= 0.0 { return Nah(vec3f(0.0), 1.0, n, 1.0); }
    return Nah(nah.rgb / summe, nah.a / summe, richtung / summe, hof / summe);
}

// Streuung der Normalen im Umfeld geht in die Rauheit ueber, damit Koerner und
// Wellenrippen in der Ferne nicht funkeln.
fn rauheit_gefiltert(p: vec2i, n: vec3f, rauheit: f32) -> f32 {
    let ende = vec2i(bild.aufloesung.xy) - 1;
    var streuung = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(1 - 2 * (k & 1), 0);
        let q = clamp(p + select(o, o.yx, k > 1), vec2i(0), ende);
        if textureLoad(p_tiefe, q, 0) <= 0.0 { continue; }
        let d = okta_lesen(textureLoad(p_normale, q, 0).xy) - n;
        streuung += dot(d, d);
    }
    let a = rauheit * rauheit;
    return sqrt(sqrt(clamp(a * a + min(streuung * 0.125, 0.18), 0.0, 1.0)));
}

struct Flaeche { matt: vec3f, f0: vec3f, rauheit: f32, durch: f32 }

// Licht aller Flammen. Menge, Richtung und Schatten kommen aus dem halben Bild, siehe
// lampen.wgsl. Hier wirken sie auf die feine Normale.
fn lampenschein(p: vec2i, hier: vec3f, n: vec3f, v: vec3f, z: f32, f: Flaeche, offen: f32) -> vec3f {
    let mass = vec2i(textureDimensions(h_flammen));
    let ort = vec2f(p) * 0.5;
    let ecke = vec2i(floor(ort));
    let teil = fract(ort);
    let breit = pixelmass() * 2.0 * z;
    var menge = vec4f(0.0);
    var hin = vec3f(0.0);
    var summe = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let q = min(ecke + o, mass - 1);
        let weit = textureLoad(h_frei, q, 0).w;
        if weit <= 0.0 { continue; }
        let d = blick_strahl((vec2f(q) * 2.0 + 0.5) * bild.aufloesung.zw) * weit - hier;
        let g = mix(1.0 - teil, teil, vec2f(o));
        let nq = okta_lesen(textureLoad(h_normale, q, 0).xy);
        let rau = 0.35 * min(length(d), 0.12);
        let w = (g.x * g.y + 0.02) * (exp(-abs(dot(d, n)) / (breit + 0.002 + rau)) * max(dot(n, nq), 0.05) + 1e-4);
        menge += textureLoad(h_flammen, q, 0) * w;
        hin += okta_lesen(textureLoad(h_flammenort, q, 0).xy) * w;
        summe += w;
    }
    if summe <= 0.0 || menge.g <= 0.0 { return vec3f(0.0); }
    menge /= summe;
    let r = normalize(hin + vec3f(0.0, 1e-6, 0.0));
    // Kommt das Licht von ueberall, trifft jede Flaeche ein Viertel, in Ritzen weniger. Nur
    // das zeigt mitten im Feuer noch die Rinde.
    let einig = sqrt(max(1.0 - menge.a * menge.a, 0.0));
    let auf = mix(0.25 * offen, lampe_auf(dot(n, r), menge.a), einig);
    let hinten = mix(0.25 * offen, lampe_auf(-dot(n, r), menge.a), einig);
    // Rueckseite duenner Blaetter wie bei der Sonne
    var l = f.matt / PI * menge.rgb * mix(auf, hinten, f.durch);
    let nl = dot(n, r);
    if nl > 0.0 && f.rauheit < 0.8 {
        // Eine grosse Flamme gibt einen breiten Glanz, sonst staende sie als Punkt im nassen
        // Sand.
        let h = normalize(r + v);
        let nv = max(dot(n, v), 1e-3);
        let w = sqrt(clamp(f.rauheit * f.rauheit + 0.5 * menge.a, 0.0, 1.0));
        l += menge.rgb * nl * ggx_verteilung(max(dot(n, h), 0.0), w) * ggx_sicht(nv, nl, w) * fresnel(dot(v, h), f.f0);
    }
    return l;
}

// Breite des Halbschattens in Vielfachen von 16 Bildpunkten, aus dem Alpha der Maske.
fn halbschatten_breit(a: f32) -> f32 { return clamp(select(1.0 - a, a - 0.5, a < 0.75) * 5.0, 0.0, 1.0); }
// Sicht zur Sonne. Unter fernen Kronen ist der Halbschatten so breit, dass 16 Proben je
// Bildpunkt sichtbar koernen. Ist er viel breiter als drei Bildpunkte, zaehlen die Nachbarn mit.
// Scharfe Schatten bleiben, wie sie sind.
//
// Die Nachbarn liegen einen oder zwei Bildpunkte weit, im Schachbrett und von Bild zu Bild im
// Wechsel. Zusammen mit dem Verlauf mittelt das ueber 5 x 5, fuer den Preis von 3 x 3. Alle 25
// auf einmal zu lesen, kostete am Waldboden bis zur Haelfte der ganzen Beleuchtung zusaetzlich.
fn maske_beruhigt(p: vec2i, sicht: vec4f, z: f32) -> f32 {
    if sicht.b <= 0.0 { return sicht.r; }
    let s = 1 + ((p.x + p.y + i32(bild.versatz_nr_schnitt.z)) & 1);
    var wege = array<vec2i, 4>(vec2i(s, 0), vec2i(0, s), vec2i(s, s), vec2i(s, -s));
    let ende = vec2i(bild.aufloesung.xy) - 1;
    var paare: array<vec2f, 4>;
    var breit = halbschatten_breit(sicht.a);
    var klein = sicht.g;
    var gross = sicht.g;
    for (var k = 0; k < 4; k++) {
        let a = textureLoad(p_maske, clamp(p + wege[k], vec2i(0), ende), 0);
        let b = textureLoad(p_maske, clamp(p - wege[k], vec2i(0), ende), 0);
        // Duennes und Festes liegt nie auf derselben Flaeche.
        let gleich = (a.a < 0.75) == (sicht.a < 0.75) && (b.a < 0.75) == (sicht.a < 0.75);
        paare[k] = select(vec2f(0.0), vec2f(a.g + b.g, 2.0), gleich);
        breit += halbschatten_breit(a.a) + halbschatten_breit(b.a);
        klein = min(klein, min(a.g, b.g));
        gross = max(gross, max(a.g, b.g));
    }
    let menge = smoothstep(0.25, 0.75, breit / 9.0);
    // Ganz im Licht und ganz im Schatten gibt es nichts zu mitteln.
    if menge <= 0.0 || gross - klein <= 0.02 { return sicht.r; }
    var summe = vec2f(sicht.g, 1.0);
    for (var k = 0; k < 4; k++) {
        let a = achsentiefe(textureLoad(p_tiefe, clamp(p + wege[k], vec2i(0), ende), 0));
        let b = achsentiefe(textureLoad(p_tiefe, clamp(p - wege[k], vec2i(0), ende), 0));
        // Liegen beide mit der Mitte auf einer Ebene, heben sich ihre Tiefenspruenge auf.
        if abs(a + b - 2.0 * z) < 0.004 * z && abs(a - b) < 0.1 * z { summe += paare[k]; }
    }
    let ruhig = mix(sicht.g, summe.x / summe.y, menge);
    // Wo der kurze Strahl etwas fand, gilt weiter sein Schatten.
    return select(min(sicht.r, ruhig), ruhig, sicht.r >= sicht.g - 0.002);
}

@compute @workgroup_size(8, 8) fn beleuchten(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    if any(vec2f(p) >= bild.aufloesung.xy) { return; }
    let t = textureLoad(p_tiefe, p, 0);
    if t <= 0.0 {
        textureStore(aus_roh, p, vec4f(0.0));
        textureStore(aus_offen, p, vec4f(1.0));
        return;
    }
    let z = achsentiefe(t);
    let hier = blick_strahl((vec2f(p) + 0.5) * bild.aufloesung.zw) * z;
    let ort = bild.auge_zeit.xyz + hier;
    let v = -normalize(hier);
    let farbe = textureLoad(p_farbe, p, 0);
    let stoff = textureLoad(p_stoff, p, 0);
    let n = okta_lesen(textureLoad(p_normale, p, 0).xy);
    let s = bild.sonne_dt.xyz;
    let sicht = textureLoad(p_maske, p, 0);
    let maske = maske_beruhigt(p, sicht, z);
    let tief = tief_unter_wasser(ort);
    var nah = Nah(vec3f(0.0), 1.0, n, 1.0);
    if !tief { nah = nah_lesen(p, hier, n, z); }
    let offen = min(nah.frei, farbe.a);

    // Freie Sektoren sehen die Ferne, verdeckte das Licht der Nachbarn. Nichts
    // davon kommt obendrauf.
    let b = normalize(n * 0.8 + nah.richtung);
    let raum = lichtraum_bei(ort, n);
    let krone = kronenlicht_bei(ort);
    let menge = kronen_laub_menge(krone);
    let laub = menge * sicht.b;
    var rund = ferne_unter(krone, laub, ort, normalize(mix(b, n, nah.frei * nah.frei))) * offen
        + hof_einstrahlung(n) * nah.hof * farbe.a + nah.licht;
    // Unter Deck kommt der Himmel nur durch die Luken, siehe `lichtraum_bei`.
    if raum.drin > 0.0 { rund = mix(rund, lichtraum_einstrahlung(raum, n) * offen + nah.licht, raum.drin); }

    let nl = max(dot(n, s), 0.0);
    let nv = max(dot(n, v), 1e-3);
    let sonne = sonne_einstrahlung() * maske * lichtraum_sonne(raum);
    var rauheit = max(stoff.r, 0.05);
    // Rauhe Flaechen funkeln nicht, der Filter aenderte an ihnen nichts Sichtbares.
    if !tief && rauheit < 0.75 { rauheit = rauheit_gefiltert(p, n, rauheit); }
    // Kennung 5 ist blankes Metall: `stoff.b` traegt dort den Anteil, die Farbe ist
    // die Spiegelfarbe.
    let blank = select(0.0, stoff.b, u32(stoff.a * 255.0 + 0.5) == 5u);
    // Unter einem Wasserfilm spiegelt Stein kaum noch: Brechzahl 1,55 gegen 1,33 statt
    // gegen Luft. Den Film selbst legt glanz.wgsl darueber, wo kein Wasser steht.
    let film = smoothstep(0.55, 0.95, stoff.g) * smoothstep(-0.05, 0.0, ort.y);
    let f0 = mix(vec3f(mix(0.04, 0.006, film)), farbe.rgb, blank);
    let ab = textureSampleLevel(t_glanz, licht_filter, vec2f(nv, rauheit) * 0.984375 + 0.0078125, 0.0).rg;
    let ganz = f0 * ab.x + ab.y;

    // Duenne Teile lassen einen Rest der Sonne durch.
    // Was hindurchgeht, wirft die Vorderseite nicht zurueck.
    let durch = 0.5 * select(stoff.b, 0.0, blank > 0.0);
    var ein = sonne * nl + rund;
    if durch > 0.0 {
        let hinten = mix(ferne_unter(krone, laub, ort, -n), lichtraum_einstrahlung(raum, -n), raum.drin);
        ein = mix(ein, sonne * max(-dot(n, s), 0.0) + hinten * offen, durch);
    }
    var l = farbe.rgb * (1.0 - blank) / PI * (1.0 - ganz) * ein;

    let h = normalize(s + v);
    // Die Sonnenscheibe verbreitert den Glanz um ihren halben Winkel.
    let breit = min(sqrt(rauheit * rauheit + 0.0023), 1.0);
    l += sonne * nl * ggx_verteilung(max(dot(n, h), 0.0), breit) * ggx_sicht(nv, nl, breit)
        * fresnel(dot(v, h), f0);
    if lampen.zahl > 0u { l += lampenschein(p, hier, n, v, z, Flaeche(farbe.rgb * (1.0 - blank) * (1.0 - ganz), f0, rauheit, durch), offen); }
    let r = reflect(-v, n);
    let glanz_frei = clamp(pow(nv + offen, exp2(-16.0 * rauheit * rauheit - 1.0)) - 1.0 + offen, 0.0, 1.0);
    // Unter Baeumen spiegelt sich das Dach statt des Himmels.
    var umgebung = umgebung_strahl(r, rauheit) * kronen_blick(krone, r, rauheit) + menge * (0.6 + 0.4 * r.y) / PI;
    if raum.drin > 0.0 { umgebung = mix(umgebung, lichtraum_strahl(raum, r, rauheit), raum.drin); }
    l += (umgebung * glanz_frei + nah.licht / PI * (1.0 - glanz_frei)) * ganz;
    textureStore(aus_roh, p, vec4f(l, 1.0));
    textureStore(aus_offen, p, vec4f(offen, maske, 0.0, 0.0));
}
