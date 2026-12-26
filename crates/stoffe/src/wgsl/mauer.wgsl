
// --- Mauern -------------------------------------------------------------------
// Verband aus Lagen und Stossfugen in der Ebene der Wand. Jeder Stein hat einen
// eigenen Ton, eine eigene Lage im Material und steht etwas vor oder zurueck.

struct StoffStein {
    // Abstand zur Kante in m, negativ in der Fuge.
    rand: f32,
    // Ort ab der Steinmitte in m.
    ort: vec2f,
    wahl: vec3f,
    // Halbe Breite der Fuge in m.
    fuge: f32,
}

fn stoff_eckig(q: vec2f, halb: vec2f, rund: f32) -> f32 {
    let d = abs(q) - halb + rund;
    return -(length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - rund);
}

// Blockverband: eine Lage Laeufer, eine Lage Binder, um einen Viertelstein
// versetzt. `w` in m, y abwaerts.
fn stoff_ziegelverband(w: vec2f, saat: i32) -> StoffStein {
    const HOCH = 0.063;
    const LANG = 0.228;
    let y = (w.y + 0.004 * stoff_wert(vec3f(w.x / 1.4, 0.3, f32(saat) * 0.01), 0.0)) / HOCH;
    let lage = i32(floor(y));
    let binder = (lage & 1) == 1;
    let breit = select(LANG, 0.5 * LANG, binder);
    let x = w.x / breit + select(0.0, 0.5, binder) + 0.03 * (zufall3(vec3i(lage, saat, 65)).x - 0.5);
    let nr = i32(floor(x));
    let h = zufall3(vec3i(nr, lage, 66 + saat));
    let g = zufall3(vec3i(nr, lage, 67 + saat));
    var q = vec2f((fract(x) - 0.5) * breit, (fract(y) - 0.5) * HOCH) - 0.003 * (g.xy - 0.5);
    // Leicht verdreht.
    q += vec2f(-q.y, q.x) * 0.030 * (g.z - 0.5);
    let halb = 0.5 * vec2f(breit, HOCH) - vec2f(0.0060, 0.0058) - 0.0025 * h.xy;
    let rund = 0.004 + 0.004 * h.z;
    return StoffStein(stoff_eckig(q, halb, rund), q, h, 0.0072);
}

// Lagen aus Steinen verschiedener Breite. `wild` 0 sind Quader, 1 Bruchstein.
fn stoff_steinverband(w: vec2f, hoch: f32, wild: f32, saat: i32) -> StoffStein {
    let v = w + mix(0.010 * hoch, 0.024, wild) * stoff_schub(vec3f(w / 0.16, 0.7 + f32(saat) * 0.01), 0.0).xy;
    // Lagenhoehe schwankt, die Grenzen bleiben in ihrer Reihenfolge.
    let y = v.y / hoch;
    let k = i32(floor(y));
    let g0 = f32(k) + 0.34 * (zufall3(vec3i(k, saat, 68)).x - 0.5);
    let g1 = f32(k + 1) + 0.34 * (zufall3(vec3i(k + 1, saat, 68)).x - 0.5);
    let lage = select(select(k, k + 1, y >= g1), k - 1, y < g0);
    let von = f32(lage) + 0.34 * (zufall3(vec3i(lage, saat, 68)).x - 0.5);
    let bis = f32(lage + 1) + 0.34 * (zufall3(vec3i(lage + 1, saat, 68)).x - 0.5);
    let breit = hoch * mix(1.9, 1.35, wild);
    let x = v.x / breit + 7.3 * zufall3(vec3i(lage, saat, 69)).y;
    let m = i32(floor(x));
    // Stossfugen stehen schief.
    let hang = wild * 0.9 * (y - f32(lage) - 0.5);
    let a0 = f32(m) + 0.62 * (zufall3(vec3i(m, lage, 70)).x - 0.5) + hang * (zufall3(vec3i(m, lage, 70)).y - 0.5);
    let a1 = f32(m + 1) + 0.62 * (zufall3(vec3i(m + 1, lage, 70)).x - 0.5) + hang * (zufall3(vec3i(m + 1, lage, 70)).y - 0.5);
    let nr = select(select(m, m + 1, x >= a1), m - 1, x < a0);
    let links = f32(nr) + 0.62 * (zufall3(vec3i(nr, lage, 70)).x - 0.5) + hang * (zufall3(vec3i(nr, lage, 70)).y - 0.5);
    let rechts = f32(nr + 1) + 0.62 * (zufall3(vec3i(nr + 1, lage, 70)).x - 0.5) + hang * (zufall3(vec3i(nr + 1, lage, 70)).y - 0.5);
    let q = vec2f((x - 0.5 * (links + rechts)) * breit, (y - 0.5 * (von + bis)) * hoch);
    let fuge = min(mix(0.005, 0.007, wild), 0.03 * hoch) * mix(1.0, 1.8 + 3.0 * stoff_wert(vec3f(w / 0.22, 4.7), 0.0), wild);
    // Die Breite wandert stetig, sonst springt der Schatten in der Fugenmitte.
    let halb = 0.5 * vec2f((rechts - links) * breit, (bis - von) * hoch) - fuge;
    let h = zufall3(vec3i(nr, lage, 71 + saat));
    let rund = min(mix(0.006, 0.022 + 0.030 * h.z, wild), select(0.06, 0.3, hoch > 0.1) * hoch);
    return StoffStein(stoff_eckig(q, halb, rund), q, h, fuge);
}

