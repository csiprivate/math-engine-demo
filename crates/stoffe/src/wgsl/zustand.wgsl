
// --- Bearbeitung und Verfall von Holz -----------------------------------------
// Schichten ueber einem Holzmuster, alle Werte 0..1. Reihenfolge wie in der Zeit:
// Werkzeug, Faeulnis, Bohrwurm, Farbe, Teer, Feuer.

struct StoffZustand {
    // Farbe des Anstrichs, w wie viel davon noch haftet, 0 ohne.
    anstrich: vec4f,
    // Eine der Nummern STOFF_SPUR_.
    spuren: u32,
    faeule: f32,
    wurm: f32,
    teer: f32,
    kohle: f32,
}

const STOFF_SPUR_KEINE = 0u;
const STOFF_SPUR_GRUBENSAEGE = 1u;
const STOFF_SPUR_GATTER = 2u;
const STOFF_SPUR_BEIL = 3u;
const STOFF_SPUR_DECHSEL = 4u;
const STOFF_SPUR_HOBEL = 5u;
const STOFF_SPUR_BRUCH = 6u;

// Lage auf der Flaeche: x entlang der Faser, y quer dazu, am Hirnholz y und z.
fn stoff_auf_holz(o: StoffOrt) -> vec2f {
    if abs(o.n.x) > 0.7 { return o.p.yz; }
    return vec2f(o.p.x, select(o.p.y, o.p.z, abs(o.n.y) > abs(o.n.z)));
}

