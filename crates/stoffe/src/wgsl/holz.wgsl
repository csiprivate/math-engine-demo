
// --- Holz ---------------------------------------------------------------------
// Stammkoordinaten: x entlang der Achse nach oben, Mark bei y = z = 0. Dasselbe
// Feld liefert Flader im Brett, Ringe am Hirnholz und Aeste. Alle Beiwerte ohne
// andere Angabe geschaetzt, siehe hoelzer.md Abschnitt 3 und 4.

struct StoffHolzart {
    // Farbfaktor des Spaetholzes.
    spaet: vec3f,
    // Ringbreite am Mark und aussen in m, dazwischen Abklingen in Jahren.
    ring_innen: f32,
    ring_aussen: f32,
    jahre: f32,
    // Anteil des Spaetholzes am Ring und Breite des Uebergangs dorthin.
    spaet_anteil: f32,
    weich: f32,
    // Porenrillen im Fruehholz und breite Holzstrahlen, 0..1.
    poren: f32,
    strahlen: f32,
    // Aeste je Hoehe, Abstand der Hoehen in m, Anteil besetzter Plaetze.
    quirl: f32,
    ast_abstand: f32,
    ast_anteil: f32,
    // Halbmesser des Kerns in m. Dort gilt der Zweitton, 0: Zweitton als Flecken.
    kern: f32,
    // 1 vergraut erst mit dem Alter, 0 ist schon grau.
    frisch: f32,
}

const STOFF_EICHE = StoffHolzart(vec3f(0.80, 0.75, 0.68), 0.0030, 0.0015, 40.0, 0.60, 0.25, 1.0, 1.0, 1.0, 0.8, 0.6, 0.0, 1.0);
const STOFF_KIEFER = StoffHolzart(vec3f(0.55, 0.42, 0.32), 0.0040, 0.0012, 25.0, 0.30, 0.35, 0.0, 0.0, 4.0, 0.4, 0.7, 0.10, 1.0);
const STOFF_TROPENHOLZ = StoffHolzart(vec3f(0.90, 0.88, 0.85), 0.0060, 0.0030, 40.0, 0.50, 0.45, 0.6, 0.1, 1.0, 1.2, 0.3, 0.0, 1.0);
// Dieselben Baeume nach Jahren in Sonne und Regen: Ringe ohne Braun.
const STOFF_GRAUHOLZ = StoffHolzart(vec3f(0.74, 0.72, 0.69), 0.0040, 0.0012, 25.0, 0.30, 0.35, 0.0, 0.0, 4.0, 0.4, 0.7, 0.0, 0.0);
const STOFF_TREIBHOLZ = StoffHolzart(vec3f(0.84, 0.82, 0.78), 0.0060, 0.0030, 40.0, 0.50, 0.45, 0.6, 0.1, 1.0, 1.2, 0.3, 0.0, 0.0);

// Abstand vom Mark im Jahr n.
fn stoff_ring_radius(a: StoffHolzart, n: f32) -> f32 {
    return a.ring_aussen * n + (a.ring_innen - a.ring_aussen) * a.jahre * (1.0 - exp(-n / a.jahre));
}
fn stoff_ring_breite(a: StoffHolzart, n: f32) -> f32 {
    return a.ring_aussen + (a.ring_innen - a.ring_aussen) * exp(-n / a.jahre);
}
// Umkehrung mit Newton. Die Kurve ist gewoelbt, der Start liegt immer links der
// Loesung, darum laeuft sie ohne Ueberschwingen hin.
fn stoff_ring_jahr(a: StoffHolzart, r: f32) -> f32 {
    var n = r / a.ring_innen;
    for (var i = 0; i < 3; i++) {
        n += (r - stoff_ring_radius(a, n)) / stoff_ring_breite(a, n);
    }
    return max(n, 0.0);
}

struct StoffAst {
    // Abstand zur Astachse und Halbmesser des Astes in m, 0 ohne Ast.
    abstand: f32,
    radius: f32,
    // 1 hinter dem Jahr, in dem der Ast abstarb.
    tot: f32,
}

