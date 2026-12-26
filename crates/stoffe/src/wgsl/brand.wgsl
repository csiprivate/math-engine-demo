// --- Verbrannter Boden -------------------------------------------------------------
// Legt sich auf jede fertige Flaeche und kennt den Boden darunter nicht. Braucht
// `grund.wgsl`, aus `boden.wgsl` nur Hilfen fuer lose Stuecke, nichts aus `aushub.wgsl`.
// Farben und Anteile geschaetzt.

struct StoffBrand {
    // Anteil der Auflage aus Laub, Gras und Humus, der verkohlt oder verbrannt ist.
    kohle: f32,
    // Wie viel davon zu heller Asche ausgebrannt ist.
    asche: f32,
    // Glut jetzt, 0 kalt, 1 die hellste.
    glut: f32,
}

// Wo genau es gebrannt hat. Farbe und Glut lesen beide diesen Rand, damit sie
// aufeinander liegen.
struct StoffBrandrand {
    feld: StoffRausch,
    zacken: f32,
    grenze: f32,
    // Deckung des Verbrannten, 0..1.
    da: f32,
}

fn stoff_brandrand(o: StoffOrt, kohle: f32) -> StoffBrandrand {
    let ort = o.p + o.saat * 23.0;
    // Feuer laeuft in Zungen, laesst Inseln stehen und greift am Rand Blatt um Blatt.
    let gross = stoff_lagen(ort + 91.0, vec3f(0.50), 4, o.punkt);
    let zacken = stoff_fransen(ort + 5.0, o.punkt);
    let feld = StoffRausch(gross.wert + 0.45 * zacken.wert, gross.fehlt + 0.20 * zacken.fehlt, 0.0);
    let grenze = mix(0.72, -0.72, kohle);
    let da = max(smoothstep(0.0, 0.05, kohle) * stoff_deckung(feld, grenze, 0.020), smoothstep(0.93, 1.0, kohle));
    return StoffBrandrand(feld, zacken.wert, grenze, da);
}

fn stoff_brandnaesse(o: StoffOrt) -> f32 { return smoothstep(0.15, 0.85, o.nass); }

// Glut im verbrannten Boden: x Anteil des Bildpunkts, der glueht, y Staerke 0..1. Die
// Temperatur ist 980 + 440 y in Kelvin, Farbe und Leuchtdichte rechnet das Feuer in einem
// eigenen Durchlauf. Liest von `o` nur `p`, `punkt`, `saat` und `nass`, sie muessen so
// gefuellt sein wie beim Zeichnen des Bodens.
fn stoff_brandglut(o: StoffOrt, b: StoffBrand) -> vec2f {
    if b.kohle <= 0.0 || b.glut <= 0.0 { return vec2f(0.0); }
    let rand = stoff_brandrand(o, b.kohle);
    if rand.da <= 0.0 { return vec2f(0.0); }
    let ort = o.p + o.saat * 23.0;
    // Der Saum glimmt nur stueckweise, dazwischen ist er schon kalt. Dahinter halten sich
    // einzelne Nester unter der Asche.
    let stueck = smoothstep(-0.02, 0.16, stoff_lagen(ort + 97.0, vec3f(0.085), 4, o.punkt).wert);
    let tief = rand.feld.wert - rand.grenze;
    let saum = smoothstep(-0.02, 0.01, tief) * (1.0 - smoothstep(0.02, 0.11 + 6.0 * o.punkt, tief)) * stueck;
    let nester = stoff_deckung(stoff_lagen(ort + 101.0, vec3f(0.060), 4, o.punkt), 0.40, 0.04);
    let koernung = 0.65 + 1.2 * stoff_lagen(ort + 99.0, vec3f(0.0060), 2, o.punkt).wert;
    let glueht = clamp(0.85 * saum + 0.18 * nester, 0.0, 1.0);
    return vec2f(rand.da * glueht * (1.0 - stoff_brandnaesse(o)) * smoothstep(0.0, 0.15, b.glut), clamp(b.glut * koernung * (0.35 + 0.65 * max(saum, nester)), 0.0, 1.0));
}

// Brandspur ohne den Boden darunter, fuer eigene Durchlaeufe ueber dem fertigen Bild. Die
// Farbe wird `mix(boden * seng, flaeche.farbe, da)`.
struct StoffBrandspur {
    // Kohle, Asche und Reste.
    flaeche: StoffFlaeche,
    // Deckung des Verbrannten.
    da: f32,
    // So viel laesst die Hitze von der Farbe des Bodens uebrig, wo er noch zu sehen ist.
    seng: vec3f,
    // So viel vom Relief des Bodens zeichnet sich unter der Kohle noch ab.
    relief: f32,
}

// Legt Brandspuren auf fertigen Boden samt Laub und Wiese.
fn stoff_brand_auf(f: StoffFlaeche, o: StoffOrt, b: StoffBrand) -> StoffFlaeche {
    let s = stoff_brandspur(o, b);
    var g = f;
    g.farbe = mix(f.farbe * s.seng, s.flaeche.farbe, s.da);
    g.rauheit = mix(f.rauheit, s.flaeche.rauheit, s.da);
    g.hoehe = mix(f.hoehe, s.flaeche.hoehe + s.relief * f.hoehe, s.da);
    g.streu = f.streu + s.da * s.flaeche.streu;
    return g;
}

