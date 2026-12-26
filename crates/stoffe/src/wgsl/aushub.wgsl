// --- Gegrabener Boden --------------------------------------------------------------
// Grubenwand und Schuettung. Braucht `grund.wgsl` und `boden.wgsl`, keine Bindungen
// darueber hinaus und nichts aus `brand.wgsl`. Der teuerste Boden: gehoert in einen
// eigenen Durchlauf, der nur gegrabene Stellen zeichnet. Farben und Tiefen geschaetzt.

struct StoffTiefe {
    // Unter der gewachsenen Oberflaeche in m, senkrecht gemessen. Auf Haufen negativ.
    tiefe: f32,
    // Ueber diese Strecke klingt der Humus ab, in m.
    humus_dick: f32,
    // Von hier senkrecht bis zum Fels in m, sehr gross ohne Fels.
    fels_in: f32,
    // 0 gewachsen mit Schichten, 1 lose geschuettet.
    lose: f32,
    // Humus in der Schuettung, 0 helle Erde, 1 reiner Humus.
    humus_lose: f32,
}

// Schnitt durch den Boden oder Aushub: dunkler Humus mit Faserwurzeln, darunter hellere
// Erde mit dickeren Wurzeln, Schollen und Steinen.
// Mit Tiefe 0 und ohne lose Erde kommt genau `stoff_boden` heraus.
//
// `o.n` waehlt nur die Richtung des Musters und darf darum geglaettet sein. Zwischen 55
// und 65 Grad geht der Blick von oben weich in den auf die Wand ueber, ebenso die beiden
// Wandrichtungen ineinander.
fn stoff_aushub(o: StoffOrt, boden: StoffBoden, s: StoffTiefe) -> StoffFlaeche {
    // An einer gegrabenen Wand haelt kein Laub: ab 25 Grad weniger, ab 35 Grad keines.
    var b = boden;
    b.streu *= 1.0 - max(s.lose, smoothstep(0.003, 0.012, s.tiefe)) * stoff_laubrutscht(o.n, o.unten);
    let fest = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(o.unten.x) > 0.7);
    let a = normalize(fest - o.unten * dot(fest, o.unten));
    let q = cross(o.unten, a);
    let na = dot(o.n, a);
    let nq = dot(o.n, q);
    let wand = 1.0 - smoothstep(0.42, 0.57, abs(dot(o.n, o.unten)));
    let seite = smoothstep(0.35, 0.65, na * na / max(na * na + nq * nq, 1e-6));
    let anteil = vec3f(1.0 - wand, wand * seite, wand * (1.0 - seite));
    var f = StoffFlaeche(vec3f(0.0), 0.0, 0.0, 0.0, 0.0);
    for (var k = 0; k < 3; k++) {
        if anteil[k] <= 0.0 { continue; }
        var n = -o.unten;
        if k == 1 { n = a; }
        if k == 2 { n = q; }
        let g = stoff_aushub_richtung(StoffOrt(o.p, n, o.punkt, o.saat, o.alter, o.nass, o.unten), b, s, wand);
        f = StoffFlaeche(f.farbe + anteil[k] * g.farbe, f.rauheit + anteil[k] * g.rauheit, f.hoehe + anteil[k] * g.hoehe, 0.0, f.streu + anteil[k] * g.streu);
    }
    return f;
}

// 1, wo eine gegrabene Flaeche zu steil fuer Laub ist. Auch fuer Aufrufer, die Laub selbst
// auflegen: Von oben gezeichnet zoege es sich an der Wand in die Laenge.
fn stoff_laubrutscht(n: vec3f, unten: vec3f) -> f32 { return 1.0 - smoothstep(0.819, 0.906, abs(dot(n, unten))); }

