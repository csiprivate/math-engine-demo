
// --- Stein und Koerniges ------------------------------------------------------

// Einfaches Gemenge aus Farbe und Zweitfarbe: Granit, Ziegel, Boden, Keramik,
// Schalen. Glatte Stoffe bekommen kaum Relief.
fn stoff_koernig(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 19.0;
    let grob_r = stoff_lagen(ort, vec3f(0.11), 5, o.punkt);
    let grob = grob_r.wert;
    // Eckige Koerner, jedes mit eigenem Ton.
    let an = stoff_sichtbar(0.0045, o.punkt);
    var anteil = 0.33;
    var eigen = 0.5;
    if an > 0.0 {
        let z = stoff_zellen(ort / 0.0045 + 0.25 * stoff_schub(ort / 0.003, o.punkt / 0.003), 45);
        anteil = mix(anteil, step(z.wahl.x, 0.33), an);
        eigen = mix(eigen, z.wahl.y, an);
    }
    let fein_r = stoff_rausch(ort + 3.0, vec3f(0.0013), o.punkt);
    let fein = fein_r.wert;
    let rau = smoothstep(0.3, 0.9, rauheit);
    var c = mix(farbe, zweit, 0.6 * anteil * rau);
    c *= 1.0 + 0.5 * rau * (eigen - 0.5) + 0.4 * rau * grob + 0.35 * rau * fein;
    let h = rau * (0.0006 * grob_r.glatt + 0.00020 * eigen + 0.00012 * fein_r.glatt);
    return StoffFlaeche(c, rauheit, h, 0.0, rau * stoff_streu(0.00035, 0.0045, an));
}

// Granit: Feldspat in zwei Toenen, dazwischen durchscheinender Quarz, dunkler
// Glimmer in Nestern. `farbe` ist der helle Feldspat mit Quarz im Mittel, `zweit`
// der rote.
fn stoff_granit(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 19.0;
    let grob_r = stoff_lagen(ort, vec3f(0.16), 6, o.punkt);
    let grob = grob_r.wert;
    let fein_r = stoff_lagen(ort + 3.0, vec3f(0.0024), 3, o.punkt);
    let fein = fein_r.wert;
    let krumm = ort + 0.0012 * stoff_schub(ort / 0.0048, o.punkt / 0.0048) + 0.0005 * stoff_schub(ort / 0.0015, o.punkt / 0.0015);
    const KORN = 0.0078;
    let an = stoff_sichtbar(KORN, o.punkt);
    // Mittel ueber alle Minerale.
    var c = mix(farbe, zweit, 0.36);
    var quarz = 0.32;
    var eigen = 0.5;
    if an > 0.0 {
        let z = stoff_zellen(krumm / KORN, 45);
        let feldspat = mix(farbe * 1.45, mix(farbe, zweit, 0.75) * 1.10, smoothstep(0.38, 0.52, z.wahl.y));
        let da = step(z.wahl.x, 0.32);
        // Quarz ist grau und tief, Feldspat in sich gebaendert.
        let k = mix(feldspat * (0.80 + 0.40 * z.wahl.z + 0.55 * fein), farbe * vec3f(0.76, 0.76, 0.76) * (0.85 + 0.3 * z.wahl.z + 0.3 * fein), da);
        // Korngrenzen verschwimmen, weil das Mineral durchscheint.
        c = mix(c, k, an * mix(0.35, 0.78, smoothstep(0.0, 0.14, z.rand)));
        quarz = mix(quarz, da, an);
        eigen = mix(eigen, z.wahl.z, an);
    }
    let nest = stoff_lagen(krumm + 5.0, vec3f(0.0048), 3, o.punkt);
    let glimmer = stoff_deckung(StoffRausch(nest.wert + 0.35 * grob, nest.fehlt, 0.0), 0.22, 0.05);
    c = mix(c, vec3f(0.030, 0.028, 0.026) * (1.0 + 2.0 * max(fein, 0.0)), 0.90 * glimmer);
    // Verwitterung: gelbliche Haut, dunkler Belag in Wolken, Quarz bleibt stehen.
    let haut = o.alter * smoothstep(-0.25, 0.35, grob);
    c = mix(c, c * vec3f(0.86, 0.74, 0.56), 0.7 * haut) * (1.0 + 0.55 * grob);
    c = mix(c, vec3f(0.10, 0.095, 0.080), 0.45 * o.alter * smoothstep(0.05, 0.40, -grob));
    let h = 0.0009 * grob_r.glatt + 0.00030 * fein_r.glatt + o.alter * (0.00035 * quarz - 0.00045 * glimmer) + 0.00018 * eigen;
    let r = mix(mix(rauheit, 0.42, 0.7 * quarz * (1.0 - o.alter)), 0.30, 0.6 * glimmer * eigen);
    return StoffFlaeche(c, r, h, 0.0, stoff_streu(0.00035, 0.0060, an));
}

struct StoffSchalen {
    // Hoehe der Bruchflaeche und Abstand zum naechsten Grat, in Zellweiten.
    hoehe: f32,
    grat: f32,
    wahl: vec3f,
}