fn stoff_werkzeug(f: StoffFlaeche, o: StoffOrt, spuren: u32) -> StoffFlaeche {
    if spuren == STOFF_SPUR_KEINE { return f; }
    var g = f;
    let q = stoff_auf_holz(o) + 5.0 * o.saat;
    let ort = vec3f(q, o.saat * 7.0);
    let rauh = stoff_lagen(ort, vec3f(0.012, 0.0011, 1.0), 3, o.punkt).wert;
    switch spuren {
        case STOFF_SPUR_GRUBENSAEGE, STOFF_SPUR_GATTER: {
            // Grubensaege: schraege Rillen, je Zug ein anderer Winkel und Abstand.
            // Gatter: senkrecht und gleichmaessig.
            let grube = select(0.0, 1.0, spuren == STOFF_SPUR_GRUBENSAEGE);
            let zug = floor(q.x / 0.07 + 0.5 * stoff_wert(ort / 0.3, o.punkt / 0.3));
            let h = zufall3(vec3i(i32(zug), i32(o.saat * 512.0), 72));
            let neigung = grube * (0.32 + 0.10 * (h.x - 0.5));
            let abstand = mix(0.0062, mix(0.0040, 0.0085, h.y), grube);
            let r = (q.x + neigung * q.y + (0.0010 + 0.0020 * grube) * stoff_wert(ort / 0.03, o.punkt / 0.03)) / abstand;
            let an = stoff_sichtbar(abstand, o.punkt);
            let stark = smoothstep(-0.25, 0.45, stoff_lagen(ort + 11.0, vec3f(0.28, 0.11, 1.0), 4, o.punkt).wert);
            let rille = stark * an * pow(0.5 + 0.5 * cos(6.283185 * r), 3.0) * (0.55 + 2.2 * abs(stoff_wert(vec3f(floor(r), q.y / 0.09, 0.4), o.punkt / 0.09)));
            g.farbe *= 1.0 - 0.20 * rille + 0.12 * rauh;
            g.hoehe -= 0.00032 * rille - 0.00010 * rauh;
            g.rauheit = max(g.rauheit, 0.8);
            g.streu += stoff_streu(0.0003, abstand, an);
        }
        case STOFF_SPUR_BEIL, STOFF_SPUR_DECHSEL: {
            // Beil: lange flache Schlaege mit Kante. Dechsel: ueberlappende Mulden.
            let beil = spuren == STOFF_SPUR_BEIL;
            let weite = select(vec3f(0.085, 0.060, 1.0), vec3f(0.150, 0.070, 1.0), beil);
            let z = stoff_zellen(vec3f(q + 0.006 * stoff_schub(ort / 0.05, o.punkt / 0.05).xy, 0.5) / weite, 73);
            let an = stoff_sichtbar(weite.y, o.punkt);
            let kipp = (z.wahl.xy - 0.5) * select(vec2f(0.02), vec2f(0.055, 0.075), beil);
            let mulde = select(0.0090, 0.0065, beil) * z.mitte * z.mitte + select(0.0, 0.35, beil) * dot(z.weg.xy * weite.xy, kipp) * smoothstep(0.0, 0.35, z.rand);
            let kante = 1.0 - smoothstep(0.0, 0.0016 + o.punkt, z.rand * weite.y);
            // Kerbschlaege quer, nur beim Beil.
            let kerbe = select(0.0, stoff_linie(abs(z.weg.x * weite.x + 0.25 * z.weg.y * weite.y), 0.0009, o.punkt) * smoothstep(0.45, 0.25, abs(z.weg.y)), beil && z.wahl.x > 0.80);
            g.farbe *= (1.0 + an * 0.22 * (z.wahl.z - 0.5)) * (1.0 - 0.10 * an * kante) * (1.0 - 0.5 * kerbe);
            g.hoehe += an * mulde - 0.0012 * kerbe + 0.0003 * rauh;
            g.rauheit = max(g.rauheit, 0.65);
        }
        case STOFF_SPUR_HOBEL: {
            // Bahnen von 55 mm mit feinem Absatz, an unruhiger Faser reisst es aus.
            let b = q.y / 0.055 + 0.15 * stoff_wert(vec3f(q.x / 0.7, 0.2, o.saat), o.punkt / 0.7);
            let absatz = stoff_linie(abs(fract(b) - 0.5) * 0.055, 0.0005, o.punkt);
            let riss = stoff_deckung(stoff_lagen(ort + 4.0, vec3f(0.045, 0.0055, 1.0), 5, o.punkt), 0.42, 0.14);
            g.hoehe += 0.0004 * abs(fract(b) - 0.5) - 0.0004 * riss;
            g.farbe *= (1.0 - 0.12 * absatz) * (1.0 - 0.12 * riss);
            g.rauheit = mix(min(g.rauheit, 0.55), 0.85, riss);
        }
        default: {
            // Bruch: Splitter laengs in Stufen, frisch und heller als die Haut.
            let lang = stoff_lagen(ort, vec3f(0.085, 0.0065, 1.0), 5, o.punkt);
            let stufe = stoff_zellen(vec3f(q / vec2f(0.095, 0.0075) + 0.4 * stoff_wert(ort / 0.02, o.punkt / 0.02), 0.5), 74);
            let an = stoff_sichtbar(0.0075, o.punkt);
            let faser = stoff_lagen(ort + 3.0, vec3f(0.030, 0.0012, 1.0), 3, o.punkt).wert;
            let spalt = an * (1.0 - smoothstep(0.0, 0.10, stufe.rand));
            g.farbe *= 1.05 * (1.0 + 0.9 * faser + 0.35 * an * (stufe.wahl.x - 0.5)) * (1.0 - 0.45 * spalt);
            g.hoehe += an * 0.0050 * (stufe.wahl.y - 0.5) + 0.0060 * lang.wert + 0.0008 * faser - 0.0020 * spalt;
            g.rauheit = 0.85;
            g.streu += stoff_streu(0.0020, 0.0075, an);
        }
    }
    return g;
}

// Schwindendes Holz reisst zuerst lang mit der Faser in Streifen, dann bricht
// jeder Streifen fuer sich quer. Nach Aufnahmen von Wuerfelbruch und Kohle.
struct StoffBruch {
    // Abstand zur Spalte und zum Querriss in m, dazu deren halbe Breite.
    spalte: f32,
    quer: f32,
    spalte_halb: f32,
    quer_halb: f32,
    // Abstand zum feinen Riss, der das Stueck nochmals teilt.
    fein: f32,
    // Lage im Stueck von -1 bis 1, laengs und quer, und Seite der naechsten Risse.
    lage: vec2f,
    seite: vec2f,
    // Zufall je Stueck und je Streifen.
    wahl: vec3f,
    streifen: f32,
}

