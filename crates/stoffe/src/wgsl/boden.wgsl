// --- Boden und Sand -----------------------------------------------------------
// Boeden entstehen aus Eingaben statt aus festen Sorten. Walderde, Laterit und
// alles dazwischen sind Punkte im selben Raum, siehe gestein-boden.md 2.11 bis
// 2.15. Die Form des Gelaendes, Naesse und Spuren kommen vom Aufrufer.

// Wie weit Blaetter Koerper sind, `abstand` zum Auge in m. Koerper und Muster
// lesen beide diesen Wert, sonst liegt Laub doppelt oder gar nicht.
fn stoff_laubkoerper(abstand: f32) -> f32 { return 1.0 - smoothstep(12.0, 18.0, abstand); }

// Boden in der Tiefe `tiefe` unter der gewachsenen Oberflaeche, fuer gegrabene
// Flaechen. Das Laub bleibt oben, der Humus klingt ueber `humus_dick` ab.
fn stoff_boden_in_tiefe(b: StoffBoden, tiefe: f32, humus_dick: f32) -> StoffBoden {
    let t = max(tiefe, 0.0);
    var u = b;
    // Ein Tritt drueckt das Laub nur ein, erst wer graebt, nimmt es weg.
    u.streu = b.streu * (1.0 - smoothstep(0.015, 0.060, t));
    u.humus = b.humus * exp(-t / max(humus_dick, 0.001));
    // Unten trocknet nichts aus.
    u.feuchte = mix(b.feuchte, max(b.feuchte, 0.55), 1.0 - exp(-t / 0.15));
    return u;
}

// Farbe eines gefallenen Blatts. `alter` 0 frisch gefallen, 1 kurz vor dem
// Zerfall, `zufall` je Blatt. Auch fuer Blaetter als Koerper gedacht, damit nah
// und fern zusammenpassen.
fn stoff_blattfarbe(alter: f32, zufall: f32) -> vec3f {
    let frisch = mix(vec3f(0.50, 0.34, 0.05), vec3f(0.42, 0.17, 0.04), smoothstep(0.4, 0.8, zufall));
    // Dieselben Toene wie `wald_laub`: meist graubraun, viel fahles Grau, wenig rotbraun.
    let braun = mix(mix(vec3f(0.205, 0.112, 0.056), vec3f(0.122, 0.079, 0.051), smoothstep(0.06, 0.34, zufall)), vec3f(0.245, 0.198, 0.150), smoothstep(0.48, 0.92, zufall));
    let bleich = 0.92 * braun;
    let morsch = vec3f(0.088, 0.050, 0.027);
    var c = mix(frisch, braun, smoothstep(0.03, 0.12, alter));
    c = mix(c, bleich, smoothstep(0.45, 0.75, alter));
    return mix(c, morsch, smoothstep(0.80, 1.0, alter));
}
// Mittel ueber alle Alter, wie sie in der Streu liegen.
const STOFF_LAUBMITTEL = vec3f(0.116, 0.080, 0.053);

// Abstand zum Blattrand in m, innen positiv. `q` ab der Blattmitte, x zur Spitze.
fn stoff_blattrand(q: vec2f, lang: f32, breit: f32) -> f32 {
    let u = 2.0 * q.x / lang;
    let halb = 0.5 * breit * pow(max(1.0 - u * u, 0.0), 0.72) * (1.0 - 0.28 * u);
    return min(halb - abs(q.y), 0.5 * lang * (1.0 - abs(u)));
}

// Ein Stueck Streu: ganzes Blatt, abgerissenes Blatt oder Zweig. `riss.xy` zeigt
// vom Riss weg, `riss.z` ist sein Abstand zur Blattmitte.
fn stoff_streustueck(q: vec2f, lang: f32, breit: f32, riss: vec3f, zweig: bool) -> f32 {
    if zweig { return min(breit * (0.5 - 0.3 * q.x / lang) - abs(q.y), 0.5 * lang - abs(q.x)); }
    return min(stoff_blattrand(q, lang, breit), dot(q, riss.xy) + riss.z);
}

// Achsen fuer loses Material, unabhaengig vom Gefaelle. Drehten sie sich mit der
// Falllinie, verschoebe schon ein Grad das Muster 700 m vom Nullpunkt um Meter, und Laub
// zoege sich zu Wirbeln. Bis 60 Grad gilt der Blick von oben, steiler eine von zwei
// festen Waenden.
fn stoff_bodenachsen(o: StoffOrt) -> mat2x3f {
    let fest = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(o.unten.x) > 0.7);
    let a = normalize(fest - o.unten * dot(fest, o.unten));
    let b = cross(o.unten, a);
    if abs(dot(o.n, o.unten)) > 0.5 { return mat2x3f(a, b); }
    if abs(dot(o.n, a)) > abs(dot(o.n, b)) { return mat2x3f(b, o.unten); }
    return mat2x3f(a, o.unten);
}

fn stoff_dreh(w: f32) -> mat2x2f { let c = cos(w); let s = sin(w); return mat2x2f(c, s, -s, c); }