// Muscheliger Bruch: Jede Zelle ist eine flache, schraeg liegende Schale, die tiefste
// gewinnt. So stossen hohle Flaechen in scharfen Graten zusammen, ohne Sprung in der Hoehe
// und ohne Wand, die ein Hoehenfeld nicht zeigen kann.
fn stoff_schalen(q: vec3f, saat: i32) -> StoffSchalen {
    // Die Mitten liegen hoechstens 0,2 neben der Mitte ihrer Zelle und die Schalen flach
    // genug, dass die acht naechsten genuegen.
    let i = vec3i(floor(q - 0.5));
    var nah = 1e9;
    var zweit = 1e9;
    var fall_nah = vec3f(0.0);
    var fall_zweit = vec3f(0.0);
    var wahl = vec3f(0.0);
    for (var k = 0; k < 8; k++) {
        let z = i + vec3i(k & 1, (k >> 1) & 1, k >> 2);
        let e = zufall3(z + vec3i(saat, 0, 0));
        let v = q - vec3f(z) - 0.3 - 0.4 * e;
        // Neigung und Tiefe aus denselben Zahlen, ein zweiter Zufall kostete das Doppelte.
        let schraeg = 0.4 * (fract(57.31 * e.yzx) - 0.5);
        let d = dot(v, 0.5 * v + schraeg) + 0.12 * (fract(91.7 * e.x) - 0.5);
        if d < nah {
            zweit = nah; fall_zweit = fall_nah;
            nah = d; fall_nah = v + schraeg; wahl = e;
        } else if d < zweit { zweit = d; fall_zweit = v + schraeg; }
    }
    // Im Mittel liegt die Flaeche bei 0, danach richten sich Moos und Belag.
    return StoffSchalen(min(nah, 0.6) - 0.11, (zweit - nah) / max(length(fall_zweit - fall_nah), 1e-3), wahl);
}

// Dichter Basalt bricht muschelig: grosse kantige Flaechen, an deren Graten kleinere Stuecke
// abgeplatzt sind. Einzelne Grate klaffen als Kluft. Frisch gebrochen ist er dunkel, die
// Verwitterung legt eine graubraune Haut darauf und rostet von den Klueften her. Stufen
// ueber rund 4 cm muss die Geometrie tragen.
fn stoff_basalt(o: StoffOrt, bruch: vec3f, haut: vec3f, rauheit: f32) -> StoffFlaeche {
    const GROSS = 0.32;
    const KLEIN = 0.085;
    let ort = o.p + o.saat * 37.0;
    let nah = stoff_nah(o.punkt);
    let punkt = stoff_fernpunkt(o.punkt);
    let gross = stoff_lagen(ort, vec3f(0.90), select(3, 5, nah > 0.0), punkt).wert;
    var h = 0.010 * gross;
    // Sonst laegen die Schalen in Reihen.
    var krumm = ort + 0.10 * stoff_schub(ort / 1.1 + 2.7, punkt / 1.1);
    if nah > 0.0 {
        krumm += 0.010 * stoff_schub(ort / 0.35, o.punkt / 0.35) + 0.0015 * stoff_schub(ort / 0.045, o.punkt / 0.045);
    }
    var frisch = 0.08;
    var ton = 0.0;
    var spalt = 0.0;
    var rand = 0.0;
    var grat = 0.0;
    let an = stoff_sichtbar(0.5 * GROSS, o.punkt);
    if an > 0.0 {
        // Laenger als hoch, wie Lava in flachen Stroemen erkaltet.
        let a = stoff_schalen(krumm / (GROSS * vec3f(1.0, 0.72, 1.0)), 53);
        let weg = a.grat * GROSS;
        let feld = stoff_abruf(ort / 0.40 + 3.1, o.punkt / 0.40).rg;
        // Abgeplatzt ist es vor allem an den Graten und an manchen Flaechen mehr.
        let platzt = an * smoothstep(0.02, 0.24, feld.x + 0.55 * (a.wahl.x - 0.5) + 0.35 * exp(-weg / 0.04) - 0.08);
        h += an * 0.52 * GROSS * a.hoehe;
        let wo = step(a.wahl.y, 0.20) * smoothstep(-0.25, 0.10, feld.y);
        frisch = mix(frisch, wo, an);
        ton = an * 0.20 * (fract(7.7 * a.wahl.z) - 0.5);
        // Nur ein Teil der Grate ist bis in die Tiefe gerissen, und keiner ueberall gleich weit.
        let offen = smoothstep(0.10, 0.30, feld.y + 0.25 * (a.wahl.z - 0.5));
        // Kleine Ausbrueche an beiden Kanten, sonst sieht die Kluft geschnitten aus.
        let rauh = stoff_abruf(ort / 0.028 + 8.0, o.punkt / 0.028).rg;
        let halb = (0.0003 + 0.0020 * offen * offen) * max(1.0 + 1.6 * rauh.x + 0.9 * rauh.y, 0.15);
        spalt = an * offen * stoff_linie(weg, halb, o.punkt);
        rand = an * exp(-weg / 0.02);
        grat = an * exp(-weg / 0.0035) * stoff_sichtbar(0.014, o.punkt);
        let fein = stoff_sichtbar(0.5 * KLEIN, o.punkt);
        if platzt > 0.0 && fein > 0.0 {
            let b = stoff_schalen(krumm / (KLEIN * vec3f(0.8, 1.0, 1.0)) + 7.3, 57);
            h += platzt * fein * 0.42 * KLEIN * b.hoehe;
            ton += platzt * fein * 0.18 * (b.wahl.z - 0.5);
            frisch = max(frisch, platzt * fein * 0.8 * step(b.wahl.y, 0.16));
            grat = max(grat, platzt * fein * 0.7 * exp(-b.grat * KLEIN / 0.002) * stoff_sichtbar(0.008, o.punkt));
        }
    }
    // Ruhige Wellen und feine Kristalle.
    var welle = 0.0;
    var korn = 0.0;
    if nah > 0.0 {
        let w = stoff_lagen(ort + 5.0, vec3f(0.075), 5, o.punkt);
        let k = stoff_lagen(ort + 9.0, vec3f(0.0034), 3, o.punkt);
        welle = nah * w.wert;
        korn = nah * k.wert;
        h += nah * (0.0020 * w.glatt + 0.00035 * k.glatt);
    }
    h -= 0.004 * spalt * stoff_sichtbar(0.012, o.punkt);
    let decke = smoothstep(0.05, 0.75, o.alter + 0.7 * gross + 0.5 * welle) * (1.0 - 0.85 * frisch);
    var c = mix(bruch, haut * vec3f(0.95, 0.99, 1.04), decke) * (1.0 + ton);
    let rost = smoothstep(0.20, 0.75, 0.35 * rand + 1.1 * gross + 0.6 * welle) * smoothstep(0.1, 0.5, o.alter) * (1.0 - 0.8 * frisch);
    c = mix(c, haut * vec3f(1.15, 0.78, 0.50), 0.45 * rost);
    // Grate sind abgestossen und heller, Kluefte liegen im Dunkeln.
    c *= (1.0 + 0.45 * welle + 0.70 * korn) * (1.0 + 0.30 * grat) * (1.0 - 0.85 * spalt);
    return StoffFlaeche(c, mix(rauheit, 0.9, 0.6 * decke), h, 0.0, stoff_streu(0.040, 0.5 * GROSS, an) + stoff_streu(0.0060, KLEIN, nah));
}