// Grenzen der Zelle um `x`. Jede Grenze sitzt bis 0,3 neben der ganzen Zahl.
fn stoff_teilung(x: f32, reihe: i32, saat: i32) -> vec3f {
    let k = i32(floor(x));
    let a = f32(k) + 0.6 * (zufall3(vec3i(k, reihe, saat)).x - 0.5);
    let b = f32(k + 1) + 0.6 * (zufall3(vec3i(k + 1, reihe, saat)).x - 0.5);
    let nr = select(select(k, k + 1, x >= b), k - 1, x < a);
    return vec3f(f32(nr), f32(nr) + 0.6 * (zufall3(vec3i(nr, reihe, saat)).x - 0.5), f32(nr + 1) + 0.6 * (zufall3(vec3i(nr + 1, reihe, saat)).x - 0.5));
}

// `krumm` 1 laesst Querrisse schwingen wie in Kohle, 0 bricht kantig und gerade.
fn stoff_bruch(o: StoffOrt, breit: f32, lang: f32, krumm: f32, saat: i32) -> StoffBruch {
    let q = stoff_auf_holz(o) + 3.0 * o.saat;
    // Die Spalten folgen der Faser und schwingen nur flach.
    let y = q.y / breit + 0.9 * stoff_wert(vec3f(q.x / (7.0 * breit), 0.35 * q.y / breit, 1.3), o.punkt / breit)
        + 0.10 * stoff_wert(vec3f(q.x / (0.9 * breit), q.y / (0.3 * breit), 4.1), o.punkt / (0.3 * breit));
    let s = stoff_teilung(y, 0, saat);
    var von = s.y;
    var bis = s.z;
    var nr = 2 * i32(s.x);
    // Gut die Haelfte der Streifen ist nochmals gespalten.
    let teilt = zufall3(vec3i(nr, 7, saat));
    if teilt.x < 0.55 {
        let mitte = mix(von, bis, 0.28 + 0.44 * teilt.y);
        if y < mitte { bis = mitte; } else { von = mitte; nr += 1; }
    }
    let eigen = zufall3(vec3i(nr, 11, saat));
    let weite = lang * (0.6 + 0.9 * eigen.x);
    // Querrisse sind krumm, in jedem Streifen anders.
    let x = q.x / weite + 9.0 * eigen.y
        + mix(0.22, 0.75, krumm) * stoff_wert(vec3f(q.y / (0.8 * breit), 3.7 * f32(nr), 0.25 * q.x / weite), o.punkt / breit)
        + mix(0.07, 0.16, krumm) * stoff_wert(vec3f(q.y / (0.16 * breit), 3.7 * f32(nr) + 0.4, 0.8 * q.x / weite), o.punkt / (0.16 * breit));
    let t = stoff_teilung(x, nr, saat + 1);
    let wahl = zufall3(vec3i(i32(t.x), nr, saat + 2));

    var b: StoffBruch;
    let unten = y - von < bis - y;
    let links = x - t.y < t.z - x;
    b.spalte = min(y - von, bis - y) * breit;
    b.quer = min(x - t.y, t.z - x) * weite;
    b.seite = vec2f(select(1.0, -1.0, links), select(1.0, -1.0, unten));
    // Beide Seiten eines Risses kennen dieselbe Grenze, so ist er durchgehend
    // gleich breit. Spalten klaffen und schliessen sich wieder.
    let grenze = select(bis, von, unten);
    b.spalte_halb = 0.00015 + breit * 0.16 * max(stoff_wert(vec3f(q.x / (3.0 * breit), 5.3 * grenze, 2.2), 0.0) + 0.04, 0.0);
    let riss = zufall3(vec3i(i32(t.x) + select(1, 0, links), nr, saat + 3)).x;
    b.quer_halb = 0.00010 + 0.045 * lang * riss * riss * riss * riss;
    b.fein = select(1.0, abs(x - mix(t.y, t.z, 0.32 + 0.36 * wahl.y)) * weite, wahl.z > 0.45);
    b.lage = vec2f((2.0 * x - t.y - t.z) / (t.z - t.y), (2.0 * y - von - bis) / (bis - von));
    b.wahl = wahl;
    b.streifen = eigen.z;
    return b;
}