// Anteil Schotter im Boden.
fn stoff_schotter(korn: f32) -> f32 { return smoothstep(0.004, 0.010, korn); }
fn stoff_erde_fern(o: StoffOrt, b: StoffBoden, wolke: f32) -> StoffFlaeche {
    let naesse = stoff_erdnaesse(b, wolke, o.nass);
    let ton = mix(stoff_erdton(b, wolke).rgb, vec3f(0.150, 0.135, 0.115), 0.55 * stoff_schotter(b.korn));
    return StoffFlaeche(0.96 * ton * naesse.rgb, mix(0.95, 0.84, naesse.a), 0.012 * wolke, 0.0, stoff_streu(0.20, 1.0, 0.0));
}
// Deckkraft des Wasserfilms in den Mulden von Schlamm, gesetzt von `stoff_erde`. Das Licht
// legt darauf eine eigene glatte Schicht.
var<private> stoff_schlammfilm: f32 = 0.0;
fn stoff_erde(o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let ort = o.p + o.saat * 23.0;
    let wolke = stoff_lagen(ort, vec3f(0.62), 6, o.punkt).wert;
    let korn = clamp(b.korn, 0.0005, 0.02);
    // Kruemel verkleben zu Klumpen vieler Groessen.
    let klumpen_r = stoff_lagen(ort + 3.0, vec3f(9.0 * korn), 6, o.punkt);
    let klumpen = klumpen_r.wert;
    let weite = 2.6 * korn;
    let an = stoff_sichtbar(weite, o.punkt);
    // Regen und Tritte glaetten die Flaeche, dazwischen liegen lose Kruemel.
    var lose = smoothstep(-0.30, 0.26, stoff_lagen(ort + 8.0, vec3f(0.17), 3, o.punkt).wert + 0.4 * klumpen);
    // Lehm am Wasser: Durchnaesst fliesst er zu glattem Schlamm zusammen, am Rand trocknet
    // er zu Platten mit Rissen. Humus und Schotter halten die Kruemel offen.
    let schotter = stoff_schotter(b.korn);
    let lehm = (1.0 - smoothstep(0.25, 0.60, b.humus)) * (1.0 - schotter);
    let schlamm = lehm * smoothstep(0.30, 0.54, o.nass + 0.10 * wolke);
    let platten = lehm * smoothstep(0.05, 0.14, o.nass) * (1.0 - smoothstep(0.24, 0.34, o.nass + 0.10 * wolke));
    lose *= 1.0 - max(0.95 * schlamm, 0.75 * platten);
    // Einzelne Klumpen in zwei Groessen. Wo wenig lose liegt, bleiben nur die
    // Mitten uebrig, so entsteht kein Netz aus Zellen.
    let krumm = ort + 0.4 * weite * stoff_schub(ort / weite, o.punkt / weite);
    let grosse = 1.25 * lose - 2.4 * stoff_naepfe(krumm, weite, o.punkt);
    let kleine = 0.95 * lose - 2.2 * stoff_naepfe(krumm + 5.0, 0.43 * weite, o.punkt);
    let kuppe = clamp(max(grosse, 0.45 * kleine), 0.0, 1.0);
    let erdton = stoff_erdton(b, wolke);
    let humus = erdton.a;
    let eisen = clamp(b.eisen + 0.30 * wolke, 0.0, 1.0);
    var c = erdton.rgb;
    // Feines Korn auf der ganzen Flaeche, auch wo der Regen sie geglaettet hat.
    c *= 1.0 + 0.75 * stoff_lagen(ort + 12.0, vec3f(0.0075), 3, o.punkt).wert;
    c *= (1.0 - 0.40 * schotter) * (1.0 + 0.35 * klumpen) * mix(1.0, 0.72 + 0.55 * kuppe, lose);
    let lang = o.punkt * stoff_flach;
    var h = 0.012 * wolke + 0.30 * weite * stoff_sichtbar(0.5 * weite, lang) * kuppe + korn * stoff_sichtbar(2.0 * korn, lang) * (0.30 + 0.45 * lose) * klumpen;
    var rau = 0.95;
    if platten > 0.02 && stoff_sichtbar(0.012, o.punkt) > 0.0 {
        let da = platten * stoff_sichtbar(0.012, o.punkt);
        // Ein grobes Feld zieht das Netz auseinander und zusammen, so werden die Platten
        // zwei bis dreimal so gross wie ihre Nachbarn.
        let q = (ort * stoff_bodenachsen(o)) / 0.105 + 0.42 * stoff_schub(ort / 0.33, o.punkt / 0.33).xy + 0.05 * stoff_schub(ort / 0.03, o.punkt / 0.03).xy;
        let z = stoff_zellen(vec3f(q, 0.5), 131);
        // Mal klafft der Riss, mal laeuft er aus.
        let klafft = smoothstep(-0.22, 0.45, stoff_lagen(ort + 6.0, vec3f(0.16), 3, o.punkt).wert);
        let abstand = z.rand * 0.105;
        let riss = da * smoothstep(0.02, 0.12, klafft) * (1.0 - stoff_stufe(abstand - 0.0003 - 0.0042 * klafft * klafft, 0.0010, o.punkt));
        // Glatt getrocknet ist Lehm heller, zum Riss hin faellt der aufgebogene Rand ab.
        c *= mix(1.0, 1.32 + 0.20 * (z.wahl.y - 0.5), da) * (1.0 - 0.22 * da * klafft * smoothstep(0.012, 0.002, abstand));
        c = mix(c, 0.22 * c, riss);
        h += da * 0.0035 * klafft * smoothstep(0.030, 0.004, abstand) - 0.007 * riss;
    }

    // Steinchen in drei Weiten, je Weite viele kleine und wenige grosse. Sie
    // stecken im Boden, Staub in ihrer Farbe haftet daran.
    let anteil = 0.38 + 0.15 * eisen + 0.35 * smoothstep(-0.1, 0.3, wolke + klumpen) - 0.30 * humus + 0.75 * schotter - 0.45 * schlamm;
    let w = ort * stoff_bodenachsen(o);
    for (var k = 0; k < 3; k++) {
        let zelle = select(select(0.0062, 0.0145, k == 1), mix(0.040, 0.058, schotter), k == 2);
        let da_an = stoff_sichtbar(0.5 * zelle, o.punkt);
        if da_an <= 0.0 { continue; }
        let z = stoff_fund(w / zelle, 102 + k);
        if z.wahl.x > anteil * select(select(1.0, 1.7, k == 0), 1.0 - 0.35 * schotter, k == 2) { continue; }
        let r = 0.13 + 0.30 * mix(z.wahl.y * z.wahl.y * z.wahl.y, z.wahl.y, 0.7 * schotter);
        // Laenglich und kantig, jeder anders gedreht.
        let q = stoff_dreh(6.283185 * z.wahl.z) * z.weg * vec2f(1.0, 1.0 + 0.7 * fract(7.1 * z.wahl.y));
        let winkel = atan2(q.y, q.x);
        let mitte = length(q) * (1.0 + 0.13 * sin(3.0 * winkel + 40.0 * z.wahl.y) + 0.08 * sin(5.0 * winkel + 70.0 * z.wahl.z));
        let s = da_an * stoff_stufe((r - mitte) * zelle, 0.0006, o.punkt);
        let rot = eisen * (1.0 - 0.8 * schotter);
        // Schotter ist Bruch des Basalts ringsum. Helle Steinchen saehen darin aus wie
        // Flechten auf der Erde.
        let hell = mix(mix(vec3f(0.36, 0.31, 0.24), vec3f(0.40, 0.19, 0.095), rot), vec3f(0.23, 0.205, 0.18), 0.85 * schotter) * (1.0 - 0.35 * schotter);
        let dunkel = mix(vec3f(0.13, 0.115, 0.10), vec3f(0.13, 0.055, 0.038), rot) * (1.0 - 0.35 * schotter);
        c = mix(c, mix(mix(dunkel, hell, smoothstep(0.15, 0.75, z.wahl.z)), c, 0.25 + 0.45 * humus * (1.0 - schotter) - 0.15 * schotter) * (1.0 + 0.7 * klumpen), 0.92 * s);
        // Kleiner als vier Bildpunkte zerfiele ein Stein in der Normale zu Punkten.
        let kuppel = max(1.0 - mitte * mitte / (r * r), 0.0);
        h += smoothstep(2.5, 5.0, r * zelle / lang) * zelle * 0.42 * r * kuppel * (1.5 - 0.5 * kuppel);
        rau = mix(rau, 0.82, s);
    }
    // Feinwurzeln im Humus.
    if b.humus > 0.05 {
        let faden = stoff_rausch(ort + 0.010 * stoff_schub(ort / 0.05, o.punkt / 0.05), vec3f(0.060), o.punkt);
        let wurzel = humus * stoff_spalt(faden, 0.06, 0.010, o.punkt) * smoothstep(0.02, 0.22, stoff_wert(ort / 0.09 + 5.0, o.punkt / 0.09));
        c = mix(c, vec3f(0.20, 0.135, 0.085), 0.55 * wurzel);
        h += 0.0007 * wurzel * stoff_sichtbar(0.0016, o.punkt);
    }
    let naesse = stoff_erdnaesse(b, wolke, o.nass);
    c *= naesse.rgb;
    rau = mix(rau, 0.84, naesse.a);
    if schlamm > 0.0 {
        // In den Mulden steht ein Wasserfilm und spiegelt scharf, dazwischen ist der Schlamm
        // matt und koernig. Er fliesst in Zungen und traegt Schleifspuren.
        let zug = stoff_lagen(vec3f(stoff_dreh(0.6) * w, 7.0), vec3f(0.70, 0.075, 1.0), 3, o.punkt).wert;
        let film = schlamm * smoothstep(-0.02, 0.16, stoff_lagen(ort + 17.0, vec3f(0.34), 4, o.punkt).wert - 0.25 * zug);
        stoff_schlammfilm = film;
        rau = mix(rau, mix(0.62, 0.42, film), schlamm);
        c *= 1.0 - 0.15 * schlamm * (1.0 - film);
        // Stellenweise ist die Haut des Schlamms geknittert, dort blitzt die Sonne in vielen
        // kleinen Lichtern. Dazwischen liegt er glatt.
        let knitter = film * smoothstep(-0.10, 0.22, stoff_lagen(ort + 37.0, vec3f(0.21), 3, o.punkt).wert) * stoff_sichtbar(0.018, o.punkt);
        h = mix(h, 0.20 * h + 0.0045 * stoff_lagen(ort + 27.0, vec3f(0.055), 4, o.punkt).glatt, film) + 0.003 * schlamm * zug * stoff_sichtbar(0.05, o.punkt);
        if knitter > 0.0 { h += 0.0038 * knitter * stoff_lagen(ort + 33.0, vec3f(0.018), 3, o.punkt).glatt; }
    }
    return StoffFlaeche(c, rau, h, 0.0, stoff_streu(0.20 * weite, weite, an));
}

// Laub sammelt sich in Mulden, Kuppen bleiben kahl. `w` in m auf der Flaeche. Wer
// Blaetter als Koerper streut, nimmt dieselben Flecken.
fn stoff_laubfeld(w: vec2f, punkt: f32) -> f32 { return stoff_lagen(vec3f(w, 2.0) + 7.0, vec3f(0.80, 0.80, 1.0), 4, punkt).wert; }
// Fern stehen die Flecken dicht hintereinander und wuerden zu Streifen, darum gleichen
// sie sich allmaehlich an.
fn stoff_laubruhe(punkt: f32) -> f32 { return 1.0 - 0.8 * smoothstep(0.02, 0.25, punkt * stoff_flach); }
fn stoff_laubmenge(streu: f32, feld: f32) -> f32 {
    let s = min(streu, 1.0);
    return clamp(s * (1.0 + (4.2 * (1.0 - s) + 0.35) * feld), 0.0, 1.0);
}