// Riffkalk. Alter 0 zeigt frischen, hellen Bruch mit Kelchen, 1 die graue bis
// schwarze, vom Wasser zerfressene Haut. Breite Mulden stossen an schmalen Graten
// zusammen, die Flaeche dazwischen ist sandig rau. Im Spritzbereich hat die Form
// keine Richtung. Mulden tiefer als 2 cm muss die Geometrie tragen.
fn stoff_korallenkalk(o: StoffOrt, bruch: vec3f, haut: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 23.0;
    let grob = stoff_lagen(ort, vec3f(0.50), 3, o.punkt).wert;
    let krumm = ort + 0.030 * stoff_schub(ort / 0.15, o.punkt / 0.15);
    let mulde = stoff_naepfe(krumm, 0.17, o.punkt);
    let alt = smoothstep(0.15, 0.6, o.alter + 0.35 * grob);
    // Schwarz wird nur, was lange nass bleibt.
    let schwarz = smoothstep(-0.10, 0.25, grob + mix(-0.45, 0.10, smoothstep(0.5, 1.0, o.alter)));
    let kruste = mix(haut * 1.45, vec3f(0.050, 0.049, 0.046), 0.75 * schwarz);
    // Frischer Bruch ist creme, um alte Hohlraeume ocker.
    let frisch = mix(bruch, bruch * vec3f(0.92, 0.72, 0.50), 0.7 * smoothstep(0.05, 0.35, grob));
    var c = mix(frisch, kruste, alt) * (1.0 + 0.35 * grob);
    // Am Grund der Mulden sammelt sich Dunkles, Grate scheuern etwas heller.
    c *= mix(1.0, 0.62 + 1.25 * mulde, mix(0.35, 1.0, alt));
    let form = mix(0.35, 1.0, alt);
    var h = form * 0.034 * mulde + 0.004 * grob;
    let nah = stoff_nah(o.punkt);
    if nah > 0.0 {
        // Kleinere Naepfe nur stellenweise, Koerner, Gruben und Sprenkel aus einem Abruf.
        let klein = stoff_naepfe(krumm + 1.7, 0.042, o.punkt);
        // Loecher sitzen in Schwaermen, am Rand laufen sie flach aus.
        let loch = stoff_deckung(stoff_lagen(krumm + 6.0, vec3f(0.048), 3, o.punkt), 0.36 - 0.35 * grob, 0.09);
        const KORN = 0.0100;
        let an = vec3f(stoff_sichtbar(KORN, o.punkt), stoff_sichtbar(0.5 * KORN, o.punkt), stoff_sichtbar(0.25 * KORN, o.punkt));
        let korn = stoff_abruf(ort / KORN + 4.0, o.punkt / KORN);
        let sand = 0.5 * an.x * korn.r + 0.8 * an.y * korn.g + 0.8 * an.z * korn.b;
        let grube = an.x * smoothstep(0.16, 0.02, korn.a);
        // Schalen und Seepocken, weiss und einzeln.
        let sprenkel = an.x * alt * smoothstep(0.30, 0.36, korn.r + 0.35 * korn.g + 0.25 * grob);
        let stellen = smoothstep(-0.15, 0.20, grob);
        c *= (1.0 + nah * (0.70 * sand + 0.9 * stellen * (klein - 0.24))) * (1.0 - 0.28 * nah * grube) * (1.0 - mix(0.42, 0.60, alt) * nah * loch);
        c = mix(c, vec3f(0.55, 0.53, 0.48), 0.75 * nah * sprenkel);
        h += nah * form * (0.0085 * stellen * klein + 0.0018 * sand - 0.0011 * grube - 0.0090 * loch * stoff_sichtbar(0.018, o.punkt) + 0.0008 * sprenkel);
        // Kelche alter Koloniestuecke im frischen Bruch, nur in Flecken.
        let kelch_an = (1.0 - alt) * stoff_sichtbar(0.005, o.punkt) * smoothstep(0.0, 0.10, grob);
        if kelch_an > 0.0 {
            let z = stoff_zellen(ort / 0.0055, 41);
            let ring = kelch_an * smoothstep(0.22, 0.32, z.mitte) * (1.0 - smoothstep(0.38, 0.46, z.mitte));
            c *= 1.0 + 0.15 * ring;
            h += 0.0005 * ring;
        }
    }
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0040 * form, 0.030, nah));
}

