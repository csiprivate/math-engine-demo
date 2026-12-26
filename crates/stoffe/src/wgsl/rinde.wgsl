
// --- Rinde --------------------------------------------------------------------
// Stammkoordinaten wie beim Holz. Das Muster haengt am Raum, darum gibt es rund
// um den Stamm keine Naht. Der Umfang waechst, die tote Schicht reisst.

struct StoffBorke {
    // Breite einer Platte quer, Streckung laengs.
    breite: f32,
    streckung: f32,
    // Halbe Breite und Tiefe eines Risses in m.
    halb: f32,
    tiefe: f32,
    // Zahl der Schuppenlagen je Platte, 0 ohne.
    lagen: f32,
}

const STOFF_RIPPEN = StoffBorke(0.028, 6.0, 0.0036, 0.018, 0.0);
const STOFF_PLATTEN = StoffBorke(0.055, 2.4, 0.0028, 0.012, 4.0);

fn stoff_borke(o: StoffOrt, farbe: vec3f, grund: vec3f, rauheit: f32, b: StoffBorke) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 37.0, 0.0, 0.0);
    // Risse schlaengeln sich und werden mal breit, mal schliessen sie sich.
    // Gerechnet statt abgerufen: Die Platten wirken damit klarer gegliedert.
    let lang = rauschen3(ort / vec3f(0.16, 0.05, 0.05)).xyz;
    let kurz = rauschen3(ort / vec3f(0.030, 0.012, 0.012)).xyz;
    let q = ort + b.breite * (vec3f(0.0, 0.30 * lang.yz) + vec3f(0.3, 0.12, 0.12) * kurz);
    let offen = 0.25 + 1.3 * smoothstep(-0.25, 0.30, rauschen3(ort / vec3f(0.12, 0.035, 0.035) + 4.0).w);
    let halb = b.halb * offen * mix(0.4, 1.0, o.alter);
    let weite = vec3f(b.breite * b.streckung, b.breite, b.breite);
    let netz = stoff_netz(q, weite, halb, o.punkt, 21);
    // Nebenrisse und Querbrueche teilen die Rippen weiter.
    let neben = stoff_netz(q + 5.0, vec3f(0.30 * b.streckung, 0.45, 0.45) * b.breite, 0.22 * halb, select(1.0, 3.5, b.lagen > 0.0) * o.punkt, 22);
    // Die tote Aussenschicht ist krumelig.
    let krume = stoff_lagen(ort, vec3f(0.022, 0.009, 0.009), 6, o.punkt);
    let fleck = stoff_rausch(ort, vec3f(0.3, 0.09, 0.09), o.punkt).wert;
    let kuppe = smoothstep(0.0, 0.42 * b.breite, netz.abstand);

    // Schuppen brechen in Stufen ab, wo eine fehlt, ist die Rinde roetlich.
    var stufe = 0.0;
    var frisch = 0.0;
    if b.lagen > 0.0 {
        let feld = stoff_lagen(q + 9.0, vec3f(0.09, 0.040, 0.040), 4, o.punkt);
        let hoch = b.lagen * clamp(0.5 + 1.3 * feld.wert, 0.0, 1.0);
        // Die Stufe braucht fuenf Bildpunkte, eine Lage ist rund ein Achtel Platte breit.
        let grat = clamp(o.punkt / (0.025 * b.breite), 0.12, 1.0);
        stufe = mix(0.5, (floor(hoch) + smoothstep(1.0 - grat, 1.0, fract(hoch))) / b.lagen, stoff_sichtbar(0.4 * b.breite, o.punkt));
        frisch = stoff_deckung(StoffRausch(-feld.wert, feld.fehlt, 0.0), 0.17, 0.02);
    }
    var c = farbe * (0.80 + 0.40 * netz.wahl) * (1.0 + 0.9 * krume.wert + 0.6 * fleck);
    c = mix(mix(c, grund, 0.35) * 0.62, c * 1.12, kuppe);
    c = mix(c, grund * (0.75 + 0.8 * krume.wert), 0.85 * frisch);
    c *= 1.0 - 0.55 * neben.schatten;
    // Im Riss liegt junges Gewebe, aber kaum Licht.
    c = mix(c, mix(grund, farbe, 0.5) * 0.25, netz.schatten);
    // Schatten der Rippen in den Rissen. Grenzen, die flach unter der Oberflaeche
    // liegen, sind keine Risse. Schmale Risse zwischen Platten wuerden zu
    // gezeichneten Linien.
    let flach = netz.quer - o.n * dot(netz.quer, o.n);
    let steil = max(length(flach), 1e-3);
    stoff_rille(netz.abstand / steil, 1.4 * halb / steil, b.tiefe * (0.10 + 0.60 * offen) * smoothstep(0.55, 0.90, steil) * select(1.0, smoothstep(0.0024, 0.0050, halb), b.lagen > 0.0), 1.0,
        -dot(stoff_weg, flach) / steil, o.punkt);
    if b.lagen <= 0.0 { stoff_fernschatten(0.035, stoff_sichtbar(5.0 * b.halb, o.punkt)); }
    let h = b.tiefe * (0.35 * kuppe - 0.65 * offen * netz.mulde - 0.12 * neben.mulde * stoff_formsichtbar(0.30 * b.breite, o.punkt)) + 0.0045 * stufe + 0.0048 * krume.glatt;
    return StoffFlaeche(c, rauheit, h, 0.0,
        stoff_streu(0.4 * b.tiefe, b.breite, stoff_sichtbar(b.breite, o.punkt)) + stoff_streu(0.0012, 0.009, stoff_sichtbar(0.009, o.punkt)));
}