// Wie weit statt der Flecken aus mittlerem Ton noch Laub gemalt wird. Aus der Kachel geht
// das in jede Entfernung: Ihre Verkleinerungen mitteln die Blaetter von selbst, darum
// endet das Laub nirgends an einer Linie. Ohne Kachel bleibt nur der Ton.
fn stoff_laubnah(punkt: f32) -> f32 { return select(stoff_nah(punkt), 1.0, STOFF_KACHEL_DA); }

fn stoff_boden(o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let nah = stoff_laubnah(o.punkt);
    if nah <= 0.0 { return stoff_boden_fern(o, b); }
    let f = stoff_boden_nah(o, b);
    if nah >= 1.0 { return f; }
    return stoff_mischen(stoff_boden_fern(o, b), f, nah);
}
// Erde allein, fern ohne Kruemel und Steinchen.
fn stoff_erdboden(o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let nah = stoff_nah(o.punkt);
    var fern: StoffFlaeche;
    if nah < 1.0 { fern = stoff_erde_fern(o, b, stoff_lagen(o.p + o.saat * 23.0, vec3f(0.62), 3, stoff_fernpunkt(o.punkt)).wert); }
    if nah <= 0.0 { return fern; }
    let f = stoff_erde(o, b);
    if nah >= 1.0 { return f; }
    return stoff_mischen(fern, f, nah);
}
// Flaechenanteil, den alle Lagen Laub zusammen decken.
// Die Lagen decken je rund ein Fuenftel, ihre Dichten bilden eine geometrische Reihe.
fn stoff_laubdeckung(menge: f32) -> f32 {
    let m = clamp(menge, 1e-3, 0.98);
    let q = pow(m, 0.17);
    return 1.0 - exp(-0.26 * m * (1.0 - pow(q, 12.0)) / (1.0 - q));
}
fn stoff_laubnaesse(nass: f32) -> vec3f { return mix(vec3f(1.0), vec3f(0.48, 0.44, 0.42), smoothstep(0.0, 0.9, nass)); }
fn stoff_boden_fern(o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let ort = o.p + o.saat * 23.0;
    if b.streu <= 0.0 { return stoff_erde_fern(o, b, stoff_lagen(ort, vec3f(0.62), 3, o.punkt).wert); }
    let weit = stoff_lagen(vec3f(ort * stoff_bodenachsen(o), 9.0), vec3f(2.6, 2.6, 1.0), 3, o.punkt).wert;
    return stoff_laub_fern(stoff_erde_fern(o, b, weit), o, b);
}
fn stoff_laub_fern(f: StoffFlaeche, o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let w = (o.p + o.saat * 23.0) * stoff_bodenachsen(o);
    let feld = stoff_lagen(vec3f(w, 2.0) + 7.0, vec3f(0.80, 0.80, 1.0), 3, o.punkt).wert;
    let weit = stoff_lagen(vec3f(w, 9.0), vec3f(2.6, 2.6, 1.0), 3, o.punkt).wert;
    let deckt = stoff_laubdeckung(stoff_laubmenge(b.streu, feld));
    let nass = max(b.feuchte, o.nass);
    let ton = STOFF_LAUBMITTEL * 0.80 * stoff_laubnaesse(nass) * (1.0 + 0.6 * feld + 0.5 * weit + 0.9 * stoff_rausch(vec3f(w, 4.0), vec3f(0.075, 0.075, 1.0), o.punkt).wert);
    // Im Uebergang zaehlt ihn schon die nahe Fassung.
    if stoff_laubnah(o.punkt) <= 0.0 { stoff_fernschatten(0.10 * deckt, 0.0); }
    return StoffFlaeche(mix(f.farbe, ton, deckt), mix(f.rauheit, mix(0.62, 0.30, nass), deckt), f.hoehe, 0.0, f.streu + stoff_streu(0.0045 * deckt, 0.04, 0.0));
}

// Was die Lagen Laub an einer Stelle zeigen, noch ohne den Grund darunter.
struct StoffLaub {
    // Schon mit der Deckung malgenommen, trocken.
    farbe: vec3f,
    // Anteil, an dem der Grund frei liegt, fuer Farbe und Form.
    frei: f32,
    frei_h: f32,
    hoehe: f32,
    // Licht, das zwischen den Blaettern bis zum Grund kommt.
    licht: f32,
    // Schlagschatten auf den Blaettern und auf dem Grund.
    dunkel: f32,
    wurf: f32,
    // Ab dieser Menge liegt das oberste Blatt da, malgenommen wie die Farbe.
    schwelle: f32,
}

// Gitterzelle auf ihre Stelle in der ersten Kachel zurueck. Das Gitter faellt nach
// (g.x, g.y) und nach (-g.y, g.x) Schritten auf sich selbst.
fn stoff_umlauf(nr: vec2i, g: vec2i) -> vec2i {
    let n = dot(g, g);
    let u = vec2i(dot(nr, g), dot(nr, vec2i(-g.y, g.x)));
    let k = vec2i(floor(vec2f(u) / f32(n) + 1e-5));
    return nr - k.x * g - k.y * vec2i(-g.y, g.x);
}

// Zellweite je Lage in m, von oben nach unten: ganze Blaetter jeder Groesse, dazwischen
// drei Lagen Stiele und Zweige, zuunterst Bruchstuecke.
const STOFF_LAUBLAGEN = array<f32, 12>(0.098, 0.124, 0.114, 0.062, 0.140, 0.082, 0.101, 0.049, 0.114, 0.034, 0.022, 0.027);
// Ab einer Menge von 0,74 ist jede Zelle einer Blattlage belegt.
const STOFF_LAUBFUELLE = 1.35;
// Wenig Laub sind einzelne Blaetter und Kruemel. Erst viel Laub hat tiefe Lagen.
fn stoff_lagenkraft(k: i32) -> f32 { return select(1.0 + 0.17 * f32(k), 1.9, k >= 9); }