// Stricklava, x zeigt in Fliessrichtung. Die Decke besteht aus Lappen, ein Teil
// davon ist glatt. Wo ein Lappen gestaut wurde, liegt die Haut in schmalen Wuelsten,
// die Mitte floss schneller, darum zeigen die Boegen stromab. Poren und Faeden sind
// laengs der Wuelste gerissen. Teuer, nur fuer kleine Flaechen, siehe
// docs/Schnittstellen.md.
fn stoff_stricklava(o: StoffOrt, frisch: vec3f, matt: vec3f, rauheit: f32) -> StoffFlaeche {
    let nah = stoff_nah(o.punkt);
    if nah <= 0.0 { return stoff_stricklava_fern(o, frisch, matt, rauheit); }
    // Drei Bereiche: Oberflaeche, Wuelste, Lappen. Je einer genuegt ausser im Uebergang.
    let dicht = 1.0 - smoothstep(0.0015, 0.0030, o.punkt);
    if dicht >= 1.0 { return stoff_stricklava_haut(o, frisch, matt, rauheit); }
    var f = stoff_stricklava_nah(o, frisch, matt, rauheit);
    if dicht > 0.0 { f = stoff_mischen(f, stoff_stricklava_haut(o, frisch, matt, rauheit), dicht); }
    if nah >= 1.0 { return f; }
    return stoff_mischen(stoff_stricklava_fern(o, frisch, matt, rauheit), f, nah);
}
// Fern bleiben die Lappen mit ihren Naehten, ohne Wuelste.
fn stoff_stricklava_fern(o: StoffOrt, frisch: vec3f, matt: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 29.0, o.saat * 11.0, 0.0);
    let gross = stoff_lagen(ort + 21.0, vec3f(0.90), 3, o.punkt).wert;
    const LAPPEN = vec3f(1.05, 0.62, 0.62);
    let an = stoff_sichtbar(0.31, o.punkt);
    var h = 0.012 * gross;
    var ton = 1.0;
    if an > 0.0 {
        let z = stoff_zellen((ort + 0.10 * stoff_schub(ort / 0.42, o.punkt / 0.42)) / LAPPEN, 46);
        let rand = z.rand / length(z.quer / LAPPEN);
        // Die Naehte klaffen verschieden weit, gestaute Lappen sind rau und dunkler.
        let klafft = smoothstep(-0.12, 0.25, gross + 0.25 * (z.wahl.y - 0.5));
        ton = mix(1.0, (0.80 + 0.4 * z.wahl.z) * (1.0 - 0.8 * stoff_linie(rand, 0.004 + 0.034 * klafft, o.punkt)), an);
        // Gestaute Lappen stehen hoeher.
        h += an * (0.020 + 0.030 * z.wahl.x) * smoothstep(0.0, 0.11 + 2.0 * o.punkt, rand);
    }
    let haut = 1.0 - smoothstep(0.0, 0.8, o.alter + 0.3 * gross);
    let rost = smoothstep(-0.20, 0.20, gross - mix(0.75, 0.10, o.alter));
    let c = mix(0.98 * mix(matt, frisch, haut) * (1.0 + 0.4 * gross) * ton, vec3f(0.16, 0.09, 0.05), 0.4 * rost);
    return StoffFlaeche(c, mix(max(rauheit, 0.8), rauheit, haut), h, 0.0, stoff_streu(0.008, 0.11, 0.0));
}
// Aus der Naehe: gerissene Poren, Faeden und raue Krume auf denselben Lappen.
fn stoff_stricklava_haut(o: StoffOrt, frisch: vec3f, matt: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 29.0, o.saat * 11.0, 0.0);
    let feld = stoff_abruf(ort / 0.90, o.punkt / 0.90).rgb;
    let krumm = ort + 0.10 * stoff_schub(ort / 0.42, o.punkt / 0.42) + 0.007 * stoff_schub(ort / 0.075, o.punkt / 0.075);
    const LAPPEN = vec3f(1.05, 0.62, 0.62);
    let z = stoff_zellen(krumm / LAPPEN, 46);
    // Ort im Lappen ab seiner Mitte in m, dazu der Abstand zum Rand.
    let im = -z.weg * LAPPEN;
    let rand = z.rand / length(z.quer / LAPPEN);
    let seite = length(im.yz);
    let stau = smoothstep(0.20, 0.35, z.wahl.x) * smoothstep(-0.45, 0.00, im.x + 0.5 * z.wahl.z - 0.2) * smoothstep(0.015, 0.08, rand);

    let wulst = mix(0.050, 0.105, z.wahl.y);
    let an = stoff_sichtbar(0.7 * wulst, o.punkt);
    let lauf = (im.x + 2.2 * seite * seite) / wulst + 1.4 * feld.g + 0.7 * feld.b;
    let t = stoff_teilung(lauf, i32(z.wahl.x * 4096.0), 47);
    let s = (lauf - t.y) / (t.z - t.y);
    let e = zufall3(vec3i(i32(t.x), i32(z.wahl.x * 4096.0), 48));
    let bauch = 2.0 * s - 1.0;
    let kuppe = mix(0.70, sqrt(max(1.0 - bauch * bauch, 0.0)), an);
    let tal = stau * (1.0 - smoothstep(0.0, 0.55, kuppe));

    // Faeden und Poren laufen laengs der Wuelste.
    let faden_r = stoff_lagen(krumm + 5.0, vec3f(0.0085, 0.060, 0.060), 3, o.punkt);
    let faden = faden_r.wert;
    let pore = stoff_deckung(stoff_lagen(krumm + 9.0, vec3f(0.013, 0.034, 0.034), 2, o.punkt), 0.29 - 0.2 * feld.b, 0.05);
    const KORN = 0.0090;
    let sicht = vec3f(stoff_sichtbar(KORN, o.punkt), stoff_sichtbar(0.5 * KORN, o.punkt), stoff_sichtbar(0.25 * KORN, o.punkt));
    let korn = dot(stoff_abruf(ort / KORN, o.punkt / KORN).rgb * sicht, vec3f(0.6, 0.6, 0.5));
    // Raue Krume von 1 bis 6 cm, sie traegt die Flaeche auf mittlere Entfernung.
    let krume_r = stoff_lagen(ort + 21.0, vec3f(0.060), 6, o.punkt);
    let krume = krume_r.wert;

    // Naehte klaffen verschieden weit, die Raender rollen hinein.
    let klafft = smoothstep(-0.12, 0.25, feld.r + 0.25 * (z.wahl.y - 0.5));
    let naht = stoff_linie(rand + 0.004 * korn, 0.0015 + 0.006 * klafft, o.punkt);
    let haut = 1.0 - smoothstep(0.0, 0.8, o.alter + 0.5 * feld.g);
    var c = mix(matt, frisch, haut) * (0.85 + 0.3 * z.wahl.z) * (1.0 + 0.35 * feld.g);
    c *= (1.0 + 0.55 * faden + 0.60 * korn * (1.0 - 0.6 * haut)) * (1.0 - 0.60 * pore) * (1.0 - 0.70 * tal) * (1.0 + 0.75 * krume * (1.0 - 0.7 * haut));
    // Dasselbe Rostfeld wie auf mittlere Entfernung, sonst wechselt die Farbe beim
    // Naeherkommen. Die Krume franst nur den Rand aus.
    let feld_rost = stoff_lagen(ort + 21.0, vec3f(0.45), 5, o.punkt);
    let rost = stoff_deckung(StoffRausch(feld_rost.wert + 0.25 * krume, feld_rost.fehlt, 0.0), mix(0.75, 0.10, o.alter), 0.12);
    c = mix(c, vec3f(0.165, 0.089, 0.047) * (1.0 + 0.8 * korn + 0.5 * krume), 0.6 * rost);
    // Die duenne Glashaut schillert blaeulich, wo sie noch haftet.
    c = mix(c, c * vec3f(0.80, 0.98, 1.30), 0.7 * haut) * (1.0 - 0.85 * naht);
    let h = stau * (0.008 + 0.018 * e.x) * kuppe + (0.012 + 0.026 * klafft) * smoothstep(0.0, 0.11, rand) + 0.010 * feld.r + 0.0065 * krume_r.glatt * (1.0 - 0.8 * haut)
        + 0.0028 * faden_r.glatt * (1.0 - 0.5 * haut) + 0.0012 * korn * stoff_formsichtbar(0.5 * KORN, o.punkt) * (1.0 - 0.8 * haut) - 0.0050 * pore * stoff_formsichtbar(0.013, o.punkt);
    stoff_rille(min(s, 1.0 - s) * (t.z - t.y) * wulst, 0.0045, 0.012 * stau * an, 0.6, 0.0, o.punkt);
    let rau = mix(mix(max(rauheit, 0.8), rauheit, haut), 0.9, max(pore, 0.5 * tal));
    return StoffFlaeche(c, rau, h, 0.0, stoff_streu(0.0100 * stau, wulst, an));
}