fn stoff_aushub_richtung(o: StoffOrt, b: StoffBoden, s: StoffTiefe, wand: f32) -> StoffFlaeche {
    // Ein Fussabdruck drueckt den Boden nur ein, erst ab einigen Zentimetern ist gegraben.
    let offen = max(s.lose, smoothstep(0.005, 0.070, s.tiefe));
    let ort = o.p + o.saat * 23.0;
    let w = ort * stoff_bodenachsen(o);
    let dick = max(s.humus_dick, 0.01);
    // Die Schichtgrenze laeuft in Taschen und Zungen, nirgends als Linie.
    let zunge = stoff_lagen(ort + 81.0, vec3f(0.34, 0.20, 0.34), 5, o.punkt).wert;
    let tief = max(s.tiefe + 1.6 * dick * zunge * smoothstep(0.0, dick, s.tiefe), 0.0);
    var u = stoff_boden_in_tiefe(b, tief, dick);
    u.eisen = clamp(b.eisen + 0.15 * smoothstep(dick, 4.0 * dick, tief), 0.0, 1.0);
    // Zuerst, was oben liegt: Haeufchen von einigen Zentimetern, am Rand koernig. Ein Blatt
    // steckt so mit einer Seite darin. Ganz verdeckter Boden wird nicht gerechnet.
    var liegt = s.lose;
    var fuss = 0.0;
    var hub = 0.0;
    if s.lose > 0.0 && s.lose < 1.0 {
        let haeufchen = stoff_lagen(ort + 89.0, vec3f(0.19), 3, o.punkt);
        let saum = stoff_wert((ort + 29.0) / 0.011, o.punkt / 0.011);
        let feld = StoffRausch(haeufchen.wert + 0.07 * saum, haeufchen.fehlt, 0.0);
        let grenze = mix(0.62, -0.62, s.lose);
        let da = smoothstep(0.0, 0.06, s.lose);
        liegt = max(da * stoff_deckung(feld, grenze, 0.025), smoothstep(0.92, 1.0, s.lose));
        // Am Fuss des Haeufchens liegt schmaler Schatten.
        fuss = da * stoff_deckung(feld, grenze - 0.045, 0.05);
        hub = 0.012 * smoothstep(0.0, 0.35, feld.wert - grenze) * stoff_formsichtbar(0.06, o.punkt * stoff_flach);
    }
    var f = StoffFlaeche(vec3f(0.0), 0.95, 0.0, 0.0, 0.0);
    if liegt < 1.0 {
        f = stoff_boden(o, u);
        // Der Unterboden hat kaum noch Humus zwischen den Koernern und ist heller.
        f.farbe *= (1.0 + 0.22 * smoothstep(1.5 * dick, 5.0 * dick, tief)) * (1.0 - 0.45 * fuss);
    }
    if liegt > 0.0 {
        var locker = stoff_schuettung(o, b, s.humus_lose, wand);
        locker.hoehe += hub;
        f = stoff_mischen(f, locker, liegt);
    }

    // Schollen: Beim Stechen bricht die Erde in Stuecke von einigen Zentimetern. Nur an der
    // Wand, auf flachem Grund sind sie wirkliche Form.
    let lang = o.punkt * stoff_flach;
    for (var k = 0; k < 2; k++) {
        if wand * offen * (1.0 - s.lose) <= 0.0 { break; }
        let zelle = select(0.034, 0.075, k == 1);
        let an = wand * offen * (1.0 - s.lose) * stoff_sichtbar(0.6 * zelle, o.punkt);
        if an <= 0.0 { continue; }
        let z = stoff_fund_nah(w / zelle, 160 + k);
        if z.wahl.x > 0.35 { continue; }
        let q = stoff_dreh(6.283185 * z.wahl.z) * z.weg * vec2f(1.0, 1.25);
        // Ein Vieleck mit ausgebrochenem Rand. Oben schraeg abgebrochen statt gewoelbt.
        let bruch = stoff_lagen(ort + 85.0 + z.wahl, vec3f(0.45 * zelle), 3, o.punkt).wert;
        let kante = max(max(abs(q.x), abs(q.y)), 0.74 * (abs(q.x) + abs(q.y))) + 0.30 * bruch;
        let r = 0.22 + 0.22 * z.wahl.y;
        // Der Abbruch braucht einige Bildpunkte, sonst wird die Normale kantig.
        let kuppe = (1.0 - smoothstep(r - max(0.28 * r, 6.0 * lang / zelle), r, kante)) * (1.0 - smoothstep(0.40, 0.55, z.mitte)) * clamp(0.70 + dot(q, z.wahl.xy - 0.5) / r + 0.8 * bruch, 0.0, 1.0);
        f.farbe *= 1.0 + an * (0.28 * (z.wahl.z - 0.5) * smoothstep(0.0, 0.4, kuppe) - 0.35 * smoothstep(1.3 * r, r, kante) * (1.0 - kuppe));
        f.hoehe += wand * offen * (1.0 - s.lose) * stoff_formsichtbar(r * zelle, lang) * 0.15 * zelle * kuppe;
    }

    // Faserwurzeln durchziehen den Humus dicht, darunter werden sie selten.
    let dichte = offen * mix(exp(-tief / (1.8 * dick)), 0.32 * s.humus_lose, s.lose);
    if dichte > 0.02 && liegt < 1.0 {
        // Fern bleibt ihr mittlerer Anteil, sonst endeten die Fasern an einer Linie.
        let einzeln = 1.0 - smoothstep(0.0012, 0.0038, o.punkt);
        var faser = 0.0;
        if einzeln > 0.0 {
            let krumm = ort + 0.012 * stoff_schub(ort / 0.06, o.punkt / 0.06);
            for (var k = 0; k < 2; k++) {
                let da = smoothstep(0.20, 0.80, dichte + 0.9 * stoff_wert(ort / 0.08 + 3.0 * f32(k), o.punkt / 0.08));
                if da <= 0.0 { continue; }
                let faden = stoff_rausch(krumm + 11.0 * f32(k), vec3f(select(0.046, 0.030, k == 1)), o.punkt);
                faser = max(faser, da * stoff_spalt(faden, 0.030, 0.012, o.punkt));
            }
        }
        faser = (1.0 - liegt) * mix(0.10 * smoothstep(0.20, 0.80, dichte), faser, einzeln);
        f.farbe = mix(f.farbe, vec3f(0.27, 0.185, 0.115), 0.65 * faser);
        f.hoehe += 0.0008 * einzeln * faser * stoff_formsichtbar(0.0030, lang);
    }
    // Einzelne Wurzeln von 2 bis 9 mm, an der Wand abgeschnitten oder laengs freigelegt.
    let zelle = 0.13;
    let an = offen * stoff_sichtbar(0.012, o.punkt);
    if an > 0.0 {
        let z = stoff_fund_nah(w / zelle, 165);
        let q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
        let halb = 0.0010 + 0.0035 * z.wahl.y * z.wahl.y;
        let weit = zelle * (0.18 + 0.32 * fract(7.7 * z.wahl.y));
        let quer = q.y + 0.10 * zelle * sin(q.x * 6.0 / zelle + 6.0 * z.wahl.z) * (z.wahl.y - 0.3);
        // Zur Spitze duenner.
        let d = min(halb * (0.65 - 0.35 * q.x / weit) - abs(quer), weit - abs(q.x));
        let da = an * step(z.wahl.x, 0.60 * mix(exp(-tief / (4.0 * dick)), 0.45 * s.humus_lose + 0.10, s.lose)) * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        let rund = sqrt(clamp(1.0 - quer * quer / (halb * halb), 0.0, 1.0));
        f.farbe = mix(f.farbe, mix(vec3f(0.125, 0.078, 0.048), vec3f(0.34, 0.235, 0.145), z.wahl.z) * (0.65 + 0.45 * rund), 0.92 * da);
        f.hoehe += da * halb * rund * stoff_formsichtbar(2.0 * halb, lang);
        f.rauheit = mix(f.rauheit, 0.78, da);
    }
    return f;
}