// Blaetter liegen in vielen Lagen, von oben nach unten gemalt, bis alles deckt. Je
// Lage steht hoechstens ein Stueck in einer gedrehten Zelle. Jedes hebt sich
// verschieden stark vom Grund ab: Flache werfen fast keinen Schatten, gerollte einen
// breiten. `weg` ist der Versatz zur Sonne bei 4,5 mm Hoehe. `ab` laesst obere Lagen
// weg, `kachel` ueber 0 macht das Bild nach so vielen m nahtlos.
fn stoff_blattlagen(w: vec2f, menge: f32, nass: f32, koerper: f32, weg: vec2f, ab: i32, kachel: f32, punkt: f32) -> StoffLaub {
    // Zacken und Flecken je Blatt sind fern feiner als ein Bildpunkt.
    let fein = 1.0 - smoothstep(0.0024, 0.0038, punkt);
    var frei = 1.0;
    var frei_h = 1.0;
    var licht = 1.0;
    var wurf = 0.0;
    var dunkel = 0.0;
    var schwelle = 0.0;
    var c = vec3f(0.0);
    var h = 0.0;
    let sonnig = any(weg != vec2f(0.0));
    // Feucht und morsch ist nur, was unter anderem liegt.
    let haufen = smoothstep(0.15, 0.65, menge);
    for (var k = ab; k < 12; k++) {
        let lage = f32(k);
        let tief = lage / 11.0;
        // Die oberen Lagen sind vom letzten Jahr, erst darunter zerfaellt das Laub.
        let moder = tief * tief * haufen;
        let stiele = k == 1 || k == 4 || k == 8;
        var zelle = STOFF_LAUBLAGEN[k];
        var dreh = stoff_dreh(2.4 * lage + 0.3);
        var gitter = vec2f(0.0);
        if kachel > 0.0 {
            // Nur Gitter, die nach einer Kachelbreite auf sich selbst fallen.
            gitter = round(kachel / zelle * dreh[0]);
            zelle = kachel / length(gitter);
            dreh = mat2x2f(gitter / length(gitter), vec2f(-gitter.y, gitter.x) / length(gitter));
        }
        let r = dreh * w / zelle + vec2f(3.7, 9.1) * lage;
        var nr = vec2i(floor(r));
        if kachel > 0.0 { nr = stoff_umlauf(nr, vec2i(gitter)); }
        let a = zufall3(vec3i(nr, 110 + k));
        // Blaetter der obersten Lage weichen den Koerpern eines nach dem andern.
        let kraft = stoff_lagenkraft(k);
        let da_noch = STOFF_LAUBFUELLE * pow(menge, kraft) * select(1.0, 1.0 - koerper, k == 0) * select(1.0, 0.85, stiele);
        if a.x >= da_noch { continue; }
        let voll = min((da_noch - a.x) * 12.0, 1.0);
        let e = zufall3(vec3i(nr, 130 + k));
        let i = zufall3(vec3i(nr, 170 + k));
        let zweig = stiele || i.x > 0.94;
        // Trockene Blaetter rollen sich ein und zeigen nur einen Streifen.
        let rolle = (1.0 - 0.75 * nass) * smoothstep(0.35, 1.0, i.y) * (1.0 - 0.6 * tief);
        // Wie weit sich das Stueck vom Grund hebt, 0 flach, 1 rund 9 mm.
        let hebt = select(0.06 + 0.24 * e.y * e.y + 0.70 * rolle, 0.10 + 0.25 * e.y, zweig) * (1.0 - 0.5 * nass);
        let reicht = max(0.0025 + 0.018 * hebt, max(2.0 * hebt * length(weg) + 0.0010 + punkt, 1.5 * punkt));
        let lang = voll * zelle * select(select(0.56 + 0.41 * a.y, mix(0.14, 0.50, haufen) + mix(0.80, 0.46, haufen) * a.y * a.y * a.y, k >= 9), 0.40 + 0.57 * a.y, zweig);
        // Zuerst der Umkreis, dann die Breite: Die meisten Blaetter liegen daneben.
        let ab_mitte = (fract(r) - 0.5) * zelle - 0.9 * (zelle - lang) * (e.xy - 0.5);
        let umkreis = 0.53 * lang + reicht;
        if dot(ab_mitte, ab_mitte) > umkreis * umkreis { continue; }
        let g = zufall3(vec3i(nr, 150 + k));
        let breit = select(lang * (0.42 + 0.20 * a.z) * (1.0 - 0.45 * rolle), 0.0010 + 0.0085 * a.z * a.z * a.z * a.z, zweig);
        // Unten ist das meiste zerbrochen.
        let ganz = i.z > 0.26 + 0.64 * tief;
        let riss = vec3f(normalize(e.xy - 0.5 + 1e-4), select((0.02 + 0.24 * g.z) * lang, 1.0, ganz || zweig));
        let eigen = stoff_dreh(6.283185 * g.x);
        var q = eigen * ab_mitte;
        // Verwunden: Die Mittelrippe ist gebogen.
        let bogen = select(1.2, 0.9, zweig) * (e.z - 0.5) / lang;
        q.y += bogen * q.x * q.x;
        if abs(q.y) > 0.62 * breit + reicht { continue; }
        // Unten liegt, was laenger liegt.
        let alter = clamp(mix(0.08 + 0.60 * g.y, 0.62 + 0.38 * g.y, moder), 0.0, 1.0);
        let bucht = select(0.24, 0.6, zweig) * breit;
        var zahn = 0.0;
        if fein > 0.0 && !zweig { zahn = fein * (0.10 + 0.24 * moder) * breit * stoff_wert(vec3f(q / bucht, 7.0 * g.z), punkt / bucht); }
        let d = stoff_streustueck(q, lang, breit, riss, zweig) + zahn;
        // Der Rand steigt in der Hoehe ueber fuenf Bildpunkte an. Steiler zerfiele er in
        // der Neigung zu Strichen, die bei jeder Bewegung kippen.
        let halb = max(0.0012, 2.5 * punkt);
        let stufe = smoothstep(-0.4 * halb, 1.6 * halb, d);
        let da = smoothstep(-0.5 * punkt, 0.5 * punkt, d);
        if max(stufe, da) > 0.0 {
            let rippe = stoff_linie(abs(q.y), 0.018 * breit, punkt) * smoothstep(0.0, 0.004, d);
            // Seitennerven laufen schraeg zur Spitze.
            let nerv_an = stoff_sichtbar(0.022 * lang, punkt);
            var nerv = 0.0;
            if nerv_an > 0.0 && !zweig { nerv = nerv_an * pow(0.5 + 0.5 * cos(6.283185 * (q.x - 0.75 * abs(q.y)) / (0.055 * lang)), 4.0); }
            var fleck = 0.0;
            if fein > 0.0 { fleck = fein * stoff_lagen(vec3f(q + 0.3 * g.xy, 5.0 * g.z), vec3f(0.030, 0.022, 1.0), 3, punkt).wert; }
            var ton = stoff_blattfarbe(clamp(alter + min(alter, 0.35) * fleck, 0.0, 1.0), g.z) * (0.70 + 0.60 * e.x) * (1.0 + 0.45 * fleck);
            // Ein Drittel zeigt die mattere Unterseite.
            if i.y < 0.35 { ton *= vec3f(1.22, 1.17, 1.12); }
            ton *= 1.0 - 0.13 * nerv;
            ton = mix(ton, vec3f(0.17, 0.145, 0.065), 0.6 * rippe * (1.0 - moder));
            // Die eingerollte Haelfte liegt im eigenen Schatten.
            ton *= 1.0 - 0.6 * rolle * smoothstep(-0.05, 0.30, q.y / breit);
            // Stiele sind strohhell, Zweige graubraun.
            if zweig { ton = mix(vec3f(0.36, 0.27, 0.165), vec3f(0.105, 0.075, 0.052), smoothstep(0.45, 0.75, g.z)) * (0.75 + 0.5 * e.x) * (1.0 - 0.45 * moder); }
            // Zwischen den Lagen ist es feucht und dunkel.
            ton *= 1.0 - 0.46 * moder;
            c += frei * da * licht * ton;
            schwelle += frei * da * pow(a.x / (STOFF_LAUBFUELLE * select(1.0, 0.85, stiele)), 1.0 / kraft);
            dunkel += frei * da * wurf;
            frei *= 1.0 - da;
            // Der Rand liegt auf, gehoben ist die Mitte oder bei gerollten eine Seite.
            // So hat ein flaches Blatt keine Kante, die ringsum gleich leuchtet.
            let quer = 2.0 * q.y / breit;
            let woelbt = smoothstep(0.0, 0.45 * breit, d) * (0.45 + 0.35 * quer * select(1.0, -1.0, e.y > 0.5) + 0.9 * rolle * quer * quer);
            // In die Hoehe duerfen nur Formen ueber drei Bildpunkten, sonst zerfallen
            // sie in der Normale zu Punkten.
            let form = select(0.0090 * hebt * woelbt + 0.10 * hebt * dot(q, (e.zy - 0.5)) + 0.0005 * (0.4 + hebt) * fleck, 0.0006 + 0.35 * breit * (1.0 - quer * quer) * smoothstep(4.0, 9.0, breit / punkt), zweig);
            h += frei_h * stufe * (0.0016 * (1.0 - tief) + form);
            frei_h *= 1.0 - stufe;
            if max(frei, frei_h) < 0.004 { break; }
        }
        // Verdeckung: schmal unter flachen, breit und tief unter gehobenen Blaettern.
        let saum = 0.0011 + 0.0105 * hebt;
        licht *= 1.0 - (0.18 + 0.44 * hebt) * exp(-max(-d, 0.0) / saum);
        if sonnig { wurf = max(wurf, 0.85 * smoothstep(-0.0008 - punkt - 0.003 * hebt, 0.0008 + punkt, stoff_streustueck(q + 2.0 * hebt * (eigen * dreh * weg), lang, breit, riss, zweig))); }
    }
    return StoffLaub(c, frei, frei_h, h, licht, dunkel, wurf, schwelle);
}

// Flecken mit eigenem Versatz in der Kachel, sonst saehe man die Wiederholung. `hin`
// laeuft vom einen zum anderen.
struct StoffKachelort { a: vec2f, b: vec2f, hin: f32 }
fn stoff_kachelort(w: vec2f, punkt: f32) -> StoffKachelort {
    // Schmale Flecken zerschnitten viele Blaetter an ihrem Rand, darum rund 40 cm breit.
    let feld = 3.5 * (0.5 + stoff_wert(vec3f(w / 1.3, 6.5), stoff_fernpunkt(punkt) / 1.3));
    let i = floor(feld);
    let uv = w / STOFF_KACHELWEITE;
    return StoffKachelort(uv + zufall3(vec3i(i32(i), 7, 901)).xy, uv + zufall3(vec3i(i32(i) + 1, 7, 901)).xy, smoothstep(0.15, 0.85, feld - i));
}
// Das hoehere Stueck gewinnt, darum laeuft die Grenze um Blaetter herum.
fn stoff_kachelwahl(hin: f32, hoeher: f32) -> f32 { return smoothstep(-0.10, 0.10, hin - 0.5 + 3.6 * hoeher * hin * (1.0 - hin)); }