// Auf mittlere Entfernung tragen Boegen und Wuelste das Bild.
fn stoff_stricklava_nah(o: StoffOrt, frisch: vec3f, matt: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + vec3f(o.saat * 29.0, o.saat * 11.0, 0.0);
    let gross = stoff_wert(ort / vec3f(0.9, 1.3, 1.3) + 2.0, o.punkt / 0.9);
    let krumm = ort + 0.10 * stoff_schub(ort / 0.42, o.punkt / 0.42) + 0.022 * stoff_schub(ort / 0.11, o.punkt / 0.11);
    const LAPPEN = vec3f(1.05, 0.62, 0.62);
    let z = stoff_zellen(krumm / LAPPEN, 46);
    // Ort im Lappen ab seiner Mitte in m, dazu der Abstand zum Rand.
    let im = -z.weg * LAPPEN;
    let rand = z.rand / length(z.quer / LAPPEN);
    let seite = length(im.yz);
    let lang = mix(0.075, 0.150, z.wahl.y);
    let an = stoff_sichtbar(lang, o.punkt);
    // Stau: die Haelfte der Lappen, vorn mehr als hinten.
    let stau = smoothstep(0.25, 0.40, z.wahl.x) * smoothstep(-0.45, 0.00, im.x + 0.5 * z.wahl.z - 0.2)
        * smoothstep(0.02, 0.10, rand);
    let lauf = (im.x + 2.2 * seite * seite) / lang + 0.55 * stoff_wert(ort / vec3f(0.28, 0.16, 0.16) + 5.0, o.punkt / 0.16)
        + 0.16 * stoff_wert(ort / 0.05, o.punkt / 0.05);
    let nr = i32(floor(lauf));
    let eigen = 0.45 + 0.55 * zufall3(vec3i(nr, i32(z.wahl.x * 4096.0), 47)).x;
    // Runde Kuppen und enge Taeler, 0,53 ist das Mittel. Auf jedem Wulst sitzen
    // schmale Falten der ersten, duenneren Haut.
    let kuppe = mix(0.53, eigen * pow(abs(sin(3.141593 * lauf)) + 1e-4, 0.55), an);
    let zweite = mix(0.73, pow(abs(sin(3.141593 * (4.0 * lauf + 1.2 * stoff_wert(ort / 0.06, o.punkt / 0.06)))) + 1e-4, 0.6),
        stoff_sichtbar(0.25 * lang, o.punkt));
    // Zoepfe: Straenge laufen schraeg ueber den Wulst. Dazu Ziehstreifen.
    let dreh = select(-1.0, 1.0, zufall3(vec3i(nr, 5, 48)).y > 0.5);
    let q = krumm.y + krumm.z;
    let strang = stoff_rausch(vec3f(ort.x + dreh * 0.8 * q, ort.yz * 0.25), vec3f(0.026), o.punkt).wert;
    // Die Ziehstreifen laufen quer zu den Wuelsten und biegen sich mit ihnen: Auf
    // einer Stromlinie bleibt der Abstand von der Lappenmitte mal exp(-4,4 x)
    // gleich. Auf den Kuppen sind sie am tiefsten.
    let strom = im.yz * exp(-4.4 * clamp(im.x, -0.25, 0.25)) + 9.0 * z.wahl.xy + 0.010 * stoff_schub(ort / vec3f(0.30, 0.08, 0.08), o.punkt / 0.08).yz;
    let zug = stoff_lagen(vec3f(ort.x, strom), vec3f(0.14, 0.0095, 0.0095), 3, o.punkt);
    let gezogen = mix(0.16, 1.3 * kuppe + 0.2, stau) * smoothstep(-0.35, 0.10, stoff_wert(ort / 0.20 + 15.0, o.punkt / 0.2));
    let krume_r = stoff_lagen(ort + 11.0, vec3f(0.030), 5, o.punkt);
    let krume = krume_r.wert;
    let blase = stoff_deckung(stoff_rausch(ort + 5.0, vec3f(0.009), o.punkt), 0.40, 0.09) * smoothstep(0.0, 0.25, gross);
    // Spalt zwischen den Lappen, die Raender rollen hinein.
    let rolle = smoothstep(0.0, 0.11, rand);
    // Viele Lappen sind verschweisst, dort bleibt nur eine flache Naht.
    let klafft = smoothstep(-0.05, 0.22, stoff_wert(ort / 0.50 + 9.0, o.punkt / 0.5));
    let zacken = rand + 0.006 * krume;
    let spalt = klafft * (1.0 - smoothstep(0.0, 0.004 + 0.014 * klafft + o.punkt, zacken));
    // Die Glashaut blaettert in Schuppen ab.
    let haut = 1.0 - smoothstep(0.1, 0.7, o.alter + 0.9 * stoff_lagen(ort, vec3f(0.035), 3, o.punkt).wert);
    let rost = stoff_deckung(stoff_lagen(ort + 21.0, vec3f(0.45), 5, o.punkt), mix(0.75, 0.10, o.alter), 0.12);
    var c = mix(matt, frisch, haut) * (1.0 + 0.55 * gezogen * zug.wert + 0.25 * strang + 0.6 * krume) * (0.85 + 0.3 * z.wahl.z);
    c = mix(c, vec3f(0.16, 0.09, 0.05) * (1.0 + 0.8 * krume), 0.6 * rost);
    c *= mix(1.0, 0.58 + 0.80 * kuppe, stau) * (1.0 - 0.6 * blase * (1.0 - 0.6 * haut)) * (1.0 - 0.8 * spalt);
    let h = stau * (0.034 * kuppe + 0.0035 * zweite * kuppe + 0.006 * strang) + mix(0.008, 0.040, klafft) * rolle + 0.012 * gross
        + 0.0024 * gezogen * zug.wert + 0.0030 * (1.0 - 0.8 * haut) * krume_r.glatt - 0.002 * blase * (1.0 - haut);
    let streu = stoff_streu(0.012 * stau, lang, an) + stoff_streu(0.0012, 0.0085, stoff_sichtbar(0.0085, o.punkt));
    return StoffFlaeche(c, mix(max(rauheit, 0.8), rauheit, haut), h, 0.0, streu);
}