// Naechster Ast. Aeste steigen vom Mark schraeg nach oben und werden nach aussen
// dicker, bis sie absterben.
fn stoff_ast(a: StoffHolzart, p: vec3f, r: f32, saat: i32) -> StoffAst {
    const STEIGT = 0.47;
    let x = (p.x - STEIGT * r) / a.ast_abstand;
    let nr = i32(floor(x));
    let h = zufall3(vec3i(nr, saat, 5));
    let winkel = atan2(p.z, p.y) + 2.399963 * f32(nr) + 1.5 * h.x;
    let teil = 6.283185 / a.quirl;
    let k = round(winkel / teil);
    // Der Zufall je Ast braucht dieselbe Nummer auf beiden Seiten von +-pi.
    let q = i32(k) - i32(floor(k / a.quirl)) * i32(a.quirl);
    let eigen = zufall3(vec3i(nr * 8 + q, saat, 6));
    if eigen.x > a.ast_anteil { return StoffAst(1.0, 0.0, 0.0); }
    let quer = 2.0 * r * sin(0.5 * (winkel - k * teil));
    let hoch = (x - f32(nr) - 0.35 - 0.3 * h.y) * a.ast_abstand * 0.905;
    let tot_ab = 0.02 + 0.12 * eigen.y;
    let radius = 0.20 * (0.4 + 0.6 * eigen.z) * min(r, tot_ab);
    return StoffAst(length(vec2f(quer, hoch)), radius, smoothstep(tot_ab, tot_ab + 0.006, r));
}

// Weiches Minimum, `weich` 0 schneidet hart.
fn stoff_min(a: f32, b: f32, weich: f32) -> f32 {
    let h = max(weich - abs(a - b), 0.0);
    return min(a, b) - 0.25 * h * h / max(weich, 1e-6);
}