// Frisch geschaufelte Erde, Vorbild erde-locker.jpg: Kruemel vieler Groessen haften zu
// Brocken, dazwischen dunkle Loecher. Eine Farbe, die Form macht das Bild. Ab 12 mm sind
// Brocken auf flachem Grund wirkliche Form und fehlen hier, an der Wand sind alle gemalt.
fn stoff_schuettung(o: StoffOrt, b: StoffBoden, humus: f32, wand: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 23.0;
    let w = ort * stoff_bodenachsen(o);
    let lang = o.punkt * stoff_flach;
    let wolke = stoff_lagen(ort, vec3f(0.62), 3, o.punkt).wert;
    // Humus und helle Erde liegen in Brocken nebeneinander.
    let brocken = stoff_lagen(ort + 83.0, vec3f(0.085), 3, o.punkt).wert;
    var u = b;
    u.humus = clamp(humus + 1.3 * brocken * (0.08 + humus * (1.0 - humus)), 0.0, 1.0);
    var ton = stoff_erdton(u, 0.4 * wolke).rgb;
    let klumpig = stoff_lagen(ort + 3.0, vec3f(0.030), 4, o.punkt);
    let gries = stoff_lagen(ort + 12.0, vec3f(0.0040), 2, o.punkt);
    ton *= 1.0 + 0.55 * gries.wert;
    // Loecher zwischen den Brocken.
    let loch = stoff_deckung(StoffRausch(-klumpig.wert, klumpig.fehlt, 0.0), 0.20, mix(0.20, 0.07, wand));
    var licht = 1.0 - mix(0.34, 0.62, wand) * loch;
    // 0 im Loch, 1 oben auf einem Brocken.
    var oben = 0.5 * (1.0 - loch);
    var h = 0.010 * klumpig.glatt - 0.0030 * loch * stoff_formsichtbar(0.012, lang) + 0.0016 * gries.glatt;
    var zellen = array<f32, 5>(0.0036, 0.0078, 0.0170, 0.0340, 0.0750);
    var anteile = array<f32, 5>(0.95, 0.82, 0.55, 0.42, 0.34);
    // Liegend sind grobe Brocken meist wirkliche Form, gemalt bleiben einzelne dazwischen.
    var flach = array<f32, 5>(1.0, 1.0, 0.8, 0.45, 0.20);
    for (var k = 0; k < 5; k++) {
        let zelle = zellen[k];
        let an = stoff_sichtbar(0.55 * zelle, o.punkt) * mix(flach[k], 1.0, wand);
        if an <= 0.0 { continue; }
        // Je Groesse anders gedreht, sonst fielen die Gitter zusammen auf.
        let z = stoff_fund_nah(stoff_dreh(0.7 + 1.1 * f32(k)) * w / zelle, 180 + k);
        if z.wahl.x > anteile[k] { continue; }
        let r = 0.20 + 0.24 * z.wahl.y;
        let q = stoff_dreh(6.283185 * z.wahl.z) * z.weg * vec2f(1.0, 1.0 + 0.5 * fract(7.1 * z.wahl.y));
        let weg = length(q) / r;
        // Bis zur Grenze der Zelle und bis zum doppelten Umkreis ist alles ausgelaufen.
        let innen = an * (1.0 - smoothstep(0.42, 0.62, z.mitte)) * (1.0 - smoothstep(1.5, 2.0, weg));
        if innen <= 0.0 { continue; }
        // Der Rand ist aus kleineren Kruemeln, nicht gezogen. Den kleinsten genuegt der Gries.
        var rau = gries.wert;
        if k > 1 { rau = stoff_lagen(ort + 85.0 + 3.0 * z.wahl, vec3f(0.9 * r * zelle), 2, o.punkt).wert; }
        let m = weg * (1.0 + 0.55 * rau);
        let p = clamp(1.0 - m * m, 0.0, 1.0);
        h += innen * stoff_formsichtbar(1.6 * r * zelle, lang) * 0.62 * r * zelle * p * (1.5 - 0.5 * p) * (1.0 + 0.4 * rau);
        // Oben hell und trocken, am Fuss liegt Schatten.
        licht = mix(licht, max(licht, 0.86 + 0.22 * z.wahl.z), innen * smoothstep(0.0, 0.5, p));
        oben = mix(oben, 1.0, innen * p * select(0.3, 1.0, k > 1));
        licht *= 1.0 - 0.46 * innen * smoothstep(0.80, 1.02, m) * exp(-max(m - 1.0, 0.0) / 0.30);
    }
    // Wo Kruemel feiner als ein Bildpunkt sind, bleibt der mittlere Schatten.
    licht *= mix(0.80, 1.0, stoff_sichtbar(0.0050, o.punkt));
    let naesse = stoff_erdnaesse(u, wolke, o.nass);
    // Wasser zwischen den Kruemeln macht die Erde satter. Glanz haben nur die Kuppen, sonst
    // laege der Himmel als grauer Schleier darauf.
    let satt = pow(max(ton, vec3f(1e-4)) / max(max(ton.r, max(ton.g, ton.b)), 1e-4), vec3f(0.30 * naesse.a));
    return StoffFlaeche(ton * satt * licht * naesse.rgb, mix(0.96, mix(0.92, 0.48, smoothstep(0.45, 0.95, oben)), naesse.a), h, 0.0, stoff_streu(0.0040, 0.012, stoff_formsichtbar(0.012, o.punkt)));
}

// Anteil Fels am Grund einer Grube. Zuerst ragen Kuppen heraus, zuletzt liegt er frei.
// Der Aufrufer mischt sein Gestein mit `stoff_schicht` oder `mix` darunter.
fn stoff_felsanteil(o: StoffOrt, fels_in: f32) -> f32 {
    if fels_in > 0.30 { return 0.0; }
    let feld = stoff_lagen(o.p + 87.0, vec3f(0.42), 5, o.punkt);
    return stoff_deckung(feld, mix(-0.75, 0.62, smoothstep(0.0, 0.30, fels_in)), 0.02);
}