// --- Zerbrochenes Gestein --------------------------------------------------------

// Ort und Standort auf einer Bruchflaeche: `bruch` 0 ist alte Haut, 1 frisch. Frische
// Flaechen sind unverwittert und tragen keinen Bewuchs.
fn stoff_bruchort(o: StoffOrt, bruch: f32) -> StoffOrt { var t = o; t.alter = o.alter * (1.0 - bruch); return t; }
fn stoff_bruchstandort(s: StoffStandort, bruch: f32) -> StoffStandort { var t = s; t.alter = s.alter * (1.0 - bruch); return t; }

// Zerstossenes Gestein mit Deckung `da`. Mehl streut stark: Auch schwarzer Stein wird
// mittelgrau, heller fast weiss.
fn stoff_mehl(f: StoffFlaeche, da: f32, rau: f32, nass: f32) -> StoffFlaeche {
    var g = f;
    // Mehl ist voller Poren, darum wird es nass viel dunkler als dichter Stein.
    let p = 0.60 * clamp(nass, 0.0, 1.0);
    let mehl = 0.26 + 0.62 * f.farbe;
    g.farbe = mix(f.farbe, (1.0 - p) * mehl / (1.0 - p * mehl) * (1.0 + 0.5 * rau), 0.85 * da);
    g.rauheit = mix(f.rauheit, 0.95, da);
    g.metall = f.metall * (1.0 - da);
    g.hoehe = f.hoehe + 0.0003 * da * rau;
    return g;
}