fn stoff_wandstein(w: vec2f, weite: f32, art: i32, saat: i32) -> StoffStein {
    if art == 0 { return stoff_ziegelverband(w, saat); }
    return stoff_steinverband(w, weite, select(0.0, 1.0, art == 1), saat);
}

fn stoff_ausbruch(s: StoffStein) -> f32 { return 0.003 + 0.014 * s.wahl.x * s.wahl.x; }

// Handziegel: Sandhaut, Brandflecken, Einschluesse, feine Risse.
fn stoff_ziegel(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 19.0;
    let brand_r = stoff_lagen(ort, vec3f(0.085), 5, o.punkt);
    let brand = brand_r.wert;
    let sand_r = stoff_lagen(ort + 3.0, vec3f(0.0050), 3, o.punkt);
    let sand = sand_r.wert;
    let narbe = stoff_deckung(stoff_lagen(ort + 5.0, vec3f(0.013), 4, o.punkt), mix(0.34, 0.20, o.alter), 0.05);
    let korn = stoff_deckung(stoff_rausch(ort + 8.0, vec3f(0.0070), o.punkt), 0.36, 0.05);
    let riss = stoff_spalt(stoff_rausch(ort + 0.004 * stoff_schub(ort / 0.02, o.punkt / 0.02), vec3f(0.055), o.punkt), 0.055, 0.0045, o.punkt)
        * smoothstep(0.05, 0.25, stoff_wert(ort / 0.12 + 6.0, o.punkt / 0.12));
    var c = mix(farbe, zweit, clamp(0.35 + 2.0 * brand + 0.5 * narbe, 0.0, 1.0));
    c = mix(c, farbe * vec3f(0.34, 0.45, 0.80), smoothstep(0.12, 0.38, -brand));
    c *= 1.0 + 0.9 * sand + 0.4 * brand;
    c = mix(c, vec3f(0.42, 0.36, 0.28), 0.7 * korn);
    c *= (1.0 - 0.35 * narbe) * (1.0 - 0.6 * riss);
    let h = 0.0010 * sand_r.glatt + 0.0014 * brand_r.glatt - 0.0020 * narbe * stoff_formsichtbar(0.013, o.punkt) - 0.0010 * riss * stoff_formsichtbar(0.0060, o.punkt) + 0.0005 * korn * stoff_formsichtbar(0.0070, o.punkt);
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0006, 0.005, stoff_sichtbar(0.005, o.punkt)));
}