// Duenne Rinde: Korkwarzen, feine Querfalten, Flecken in vielen Groessen.
fn stoff_rinde_glatt(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 37.0, 0.0, 0.0);
    let lappen = 0.006 * stoff_schub(ort / 0.012, o.punkt / 0.012);
    let gross = stoff_deckung(stoff_lagen(ort + lappen, vec3f(0.12, 0.07, 0.07), 5, o.punkt), 0.14, 0.03);
    let hell = stoff_deckung(stoff_lagen(ort + lappen + 4.0, vec3f(0.06, 0.035, 0.035), 4, o.punkt), 0.20, 0.02);
    let wolke = stoff_lagen(ort + 7.0, vec3f(0.30, 0.12, 0.12), 4, o.punkt).wert;
    let falte = stoff_rausch(ort + 0.4 * lappen, vec3f(0.005, 0.045, 0.045), o.punkt).wert;
    let fein_r = stoff_lagen(ort, vec3f(0.006, 0.004, 0.004), 3, o.punkt);
    let fein = fein_r.wert;
    let an = stoff_sichtbar(0.010, o.punkt);
    var warze = 0.0;
    if an > 0.0 {
        let z = stoff_zellen(ort / vec3f(0.012, 0.022, 0.022), 31);
        warze = an * step(0.65, z.wahl.x) * (1.0 - smoothstep(0.05, 0.12 + 0.15 * z.wahl.y, z.mitte));
    }
    var c = farbe * (1.0 + 0.7 * wolke + 0.12 * falte + 0.7 * fein);
    c = mix(c, zweit * (1.0 + 0.7 * fein), 0.55 * gross);
    c = mix(c, farbe * 1.45 * (1.0 + 0.6 * fein), 0.65 * hell);
    c = mix(c, zweit * 0.6, 0.8 * warze);
    let h = 0.0002 * falte * mix(0.3, 1.0, o.alter) + 0.0009 * warze * stoff_formsichtbar(0.010, o.punkt) + 0.0006 * fein_r.glatt + 0.0004 * hell - 0.0003 * gross;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0006, 0.006, stoff_sichtbar(0.006, o.punkt)));
}

// Kokosstamm: Blattnarben laufen als flache Baender um den Stamm, dazwischen
// reisst die Haut laengs ein. Alte Stellen tragen dunkle Narben und Belag.
fn stoff_palmstamm(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 37.0, 0.0, 0.0);
    const ABSTAND = 0.075;
    let an = stoff_sichtbar(0.03, o.punkt);
    // Die Narben sind gekippt, gewellt und verschieden weit auseinander.
    let welle = 0.020 * stoff_wert(ort / vec3f(0.5, 0.11, 0.11), o.punkt / 0.11) + 0.006 * stoff_wert(ort / vec3f(0.05, 0.020, 0.020), o.punkt / 0.02);
    let lage = (ort.x + welle) / ABSTAND + 0.8 * stoff_wert(vec3f(ort.x / 0.3, 0.5, o.saat * 9.0), o.punkt / 0.3);
    let f = fract(lage);
    let narbe = mix(0.28, smoothstep(0.0, 0.08, f) * (1.0 - smoothstep(0.20, 0.42, f)), an);
    let krume = stoff_lagen(ort, vec3f(0.010, 0.007, 0.007), 4, o.punkt);
    let wolke = stoff_lagen(ort + 5.0, vec3f(0.20, 0.09, 0.09), 4, o.punkt).wert;
    // Laengsrisse, zwischen den Narben am tiefsten.
    let laengs = stoff_rausch(ort + 2.0 + 0.0008 * stoff_schub(ort / 0.013, o.punkt / 0.013), vec3f(0.17, 0.0110, 0.0110), o.punkt);
    let riss = stoff_spalt(laengs, 0.011, 0.012 * (1.0 + 1.5 * o.alter), o.punkt)
        * mix(1.0, 0.35, narbe) * smoothstep(-0.2, 0.25, wolke + 0.1);
    let grube = stoff_deckung(krume, 0.40, 0.12);
    var c = farbe * (1.0 + 0.7 * wolke + 0.9 * krume.wert);
    c = mix(c, zweit * (1.0 + 0.6 * krume.wert), 0.75 * narbe);
    c *= (1.0 - 0.65 * riss) * (1.0 - 0.5 * grube);
    let h = -0.0022 * narbe - 0.0016 * riss * stoff_formsichtbar(0.0060, o.punkt) + 0.0016 * krume.glatt - 0.0005 * grube * stoff_formsichtbar(0.0070, o.punkt);
    return StoffFlaeche(c, rauheit, h, 0.0,
        stoff_streu(0.0010, 0.007, stoff_sichtbar(0.007, o.punkt)) + stoff_streu(0.0012, ABSTAND, an));
}