// Schatten in Spalten und Querrissen, `tief` in m je Meter halber Breite.
fn stoff_bruchschatten(b: StoffBruch, menge: f32, o: StoffOrt) {
    var weg = stoff_weg.yz;
    if abs(o.n.x) <= 0.7 { weg = vec2f(stoff_weg.x, select(stoff_weg.y, stoff_weg.z, abs(o.n.y) > abs(o.n.z))); }
    // Nur klaffende Risse sind tief genug fuer einen Schatten.
    stoff_rille(b.spalte, b.spalte_halb, menge * min(4.0 * b.spalte_halb, 0.008), 0.15, -weg.y * b.seite.y, o.punkt);
    stoff_rille(b.quer, b.quer_halb, menge * min(4.0 * b.quer_halb, 0.005), 0.15, -weg.x * b.seite.x, o.punkt);
}


// Braunfaeule: Das Holz wird braun, schwindet und zerfaellt in Wuerfel. Die
// Faser bleibt sichtbar, ganze Bloecke fehlen.
fn stoff_faeule(f: StoffFlaeche, o: StoffOrt, menge: f32) -> StoffFlaeche {
    if menge <= 0.0 { return f; }
    let ort = o.p + o.saat * 27.0;
    let feld = stoff_lagen(ort, vec3f(0.42, 0.10, 0.10), 6, o.punkt);
    let da = stoff_deckung(feld, mix(0.50, -0.50, menge), 0.20);
    if da <= 0.0 { return f; }
    const BREIT = 0.034;
    let an = stoff_sichtbar(0.5 * BREIT, o.punkt);
    var teil: StoffBruch;
    if an > 0.0 { teil = stoff_bruch(o, BREIT, 0.042, 0.0, 751); }
    // Die Faser springt an den Rissen, jedes Stueck ist beim Schwinden verkippt.
    let faser = stoff_lagen(ort + an * 5.0 * teil.wahl.zxy, vec3f(0.032, 0.0013, 0.0013), 4, o.punkt).wert;
    let krume = stoff_lagen(ort + 4.0, vec3f(0.016, 0.0045, 0.0045), 4, o.punkt).wert;
    // An der Front verliert das Holz erst die Farbe, dann reisst es.
    let reif = smoothstep(0.25, 0.95, da);
    let spalt = an * reif * max(stoff_linie(teil.spalte, teil.spalte_halb, o.punkt), stoff_linie(teil.quer, teil.quer_halb, o.punkt));
    let fein = an * reif * stoff_linie(teil.fein, 0.00012, o.punkt);
    let fehlt = an * reif * step(0.88, teil.wahl.x + 0.25 * feld.wert);
    let nass = mix(1.0, 0.5, o.nass);
    let ton = mix(vec3f(0.30, 0.165, 0.080), vec3f(0.150, 0.072, 0.034), clamp(0.55 * reif + 0.9 * krume + 0.20 * (teil.wahl.y - 0.5), 0.0, 1.0)) * nass;
    var g = f;
    g.farbe = mix(f.farbe, ton * (1.0 + 0.9 * faser + 0.9 * krume) * (0.92 + an * 0.45 * (teil.wahl.y - 0.5)), 0.93 * da);
    g.farbe *= (1.0 - 0.35 * fehlt) * (1.0 - 0.80 * spalt) * (1.0 - 0.45 * fein) * mix(0.88, 1.0, an);
    g.rauheit = mix(f.rauheit, 0.95, da);
    if an > 0.0 { stoff_bruchschatten(teil, 2.2 * reif * an, o); }
    // Wer hoeher liegt, wirft einen Saum auf den Nachbarn, auch ohne Spalt.
    let saum = exp(-min(teil.spalte, teil.quer) / 0.0016) * (0.35 + 0.65 * step(teil.streifen, 0.5));
    g.farbe *= 1.0 - 0.42 * an * reif * saum;
    // Streifen liegen in Stufen, die Bruchkante ist scharf.
    let steigt = max(0.0008, 5.0 * o.punkt);
    let kante = smoothstep(0.0, steigt, teil.spalte - teil.spalte_halb) * smoothstep(0.0, steigt, teil.quer - teil.quer_halb);
    let kipp = dot(teil.lage, (teil.wahl.xy - 0.5) * vec2f(0.0050, 0.0085));
    g.hoehe = mix(f.hoehe, 0.0012 * faser + 0.0018 * krume - 0.0030 * da
        + an * (kante * (0.0110 * (teil.streifen - 0.5) + 0.0060 * (teil.wahl.z - 0.5) + kipp) - 0.0010 * (1.0 - kante) - 0.0040 * fehlt * kante), reif);
    g.streu += reif * stoff_streu(0.0020, 0.5 * BREIT, an);
    return g;
}