fn stoff_holz(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32, a: StoffHolzart) -> StoffFlaeche {
    let nah = stoff_nah(o.punkt);
    if nah <= 0.0 { return stoff_holz_fern(o, farbe, zweit, rauheit, a); }
    let f = stoff_holz_nah(o, farbe, zweit, rauheit, a);
    if nah >= 1.0 { return f; }
    return stoff_mischen(stoff_holz_fern(o, farbe, zweit, rauheit, a), f, nah);
}
// Mittel ueber Jahre, Fasern und Poren. Es bleiben Kern, Hirnholz und Grau.
fn stoff_holz_fern(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32, a: StoffHolzart) -> StoffFlaeche {
    let r0 = max(length(o.p.yz), 1e-4);
    var wo = 0.0;
    if a.kern > 0.0 {
        let b = 0.012 + 0.5 * o.punkt;
        wo = 1.0 - smoothstep(a.kern - b, a.kern + b, r0);
    } else {
        // Beide Lagen des Streifenfelds sind hier weggefiltert.
        let streuung = STOFF_STREUUNG * STOFF_STREUUNG * 1.25;
        wo = 0.7 * stoff_deckung(StoffRausch(0.0, streuung, 0.0), mix(0.25, 0.0, o.alter), 0.15);
    }
    let hirn = smoothstep(0.3, 0.8, abs(o.n.x));
    var c = mix(farbe, zweit, wo) * mix(vec3f(1.0), a.spaet, max(a.spaet_anteil - 0.25, 0.0));
    c *= mix(vec3f(1.0), vec3f(0.56, 0.45, 0.35), min(0.06 * a.poren, 1.0));
    let ort = o.p + vec3f(o.saat * 61.0, 0.0, 0.0);
    let wetter = mix(max(o.alter, 0.7), o.alter, a.frisch);
    let grau = a.frisch * smoothstep(0.25, 0.8, o.alter + 0.35 * stoff_lagen(ort + 17.0, vec3f(1.4, 0.09, 0.09), 3, o.punkt).wert);
    let hell = dot(c / max(farbe, vec3f(0.01)), vec3f(0.333));
    c *= mix(vec3f(1.0), vec3f(1.05, 0.85, 0.65), a.frisch * smoothstep(0.0, 0.3, o.alter) * (1.0 - grau));
    c = mix(c, vec3f(0.26, 0.245, 0.225) * mix(1.0, hell, 0.7), 0.92 * grau) * mix(1.0, 0.68, hirn);
    let breite = min(stoff_ring_breite(a, stoff_ring_jahr(a, r0)), 0.0030);
    return StoffFlaeche(c, mix(rauheit, 0.92, max(hirn, 0.8 * grau)), 0.0, 0.0, stoff_streu(0.00012, 0.0011, 0.0) + stoff_streu(0.06 * breite * wetter, breite, 0.0));
}
fn stoff_holz_nah(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32, a: StoffHolzart) -> StoffFlaeche {
    let saat = i32(o.saat * 4096.0);
    let ort = o.p + vec3f(o.saat * 61.0, 0.0, 0.0);
    // Das Mark laeuft nicht ganz gerade und geht bei x = 0 durch y = z = 0. Der
    // Stamm ist nicht ganz rund.
    let lauf = vec3f(0.0, o.saat * 40.0, 1.5);
    let quer = o.p.yz + 0.03 * (stoff_schub(lauf + vec3f(ort.x / 3.0, 0.0, 0.0), o.punkt / 3.0).xy
        - stoff_schub(lauf + vec3f(o.saat * 61.0 / 3.0, 0.0, 0.0), o.punkt / 3.0).xy)
        // Kleine Kruemmungen legen im Brett die Boegen der Jahre frei.
        + 0.005 * (stoff_schub(lauf + 7.0 + vec3f(ort.x / 0.85, 0.0, 0.0), 0.0).xy
        - stoff_schub(lauf + 7.0 + vec3f(o.saat * 61.0 / 0.85, 0.0, 0.0), 0.0).xy);
    let r0 = max(length(quer), 1e-4);
    let er = quer / r0;
    let wuchs = stoff_rausch(vec3f(ort.x, er * 0.05 + o.saat * 9.0), vec3f(0.6, 0.05, 0.05), 0.0).wert;
    let stamm = r0 * (1.0 + 0.10 * wuchs);

    // Jahr der Entstehung: das fruehere von Stamm und Ast. Die Ringe beulen sich
    // um den Ast nach aussen, in ihm liegen eigene, viel engere Ringe. Um tote
    // Aeste waechst der Stamm ohne Verbindung herum.
    let ast = stoff_ast(a, vec3f(ort.x, quer), r0, saat);
    var r = stamm;
    var enger = 1.0;
    if ast.radius > 0.0 {
        const AM_RAND = 0.553;
        let t = ast.abstand / (1.3 * ast.radius);
        let beule = 0.8 * ast.radius * (1.0 - 0.6 * ast.tot);
        let rand = stamm - beule * AM_RAND;
        r = stoff_min(stamm - beule * exp(-t * t), rand * ast.abstand / ast.radius, 0.004 * (1.0 - ast.tot));
        r = max(r, 1e-4);
        if ast.abstand < ast.radius { enger = max(rand / ast.radius, 1.0); }
    }

    // Lage im Jahr. Die Schwankung verschiebt Grenzen, ohne sie zu tauschen.
    let glatt = stoff_ring_jahr(a, r);
    let n = glatt + 0.8 * stoff_wert(vec3f(glatt * 0.37, o.saat * 17.0, 3.5), 0.0);
    let f = fract(n);
    let breite = stoff_ring_breite(a, glatt) / enger;
    // Im liegenden Schnitt sind dieselben Ringe viel breiter als im stehenden.
    let schief = select(max(length(o.n - vec3f(0.0, er) * dot(o.n.yz, er)), 0.05), 1.0, enger > 1.0);
    // Unter vier Bildpunkten je Jahr entstuenden Treppen und Moire.
    let ring_an = stoff_sichtbar(0.55 * breite, o.punkt * schief);
    let kante = clamp(1.6 * o.punkt * schief / breite, 0.05, 0.5);
    let beginn = 1.0 - a.spaet_anteil;
    let halb = 0.5 * a.weich;
    let spaet_hier = smoothstep(beginn - halb, beginn + halb, f) * (1.0 - smoothstep(1.0 - kante, 1.0, f));
    let spaet = mix(a.spaet_anteil - 0.5 * kante, spaet_hier, ring_an);

    // Fasern und Poren, lang in der Achse. Am Hirnholz werden daraus Punkte.
    let hirn = smoothstep(0.3, 0.8, abs(o.n.x));
    // Sie folgen den Boegen des Stamms.
    let mit = vec3f(ort.x, er * stamm);
    let faser = stoff_rausch(mit, vec3f(0.05, 0.0011, 0.0011), o.punkt);
    // Jahre unterscheiden sich im Ton, darum folgen auch breite Streifen den Ringen.
    // Neun und gut zwei Jahre breit, beides aus einem Abruf.
    var jahre = 0.0;
    let jahre_eng = o.punkt * schief / (9.0 * breite);
    if jahre_eng < 0.5 {
        let zwei = stoff_abruf(vec3f(glatt / 9.0, o.saat * 5.0, 9.5), jahre_eng).rb;
        jahre = dot(zwei, 1.0 - smoothstep(vec2f(0.2), vec2f(0.5), jahre_eng * vec2f(1.0, 4.0)));
    }
    let maser = stoff_rausch(mit + 7.0, vec3f(0.09, 0.0026, 0.0026), o.punkt).wert
        + 0.7 * stoff_rausch(ort + 9.0, vec3f(0.30, 0.0080, 0.0080), o.punkt).wert * (1.0 - hirn);
    // Weite Poren stehen in Reihen am Anfang des Jahrs, im Laengsschnitt sind sie
    // dunkle Rillen von 5 bis 15 mm. Im Spaetholz bleiben wenige feine.
    let reihe = mix(0.36, smoothstep(0.0, kante, f) * (1.0 - smoothstep(0.16, 0.40, f)), ring_an);
    var pore = 0.0;
    if a.poren > 0.0 {
        let porenort = mit + 3.0 + vec3f(0.0, 0.0010 * maser * er);
        let porenfeld = stoff_rausch(porenort, vec3f(0.0080, 0.0007, 0.0007), o.punkt);
        pore = a.poren * max(reihe * (0.45 + 1.4 * abs(faser.wert)) * stoff_deckung(porenfeld, 0.08, 0.10), 0.35 * stoff_deckung(porenfeld, 0.34, 0.05));
    }

    // Breite Strahlen: duenne Linsen in radialen Ebenen. Im Spiegelschnitt
    // werden sie zu hellen Flecken, sonst sind es Striche.
    var spiegel = 0.0;
    // Nur knapp neben der radialen Ebene, sonst sind die Strahlen zu duenn.
    let radial = smoothstep(0.94, 0.985, abs(dot(o.n.yz, vec2f(-er.y, er.x))));
    if a.strahlen * radial > 0.0 {
        let feld = exp2(round(log2(r0 / 0.004)));
        let anteil = max(length(o.n - vec3f(0.0, -er.y, er.x) * dot(o.n.yz, vec2f(-er.y, er.x))), 0.15);
        let s = stoff_rausch(vec3f(ort.x / 0.02, er * feld), vec3f(1.0), o.punkt * anteil / 0.004);
        spiegel = a.strahlen * radial * stoff_sichtbar(0.010, o.punkt) * stoff_deckung(s, 0.24, 0.05) * smoothstep(0.004, 0.010, r0);
    }

    // Trockenrisse: Nullstellen eines Felds, das nur vom Winkel und langsam von
    // der Hoehe abhaengt. Wert durch Gefaelle ergibt den Abstand in m.
    var riss = 0.0;
    var riss_tief = 0.0;
    if o.alter > 0.05 && r0 > 0.01 {
        // Zuerst, wo ueberhaupt ein Riss offen ist: Das Feld dahinter ist teuer.
        let laenge = smoothstep(0.02, 0.25, stoff_wert(vec3f(ort.x / 0.5, er * 1.1 + 31.0), o.punkt / 0.5));
        if laenge > 0.0 {
        let v = rauschen3(vec3f(ort.x / 6.0, er * 2.2 + o.saat * 23.0) + 11.0);
        let tangential = abs(dot(v.yz, vec2f(-er.y, er.x))) * 2.2 / r0;
        let weit = 0.0018 * o.alter * laenge * smoothstep(0.01, 0.06, r0);
        riss = stoff_linie(abs(v.w) / max(tangential, 0.5), 0.5 * weit, o.punkt);
        // Schmaler als drei Bildpunkte wuerde die Stufe zu Strichen zerfallen.
        riss_tief = riss * smoothstep(3.0, 8.0, weit / o.punkt);
        }
    }

    // Zweitton: Kern mit Grenze zum Splint, sonst Streifen, die mit dem Alter
    // zunehmen.
    var wo = 0.0;
    if a.kern > 0.0 {
        // Der Kern reicht je Jahr verschieden weit und laeuft in Streifen aus.
        let b = 0.012 + 0.5 * o.punkt;
        wo = 1.0 - smoothstep(a.kern - b, a.kern + b, stamm + 0.014 * stoff_lagen(ort + 25.0, vec3f(0.45, 0.022, 0.022), 3, o.punkt).wert);
    } else {
        wo = 0.7 * stoff_deckung(stoff_lagen(ort + 5.0, vec3f(0.5, 0.045, 0.045), 2, o.punkt), mix(0.25, 0.0, o.alter), 0.15);
    }
    let grund = mix(farbe, zweit, wo);
    var c = grund * (1.0 + 0.42 * jahre + 0.36 * maser + 0.35 * faser.wert);
    c *= mix(vec3f(1.0), a.spaet, spaet);
    c *= mix(vec3f(1.0), vec3f(0.56, 0.45, 0.35), min(pore, 1.0));
    c = mix(c, grund * 1.22, 0.55 * spiegel * (1.0 - hirn));
    let pore_h = pore * stoff_formsichtbar(0.0020, o.punkt);
    var h = 0.00012 * faser.glatt - 0.00030 * pore_h;

    if ast.radius > 0.0 {
        // Eine weiche Kante um b deckt R*R + b*b/5 statt R*R. Der Faktor haelt
        // die Flaeche, sonst wachsen Aeste in der Ferne auf Bildpunktgroesse.
        let b = 0.5 * o.punkt + 0.0008;
        let flaeche = ast.radius * ast.radius / (ast.radius * ast.radius + 0.2 * b * b);
        let da = flaeche * (1.0 - smoothstep(-b, b, ast.abstand - ast.radius));
        c *= mix(vec3f(1.0), 0.85 * a.spaet, da);
        // Tote Aeste stecken lose in einer schwarzen Rindenfuge.
        let fuge = flaeche * ast.tot * stoff_linie(ast.abstand - ast.radius - 0.0005, 0.0005, o.punkt);
        c = mix(c, vec3f(0.02, 0.014, 0.010), fuge);
        h += da * 0.0010 * o.alter - 0.0008 * fuge;
    }

    // Licht und Regen: erst dunkler und gelber, dann silbergrau. Der Kontrast
    // der Ringe sinkt, das weiche Fruehholz weicht zurueck. Graue Hoelzer haben
    // die Farbe schon hinter sich.
    let wetter = mix(max(o.alter, 0.7), o.alter, a.frisch);
    var grau = 0.0;
    if a.frisch > 0.0 && o.alter > 0.0 { grau = a.frisch * smoothstep(0.25, 0.8, o.alter + 0.25 * maser + 0.35 * stoff_lagen(ort + 17.0, vec3f(1.4, 0.09, 0.09), 3, o.punkt).wert); }
    let hell = dot(c / max(farbe, vec3f(0.01)), vec3f(0.333));
    c *= mix(vec3f(1.0), vec3f(1.05, 0.85, 0.65), a.frisch * smoothstep(0.0, 0.3, o.alter) * (1.0 - grau));
    c = mix(c, vec3f(0.26, 0.245, 0.225) * mix(1.0, hell, 0.7), 0.92 * grau);
    // Die Kante am Jahresende ist rund gewaschen, sonst zerfaellt sie im Bild.
    let rund = stoff_sichtbar(0.5 * breite, o.punkt * schief);
    let rippe = smoothstep(beginn - halb, beginn + halb, f) * (1.0 - smoothstep(0.72, 1.0, f));
    h += 0.20 * min(breite, 0.0030) * smoothstep(0.3, 1.0, wetter) * rund * (rippe - 0.5 * a.spaet_anteil)
        // Die Rippen setzen aus und wechseln, sonst wirken sie gefraest.
        * clamp(0.55 + 2.0 * faser.wert + 1.3 * maser, 0.1, 1.5);
    h -= 0.00035 * wetter * pore_h;

    // Feine Risse entlang der Faser, in altem Holz ueberall.
    var haarriss = 0.0;
    if wetter > 0.35 && hirn < 1.0 && o.punkt < 0.0055 {
        let spalt = stoff_rausch(ort + 13.0 + 0.002 * er.x * maser, vec3f(0.30, 0.0110, 0.0110), o.punkt);
        let dicht = stoff_rausch(ort + 15.0, vec3f(0.40, 0.030, 0.030), o.punkt).wert;
        haarriss = smoothstep(0.35, 0.9, wetter) * smoothstep(-0.05, 0.30, dicht + 0.5 * maser)
            * stoff_spalt(spalt, 0.011, 0.012, o.punkt) * (1.0 - hirn);
    }
    c *= 1.0 - 0.7 * haarriss;
    h -= 0.0003 * haarriss * stoff_formsichtbar(0.0040, o.punkt);

    // Offene Poren schlucken Licht am Hirnholz.
    c *= mix(1.0, 0.68, hirn);
    c *= 1.0 - 0.85 * riss;
    h -= 0.0012 * riss_tief;
    var g = StoffFlaeche(c, mix(rauheit, 0.92, max(hirn, 0.8 * grau)), h, 0.0, 0.0);
    g.streu = stoff_streu(0.00012, 0.0011, stoff_sichtbar(0.0011, o.punkt))
        + stoff_streu(0.06 * min(breite, 0.0030) * wetter, breite, rund);
    return g;
}

