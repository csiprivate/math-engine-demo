
// --- Tauwerk, Tuch, Leder, Palmdach -------------------------------------------

// Lage im Schlag eines Seils: ganze Zahlen sind Rillen, dazwischen liegt je eine
// Litze. `x` laengs in m, `winkel` in Umdrehungen, `r` Halbmesser.
fn stoff_seillauf(x: f32, winkel: f32, r: f32, saat: f32) -> f32 { return 3.0 * winkel + 3.0 * x / (6.2 * r) + saat; }
// Abstand der Oberflaeche von der Achse durch `r`, 1 auf der Kuppe der Litze.
fn stoff_seilprofil(lauf: f32) -> f32 {
    let u = fract(lauf) - 0.5;
    return 0.83 + 0.17 * pow(0.5 + 0.5 * cos(6.283185 * u), 0.6);
}

// Umriss eines nahen Seils fuer einen Streifen, der zur Kamera zeigt: Deckung 0..1
// an der Stelle `x` laengs und `quer` zur Achse, beide in m. Er zeigt die Kuppen der
// Litzen und abstehende Fasern. 1,5-mal so breit wie das Seil genuegt. `saat` wie
// im Muster, bei Bauteilen `stoff_stamm(halb, teil).saat` und `x` samt `hoehe`.
fn stoff_seilumriss(x: f32, quer: f32, r: f32, saat: f32, alter: f32, punkt: f32) -> f32 {
    let seite = select(0.5, 0.0, quer > 0.0);
    let rand = r * stoff_seilprofil(stoff_seillauf(x, seite, r, saat));
    let aus = abs(quer) - rand;
    let koerper = 1.0 - smoothstep(-0.5 * punkt, 0.5 * punkt, aus);
    let an = stoff_sichtbar(0.0016, punkt);
    if an <= 0.0 || aus <= 0.0 || aus > 0.5 * r { return koerper; }
    // Haare: Wurzel, Laenge, Neigung und Bogen je Zelle von 0,7 mm.
    const ZELLE = 0.0007;
    let e = aus + 0.10 * r;
    let mitte = i32(floor(x / ZELLE));
    var frei = 1.0;
    for (var k = -8; k <= 8; k++) {
        let nr = mitte + k;
        let h = zufall3(vec3i(nr, i32(saat * 4096.0) + i32(4.0 * seite), 83));
        let g = zufall3(vec3i(nr, i32(saat * 4096.0) + i32(4.0 * seite), 84));
        let lang = r * (0.12 + 0.55 * h.y * h.y * h.y) * (0.6 + 0.8 * alter);
        if e > lang || h.x > 0.55 + 0.35 * alter { continue; }
        let neigung = 3.0 * (g.x - 0.45);
        let bogen = 5.0 * (g.y - 0.5) / r;
        let ort = (f32(nr) + g.z) * ZELLE + neigung * e + bogen * e * e;
        let steil = neigung + 2.0 * bogen * e;
        let dick = 0.00004 * (1.3 - e / lang);
        frei *= 1.0 - stoff_linie(abs(x - ort) / sqrt(1.0 + steil * steil), dick, punkt);
    }
    return max(koerper, an * (1.0 - frei));
}