// Schiffsbohrwurm: aussen feine Loecher, an abgetragenen Stellen offene Gaenge
// laengs der Faser mit weisser Kalkhaut.
fn stoff_bohrwurm(f: StoffFlaeche, o: StoffOrt, menge: f32) -> StoffFlaeche {
    if menge <= 0.0 { return f; }
    let ort = o.p + o.saat * 33.0;
    var g = f;
    const WEITE = 0.0135;
    let an = stoff_sichtbar(WEITE, o.punkt);
    // Gaenge weichen einander aus und schlaengeln sich.
    let quer = ort.yz + 0.011 * vec2f(stoff_wert(vec3f(ort.x / 0.11, ort.yz / 0.05), o.punkt / 0.11), stoff_wert(vec3f(ort.x / 0.11, ort.yz / 0.05) + 9.0, o.punkt / 0.11));
    let z = stoff_punkte(quer / WEITE, 76);
    let dick = 0.0022 + 0.0030 * z.y;
    let tief = dick - z.x * WEITE;
    let offen = stoff_deckung(stoff_lagen(ort + 5.0, vec3f(0.24, 0.10, 0.10), 5, o.punkt), mix(0.45, -0.25, menge), 0.025);
    let da = offen * mix(0.30, smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, tief), an);
    let kalk = da * (1.0 - smoothstep(0.0004, 0.0010 + 0.5 * o.punkt, tief));
    let nass = mix(1.0, 0.55, o.nass);
    g.farbe = mix(g.farbe, vec3f(0.055, 0.040, 0.028) * nass, 0.8 * da);
    g.farbe = mix(g.farbe, vec3f(0.50, 0.44, 0.34) * nass, 0.30 * kalk);
    g.hoehe -= 0.0055 * offen * stoff_formsichtbar(WEITE, o.punkt) * smoothstep(0.0, 1.0, tief / dick);
    // Eintritte der Larven, regellos, nur in heiler Haut.
    let e = stoff_auf_holz(o);
    let p = stoff_punkte(e / 0.010 + 3.0, 77);
    let loch = (1.0 - offen) * step(p.y, 0.55 * menge) * stoff_sichtbar(0.004, o.punkt)
        * (1.0 - smoothstep(0.0007, 0.0011 + 0.5 * o.punkt, p.x * 0.010));
    g.farbe *= 1.0 - 0.85 * loch;
    g.hoehe -= 0.0015 * loch * stoff_formsichtbar(0.004, o.punkt);
    return g;
}