// Einzelner Schlag auf einer fertigen Flaeche. `weg` fuehrt vom Schlagpunkt zum
// Punkt, `radius` in m, beide im Raum des Steins. Aussen bleiben einzelne
// Splitterpunkte. Fuer jede Marke einmal aufrufen. Nach dem Bewuchs und vor
// `stoff_fertig`.
fn stoff_schlagmarke(f: StoffFlaeche, weg: vec3f, radius: f32, punkt: f32, nass: f32) -> StoffFlaeche {
    let d = length(weg) / max(radius, 1e-4);
    if radius <= 0.0 || d >= 2.0 { return f; }
    let korn = stoff_abruf(weg / 0.0045 + 3.0, punkt / 0.0045);
    let sicht = stoff_sichtbar(0.0045, punkt);
    let rau = sicht * (korn.r + 0.6 * korn.g);
    let kern = 1.0 - smoothstep(0.55, 1.15, d + 0.9 * rau);
    let splitter = sicht * smoothstep(0.18, 0.28, korn.r - 0.16 * d) * (1.0 - smoothstep(1.2, 2.0, d));
    var g = stoff_mehl(f, max(kern, 0.8 * splitter), rau, nass);
    // Tiefer als 2,5 mm muss die Geometrie tragen.
    g.hoehe -= min(0.10 * radius, 0.0025) * kern;
    return g;
}

// Viele alte Schlaege zusammen. `anteil` ist der Flaechenanteil, den sie bedecken.
// Kommt eine Marke mit Radius r auf einem Stein mit Oberflaeche A dazu, wird er
// anteil + (1 - anteil) * pi * r * r / A. So geht kein Schlag verloren, auch wenn er
// nicht mehr einzeln gespeichert ist. `ort` im Raum des Steins.
fn stoff_abnutzung(f: StoffFlaeche, ort: vec3f, anteil: f32, punkt: f32, nass: f32) -> StoffFlaeche {
    if anteil <= 0.0 { return f; }
    let feld = stoff_lagen(ort + 17.0, vec3f(0.013), 6, punkt);
    let da = max(stoff_deckung(feld, mix(0.50, -0.50, anteil), 0.05), smoothstep(0.9, 1.0, anteil)) * smoothstep(0.0, 0.02, anteil);
    // Alte Marken sind ausgewaschen, darum etwas blasser als ein frischer Schlag.
    return stoff_mehl(f, 0.75 * da, feld.wert, nass);
}

// --- Fundsteine zum Feuerschlagen ------------------------------------------------

// Jaspis und Feuerstein: wachsig matter Bruch in flachen Wellen. `innen` ist der
// Grundton, `haut` die matte Rinde. `band` 1 ist gelagert wie Jaspis: Lagen von
// Zentimetern bis unter einen Millimeter, versetzt an verheilten Rissen. Alter 0
// zeigt nur Bruch.
fn stoff_kiesel(o: StoffOrt, innen: vec3f, haut: vec3f, rauheit: f32, band: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 43.0;
    let schub = stoff_schub(ort / 0.070, o.punkt / 0.070);
    let riss_feld = stoff_lagen(ort + 0.004 * schub + 11.0, vec3f(0.075), 3, o.punkt);
    // Beidseits eines Risses liegen die Lagen verschieden hoch.
    let versatz = 0.006 * sign(riss_feld.wert) * band;
    let y = ort.y + versatz + 0.007 * schub.y;
    let gross = stoff_lagen(vec3f(0.12 * ort.x, y, 0.12 * ort.z), vec3f(0.030), 3, o.punkt).wert;
    let duenn = stoff_lagen(vec3f(0.05 * ort.x, y, 0.05 * ort.z) + 5.0, vec3f(0.0042), 5, o.punkt).wert;
    let wolke = stoff_lagen(ort + 0.008 * schub + 4.0, vec3f(0.034), 5, o.punkt).wert;
    let grob = stoff_lagen(ort + 7.0, vec3f(0.045), 5, o.punkt);
    let fein = stoff_lagen(ort + 3.0, vec3f(0.0032), 3, o.punkt).wert;
    let rinde = stoff_deckung(grob, mix(0.62, -0.62, smoothstep(0.05, 0.95, o.alter)), 0.03) * smoothstep(0.0, 0.05, o.alter);

    let lage = gross + 0.45 * duenn;
    var lagig = mix(innen, vec3f(0.30, 0.095, 0.030), smoothstep(-0.12, 0.00, lage));
    lagig = mix(lagig, vec3f(0.36, 0.17, 0.045), smoothstep(0.04, 0.12, lage));
    lagig = mix(lagig, vec3f(0.24, 0.23, 0.20), smoothstep(0.24, 0.30, lage));
    let wolkig = mix(innen, mix(innen, haut, 0.40), smoothstep(0.06, 0.34, wolke));
    // Verheilte Risse tragen Quarz, dunkle Punkte sind Erz.
    let ader = stoff_spalt(riss_feld, 0.019, 0.003, o.punkt) * band;
    let erz = stoff_deckung(stoff_rausch(ort + 15.0, vec3f(0.00055), o.punkt), 0.50 - 0.20 * band * smoothstep(0.10, 0.22, duenn), 0.05);
    var kern = mix(wolkig, lagig, band) * (1.0 + 0.30 * wolke + 0.55 * mix(fein, duenn, 0.8 * band));
    kern = mix(kern, vec3f(0.34, 0.31, 0.27), 0.35 * ader);
    kern *= 1.0 - 0.85 * erz;
    let c = mix(kern, haut * (1.0 + 0.5 * fein + 0.5 * grob.wert), rinde);
    // Fast eben mit wenigen flachen Schalen. Das Korn ist zu fein fuer ein Relief.
    let welle = abs(stoff_lagen(ort + 0.010 * schub + 21.0, vec3f(0.060), 2, o.punkt).wert);
    let bruch = 0.0050 * sqrt(welle * welle + 0.0016) + 0.00006 * fein;
    let h = mix(bruch, 0.0028 + 0.00045 * fein + 0.0012 * grob.wert, rinde);
    return StoffFlaeche(c, mix(rauheit, 0.88, rinde), h, 0.0, 0.0);
}