// Palme: keine Ringe, keine Aeste. Dunkle Faserbuendel, aussen dicht. Dichte je
// cm2 nach der Recherche 18 innen und 68 aussen, also Abstand 2,4 und 1,2 mm.
fn stoff_palmholz(o: StoffOrt, farbe: vec3f, buendel: vec3f, rauheit: f32) -> StoffFlaeche {
    const HALBMESSER = 0.17;
    let r = length(o.p.yz);
    let aussen = smoothstep(0.25, 0.95, r / HALBMESSER);
    // Die Buendel laufen schraubig, bei 0,1 m Halbmesser 3 Grad schraeg.
    let dreh = 0.5 * o.p.x + 6.283 * o.saat;
    let q = vec2f(cos(dreh) * o.p.y - sin(dreh) * o.p.z, sin(dreh) * o.p.y + cos(dreh) * o.p.z);
    let welle = stoff_rausch(o.p, vec3f(0.25, 0.02, 0.02), o.punkt).wert * 0.004;
    // Zwei Gitter statt eines mit wechselnder Weite, sonst verzerrt es. Jedes
    // Buendel ist ganz da oder gar nicht, so stimmt auch dazwischen die Zahl.
    let innen = stoff_punkte((q + welle) / 0.0024, 3);
    let rand = stoff_punkte((q + welle) / 0.0012, 4);
    let schief = max(abs(o.n.x), 0.35);
    let b = 0.5 * o.punkt * schief + 1e-5;
    let di = step(aussen, innen.y) * (1.0 - smoothstep(0.0003 - b, 0.0003 + b, innen.x * 0.0024));
    let da = step(rand.y, aussen) * (1.0 - smoothstep(0.0004 - b, 0.0004 + b, rand.x * 0.0012));
    let an = stoff_sichtbar(0.0018, o.punkt * schief);
    // Flaechenanteil der Buendel: Zahl mal Querschnitt.
    let anteil = mix(mix(0.054, 0.36, aussen), max(di, da), an);
    let faser = stoff_rausch(o.p, vec3f(0.04, 0.0009, 0.0009), o.punkt).wert;
    var c = mix(farbe * (1.0 + 0.4 * faser), buendel, anteil);
    c = mix(c, vec3f(0.26, 0.24, 0.21), 0.9 * smoothstep(0.3, 0.9, o.alter));
    c *= mix(1.0, 0.75, smoothstep(0.3, 0.8, abs(o.n.x)));
    // Das weiche Grundgewebe wittert zuerst weg.
    let h = mix(0.0001, 0.0008, o.alter) * anteil;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0008 * o.alter, 0.0018, an));
}