// Trossenschlag: drei Litzen, Achse x, der Halbmesser folgt aus dem Ort. Die
// Litzen laufen rund 45 Grad schraeg, die Garne darauf fast laengs. Aus der Naehe
// ist Hanf ein wolliges Buendel Fasern, die Garne zeichnen sich nur schwach ab.
fn stoff_tauwerk(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let r = max(length(o.p.yz), 0.0015);
    let winkel = atan2(o.p.z, o.p.y) / 6.283185;
    let lauf = stoff_seillauf(o.p.x, winkel, r, o.saat);
    let u = fract(lauf) - 0.5;
    let litze = i32(floor(lauf)) % 3;
    // Eine Litze ist im Bild rund einen Halbmesser breit. Unter zwei Bildpunkten
    // bleibt nur ihr Mittel.
    let an = stoff_sichtbar(r, o.punkt);
    let rund = sqrt(max(1.0 - 3.6 * u * u, 0.0));
    let rille = mix(0.16, smoothstep(0.36, 0.50, abs(u)), an);
    // Die Litze zur Sonne hin verschattet die Rille. Quer zur Rille steigt `lauf`.
    let um = vec3f(0.0, -o.p.z, o.p.y) / r;
    let steigt = vec3f(3.0 / (6.2 * r), 0.0, 0.0) + um * 3.0 / (6.283185 * r);
    let eng = length(steigt);
    stoff_rille((0.5 - abs(u)) / eng, 0.34 / eng, an * 0.28 * r * smoothstep(3.0, 1.3, length(stoff_weg)), 1.0, -sign(u) * dot(stoff_weg, steigt) / eng, o.punkt);
    // Ort auf der abgewickelten Litze: laengs und quer zum Garn, in m. Der Drall der
    // Litze stellt die Garne um rund 12 Grad schief.
    let bogen = winkel * 6.283185 * r;
    let quer = bogen - 0.21 * o.p.x + 0.35 * r * u * abs(u);
    let laengs = o.p.x + 3.0 * o.saat + 0.21 * bogen;
    let ort = vec3f(o.p.x + 3.0 * o.saat, o.p.yz);
    let auf = vec3f(laengs, quer, 0.37 * f32(litze));
    // Garne: ungleich dick, der Drall in ihnen laeuft entgegen.
    let krumm = quer / 0.0026 + 1.1 * stoff_wert(auf / vec3f(0.050, 0.0060, 1.0), o.punkt / 0.006) + 0.18 * stoff_wert(auf / vec3f(0.012, 0.0024, 1.0) + 5.0, o.punkt / 0.0024);
    let garn_an = stoff_sichtbar(0.0026, o.punkt);
    let q = fract(krumm) - 0.5;
    let garn_rund = mix(0.70, 1.0 - 3.2 * q * q, garn_an);
    let eigen = zufall3(vec3i(i32(floor(krumm)), litze, 61)).x;
    // Fasern in drei Lagen, die feinste schraeg im Garn.
    let faser = stoff_lagen(auf, vec3f(0.020, 0.0010, 1.0), 4, o.punkt).wert;
    let drall = stoff_lagen(vec3f(laengs + 0.9 * quer, quer - 0.45 * laengs, 5.0), vec3f(0.0060, 0.00080, 1.0), 3, o.punkt).wert;
    // Ein Garn ist ein Buendel: Mal liegt es stramm, mal quillt es auf und die
    // Grenze zum Nachbarn verschwindet.
    let stramm = clamp(0.85 + 1.2 * stoff_wert(auf / vec3f(0.030, 0.0050, 1.0) + 11.0, o.punkt / 0.005), 0.55, 1.0);
    let garn = mix(0.76, garn_rund, stramm);
    let wolke = stoff_lagen(ort, vec3f(0.14, 0.05, 0.05), 5, o.punkt).wert;
    // Lose Haare liegen kreuz und quer darueber und fangen Licht.
    let haar_a = stoff_rausch(vec3f(laengs + 0.8 * quer, quer - 0.8 * laengs, 2.0), vec3f(0.013, 0.0016, 1.0), o.punkt);
    let haar_b = stoff_rausch(vec3f(laengs - 1.4 * quer, quer + 1.4 * laengs, 8.0), vec3f(0.011, 0.0019, 1.0), o.punkt);
    let dichte = smoothstep(-0.25, 0.30, wolke + 0.3 * (o.alter - 0.3));
    let haare = dichte * max(stoff_spalt(haar_a, 0.0016, 0.020, o.punkt) * smoothstep(0.02, 0.2, stoff_wert(auf / 0.006 + 3.0, o.punkt / 0.006)),
        stoff_spalt(haar_b, 0.0019, 0.018, o.punkt) * smoothstep(0.05, 0.2, stoff_wert(auf / 0.007 + 9.0, o.punkt / 0.007)));
    var c = mix(farbe, zweit, clamp(smoothstep(0.1, 0.9, o.alter + 0.9 * wolke), 0.0, 1.0));
    c *= (1.0 + 0.8 * faser + 0.6 * drall + 0.6 * wolke) * mix(1.0, 0.88 + 0.24 * eigen, garn_an) * (0.36 + 0.78 * garn);
    c *= 1.0 - 0.72 * rille;
    c = mix(c, c * 1.25 + 0.10 * farbe, 0.30 * haare);
    let h = an * r * 0.36 * rund + garn_an * 0.00082 * garn + 0.00018 * faser + 0.00010 * drall + 0.00004 * haare;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0003, 0.0026, garn_an) + stoff_streu(0.10 * r, r, an));
}