// Oelfarbe auf hellem Grundanstrich: kreidet, reisst laengs der Faser und
// blaettert in langen Schollen. Der Rand steht um die Dicke der Schicht vor und
// biegt sich auf, freies Holz vergraut.
fn stoff_anstrich(f: StoffFlaeche, o: StoffOrt, farbe: vec3f, haftet: f32) -> StoffFlaeche {
    if haftet <= 0.0 { return f; }
    let ort = o.p + o.saat * 21.0;
    let gross = stoff_lagen(ort, vec3f(0.60, 0.080, 0.080), 5, o.punkt);
    let krumm = ort + 0.003 * stoff_schub(ort / 0.02, o.punkt / 0.02) + 6.0;
    let scholle = stoff_lagen(krumm, vec3f(0.150, 0.0110, 0.0110), 5, o.punkt);
    // Sproede Farbe bricht in kleinen Ecken, nicht in Boegen.
    let ecken = stoff_lagen(ort + 33.0, vec3f(0.0080, 0.0032, 0.0032), 3, o.punkt);
    let feld = StoffRausch(gross.wert + 0.70 * scholle.wert + 0.32 * ecken.wert, gross.fehlt + 0.49 * scholle.fehlt + 0.10 * ecken.fehlt, 0.0);
    let grenze = mix(-0.75, 0.75, 1.0 - haftet);
    // `scharf` und `weich` sind ein und drei Bildpunkte in Einheiten des Felds.
    let scharf = 0.006 + 18.0 * o.punkt;
    let weich = 0.020 + 55.0 * o.punkt;
    let da = stoff_deckung(feld, grenze, scharf);
    let hoch = stoff_deckung(feld, grenze, weich);
    let innen = feld.wert - grenze;
    let alt = 1.0 - haftet;
    // Steht die Farbe zur Sonne hin, liegt das Holz im Schatten. Zwei Proben auf
    // dem Weg zur Sonne, der Rand steht rund 1 mm auf.
    let wurf_an = stoff_sichtbar(0.0060, o.punkt);
    if wurf_an > 0.0 && any(stoff_weg != vec3f(0.0)) && da < 1.0 {
        var wurf = 0.0;
        for (var i = 1; i <= 2; i++) {
            let nah = stoff_lagen(krumm + stoff_weg * 0.00032 * f32(i), vec3f(0.150, 0.0110, 0.0110), 3, o.punkt).wert;
            wurf = max(wurf, smoothstep(-0.02, 0.05 + scharf, gross.wert + 0.70 * nah + 0.32 * ecken.wert - grenze));
        }
        stoff_dunkel = max(stoff_dunkel, 0.88 * wurf_an * wurf * (1.0 - da));
    }
    // Der Grundanstrich haelt laenger und bleibt in den Poren.
    let rest = stoff_lagen(ort + 15.0, vec3f(0.045, 0.0022, 0.0022), 4, o.punkt);
    let grund = stoff_deckung(StoffRausch(innen + 0.9 * rest.wert, feld.fehlt + 0.81 * rest.fehlt, 0.0), -0.02, 0.05 + scharf) * (1.0 - 0.35 * alt);

    let kreide = stoff_lagen(ort + 12.0, vec3f(0.16, 0.05, 0.05), 6, o.punkt).wert;
    let schmutz = stoff_deckung(stoff_laeufer(ort, o, 0.02, 0.5), 0.05, 0.25);
    // Feine Risse, wo die Farbe bald faellt. Holz drueckt sich durch die Schicht.
    let risse = stoff_rausch(ort + 9.0 + 0.0010 * stoff_schub(ort / 0.008, o.punkt / 0.008), vec3f(0.050, 0.0042, 0.0042), o.punkt);
    let riss = stoff_spalt(risse, 0.0042, 0.020, o.punkt) * smoothstep(0.35, 0.0, innen) * smoothstep(1.0, 0.75, haftet);
    var ton = mix(farbe * 0.80, farbe * 0.85 + 0.045, clamp(0.5 * alt + 1.6 * kreide, 0.0, 1.0)) * (1.0 + 0.9 * kreide + 0.6 * rest.wert);
    ton *= mix(vec3f(1.0), vec3f(0.62, 0.58, 0.50), 0.6 * schmutz * (0.3 + alt)) * (1.0 - 0.32 * riss);

    // Altes Holz: am laengsten frei, am staerksten grau. Neben der Scholle liegt
    // Schatten und Staub.
    let hell = dot(f.farbe, vec3f(0.33));
    var holz = mix(f.farbe, vec3f(0.60, 0.56, 0.49) * (0.35 * hell + 0.10) * 2.2, clamp(0.35 + 0.9 * smoothstep(0.0, 0.5, -innen), 0.0, 0.85) * alt);
    holz *= 1.0 - 0.45 * (1.0 - hoch) * exp(min(innen, 0.0) / (0.05 + weich));
    let nass = mix(1.0, 0.85, o.nass);
    holz = mix(holz, vec3f(0.36, 0.33, 0.26) * (1.0 + 0.8 * rest.wert) * nass, 0.75 * grund);
    var g = f;
    g.farbe = mix(holz, ton * nass, da);
    g.rauheit = mix(max(f.rauheit, 0.8), mix(0.35, 0.75, clamp(alt + kreide, 0.0, 1.0)), da);
    // 0,35 mm Schicht, der Rand biegt sich noch einmal so weit auf.
    let bogen = 1.0 - smoothstep(0.0, 0.10, innen);
    g.hoehe = mix(f.hoehe + 0.00008 * grund, 0.35 * f.hoehe + 0.00024 + 0.00008 * bogen - 0.00012 * riss + 0.0001 * kreide, hoch);
    g.metall = f.metall * (1.0 - da);
    return g;
}