// Mittlerer Schatten, den Laub auf sich und den Grund wirft, bei 45 Grad Sonne.
const STOFF_LAUBSCHATTEN = 0.03;

// Dasselbe aus der vorgerechneten Kachel, fuer Bildpunkte ueber 0,6 mm. Drei Dichten
// liegen bereit. Ein Blatt der dichteren gilt, sobald die Menge seine Schwelle
// erreicht, so kommen Blaetter einzeln dazu, statt durchzuscheinen.
fn stoff_laub_aus_kachel(w: vec2f, menge: f32, weg: vec2f, punkt: f32) -> StoffLaub {
    let lod = log2(max(punkt / STOFF_KACHELPUNKT, 1.0));
    let stelle = stoff_kachelort(w, punkt);
    let uv_a = stelle.a;
    let uv_b = stelle.b;
    let dicht = select(select(0, 1, menge > STOFF_KACHELMENGEN.x), 2, menge > STOFF_KACHELMENGEN.y);
    // Wo ein Texel der Verkleinerung mehrere Blaetter mittelt, sagt seine Schwelle nichts
    // mehr. Dort zaehlt, wie weit die Menge zwischen den beiden Dichten liegt.
    let einzeln = 1.0 - smoothstep(0.006, 0.030, punkt);
    let stufen = vec4f(0.0, STOFF_KACHELMENGEN, STOFF_KACHELVOLL);
    let gemittelt = clamp((menge - stufen[dicht]) / (stufen[dicht + 1] - stufen[dicht]), 0.0, 1.0);
    // Die Form eine Stufe groeber: Eine Neigung braucht mehrere Bildpunkte.
    let ruhig = lod + 1.2 + log2(stoff_flach);
    let form_a = stoff_kachelabruf(uv_a, 2 * dicht + 1, ruhig);
    let form_b = stoff_kachelabruf(uv_b, 2 * dicht + 1, ruhig);
    let t = stoff_kachelwahl(stelle.hin, form_b.x - form_a.x);
    let form = mix(form_a, form_b, t);
    let ort = select(uv_a, uv_b, t > 0.5);
    let farbe = mix(stoff_kachelabruf(uv_a, 2 * dicht, lod), stoff_kachelabruf(uv_b, 2 * dicht, lod), t);
    var l = StoffLaub(farbe.rgb * farbe.rgb, 1.0 - farbe.a, 1.0 - farbe.a, mix(STOFF_KACHELHOEHE.x, STOFF_KACHELHOEHE.y, form.x), form.y, 0.0, 0.0, form.z);
    // Blaetter ueber der Schwelle weichen dem, was die duennere Dichte dort zeigt.
    var liegt = gemittelt;
    if einzeln > 0.0 { liegt = mix(gemittelt, smoothstep(-0.04, 0.04, menge * max(farbe.a, 0.02) - mix(stoff_kachelabruf(uv_a, 2 * dicht + 1, lod).z, stoff_kachelabruf(uv_b, 2 * dicht + 1, lod).z, t)), einzeln); }
    // Fuer die Farbe darf der Rand eines Blatts scharf sein, fuer die Hoehe nicht: Aus
    // einer Stufe von einem Bildpunkt werden in der Neigung Striche.
    let liegt_h = mix(gemittelt, smoothstep(-0.15, 0.15, menge * max(form.a, 0.02) - form.z), einzeln);
    if dicht > 0 {
        let duenn = stoff_kachelabruf(ort, 2 * dicht - 2, lod);
        let tiefer = stoff_kachelabruf(ort, 2 * dicht - 1, ruhig);
        l.farbe = mix(duenn.rgb * duenn.rgb, l.farbe, liegt);
        l.frei = 1.0 - mix(duenn.a, farbe.a, liegt);
        l.hoehe = mix(mix(STOFF_KACHELHOEHE.x, STOFF_KACHELHOEHE.y, tiefer.x), l.hoehe, liegt_h);
        l.frei_h = 1.0 - mix(tiefer.a, form.a, liegt_h);
        l.licht = mix(tiefer.y, form.y, liegt);
    } else {
        l.farbe *= liegt;
        l.frei = 1.0 - farbe.a * liegt;
        l.hoehe *= liegt_h;
        l.frei_h = 1.0 - form.a * liegt_h;
        l.licht = mix(1.0, form.y, liegt);
    }
    // Schlagschatten sind hier schmaler als ein Texel, es bleibt ihr Mittel.
    l.wurf = min(STOFF_LAUBSCHATTEN * length(weg) / 0.0045, 0.5);
    l.dunkel = (1.0 - l.frei) * l.wurf;
    // Gewoelbte Blaetter fangen mehr Licht als die ebene Flaeche, die in der Ferne von
    // ihnen bleibt. Gemessen fehlten ihr rund 12 %.
    l.farbe *= 1.0 + 0.13 * smoothstep(0.003, 0.030, punkt);
    return l;
}

// Nah rechnet dasselbe Muster wie die Kachel an derselben Stelle. Wer sich bueckt, sieht
// die Blaetter schaerfer werden und keine anderen auftauchen.
fn stoff_laub_wie_kachel(w: vec2f, menge: f32, nass: f32, weg: vec2f, punkt: f32) -> StoffLaub {
    let ort = stoff_kachelort(w, punkt);
    var uv = select(ort.a, ort.b, ort.hin > 0.5);
    if ort.hin > 0.0 && ort.hin < 1.0 {
        // Welches der beiden Stuecke gilt, entscheiden dieselben Hoehen wie in der Kachel.
        let dicht = select(select(0, 1, menge > STOFF_KACHELMENGEN.x), 2, menge > STOFF_KACHELMENGEN.y);
        let ruhig = log2(max(punkt / STOFF_KACHELPUNKT, 1.0)) + 1.2 + log2(stoff_flach);
        let hoeher = stoff_kachelabruf(ort.b, 2 * dicht + 1, ruhig).x - stoff_kachelabruf(ort.a, 2 * dicht + 1, ruhig).x;
        uv = select(ort.a, ort.b, stoff_kachelwahl(ort.hin, hoeher) > 0.5);
    }
    return stoff_blattlagen(fract(uv) * STOFF_KACHELWEITE, menge, nass, 0.0, weg, 0, STOFF_KACHELWEITE, punkt);
}

fn stoff_laub(o: StoffOrt, b: StoffBoden, w: vec2f, menge: f32, nass: f32) -> StoffLaub {
    let weg = 0.0045 * (stoff_weg * stoff_bodenachsen(o));
    if !STOFF_KACHEL_DA { return stoff_blattlagen(w, menge, nass, b.koerper, weg, 0, 0.0, o.punkt); }
    let fern = smoothstep(0.0005, 0.0010, o.punkt);
    if fern >= 1.0 { return stoff_laub_aus_kachel(w, menge, weg, o.punkt); }
    let l = stoff_laub_wie_kachel(w, menge, nass, weg, o.punkt);
    if fern <= 0.0 { return l; }
    let k = stoff_laub_aus_kachel(w, menge, weg, o.punkt);
    return StoffLaub(mix(l.farbe, k.farbe, fern), mix(l.frei, k.frei, fern), mix(l.frei_h, k.frei_h, fern),
        mix(l.hoehe, k.hoehe, fern), mix(l.licht, k.licht, fern), mix(l.dunkel, k.dunkel, fern), mix(l.wurf, k.wurf, fern), 0.0);
}