// Ein Faden der Leinwandbindung: Abstand `quer` zur Fadenmitte in Fadenbreiten.
fn stoff_faden(quer: f32) -> f32 { let q = fract(quer) - 0.5; return sqrt(max(1.0 - 3.4 * q * q, 0.0)); }

// Segeltuch in Leinwandbindung, Kette laengs x. Bahnen von 0,58 m mit doppelter
// Naht, Knicke vom Zusammenlegen, Wasserraender und Stockflecken.
// 1 fuer ein stehendes Segel, 0 fuer liegendes oder haengendes Tuch. Vor dem
// Muster setzen, im Streiflicht wirken lose Wellen sonst wie Putz.
var<private> stoff_gespannt: f32 = 0.0;
fn stoff_segeltuch(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let v = select(o.p.y, o.p.z, abs(o.n.y) > 0.7);
    let ort = vec3f(o.p.x + 4.0 * o.saat, v, 0.7 + o.saat);
    const KETTE = 0.00105;
    const SCHUSS = 0.00133;
    let an = stoff_sichtbar(KETTE, o.punkt);
    let dick = stoff_rausch(ort, vec3f(0.09, 0.0013, 1.0), o.punkt).wert + stoff_rausch(ort + 3.0, vec3f(0.0016, 0.09, 1.0), o.punkt).wert;
    var gewebe = 0.62;
    if an > 0.0 {
        // Von Hand gesponnen: Faeden schwanken in Dicke und Lage.
        let k = ort.y / KETTE + 1.6 * stoff_wert(ort / vec3f(0.030, 0.0060, 1.0), o.punkt / 0.006);
        let s = ort.x / SCHUSS + 1.6 * stoff_wert(ort / vec3f(0.0070, 0.035, 1.0) + 5.0, o.punkt / 0.007);
        // Kette und Schuss wechseln sich oben ab. Die Hoehen gehen weich ineinander
        // ueber, jeder Faden ist gesponnen und zeigt schraege Fasern.
        let hebt = sin(3.141593 * s) * sin(3.141593 * k);
        let kette = stoff_faden(k) * (0.62 + 0.38 * hebt);
        let schuss = stoff_faden(s) * (0.62 - 0.38 * hebt);
        let faser = stoff_lagen(vec3f(ort.x + 0.6 * ort.y, ort.y - 0.6 * ort.x, 0.0), vec3f(0.0018, 0.00035, 1.0), 2, o.punkt).wert;
        let mehr = max(0.22 - abs(kette - schuss), 0.0);
        gewebe = mix(0.62, max(kette, schuss) + mehr * mehr + 0.18 * faser, an);
    }
    // Bahn und Naht.
    const BAHN = 0.58;
    let b = v / BAHN;
    let ton = zufall3(vec3i(i32(floor(b)), i32(o.saat * 512.0), 62)).x;
    let rand = fract(b) * BAHN;
    let doppelt = (1.0 - smoothstep(0.030, 0.0312 + o.punkt, rand));
    var stich = 0.0;
    let stich_an = stoff_sichtbar(0.007, o.punkt);
    if doppelt > 0.0 && stich_an > 0.0 {
        let q = abs(abs(rand - 0.015) - 0.010) + 0.12 * (fract(ort.x / 0.0072) - 0.5) * 0.0072;
        stich = stich_an * (1.0 - smoothstep(0.0005, 0.0011, abs(q))) * smoothstep(0.12, 0.25, abs(fract(ort.x / 0.0072) - 0.5) * -1.0 + 0.5);
    }
    // Knicke: schmale Grate, dazwischen flach.
    let knick = stoff_lagen(ort + 0.02 * stoff_schub(ort / 0.10, o.punkt / 0.1), vec3f(0.17), 3, o.punkt).wert;
    let knitter = pow(max(1.0 - 9.0 * abs(knick), 0.0), 2.0) * smoothstep(0.0, 0.3, stoff_wert(ort / 0.23 + 3.0, o.punkt / 0.23));
    let welle = stoff_lagen(ort + 8.0, vec3f(0.34), 3, o.punkt).wert;
    let schmutz = stoff_lagen(ort + 11.0, vec3f(0.26), 6, o.punkt);
    // Getrocknetes Wasser laesst einen dunkleren Rand.
    let kante = abs(schmutz.wert - 0.10);
    let ring = o.alter * (1.0 - smoothstep(0.0, 0.014 + 2.0 * o.punkt, kante)) * smoothstep(-0.1, 0.2, welle);
    let stock = o.alter * stoff_deckung(stoff_lagen(ort + 17.0, vec3f(0.011), 3, o.punkt), mix(0.50, 0.27, smoothstep(-0.1, 0.25, welle)), 0.07);
    var c = mix(farbe, zweit, 0.75 * o.alter * stoff_deckung(schmutz, 0.0, 0.25)) * (0.94 + 0.12 * ton);
    c *= (1.0 + 0.30 * dick + 0.7 * stoff_lagen(ort + 23.0, vec3f(0.0011), 2, o.punkt).wert) * (0.50 + 0.72 * gewebe) * (1.0 - 0.10 * doppelt) * (1.0 + 0.12 * knitter);
    c = mix(c, c * vec3f(0.72, 0.60, 0.44), 0.7 * ring);
    c = mix(c, vec3f(0.055, 0.050, 0.042), 0.55 * stock);
    c = mix(c, zweit * 0.8, 0.6 * stich);
    let h = an * 0.00035 * gewebe + 0.0012 * doppelt + mix(0.0005, 0.00005, stoff_gespannt) * knitter
        + mix(0.010, 0.0025, stoff_gespannt) * welle + 0.0005 * stich + 0.00015 * dick;
    return StoffFlaeche(c, rauheit, h, 0.0, stoff_streu(0.0003, KETTE, an));
}