// Holzteer: duenn eine braune Lasur, dick ein schwarzer Belag mit Laeufern.
fn stoff_teer(f: StoffFlaeche, o: StoffOrt, menge: f32) -> StoffFlaeche {
    if menge <= 0.0 { return f; }
    let ort = o.p + o.saat * 15.0;
    let lauf = stoff_laeufer(ort, o, 0.020, 0.35);
    let wolke = stoff_lagen(ort, vec3f(0.24), 5, o.punkt);
    let feld = StoffRausch(wolke.wert + 0.7 * lauf.wert, wolke.fehlt + 0.49 * lauf.fehlt, 0.0);
    let duenn = stoff_deckung(feld, mix(0.45, -0.75, smoothstep(0.0, 0.5, menge)), 0.20);
    let dick = stoff_deckung(feld, mix(0.70, -0.85, smoothstep(0.25, 1.0, menge)), 0.06);
    let runzel = stoff_lagen(ort + 7.0, vec3f(0.0085), 3, o.punkt).wert;
    var g = f;
    g.farbe = f.farbe * mix(vec3f(1.0), vec3f(0.50, 0.33, 0.19), duenn);
    g.farbe = mix(g.farbe, vec3f(0.020, 0.012, 0.008) * (1.0 + 0.8 * runzel), dick);
    let matt = smoothstep(0.0, 0.3, o.alter + stoff_wert(ort / 0.05 + 5.0, o.punkt / 0.05));
    g.rauheit = mix(mix(f.rauheit, 0.42, duenn), mix(0.20, 0.50, matt), dick);
    g.hoehe = mix(f.hoehe, 0.35 * f.hoehe + 0.0007 + 0.0011 * max(lauf.wert, 0.0) + 0.0005 * runzel, dick);
    g.metall = f.metall * (1.0 - dick);
    return g;
}