// Boden samt Laub.
fn stoff_boden_nah(o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    let w = (o.p + o.saat * 23.0) * stoff_bodenachsen(o);
    let feld = stoff_laubfeld(w, stoff_fernpunkt(o.punkt)) * stoff_laubruhe(o.punkt);
    let menge = stoff_laubmenge(b.streu, feld);
    if menge <= 0.0 { return stoff_erdboden(o, b); }
    let nass = max(b.feuchte, o.nass);
    // Ohne Kachel ergaebe das Raster der Lagen fern ein Webmuster.
    let an = select(stoff_sichtbar(0.024, o.punkt), 1.0, STOFF_KACHEL_DA);
    var l = StoffLaub(vec3f(0.0), 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0);
    if an > 0.0 { l = stoff_laub(o, b, w, menge, nass); }
    // Unter geschlossenem Laub braucht es keine Erde.
    if an >= 1.0 && max(l.frei, l.frei_h) < 0.004 {
        stoff_dunkel = max(stoff_dunkel, l.dunkel);
        return StoffFlaeche(l.farbe * stoff_laubnaesse(nass) * (1.0 + 0.40 * stoff_wert(vec3f(w / 2.6, 9.0), stoff_fernpunkt(o.punkt) / 2.6)), mix(0.62, 0.30, nass), l.hoehe, 0.0, stoff_laubstreu(l, o.punkt));
    }
    // In schmalen Luecken der Kachel genuegt der Ton der Erde.
    var f: StoffFlaeche;
    if STOFF_KACHEL_DA && o.punkt > 0.0023 && l.frei < 0.30 { f = stoff_erde_fern(o, b, 0.0); } else { f = stoff_erdboden(o, b); }
    return stoff_laub_ueber(f, l, o, w, feld, menge, nass, an);
}

// Streut Laub ueber eine fertige Flaeche, auch ueber Sand, Fels und Grenzen
// dazwischen. Aus `b` zaehlen nur Feuchte, Streudichte und `koerper`.
fn stoff_laub_auf(f: StoffFlaeche, o: StoffOrt, b: StoffBoden) -> StoffFlaeche {
    if b.streu <= 0.0 { return f; }
    let nah = stoff_laubnah(o.punkt);
    if nah <= 0.0 { return stoff_laub_fern(f, o, b); }
    let w = (o.p + o.saat * 23.0) * stoff_bodenachsen(o);
    let feld = stoff_laubfeld(w, stoff_fernpunkt(o.punkt)) * stoff_laubruhe(o.punkt);
    let menge = stoff_laubmenge(b.streu, feld);
    if menge <= 0.0 { return f; }
    let nass = max(b.feuchte, o.nass);
    let an = select(stoff_sichtbar(0.024, o.punkt), 1.0, STOFF_KACHEL_DA);
    var l = StoffLaub(vec3f(0.0), 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0);
    if an > 0.0 { l = stoff_laub(o, b, w, menge, nass); }
    let mit = stoff_laub_ueber(f, l, o, w, feld, menge, nass, an);
    if nah >= 1.0 { return mit; }
    return stoff_mischen(stoff_laub_fern(f, o, b), mit, nah);
}

// Neigung der Blaetter, die fern im Bildpunkt untergeht.
fn stoff_laubstreu(l: StoffLaub, punkt: f32) -> f32 { return (1.0 - l.frei) * stoff_streu(0.0045, 0.04, stoff_sichtbar(0.04, punkt)); }

fn stoff_laub_ueber(grund: StoffFlaeche, l: StoffLaub, o: StoffOrt, w: vec2f, feld: f32, menge: f32, nass: f32, an: f32) -> StoffFlaeche {
    if any(stoff_weg != vec3f(0.0)) { stoff_dunkel = max(stoff_dunkel, an * (l.dunkel + 0.8 * l.frei * l.wurf)); }
    let dunkler = stoff_laubnaesse(nass);
    let glatt = mix(0.62, 0.30, nass);
    // Von Ort zu Ort liegt helleres und dunkleres Laub, das traegt bis in die Ferne.
    let c = l.farbe * dunkler * (1.0 + 0.40 * stoff_wert(vec3f(w / 2.6, 9.0), stoff_fernpunkt(o.punkt) / 2.6));
    // Zwischen den Blaettern: Bruchstuecke auf dem Grund.
    var f = grund;
    // Unter Laub liegt der Grund tiefer. Setzte das auf einmal ein, liefe um jede
    // kahle Stelle eine Stufe.
    let senke = 0.002 * smoothstep(0.0, 0.35, menge);
    let bruch = 0.75 * menge * menge;
    let krume = stoff_lagen(vec3f(w, 1.0), vec3f(0.011, 0.011, 1.0), 4, o.punkt).wert;
    f.farbe = mix(f.farbe, stoff_blattfarbe(0.86, 0.5) * dunkler * (1.0 + 1.8 * krume), bruch);
    // In die Luecken eines Haufens faellt kaum Licht.
    f.farbe *= 1.0 - 0.55 * menge * menge;
    f.hoehe += 0.0016 * krume * bruch;
    let rau = (1.0 - l.frei) * glatt + l.frei * f.rauheit;
    if an >= 1.0 { return StoffFlaeche(c + l.frei * l.licht * f.farbe, rau, l.hoehe + l.frei_h * (f.hoehe - senke), l.frei * f.metall, l.frei * f.streu + stoff_laubstreu(l, o.punkt)); }
    // Fern bleibt der Anteil der Blaetter mit ihrem mittleren Ton.
    let deckt = stoff_laubdeckung(menge);
    let fern = mix(f.farbe, STOFF_LAUBMITTEL * dunkler * 0.80 * (1.0 + 0.6 * feld + 0.5 * stoff_lagen(vec3f(w, 9.0), vec3f(2.6, 2.6, 1.0), 4, o.punkt).wert + 0.9 * stoff_rausch(vec3f(w, 4.0), vec3f(0.075, 0.075, 1.0), o.punkt).wert), deckt);
    stoff_fernschatten(0.10 * deckt, an);
    return StoffFlaeche(mix(fern, c + l.frei * l.licht * f.farbe, an), mix(mix(f.rauheit, glatt, deckt), rau, an),
        mix(f.hoehe, l.hoehe + l.frei_h * (f.hoehe - senke), an), (1.0 - deckt) * f.metall, mix(f.streu, 0.0, an * deckt) + stoff_streu(0.0045 * deckt, 0.04, an));
}

// --- Grenzen zwischen zwei Boeden ------------------------------------------------

// Wahrscheinlichkeit nach Gumbel: Wer je Art eine solche Zahl zum Logarithmus des
// Anteils zaehlt und die groesste nimmt, trifft jede Art genau nach ihrem Anteil.
fn stoff_los(r: StoffRausch, streuung: f32) -> f32 {
    return -log(max(log(1.0 + exp(-1.702 * r.wert / streuung)), 1e-6));
}

// Entscheidet, welcher Boden an dieser Stelle liegt. `anteile` sind Erde, Fels und
// Sand, zusammen 1 oder weniger genau. Nah entstehen Zungen und Inseln von einem
// Meter bis zu wenigen Zentimetern, fern bleiben die Anteile. Reiner Boden kommt
// unveraendert zurueck.
fn stoff_grenze(o: StoffOrt, anteile: vec3f) -> vec3f {
    let summe = max(anteile.x + anteile.y + anteile.z, 1e-6);
    var a = max(anteile, vec3f(0.0)) / summe;
    a = select(a, vec3f(0.0), a < vec3f(0.01));
    a /= a.x + a.y + a.z;
    if max(a.x, max(a.y, a.z)) >= 1.0 { return a; }
    // Streuung von sechs Lagen.
    const STREUUNG = 0.2205;
    var los = vec3f(-1e3);
    var fehlt = 0.0;
    for (var k = 0; k < 3; k++) {
        if a[k] <= 0.0 { continue; }
        let r = stoff_lagen(o.p + vec3f(3.1, 7.7, 5.3) * f32(k + 1), vec3f(1.3), 6, o.punkt);
        los[k] = log(a[k]) + stoff_los(r, STREUUNG);
        fehlt = r.fehlt / (STREUUNG * STREUUNG);
    }
    los -= max(los.x, max(los.y, los.z));
    // Ein schmaler Streifen, in dem beide Boeden gemischt liegen. Breiter wirkte er wie
    // aufgesprueht, und dort kosten beide.
    var w = exp(los / 0.38);
    w /= w.x + w.y + w.z;
    // Wenige Hundertstel eines Bodens sieht niemand, sie kosten aber seinen ganzen Stoff.
    w = max(w - 0.08, vec3f(0.0));
    w /= w.x + w.y + w.z;
    return mix(w, a, clamp(fehlt, 0.0, 1.0));
}

