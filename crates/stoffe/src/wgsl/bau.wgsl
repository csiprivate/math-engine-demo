
// --- Putz und Moertel ---------------------------------------------------------

// Moertel und Lehm: Zuschlag aus Knollen und Schalen, Holzkohle, Pressporen.
// `zuschlag` ist heller Kalk oder Stroh.
fn stoff_moertel(o: StoffOrt, farbe: vec3f, zuschlag: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 13.0;
    let wolke_r = stoff_lagen(ort, vec3f(0.18), 3, o.punkt);
    let wolke = wolke_r.wert;
    let sand = stoff_rausch(ort, vec3f(0.0016), o.punkt);
    let an = stoff_sichtbar(0.012, o.punkt);
    // Mittlere Anteile, aus Halbmessern und Besetzung der Zellen gerechnet.
    var knolle = 0.035;
    var kohle = 0.005;
    if an > 0.0 {
        // Verbogen, sonst waeren die Knollen kreisrund.
        let z = stoff_zellen((ort + 0.0016 * stoff_schub(ort / 0.0060, o.punkt / 0.006)) / 0.014, 61);
        let r = 0.05 + 0.40 * z.wahl.y * z.wahl.y;
        let da = 1.0 - smoothstep(r - 0.04, r + 0.04, z.mitte);
        knolle = mix(knolle, da * step(0.45, z.wahl.x), an);
        kohle = mix(kohle, da * step(z.wahl.x, 0.08), an);
    }
    let pore = stoff_deckung(stoff_lagen(ort + 6.0, vec3f(0.008), 3, o.punkt), 0.42, 0.04);
    // Mit dem Alter wittert das Bindemittel weg, der Zuschlag steht vor.
    let ausgewaschen = smoothstep(0.2, 0.9, o.alter + 0.6 * wolke);
    var c = farbe * (1.0 + 0.30 * wolke + 0.30 * sand.wert) * mix(vec3f(1.0), vec3f(0.80, 0.77, 0.70), o.alter);
    c = mix(c, zuschlag * (1.0 + 0.6 * sand.wert), 0.55 * knolle);
    c = mix(c, vec3f(0.045), 0.7 * kohle);
    c *= 1.0 - 0.6 * pore;
    let h = 0.0012 * wolke_r.glatt + (0.00025 + 0.0004 * ausgewaschen) * sand.glatt + 0.0016 * ausgewaschen * knolle - 0.0018 * pore;
    return StoffFlaeche(c, rauheit, h, 0.0,
        stoff_streu(0.0004, 0.0016, stoff_sichtbar(0.0016, o.punkt)) + stoff_streu(0.0008 * ausgewaschen, 0.014, an));
}

// Verputzte und getuenchte Wand. Mit dem Alter reisst die Haut, Platten fallen
// zwischen den Rissen aus und zeigen den Grobputz.
fn stoff_putz(o: StoffOrt, tuenche: vec3f, moertel: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 13.0;
    let welle = stoff_wert(ort / 0.9 + 3.0, o.punkt / 0.9);
    // Kellenzuege: flache Grate, die in Boegen laufen.
    let zug = stoff_wert(ort / 0.42, o.punkt / 0.42);
    let an_zug = stoff_sichtbar(0.05, o.punkt);
    let kelle = an_zug * smoothstep(0.0, 0.3, stoff_wert(ort / 0.27 + 8.0, o.punkt / 0.27)) * pow(1.0 - min(abs(fract(3.0 * zug) - 0.5) * 2.0, 1.0), 6.0);
    let wolke = stoff_lagen(ort, vec3f(0.35), 3, o.punkt);
    let fein = stoff_rausch(ort, vec3f(0.0022), o.punkt).wert;
    // Der Grobputz zeichnet sich durch die Haut ab, Luftblasen stehen offen.
    let rau = stoff_lagen(ort + 4.0, vec3f(0.026), 4, o.punkt);
    let nadel = stoff_deckung(stoff_lagen(ort + 6.0, vec3f(0.0075), 3, o.punkt), 0.50, 0.05);
    // Schmutz setzt sich in Wolken und in Vertiefungen fest.
    let schmutz = smoothstep(0.1, 0.8, o.alter)
        * stoff_deckung(stoff_lagen(ort + 12.0, vec3f(0.28), 5, o.punkt), 0.10 + 0.35 * rau.wert, 0.22);

    // Risse mit Maschen um 0,17 m, sie wachsen mit dem Alter.
    let reisst = smoothstep(0.1, 0.5, o.alter);
    let gestoert = ort + 0.02 * stoff_schub(ort / 0.06, o.punkt / 0.06);
    let riss = stoff_netz(gestoert, vec3f(0.17), 0.00035 * reisst, o.punkt, 71);

    // Haftung faellt fleckig aus. Der Rand der Platten ist gezackt.
    // Die groesste Welle wird gerechnet: Aus der Textur kaeme sie in Stufen, und
    // an flachen Stellen zerfiele der Rand in Punkte.
    let zacken = stoff_lagen(ort + 9.0, vec3f(0.275), 6, o.punkt);
    let halt = StoffRausch(rauschen3(ort / 0.55 + 9.0).w + 0.5 * zacken.wert, 0.25 * zacken.fehlt, 0.0);
    let grenze = mix(0.50, -0.05, o.alter);
    let ab = stoff_deckung(halt, grenze, 0.008) * smoothstep(0.15, 0.3, o.alter);
    let rand = stoff_deckung(halt, grenze - 0.03, 0.015) * smoothstep(0.15, 0.3, o.alter) - ab;

    // Viele Anstriche: duenne Stellen schimmern durch, Regen waescht sie aus.
    let duenn = smoothstep(0.35, 1.0, o.alter + 0.7 * wolke.wert);
    var c = mix(tuenche, mix(tuenche, moertel, 0.7), duenn) * (1.0 + 0.10 * fein + 0.10 * wolke.wert + 0.25 * rau.wert);
    c *= mix(vec3f(1.0), vec3f(0.62, 0.57, 0.48), 0.75 * schmutz) * (1.0 - 0.55 * nadel);
    c = mix(c, moertel * 0.35, riss.fuge);
    c = mix(c, min(tuenche * 1.15, vec3f(0.8)), 0.5 * clamp(rand, 0.0, 1.0));
    let f_haut = StoffFlaeche(c, rauheit, 0.002 * welle + 0.0004 * kelle + 0.00012 * fein + 0.0022 * rau.wert - 0.0010 * nadel - 0.0006 * riss.mulde,
        0.0, stoff_streu(0.0003, 0.05, an_zug));
    if ab <= 0.0 { return f_haut; }

    var unten = o;
    unten.alter = 0.6;
    let g = stoff_moertel(unten, moertel, min(moertel * 1.4, vec3f(0.8)), 0.92);
    return StoffFlaeche(mix(f_haut.farbe, g.farbe, ab), mix(f_haut.rauheit, g.rauheit, ab),
        mix(f_haut.hoehe, g.hoehe - 0.010, ab), 0.0, mix(f_haut.streu, g.streu, ab));
}