// Verkohlt: braune Zone, dann Kohle. Sie reisst quer zur Faser in Bloecke,
// behaelt die Maserung und ist stellenweise abgefallen. Dort steht braunes Holz.
fn stoff_kohle(f: StoffFlaeche, o: StoffOrt, menge: f32) -> StoffFlaeche {
    if menge <= 0.0 { return f; }
    let ort = o.p + o.saat * 39.0;
    let feld = stoff_lagen(ort, vec3f(0.30, 0.10, 0.10), 6, o.punkt);
    let braun = stoff_deckung(feld, mix(0.45, -0.95, menge), 0.22);
    var g = f;
    g.farbe = mix(f.farbe, f.farbe * vec3f(0.33, 0.235, 0.155) * (1.0 + 0.7 * stoff_lagen(ort + 7.0, vec3f(0.11, 0.004, 0.004), 4, o.punkt).wert), braun);
    // Kissen: Die Querrisse stehen dichter, als ein Streifen breit ist.
    const LANG = 0.013;
    let an = stoff_sichtbar(LANG, o.punkt);
    var teil: StoffBruch;
    if an > 0.0 { teil = stoff_bruch(o, 0.024, LANG, 1.0, 781); }
    let faser = stoff_lagen(ort + 3.0 + an * 5.0 * teil.wahl.zxy, vec3f(0.018, 0.0010, 0.0010), 4, o.punkt).wert;
    let rau = stoff_lagen(ort + 5.0, vec3f(0.009, 0.005, 0.005), 4, o.punkt).wert;
    // Kissen halten oder fallen als Ganzes.
    let rand = StoffRausch(feld.wert + an * 0.16 * (teil.wahl.x - 0.5) + 0.20 * rau, feld.fehlt, 0.0);
    let grenze = mix(0.62, -0.42, menge);
    let kohle = stoff_deckung(rand, grenze, 0.012 + 8.0 * o.punkt);
    let hoch = stoff_deckung(rand, grenze, 0.030 + 24.0 * o.punkt);
    let spalt = an * max(stoff_linie(teil.spalte, teil.spalte_halb, o.punkt), stoff_linie(teil.quer, 1.6 * teil.quer_halb, o.punkt));
    let fein = an * stoff_linie(teil.fein, 0.00010, o.punkt);
    if an > 0.0 { stoff_bruchschatten(teil, kohle * an, o); }
    // Seidiger Glanz auf den Kuppen, Asche liegt lose in den Mulden.
    let kuppe = an * (1.0 - teil.lage.x * teil.lage.x) * (1.0 - pow(teil.lage.y, 4.0));
    let asche = stoff_deckung(stoff_lagen(ort + 8.0, vec3f(0.090, 0.045, 0.045), 6, o.punkt), mix(0.55, 0.22, menge), 0.18) * (1.0 - o.nass) * (1.0 - 0.6 * kuppe);
    var ton = vec3f(0.034, 0.031, 0.029) * (1.0 + 1.0 * faser + 0.8 * rau) * (0.85 + an * 0.3 * teil.wahl.y);
    ton = mix(ton, vec3f(0.23, 0.215, 0.195) * (1.0 + 1.2 * faser), 0.35 * asche);
    ton *= (1.0 - 0.85 * spalt) * (1.0 - 0.5 * fein);
    // Neben der Kohle ist das Holz angesengt, mit der Faser weiter als quer.
    let seng = exp(min(rand.wert - grenze + 0.25 * faser + 0.4 * rau, 0.0) / 0.34);
    g.farbe = mix(g.farbe * mix(vec3f(1.0), vec3f(0.16, 0.11, 0.085), seng), ton, kohle);
    g.rauheit = mix(f.rauheit, mix(mix(0.72, 0.40, kuppe), 0.92, clamp(asche + 0.35 * rau, 0.0, 1.0)), kohle);
    let steigt = max(0.0008, 5.0 * o.punkt);
    let kante = smoothstep(0.0, steigt, teil.spalte - teil.spalte_halb) * smoothstep(0.0, steigt, teil.quer - teil.quer_halb);
    g.hoehe = mix(f.hoehe, 0.0030 + 0.0007 * faser + 0.0016 * rau
        + an * (kante * (0.0022 * kuppe + 0.0050 * (teil.streifen - 0.5) + 0.0014 * (teil.wahl.y - 0.5)) - 0.0010 * (1.0 - kante)), hoch);
    g.streu += kohle * stoff_streu(0.0016, LANG, an);
    return g;
}

fn stoff_zustand_leer(z: StoffZustand) -> bool {
    return z.spuren == STOFF_SPUR_KEINE && max(max(z.anstrich.w, z.faeule), max(z.wurm, max(z.teer, z.kohle))) <= 0.0;
}

fn stoff_zustand(f: StoffFlaeche, o: StoffOrt, z: StoffZustand) -> StoffFlaeche {
    var g = stoff_werkzeug(f, o, z.spuren);
    g = stoff_faeule(g, o, z.faeule);
    g = stoff_bohrwurm(g, o, z.wurm);
    g = stoff_anstrich(g, o, z.anstrich.rgb, z.anstrich.w);
    g = stoff_teer(g, o, z.teer);
    return stoff_kohle(g, o, z.kohle);
}