// Pyrit in Knollen: aussen rostbraun, im frischen Bruch koernig messinggelb mit
// Metallglanz. Einzelne Kristallflaechen blitzen, wenige tragen feine Streifen.
fn stoff_pyrit(o: StoffOrt, glanz: vec3f, rost: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 47.0;
    let grob = stoff_lagen(ort + 7.0, vec3f(0.030), 5, o.punkt);
    let fein_r = stoff_lagen(ort + 3.0, vec3f(0.0042), 4, o.punkt);
    let fein = fein_r.wert;
    const KRISTALL = 0.0046;
    let an = stoff_sichtbar(KRISTALL, o.punkt);
    var blank = 0.25;
    var ton = 0.5;
    var h = 0.0010 * grob.glatt + 0.0011 * fein_r.glatt;
    if an > 0.0 {
        let z = stoff_zellen(ort / KRISTALL + 0.45 * stoff_schub(ort / 0.006, o.punkt / 0.006), 133);
        // Rund ein Viertel sind glatte Flaechen, der Rest ist koerniger Bruch.
        let flaeche = step(0.74, z.wahl.z) * smoothstep(0.02, 0.10, z.rand);
        blank = mix(blank, flaeche, an);
        ton = mix(ton, z.wahl.x, an);
        let richtung = select(vec3f(0.8, 0.6, 0.0), vec3f(0.0, 0.6, 0.8), z.wahl.y > 0.5);
        h = mix(h, h * 0.25 + dot(z.weg, z.wahl - 0.5) * 0.0020
            + 0.000003 * stoff_sichtbar(0.0007, o.punkt) * sin(dot(ort, richtung) * 8976.0), an * flaeche);
    }
    let da = stoff_deckung(StoffRausch(grob.wert - 0.20 * fein, grob.fehlt, 0.0), mix(0.62, -0.62, smoothstep(0.05, 0.90, o.alter)), 0.06) * smoothstep(0.0, 0.05, o.alter);
    // Neben dem Rost laeuft das Metall dunkel an.
    let matt = clamp(1.6 * da + 0.5 * o.alter, 0.0, 1.0);
    let metall = glanz * (0.55 + 0.35 * ton + 0.35 * blank) * (1.0 + 0.9 * fein) * mix(1.0, 0.55, matt);
    let braun = pow(max(rost * (1.0 + 0.9 * fein + 0.8 * grob.wert), vec3f(1e-5)), vec3f(1.0 + STOFF_ROST_NASS * o.nass));
    // Unter der Rostrinde verschwinden die Kristallkanten.
    h = mix(h, 0.0012 * grob.wert + 0.0009 * fein + 0.0003, da);
    return StoffFlaeche(mix(metall, braun, da), mix(mix(rauheit + 0.18, rauheit - 0.05, blank) + 0.15 * matt, 0.92, da), h, 1.0 - da, stoff_streu(0.0008, KRISTALL, an));
}

// Halbkugel im Anschnitt: 1 am Grund, 0 am Rand.
fn stoff_blase(abstand: f32, radius: f32) -> f32 {
    let t = abstand / max(radius, 1e-3);
    return sqrt(max(1.0 - t * t, 0.0)) * smoothstep(0.0, 0.05, radius);
}

// Blasiger Basalt: Hohlraeume in zwei Groessen, die groesseren in Schwaermen.
fn stoff_blasenstein(o: StoffOrt, bruch: vec3f, rinde: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 31.0;
    let schwarm = stoff_rausch(ort, vec3f(0.25), o.punkt).wert;
    let an_gross = stoff_sichtbar(0.013, o.punkt);
    let an_klein = stoff_sichtbar(0.0045, o.punkt);
    // Mittlere Anteile, sobald die Blasen zu klein fuers Bild sind. Aus den
    // Halbmessern unten gerechnet, ohne Ueberdeckung.
    var gross = 0.06;
    var klein = 0.04;
    if an_gross > 0.0 {
        let z = stoff_zellen(ort / vec3f(0.020, 0.013, 0.013), 51);
        let r = (0.12 + 0.50 * z.wahl.x * z.wahl.x) * smoothstep(-0.30, 0.30, schwarm + 0.3 * z.wahl.z - 0.15);
        gross = mix(gross, stoff_blase(z.mitte, r), an_gross);
    }
    if an_klein > 0.0 {
        let z = stoff_zellen(ort / 0.0045, 52);
        klein = mix(klein, stoff_blase(z.mitte, 0.38 * z.wahl.y), an_klein);
    }
    let fein_r = stoff_rausch(ort, vec3f(0.0016), o.punkt);
    let fein = fein_r.wert;
    let fleck = stoff_lagen(ort + 8.0, vec3f(0.09), 2, o.punkt).wert;
    let loch = max(gross, 0.8 * klein);
    var c = mix(bruch, rinde, smoothstep(0.1, 0.8, o.alter + 0.8 * fleck)) * (1.0 + 0.4 * fein);
    let rau_r = stoff_lagen(ort + 3.0, vec3f(0.011), 4, o.punkt);
    let rau = rau_r.wert;
    c *= (1.0 - 0.75 * loch) * (1.0 + 0.5 * rau);
    let h = -0.0045 * gross * stoff_formsichtbar(0.013, o.punkt) - 0.0011 * klein * stoff_formsichtbar(0.0045, o.punkt) + 0.0002 * fein_r.glatt + 0.0016 * rau_r.glatt;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0012, 0.013, an_gross) + stoff_streu(0.0004, 0.0045, an_klein));
}