// Behauener Kalkstein: schraege Meisselbahnen, Randschlag, geloeste Naepfe.
fn stoff_quader(o: StoffOrt, stein: StoffStein, farbe: vec3f, haut: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p;
    let wolke_r = stoff_lagen(ort, vec3f(0.22), 6, o.punkt);
    let wolke = wolke_r.wert;
    let korn_r = stoff_lagen(ort + 3.0, vec3f(0.0060), 4, o.punkt);
    let korn = korn_r.wert;
    let schicht_r = stoff_lagen(ort + 5.0, vec3f(0.30, 0.018, 0.30), 4, o.punkt);
    let schicht = schicht_r.wert;
    // Meissel: Bahnen von 12 mm, am Rand entlang der Kante.
    let schlag = vec2f(0.82, 0.57) * select(1.0, -1.0, stein.wahl.x > 0.5);
    let feld = smoothstep(0.018, 0.026, stein.rand);
    let bahn = dot(stein.ort, schlag) / 0.012 + 0.7 * stoff_wert(ort / 0.05, o.punkt / 0.05);
    let an = stoff_sichtbar(0.012, o.punkt) * (1.0 - 0.75 * o.alter);
    let hieb = an * feld * abs(sin(3.141593 * bahn)) * (0.6 + 1.6 * abs(stoff_wert(ort / 0.03 + 9.0, o.punkt / 0.03)));
    let nest = stoff_wert(ort / 0.16 + 5.0, o.punkt / 0.16);
    let napf = max(stoff_deckung(stoff_lagen(ort + 9.0, vec3f(0.038, 0.022, 0.038), 5, o.punkt), mix(0.52, 0.24, o.alter) - 0.9 * nest, 0.16),
        0.7 * stoff_deckung(stoff_lagen(ort + 2.0, vec3f(0.009), 3, o.punkt), 0.40 - 0.6 * nest, 0.10));
    let alt = smoothstep(0.1, 0.9, o.alter + 1.0 * wolke);
    var c = mix(farbe, haut, 0.85 * alt) * (1.0 + 0.7 * korn + 0.5 * wolke + 0.45 * schicht);
    c *= mix(vec3f(1.0), vec3f(1.12, 0.94, 0.70), smoothstep(-0.1, 0.35, stoff_lagen(ort + 27.0, vec3f(0.30, 0.12, 0.30), 5, o.punkt).wert) * (0.4 + stein.wahl.y));
    c *= (1.0 - 0.38 * napf) * (0.92 + 0.14 * hieb);
    let h = 0.0014 * hieb + 0.0018 * korn_r.glatt - 0.0050 * napf * (0.4 + o.alter) + 0.0030 * wolke_r.glatt + 0.0015 * schicht_r.glatt;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0008, 0.012, stoff_sichtbar(0.012, o.punkt)));
}