// Legt loses Material auf festeres: Mit wachsendem Anteil steigt ein Pegel, fuellt
// zuerst die Mulden und deckt zuletzt die Kuppen. Steine ragen so lange heraus.
fn stoff_schicht(unten: StoffFlaeche, oben: StoffFlaeche, anteil: f32, o: StoffOrt) -> StoffFlaeche {
    if anteil <= 0.0 { return unten; }
    if anteil >= 1.0 { return oben; }
    const HUB = 0.006;
    const WEICH = 0.0015;
    let pegel = (2.0 * anteil - 1.0) * (HUB + WEICH);
    // Beide Koerner liegen durcheinander: Zum Relief des Grundes kommt eine
    // koernige Schwelle. Kruemel zaehlen so viel wie Flecken, sonst entstehen Kleckse.
    let fleck = stoff_lagen(o.p + 17.0, vec3f(0.16), 3, o.punkt);
    let kruemel = stoff_lagen(o.p + 29.0, vec3f(0.017), 3, o.punkt);
    let schwelle = clamp(0.35 * unten.hoehe + HUB * (0.45 * fleck.wert + kruemel.wert) / 0.32, -HUB, HUB);
    let nah = clamp(1.0 - kruemel.fehlt / 0.0479, 0.0, 1.0);
    let deckt = mix(anteil, smoothstep(-WEICH, WEICH, pegel - schwelle), nah);
    // Staub des einen faerbt den anderen.
    var f = stoff_mischen(unten, oben, deckt);
    f.farbe = mix(f.farbe, mix(unten.farbe, oben.farbe, anteil), 0.55);
    return f;
}

// Dellen und verwehte Tritte in trockenem Sand, Hoehe in m bei `staerke` 1. Nur fuer
// Sand, dessen Form kein anderes Paket rechnet.
fn stoff_sandform(o: StoffOrt, staerke: f32) -> f32 {
    if staerke <= 0.0 { return 0.0; }
    let ort = o.p + o.saat * 29.0;
    let krumm = ort + 0.09 * stoff_schub(ort / 0.6, o.punkt / 0.6);
    let grat = stoff_lagen(krumm, vec3f(0.52), 3, o.punkt).wert;
    let gross = stoff_lagen(ort + 4.0, vec3f(2.3), 2, o.punkt).wert;
    return staerke * (0.050 * gross - 0.075 * sqrt(grat * grat + 0.0016) + 0.012 * stoff_lagen(ort + 6.0, vec3f(0.14), 3, o.punkt).wert);
}

// Der naechste von neun verstreuten Punkten auf der Flaeche, Weite 1. Fuer Dinge,
// die obenauf liegen, das kostet ein Drittel von `stoff_zellen`.
struct StoffFund { mitte: f32, weg: vec2f, wahl: vec3f }
fn stoff_fund(p: vec2f, saat: i32) -> StoffFund {
    let i = vec2i(floor(p));
    var nah = 1e9;
    var weg = vec2f(0.0);
    var wahl = vec2i(0);
    for (var k = 0; k < 9; k++) {
        let z = i + vec2i(k % 3, k / 3) - 1;
        let v = vec2f(z) + 0.1 + 0.8 * zufall3(vec3i(z, saat)).xy - p;
        let d = dot(v, v);
        if d < nah { nah = d; weg = v; wahl = z; }
    }
    return StoffFund(sqrt(nah), weg, zufall3(vec3i(wahl, saat + 977)));
}

// Wie `stoff_fund`, aber nur bis 0,75 Weiten zuverlaessig, dafuer mit vier statt neun Zellen.
fn stoff_fund_nah(p: vec2f, saat: i32) -> StoffFund {
    let i = vec2i(floor(p - 0.5));
    var nah = 1e9;
    var weg = vec2f(0.0);
    var wahl = vec2i(0);
    for (var k = 0; k < 4; k++) {
        let z = i + vec2i(k & 1, k >> 1u);
        let v = vec2f(z) + 0.25 + 0.5 * zufall3(vec3i(z, saat)).xy - p;
        let d = dot(v, v);
        if d < nah { nah = d; weg = v; wahl = z; }
    }
    return StoffFund(sqrt(nah), weg, zufall3(vec3i(wahl, saat + 977)));
}

// Sand ohne Form: Farbe, Mischung der Koerner und Stuecke darin. Rippeln, Spuren
// und Naesse rechnet das Paket `sand`.
struct StoffSand {
    // Anteil dunkler Koerner aus Lava, der Rest ist Korallenkalk.
    vulkan: f32,
    // Muscheln und Korallenstuecke von 3 bis 15 mm, 0..1.
    stuecke: f32,
    // Mittleres Korn in m.
    korn: f32,
    // Mittlerer Ton der hellen Koerner.
    ton: vec3f,
}
// Ton von Korallensand, wo keine Welt einen anderen vorgibt. Siehe `Sandart::KORALLE`.
const STOFF_KORALLE = vec3f(0.620, 0.560, 0.475);

// Ton eines Korns nach seiner Art, `z` drei Zufallszahlen.
fn stoff_kornton(vulkan: f32, ton: vec3f, z: vec3f) -> vec3f {
    if z.x < vulkan {
        // Basalt und Glas, dazwischen gruener Olivin.
        let olivin = step(0.970, z.y);
        return mix(vec3f(0.050, 0.049, 0.049) * (0.6 + 0.8 * z.z), vec3f(0.13, 0.14, 0.050), olivin);
    }
    // Koralle und Kalkalge creme bis weiss, Splitter rosa, wenig Rot. Im Mittel `ton`.
    // Zwischen dunklen Koernern faellt weniger Licht auf die hellen.
    var hell = ton * mix(vec3f(0.80, 0.79, 0.78), vec3f(1.22, 1.25, 1.27), z.z);
    if z.y > 0.80 { hell = ton * vec3f(1.12, 0.90, 0.82) * (0.80 + 0.40 * z.z); }
    if z.y > 0.997 { hell = vec3f(0.42, 0.10, 0.07); }
    return hell * (1.0 - 0.4 * vulkan);
}
// Licht laeuft in Sand durch viele Koerner, darum faerben schon wenige dunkle das
// Gemisch. Der Ton folgt dem Produkt und nicht der Summe der Anteile.
fn stoff_sandmittel(vulkan: f32, ton: vec3f) -> vec3f { return pow(ton, vec3f(1.0 - vulkan)) * pow(vec3f(0.051, 0.050, 0.049), vec3f(vulkan)); }

// Dunkles und helles Korn sind verschieden schwer. Wind und Wasser trennen sie zu Zungen
// mit klarem Rand, gemischt bleibt nur wenig. Macht aus dem mittleren Anteil den am Ort.
fn stoff_sandzungen(o: StoffOrt, mittel: f32) -> f32 {
    let vulkan = clamp(mittel, 0.0, 1.0);
    if vulkan <= 0.0 || vulkan >= 1.0 { return vulkan; }
    let ort = o.p + o.saat * 29.0;
    let weit = stoff_fernpunkt(o.punkt);
    let zungen = stoff_lagen(ort + 0.25 * stoff_schub(ort / 1.1, weit / 1.1) + 2.0, vec3f(3.6, 0.85, 1.6), 6, weit);
    let dunkel = stoff_deckung(zungen, -0.1296 * log(vulkan / (1.0 - vulkan)), 0.16);
    return mix(vulkan, mix(0.45, 0.96, dunkel), min(6.0 * vulkan * (1.0 - vulkan), 1.0));
}