// Leder, Narbenseite: feines Kuppenbild, Falten quer zu x, Schuerfstellen.
fn stoff_leder(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 9.0;
    let narben = stoff_naepfe(ort + 0.0002 * stoff_schub(ort / 0.002, o.punkt / 0.002), 0.0008, o.punkt) + 0.35 * stoff_naepfe(ort + 0.7, 0.0019, o.punkt);
    let wolke = stoff_lagen(ort, vec3f(0.09), 5, o.punkt).wert;
    // Knitter sind Taeler zwischen den Narben: kurz, vernetzt, quer zur Biegung.
    let falte = stoff_lagen(ort + 0.0012 * stoff_schub(ort / 0.006, o.punkt / 0.006), vec3f(0.0045, 0.013, 0.013), 3, o.punkt);
    let gebogen = smoothstep(-0.15, 0.30, stoff_wert(ort / 0.11 + 4.0, o.punkt / 0.11)) * (0.3 + 0.7 * o.alter);
    let knick = 0.6 * gebogen * pow(max(1.0 - 4.5 * abs(falte.wert), 0.0), 2.0) * stoff_sichtbar(0.0045, o.punkt);
    let schuerf = o.alter * stoff_deckung(stoff_lagen(ort + 7.0, vec3f(0.030, 0.007, 0.007), 5, o.punkt), 0.20, 0.10);
    var c = mix(farbe, zweit, smoothstep(0.0, 0.55, o.alter + 1.2 * wolke)) * (1.0 + 0.7 * wolke) * (1.22 - 0.75 * narben);
    c *= 1.0 - 0.30 * knick;
    c = mix(c, farbe * vec3f(1.15, 1.10, 1.05), 0.35 * schuerf);
    let r = mix(0.80 * rauheit, 0.34, 0.6 * smoothstep(0.0, 0.3, wolke) * (1.0 - schuerf));
    return StoffFlaeche(c, r, -0.00010 * narben - 0.00022 * knick - 0.0001 * schuerf + 0.0010 * wolke, 0.0,
        stoff_streu(0.00006, 0.0011, stoff_sichtbar(0.0011, o.punkt)));
}