// `art` 0 Ziegel, 1 Bruchstein aus Koralle, 2 Quader aus Kalkstein. `farbe` und
// `zweit` gehoeren dem Stein, die Fuge ist Kalkmoertel.
fn stoff_mauer(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32, art: i32) -> StoffFlaeche {
    let ort = o.p + o.saat * 13.0;
    let achsen = stoff_wandachsen(o);
    let w = ort * achsen;
    let saat = i32(o.saat * 4096.0);
    let weite = select(select(0.30, 0.24, art == 1), 0.063, art == 0);
    let stein = stoff_wandstein(w, weite, art, saat);
    let an = stoff_sichtbar(weite, o.punkt);
    // Mittlerer Anteil der Fugen, aus den Massen oben.
    let anteil = select(select(0.055, 0.17, art == 1), 0.24, art == 0);
    // Ausgebrochene Kanten.
    let bruch = stoff_lagen(ort + 21.0, vec3f(0.030), 5, o.punkt).wert * (0.5 + o.alter);
    let rand = stein.rand + stoff_ausbruch(stein) * bruch;
    let b = 0.5 * o.punkt + 0.0006;
    let voll = mix(1.0 - anteil, smoothstep(-b, b, rand), an);

    // Jeder Stein liegt anders im Material und altert anders.
    var s = o;
    s.p = ort + an * 11.0 * (stein.wahl - 0.5);
    s.saat = 0.0;
    s.alter = clamp(o.alter + an * 0.45 * (stein.wahl.y - 0.5), 0.0, select(1.0, 0.60, art == 1));
    var f: StoffFlaeche;
    if voll > 0.0 {
        if art == 0 { f = stoff_ziegel(s, farbe, zweit, rauheit); }
        else if art == 1 { f = stoff_korallenkalk(s, farbe, zweit, rauheit); f.hoehe *= mix(0.12, 0.60, stein.wahl.x); }
        else { f = stoff_quader(s, stein, farbe, zweit, rauheit); }
        // Ton je Stein, bei Ziegeln staerker: Brand im Ofen, in Gruppen aehnlich.
        let gruppe = stoff_wert(vec3f(w / 0.55, 0.9), o.punkt / 0.55);
        let ton = an * ((stein.wahl.z - 0.5) * select(0.42, 0.75, art == 0) + 0.8 * gruppe);
        f.farbe *= 1.0 + ton;
        if art == 0 && stein.wahl.x > 0.95 { f.farbe = mix(f.farbe, vec3f(0.11, 0.055, 0.045), 0.6 * an); f.rauheit = mix(f.rauheit, 0.45, an); }
        // Kanten runden sich, der Stein steht vor oder zurueck.
        let kante = 1.0 - smoothstep(0.0, select(0.016, 0.006, art == 0), rand);
        f.hoehe += an * (0.006 * (stein.wahl.y - 0.5) - select(0.007, 0.0025, art == 0) * kante * kante);
        f.farbe *= 1.0 - 0.12 * an * kante;
    }
    // Schmutz und Wasserlaeufer ziehen ueber Stein und Fuge.
    let lauf = stoff_laeufer(ort, o, 0.12, 1.2);
    let grau = stoff_lagen(ort + 31.0, vec3f(0.60), 5, o.punkt).wert;
    let schmutz = o.alter * smoothstep(-0.15, 0.45, grau + 0.6 * lauf.wert);
    f.farbe = mix(f.farbe, vec3f(0.13, 0.115, 0.085) * (0.6 + 0.8 * voll), 0.55 * schmutz);
    stoff_fernschatten(select(0.011, 0.035, art == 0), stoff_sichtbar(5.0 * stein.fuge, o.punkt) * an);
    if voll >= 1.0 && rand > max(0.002, 1.5 * o.punkt) { return f; }
    var m = stoff_moertel(o, vec3f(0.52, 0.47, 0.38), vec3f(0.75, 0.72, 0.66), 0.92);
    // Die Fuge ist ausgewaschen und liegt im Schatten.
    let zurueck = select(0.012, 0.006, art == 0) * (0.5 + 1.3 * o.alter);
    // Mal ist sie randvoll oder ueber den Stein geschmiert, mal tief ausgewaschen.
    let satt = stoff_lagen(ort + 41.0, vec3f(0.17), 5, o.punkt).wert;
    m.hoehe += an * (0.010 * satt - zurueck * smoothstep(0.30, -0.25, satt));
    m.farbe *= 1.0 + 0.9 * satt;
    let tief = 0.002 + zurueck * smoothstep(0.30, -0.25, satt) - 0.010 * satt;
    let fuge = stoff_sichtbar(5.0 * stein.fuge, o.punkt) * an * (1.0 - voll);
    if fuge > 0.0 && tief > 0.0 {
        // Steht auf dem Weg zur Sonne ein Stein? So geht der Schatten ueber die
        // Fugenmitte und um Ecken, ohne zu springen.
        let weg = tief * (stoff_weg * achsen);
        let weich = max(0.20 * length(weg), 0.7 * o.punkt);
        var steht = 0.0;
        if any(weg != vec2f(0.0)) {
            for (var i = 1; i <= 2; i++) {
                let t = 0.5 * f32(i);
                let davor = stoff_wandstein(w + t * weg, weite, art, saat);
                steht = max(steht, smoothstep(-t * weich, t * weich, davor.rand + stoff_ausbruch(davor) * bruch));
            }
        }
        stoff_dunkel = max(stoff_dunkel, fuge * steht);
        stoff_verdeckt = max(stoff_verdeckt, fuge * tief / (tief + 1.2 * stein.fuge));
    }
    // Fern steht der Schatten der Fugen und Kanten als Mittel.
    f.farbe *= mix(0.93, 1.0, an);
    m.farbe *= mix(0.72, 1.0, an) * mix(1.0, select(0.62, 0.85, any(stoff_weg != vec3f(0.0))), an * smoothstep(0.0, 0.007, -rand + 0.004) * (0.4 + 0.6 * o.alter) * smoothstep(0.30, -0.20, satt));
    m.farbe = mix(m.farbe, vec3f(0.10, 0.090, 0.065), 0.65 * schmutz);
    return StoffFlaeche(mix(m.farbe, f.farbe, voll), mix(m.rauheit, f.rauheit, voll), mix(m.hoehe, f.hoehe, mix(1.0, stoff_stufe(rand, 0.004, o.punkt), an)), 0.0,
        mix(m.streu, f.streu, voll) + stoff_streu(0.006, weite, an));
}