// Das Feld des Feuers darf grob sein, die Raender fransen hier aus. Das Licht der Glut gibt
// `stoff_brandglut`.
fn stoff_brandspur(o: StoffOrt, b: StoffBrand) -> StoffBrandspur {
    var g = StoffBrandspur(StoffFlaeche(vec3f(0.0), 0.95, 0.0, 0.0, 0.0), 0.0, vec3f(1.0), 1.0);
    if b.kohle <= 0.0 { return g; }
    let ort = o.p + o.saat * 23.0;
    let w = ort * stoff_bodenachsen(o);
    let nass = stoff_brandnaesse(o);
    let rand = stoff_brandrand(o, b.kohle);
    let da = rand.da;
    // Davor ist das Laub nur braun gesengt.
    let seng = smoothstep(0.0, 0.05, b.kohle) * stoff_deckung(rand.feld, rand.grenze - 0.11, 0.10);
    g.seng = mix(vec3f(1.0), vec3f(0.36, 0.25, 0.17), 0.85 * seng);
    if da <= 0.0 { return g; }

    // Verkohlter Humus: matt, tiefschwarz, broeselig.
    let krume = stoff_lagen(ort + 93.0, vec3f(0.016), 4, o.punkt);
    var ton = vec3f(0.021, 0.019, 0.018) * (1.0 + 1.6 * krume.wert);
    var rau = 0.95;
    var h = 0.0030 * krume.glatt;
    // Asche liegt in Flecken, zuerst in den Mulden. Nass faellt sie zu grauem Brei
    // zusammen und fuellt die Fugen.
    let wolke = stoff_lagen(ort + 95.0, vec3f(0.23), 5, o.punkt);
    let asche = stoff_deckung(StoffRausch(wolke.wert - 0.5 * krume.wert, wolke.fehlt, 0.0), mix(0.66, -0.50, b.asche), 0.24) * smoothstep(0.0, 0.05, b.asche);
    let aschton = mix(vec3f(0.33, 0.315, 0.29) * (1.0 + 1.3 * krume.wert + 0.7 * rand.zacken), vec3f(0.024, 0.0225, 0.0205) * (1.0 + 1.5 * krume.wert + 1.1 * wolke.wert), nass);
    ton = mix(ton, aschton, asche * mix(0.88, 0.70, nass));
    h += 0.0015 * asche;
    // Nass klebt sie zu Klumpen zusammen, in den Mulden dazwischen steht schwarzes Wasser.
    let klumpen = stoff_lagen(ort + 103.0, vec3f(0.045), 5, o.punkt);
    h = mix(h, 0.25 * h + 0.010 * klumpen.glatt, nass);
    let lache = nass * stoff_deckung(StoffRausch(-klumpen.wert, klumpen.fehlt, 0.0), 0.10, 0.10);
    ton *= 1.0 - 0.6 * lache;

    // Blattreste in zwei Groessen: schwarze Schalen, an den Enden hochgebogen. Einzelne
    // sind weiss ausgebrannt und behalten ihre Form, bis Regen oder Wind sie zerlegt.
    let lang = o.punkt * stoff_flach;
    var ritze = 0.0;
    for (var k = 0; k < 2; k++) {
        let zelle = select(0.030, 0.062, k == 1);
        let an = stoff_sichtbar(0.45 * zelle, o.punkt);
        if an <= 0.0 { continue; }
        let z = stoff_fund(w / zelle, 170 + k);
        if z.wahl.x > (0.72 - 0.45 * b.asche) * (1.0 - 0.55 * nass) { continue; }
        var q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
        let l = zelle * (0.28 + 0.64 * z.wahl.y * z.wahl.y);
        q.y += (fract(9.3 * z.wahl.y) - 0.5) * 1.8 * q.x * q.x / l;
        let breit = l * (0.22 + 0.26 * fract(5.1 * z.wahl.z));
        let zahn = 0.16 * breit * stoff_wert(vec3f(q / (0.25 * breit), 9.0 * z.wahl.y), 4.0 * o.punkt / breit);
        // Viele sind nur noch Bruchstuecke.
        let riss = normalize(z.wahl.xy - 0.5 + 1e-4);
        let d = min(stoff_blattrand(q, l, breit), dot(q, riss) + l * (0.05 + 0.5 * z.wahl.z)) + zahn;
        let rest = an * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        let halb = max(0.0010, 2.5 * lang);
        let steigt = smoothstep(-0.4 * halb, 1.6 * halb, d);
        let quer = 2.0 * q.y / breit;
        let ende = 2.0 * q.x / l;
        let weiss = step(1.0 - 0.45 * b.asche, fract(13.7 * z.wahl.z + z.wahl.y)) * (1.0 - nass);
        let schale = mix(vec3f(0.028, 0.026, 0.027) * (0.8 + 0.7 * fract(3.3 * z.wahl.z)), vec3f(0.47, 0.455, 0.43), weiss);
        // Der Rand ist duenn ausgebrannt und grau.
        ton = mix(ton, mix(schale, vec3f(0.17, 0.162, 0.150), 0.55 * (1.0 - nass) * smoothstep(0.0012, 0.0002, d)), rest);
        rau = mix(rau, mix(0.52, 0.95, weiss), rest);
        h += steigt * stoff_formsichtbar(breit, lang) * mix(1.0, 0.25, nass) * (0.0010 + 0.0042 * quer * quer + 0.0030 * ende * ende);
        ritze = max(ritze, an * (1.0 - rest) * exp(-max(-d, 0.0) / 0.0018));
    }
    ton *= 1.0 - 0.45 * ritze;
    rau = mix(rau, mix(0.62, 0.30, lache), nass);
    // Wasser steht eben, darunter verschwinden Kruemel und Reste.
    h = mix(h, -0.002, lache);

    g.flaeche = StoffFlaeche(max(ton, vec3f(0.004)), rau, h, 0.0, stoff_streu(0.0030, 0.020, stoff_formsichtbar(0.020, o.punkt)));
    g.da = da;
    g.relief = 0.35 * mix(1.0, 0.25, nass) * (1.0 - lache);
    return g;
}