fn stoff_sand(o: StoffOrt, s: StoffSand) -> StoffFlaeche {
    let ort = o.p + o.saat * 29.0;
    let weit = stoff_fernpunkt(o.punkt);
    let wolke = stoff_lagen(ort, vec3f(0.70), 5, weit).wert;
    let vulkan = stoff_sandzungen(o, s.vulkan);
    let weite = 1.25 * clamp(s.korn, 0.0002, 0.004);
    let an = stoff_sichtbar(weite, o.punkt);
    var c = stoff_sandmittel(vulkan, s.ton) * (1.0 + 0.16 * wolke);
    var h = 0.0;
    if an > 0.0 {
        let z = stoff_zellen(ort / weite, 121);
        c = mix(c, stoff_kornton(vulkan, s.ton, z.wahl) * mix(0.62, 1.08, smoothstep(0.0, 0.25, z.rand)), an);
        h = an * 0.45 * weite * (1.0 - z.mitte);
    }
    // Gemischte Haufen Koerner bleiben als feines Rauschen.
    if an < 1.0 && o.punkt < 1.6 * weite { c *= 1.0 + 0.30 * (1.0 - an) * stoff_lagen(ort, vec3f(2.4 * weite), 3, o.punkt).wert; }
    var rau = mix(0.95 - 0.23 * vulkan, 0.38, smoothstep(0.3, 1.0, o.nass));
    let nah = stoff_nah(o.punkt);
    let nasston = mix(vec3f(1.0), vec3f(0.52, 0.47, 0.43), smoothstep(0.0, 0.9, o.nass));
    // Alles Weitere ist hier laengst feiner als ein Bildpunkt.
    if nah <= 0.0 {
        let teile = s.stuecke * 0.04 * (1.0 - 0.65 * vulkan);
        return StoffFlaeche(mix(c, vec3f(0.66, 0.58, 0.49), teile) * nasston, rau, 0.0, 0.0, stoff_streu(0.45 * weite, weite, 0.0));
    }
    let fein = stoff_lagen(ort + 9.0, vec3f(0.016), 3, o.punkt).wert;
    // Haufen gleicher Koerner sieht man noch, wenn das einzelne Korn zu klein ist.
    c *= 1.0 + 0.12 * fein + (0.10 + 0.22 * vulkan) * stoff_lagen(ort + 13.0, vec3f(0.0052), 2, o.punkt).wert;
    let w = ort * stoff_bodenachsen(o);
    // Bruchkorn von 1 bis 2 mm liegt zwischen dem feinen und bleibt laenger einzeln sichtbar.
    let bruch = stoff_sichtbar(0.0021, o.punkt);
    if bruch > 0.0 {
        let zelle = 0.0023;
        let z = stoff_fund_nah(w / zelle, 125);
        let r = 0.20 + 0.26 * z.wahl.z;
        // Kantig und verschieden lang.
        let q = stoff_dreh(40.0 * z.wahl.x) * z.weg;
        let d = min(r - z.mitte, min(r * (0.55 + 0.45 * z.wahl.y) - abs(q.y), 0.92 * r - abs(0.8 * q.x + 0.6 * q.y))) * zelle;
        let da = bruch * step(fract(13.0 * z.wahl.x), 0.62 + 0.6 * wolke) * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        c = mix(c, stoff_kornton(vulkan, s.ton, z.wahl) * (0.78 + 0.34 * clamp(d / (0.5 * r * zelle), 0.0, 1.0)), 0.8 * da);
        h += 0.35 * da * max(d, 0.0) * stoff_formsichtbar(zelle, o.punkt);
    }
    var nest = 0.4;
    // Grobe Koerner und Splitter. In hellem Sand sind es Schalen und rosa Korallen,
    // selten etwas Dunkles, in dunklem Kalk, Olivin und Basalt.
    let sprenkel = stoff_sichtbar(0.0045, o.punkt);
    if sprenkel > 0.0 {
        let zelle = 0.0068;
        let z = stoff_fund(w / zelle, 123);
        // Laenglich und eckig, der laengste rund 5 mm.
        let r = 0.0004 + 0.0021 * z.wahl.y * z.wahl.y * z.wahl.y;
        let q = stoff_dreh(40.0 * z.wahl.z) * (z.weg * zelle);
        let schlank = 0.30 + 0.65 * fract(17.0 * z.wahl.z);
        let d = min(r * schlank - abs(q.y), r - abs(q.x) - 0.5 * abs(q.y));
        let da = sprenkel * step(z.wahl.x, 0.24 - 0.08 * vulkan + 1.3 * fein + 0.8 * wolke) * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        let art = fract(7.0 * z.wahl.z);
        var auf_hell = mix(vec3f(0.80, 0.77, 0.73), vec3f(0.62, 0.42, 0.36), step(0.62, art));
        auf_hell = mix(auf_hell, vec3f(0.20, 0.165, 0.14), step(0.86, art));
        var auf_dunkel = mix(vec3f(0.44, 0.40, 0.34), vec3f(0.085, 0.092, 0.036), step(0.40, art));
        auf_dunkel = mix(auf_dunkel, vec3f(0.11, 0.10, 0.10), step(0.70, art));
        c = mix(c, mix(auf_hell, auf_dunkel, step(0.5, vulkan)) * (0.75 + 0.35 * clamp(3.0 * d / r, 0.0, 1.0)), 0.9 * da);
        h += 0.5 * da * max(d, 0.0) * smoothstep(4.0, 8.0, r * schlank / o.punkt);
    }
    // Angespuelte Halme und Stengel, meist in Nestern.
    let halme = select(0.0, stoff_sichtbar(0.0070, o.punkt), s.stuecke > 0.0);
    if halme > 0.0 {
        let zelle = 0.046;
        let z = stoff_fund(w / zelle, 124);
        let q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
        let lang = 0.005 + 0.030 * z.wahl.y * z.wahl.y;
        let dick = 0.00035 + 0.0007 * fract(9.1 * z.wahl.y);
        let bogen = q.y + (fract(3.7 * z.wahl.z) - 0.5) * 1.4 * q.x * q.x / lang;
        let d = min(dick - abs(bogen), 0.5 * lang - abs(q.x));
        let dicht = clamp(0.30 + 1.6 * wolke, 0.05, 0.75) * min(3.0 * s.stuecke, 1.0);
        let da = halme * step(z.wahl.x, dicht) * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        let art = fract(5.3 * z.wahl.y);
        c = mix(c, mix(mix(vec3f(0.085, 0.050, 0.034), vec3f(0.22, 0.12, 0.070), art), vec3f(0.42, 0.33, 0.20), step(0.80, art)), 0.9 * da);
        h += 0.0008 * halme * step(z.wahl.x, dicht) * stoff_stufe(d, 0.0008, o.punkt) * smoothstep(4.0, 8.0, 2.0 * dick / o.punkt);
    }
    if s.stuecke > 0.0 && nah > 0.0 { nest = mix(nest, smoothstep(-0.05, 0.30, stoff_lagen(ort + 5.0, vec3f(0.35), 3, o.punkt).wert), nah); }
    let gross = stoff_sichtbar(0.009, o.punkt);
    let mittel = s.stuecke * nest * 0.10 * (1.0 - 0.65 * vulkan);
    if s.stuecke > 0.0 && gross > 0.0 {
        let zelle = 0.017;
        let z = stoff_fund(w / zelle, 122);
        // Scherben: laenglich und auf einer Seite hohl.
        let q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
        let lang = 0.0035 + 0.0090 * z.wahl.y * z.wahl.y;
        let schmal = lang * (0.35 + 0.35 * fract(7.3 * z.wahl.z));
        let hohl = q.y + 0.35 * q.x * q.x / lang;
        let d = schmal * (0.5 - 0.5 * length(vec2f(2.0 * q.x / lang, 2.0 * hohl / schmal))) + 0.0005 * stoff_wert(vec3f(q / 0.0016, z.wahl.x), o.punkt / 0.0016);
        let da = gross * step(z.wahl.x, 0.75 * s.stuecke * nest * (1.0 - 0.65 * vulkan)) * stoff_stufe(d, 0.0004, o.punkt);
        let art = fract(5.1 * z.wahl.y);
        var ton = mix(vec3f(0.74, 0.70, 0.63), vec3f(0.60, 0.42, 0.33), smoothstep(0.55, 0.85, art));
        ton = mix(ton, vec3f(0.24, 0.17, 0.13), step(0.92, art));
        // Zuwachsstreifen.
        ton *= 1.0 + 0.22 * stoff_sichtbar(0.0012, o.punkt) * sin(6.283185 * hohl / 0.0012);
        c = mix(c, ton, da);
        // Der Rand steigt ueber fuenf Bildpunkte an, schmalere Scherben sind flach.
        let halb = max(0.0004, 2.5 * o.punkt);
        let da_h = step(z.wahl.x, 0.75 * s.stuecke * nest * (1.0 - 0.65 * vulkan)) * smoothstep(-0.4 * halb, 1.6 * halb, d) * smoothstep(5.0, 10.0, schmal / o.punkt);
        h += da_h * (0.0010 + 0.6 * max(d, 0.0));
        rau = mix(rau, 0.45, da);
    }
    c = mix(mix(c, vec3f(0.66, 0.58, 0.49), mittel), c, gross);
    c *= nasston;
    return StoffFlaeche(c, rau, h, 0.0, stoff_streu(0.45 * weite, weite, an));
}