// Achsen einer Wand: waagrecht entlang und abwaerts.
fn stoff_wandachsen(o: StoffOrt) -> mat2x3f {
    let quer = cross(o.n, o.unten);
    let lang = length(quer);
    // Auf waagrechten Flaechen gibt es keine Falllinie, dort gilt eine feste.
    let s = select(vec3f(1.0, 0.0, 0.0), quer / max(lang, 1e-4), lang > 0.05);
    let ab = cross(s, o.n);
    return mat2x3f(s, ab * sign(dot(ab, o.unten) + 1e-6));
}
fn stoff_wand(p: vec3f, o: StoffOrt) -> vec2f { return p * stoff_wandachsen(o); }

// Deckung aus Palmblaettern. Reihen ueberlappen wie Schindeln, die obere liegt
// auf der unteren. Von oben nach unten gemalt, bis alles deckt: Jede Lage wirft
// Schatten auf die darunter und steht um ihre Dicke vor.
fn stoff_palmdach(o: StoffOrt, farbe: vec3f, zweit: vec3f, rauheit: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 7.0;
    let achsen = stoff_wandachsen(o);
    let w = ort * achsen;
    // Verschiebung zur Sonne: Eine Lage steht rund 5 mm ueber der naechsten.
    let weg = 0.005 * (stoff_weg * achsen);
    const REIHE = 0.15;
    const SEGMENT = 0.017;
    let an = stoff_sichtbar(SEGMENT, o.punkt);
    let wolke = stoff_lagen(ort, vec3f(0.55), 5, o.punkt).wert;
    let fern = mix(farbe, zweit, smoothstep(0.15, 0.85, o.alter)) * 0.80;
    if an <= 0.0 { return StoffFlaeche(fern * (1.0 + 0.4 * wolke), rauheit, 0.0, 0.0, stoff_streu(0.004, SEGMENT, 0.0)); }
    let krumm = 0.016 * stoff_wert(ort / 0.23, o.punkt / 0.23) + 0.004 * stoff_wert(ort / 0.05, o.punkt / 0.05);
    let grob = i32(floor(w.y / REIHE));
    // Was noch frei ist, fuer Farbe und Hoehe, und das Licht, das so weit kommt.
    var frei = 1.0;
    var frei_h = 1.0;
    var licht = 1.0;
    var wurf = 0.0;
    var dunkel = 0.0;
    var c = vec3f(0.0);
    var h = 0.0;
    for (var k = -2; k <= 5; k++) {
        let nr = grob + k;
        // Jeder Faecher hat eine eigene Richtung.
        let feld = i32(floor(w.x / 0.38 + 0.37 * f32(nr)));
        let z = zufall3(vec3i(nr, 63, feld));
        let ende = f32(nr + 1) * REIHE + 0.10 * (z.z - 0.5);
        let x = (w.x + (0.75 * (z.x - 0.5)) * (w.y - ende) + krumm * (0.4 + z.y)) / SEGMENT + 17.0 * z.y;
        let teil = i32(floor(x));
        let e = zufall3(vec3i(teil, nr, 64));
        // Spitzen enden verschieden, ein Teil ist abgebrochen oder fehlt.
        let bis = ende + 0.20 * (e.x - 0.4) - 0.10 * step(0.86, e.y) - w.y;
        if bis < -0.03 { continue; }
        let e2 = zufall3(vec3i(teil, nr, 65));
        let quer = (fract(x) - 0.5) * SEGMENT;
        // Zur Spitze hin schmal, der Rand franst aus.
        let halb = 0.5 * SEGMENT * (0.72 + 0.20 * e2.x) * smoothstep(-0.004, 0.04 + 0.08 * e2.y, bis)
            + 0.0026 * stoff_wert(vec3f(w.y / 0.016, 7.0 * e.y, sign(quer)), o.punkt / 0.016) * (0.5 + smoothstep(0.15, 0.0, bis));
        // Hinter der Spitze ist nichts mehr, auch nicht in der Mitte.
        let d = min(halb - abs(quer), 0.5 * bis);
        let stufe = stoff_stufe(d, 0.0010, o.punkt);
        if stufe > 0.0 {
            let da = smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
            let faser = stoff_lagen(vec3f(quer + 0.31 * e.z, w.y, 7.0 * e.y), vec3f(0.0030, 0.11, 1.0), 3, o.punkt).wert;
            // Ganze Segmente altern verschieden, Spitzen und Raender zuerst.
            let alt = o.alter + 0.7 * (e.z - 0.5) + 0.5 * wolke + 0.35 * faser + 0.35 * smoothstep(0.12, 0.0, bis) - 0.05;
            var ton = mix(farbe, zweit, smoothstep(0.1, 0.9, alt)) * mix(vec3f(0.62, 0.56, 0.50), vec3f(1.22, 1.20, 1.12), e2.z) * (1.0 + 1.6 * faser);
            ton *= mix(vec3f(0.55, 0.50, 0.44), vec3f(1.0), smoothstep(0.0, 0.035, bis + 0.03 * faser));
            // Trockene Blaetter reissen laengs ein.
            let riss = smoothstep(0.17, 0.30, stoff_rausch(vec3f(quer + 0.7 * e.x, w.y, 5.0 * e2.z), vec3f(0.0042, 0.10, 1.0), o.punkt).wert);
            ton *= 1.0 - 0.6 * riss;
            // Stockflecken sitzen auf dem einzelnen Blatt.
            let stock = smoothstep(0.10, 0.38, stoff_lagen(vec3f(w.y, 3.0 * quer + 5.0 * e.x, 9.0 * e2.y), vec3f(0.060, 0.030, 1.0), 3, o.punkt).wert);
            ton = mix(ton, vec3f(0.085, 0.070, 0.050), 0.65 * stock * o.alter);
            c += frei * da * licht * ton;
            dunkel += frei * da * wurf;
            frei *= 1.0 - da;
            // V-foermig gefaltet mit Mittelrippe.
            let form = 0.0020 * (1.0 - abs(quer) / (0.5 * SEGMENT)) + 0.0010 * faser - 0.0008 * riss + 0.0005 * (1.0 - smoothstep(0.0, 0.0016, abs(quer)));
            h += frei_h * stufe * (0.0012 * (w.y - ende) / REIHE + form);
            frei_h *= 1.0 - stufe;
            if max(frei, frei_h) < 0.01 { break; }
        }
        licht *= 1.0 - 0.22 * exp(-max(-d, 0.0) / 0.0075) * smoothstep(-0.030, 0.0, bis);
        wurf = max(wurf, 0.9 * smoothstep(-0.0010 - o.punkt, 0.0010 + o.punkt, min(halb - abs(quer + weg.x), 0.5 * (bis - weg.y))));
    }
    c += frei * 0.12 * fern;
    h -= frei_h * 0.006;
    if any(weg != vec2f(0.0)) { stoff_dunkel = max(stoff_dunkel, an * (dunkel + frei)); }
    return StoffFlaeche(mix(fern, c, an), rauheit, an * h, 0.0, stoff_streu(0.004, SEGMENT, an));
}
