// --- Wiesengrund ----------------------------------------------------------------
// Gras von oben, wo keine Halme als Koerper stehen: gekreuzte kurze Halme, Stroh und
// Kraut ueber einem fertigen Grund, der in den Luecken durchscheint.

struct StoffWiese {
    // Anteil der Flaeche unter Gras, 1 ist geschlossen.
    dichte: f32,
    // 0 sattgruen, 1 verdorrt.
    trocken: f32,
    // Anteil runder Kraeuter zwischen dem Gras.
    kraut: f32,
}

// Dichte und Trockenheit an dieser Stelle. Wiesen wechseln alle paar Dezimeter.
fn stoff_wiesenfeld(o: StoffOrt, s: StoffWiese) -> vec2f {
    let a = stoff_lagen(o.p + 41.0, vec3f(0.62), 3, stoff_fernpunkt(o.punkt)).wert;
    let b = stoff_lagen(o.p + 53.0, vec3f(1.40), 3, stoff_fernpunkt(o.punkt)).wert;
    let dicht = clamp(s.dichte + (0.25 + 2.6 * s.dichte * (1.0 - s.dichte)) * (a + 0.5 * b), 0.0, 1.0);
    let trocken = clamp(s.trocken + (0.20 + 2.2 * s.trocken * (1.0 - s.trocken)) * (b - 0.4 * a), 0.0, 1.0);
    return vec2f(dicht * step(0.001, s.dichte), trocken);
}

fn stoff_wiese_auf(grund: StoffFlaeche, o: StoffOrt, s: StoffWiese) -> StoffFlaeche {
    if s.dichte <= 0.0 { return grund; }
    let feld = stoff_wiesenfeld(o, s);
    if feld.x <= 0.0 { return grund; }
    // Halme sind rund 2 mm breit. Danach kommt ihr Gewirr aus der Kachel, ohne sie
    // bleibt Rauschen.
    var nah = 1.0 - smoothstep(0.0013, 0.0026, o.punkt);
    // Die Verkleinerungen der Kachel mitteln die Halme bis in jede Ferne.
    if STOFF_KACHEL_DA { nah = 1.0; }
    if nah <= 0.0 { return stoff_wiese_fern(grund, o, s, feld); }
    let f = stoff_wiese_nah(grund, o, s, feld);
    if nah >= 1.0 { return f; }
    return stoff_mischen(stoff_wiese_fern(grund, o, s, feld), f, nah);
}

// Anteil, den alle Halme zusammen decken.
fn stoff_wiesendeckung(dicht: f32) -> f32 { return 1.0 - exp(-2.7 * dicht); }

fn stoff_wiese_fern(grund: StoffFlaeche, o: StoffOrt, s: StoffWiese, feld: vec2f) -> StoffFlaeche {
    // Bueschel von Zentimetern bis Dezimetern.
    let bueschel = stoff_lagen(o.p + 61.0, vec3f(0.115), 3, o.punkt);
    let fein = stoff_lagen(o.p + 67.0, vec3f(0.021), 3, o.punkt).wert;
    let deckt = clamp(stoff_wiesendeckung(feld.x) * (1.0 + 0.9 * bueschel.wert), 0.0, 1.0);
    let ton = mix(stoff_halmfarbe(0.0, 0.5), stoff_halmfarbe(1.0, 0.5), clamp(feld.y + 0.45 * fein, 0.0, 1.0));
    // Zwischen den Halmen ist es dunkel, 0,62 ist das Mittel der nahen Fassung.
    let c = ton * 0.62 * (1.0 + 0.9 * bueschel.wert + 0.8 * fein);
    let an = stoff_sichtbar(0.05, o.punkt);
    return StoffFlaeche(mix(grund.farbe * (1.0 - 0.35 * deckt), c, deckt), mix(grund.rauheit, 0.92, deckt),
        mix(grund.hoehe, grund.hoehe * 0.4 + 0.006 * bueschel.wert + 0.0012 * fein, deckt), (1.0 - deckt) * grund.metall, mix(grund.streu, stoff_streu(0.004, 0.05, an) + 0.05, deckt));
}

const STOFF_KRAUTFARBE = vec3f(0.180, 0.268, 0.041);

// Was die Halme an einer Stelle zeigen, alles mit der Deckung malgenommen.
struct StoffHalme {
    farbe: vec3f,
    // Fuer die Kachel statt der Farbe: Helligkeit, Trockenheit, ab der der Halm Stroh
    // ist, Anteil Kraut und Dichte, ab der der oberste Halm dasteht.
    hell: f32, welkt: f32, kraut: f32, schwelle: f32,
    frei: f32, frei_h: f32, hoehe: f32, licht: f32, dunkel: f32, wurf: f32,
}

// Zelle auf ihre Stelle in der ersten Kachel, `m` hat ganze Zahlen.
fn stoff_gitterumlauf(nr: vec2i, m: mat2x2f) -> vec2i {
    let a = vec2i(m[0]);
    let b = vec2i(m[1]);
    let det = a.x * b.y - b.x * a.y;
    let u = vec2i(b.y * nr.x - b.x * nr.y, a.x * nr.y - a.y * nr.x);
    let k = vec2i(floor(vec2f(u) / f32(det) + 1e-5));
    return nr - k.x * a - k.y * b;
}

// Halme stehen in Bueschen und laufen von deren Mitte nach allen Seiten. Lange schmale
// Zellen mit je einem Halm lagen dagegen in wenigen Richtungen und wirkten gewebt. Je
// Lage steht hoechstens ein Busch in einer Zelle und ragt nicht ueber sie hinaus.
fn stoff_halmlagen(w: vec2f, dicht: f32, trocken: f32, anteil_kraut: f32, weg: vec2f, kachel: f32, punkt: f32) -> StoffHalme {
    const LAGEN = 16;
    let sonnig = any(weg != vec2f(0.0));
    // Ein Halm ist schmaler als die paar Bildpunkte, die eine Neigung braucht. Fern
    // bleibt nur die Form der Buesche.
    let form_an = 1.0 - smoothstep(0.0005, 0.0014, punkt * stoff_flach);
    let halb_h = max(0.0008, 2.0 * punkt);
    var frei = 1.0;
    var frei_h = 1.0;
    var licht = 1.0;
    var wurf = 0.0;
    var huegel = 0.0;
    var f: StoffHalme;
    for (var k = 0; k < LAGEN; k++) {
        let tief = f32(k) / f32(LAGEN - 1);
        // Zwei Lagen Kraut nahe der Oberflaeche, der Rest sind Halme.
        let kraut = k == 2 || k == 5;
        let zelle = select(0.046 + 0.026 * fract(f32(k) * 0.618), 0.026 + 0.004 * f32(k), kraut);
        let dreh = stoff_dreh(2.4 * f32(k) + 0.7);
        var z = dreh * w / zelle + vec2f(3.7, 5.3) * f32(k);
        var nr = vec2i(floor(z));
        if kachel > 0.0 {
            // Ganze Zahl Zellen je Kachel in beiden Richtungen, das Gitter wird dafuer
            // um Bruchteile eines Grads schief.
            let m = mat2x2f(round(kachel * dreh[0] / zelle), round(kachel * dreh[1] / zelle));
            z = m * w / kachel;
            nr = stoff_gitterumlauf(vec2i(floor(z)), m);
        }
        let ab = (fract(z) - 0.5) * zelle;
        let a = zufall3(vec3i(nr, 310 + k));
        let sonne = dreh * weg * (1.0 - tief);
        var d = 0.0;
        var d_schatten = 0.0;
        var hell = 1.0;
        var hoch = 0.0;
        // Ab dieser Trockenheit ist der Halm Stroh, ab dieser Dichte steht er da.
        var welkt = 1.0;
        var schwelle = 0.12;
        var eigen = a.z;
        if kraut {
            if a.x > anteil_kraut * smoothstep(0.1, 0.5, dicht) { continue; }
            // Rundes Blatt mit Kerbe am Stiel.
            let e = zufall3(vec3i(nr, 340 + k));
            let q = ab + 0.25 * zelle * (e.xy - 0.5);
            let radius = 0.30 * zelle * (0.55 + 0.45 * a.y);
            let winkel = atan2(q.y, q.x) + 6.283185 * e.z;
            d = radius * (1.0 - 0.55 * pow(0.5 + 0.5 * cos(winkel), 24.0)) - length(q);
            d_schatten = radius - length(q + sonne);
            hell = (0.75 + 0.45 * a.z) * (0.80 + 0.30 * smoothstep(0.0, radius, length(q)));
            hoch = 0.0035 * smoothstep(0.0, 0.5 * radius, d);
        } else {
            // Manche Zelle bleibt leer und die Mitten streuen weit, sonst stehen die
            // Buesche in Reihen.
            let busch = fract(7.3 * a.x + 3.1 * a.y);
            if k < 6 && fract(5.9 * a.z + 2.3 * a.x) < 0.25 { continue; }
            let mitte = 0.52 * zelle * (a.xy - 0.5);
            let q = ab - mitte;
            let weit = 0.5 * zelle - max(abs(mitte.x), abs(mitte.y));
            let r = length(q);
            if r >= weit { continue; }
            let t = r / weit;
            huegel += a.z * (1.0 - tief) * smoothstep(busch - 0.2, busch + 0.2, dicht) * (1.0 - t * t) * (1.0 - t * t);
            // Die Halme eines Buschs neigen sich nach einer Seite und biegen sich
            // verschieden. Ein reiner Stern saehe aus wie ein Seeigel.
            let neigt = 0.45 * weit * (a.yz - 0.5);
            let q2 = q - neigt * (1.0 - t);
            let zahl = 15 + (k * 5) % 7;
            let s = (atan2(q2.y, q2.x) / 6.283185 + 0.10 * (a.z - 0.5) * t + a.z) * f32(zahl) + f32(2 * zahl);
            let e = zufall3(vec3i(nr, 1000 + 40 * k + i32(floor(s)) % zahl));
            eigen = e.z;
            // Gegen die Neigung stehen nur wenige Halme, das ergibt Faecher statt Sterne.
            if dot(q2, a.yz - 0.5) < (0.75 * e.y - 0.9) * r * length(a.yz - 0.5) { continue; }
            schwelle = mix(fract(17.3 * e.y + 5.1 * e.z), busch, 0.5);
            if schwelle > 1.05 * dicht { continue; }
            welkt = 1.0 - fract(7.7 * e.y + 3.0 * e.x + 0.3 * tief);
            let spalt = 6.283185 * r / f32(zahl);
            let quer = (fract(s) - 0.5 + 0.5 * (e.z - 0.5) + 0.7 * (e.y - 0.5) * (t - 0.4)) * spalt;
            let von = 0.55 * weit * e.y * e.y;
            let bis = min(von + weit * (0.50 + 0.50 * e.x), weit);
            let u = 2.0 * (r - von) / (bis - von) - 1.0;
            // Zur Spitze werden sie schmal.
            let halb = 0.5 * (0.0016 + 0.0026 * fract(9.1 * e.x + e.y)) * sqrt(clamp(0.65 * (1.0 - u), 0.0, 1.0));
            let ende = 0.5 * (bis - von) * (1.0 - abs(u));
            d = min(min(halb - abs(quer), ende), (0.5 - abs(fract(s) - 0.5)) * spalt);
            let seite = vec2f(-q.y, q.x) / max(r, 1e-5);
            d_schatten = min(halb - abs(quer + 0.5 * dot(sonne, seite)), ende);
            hell = 0.72 + 0.76 * fract(5.7 * e.x + 2.3 * e.z);
            // Heller Mittelstreif, dunkler Fuss.
            hell *= (1.0 + 0.18 * (1.0 - smoothstep(0.0, max(halb, 1e-5), abs(quer)))) * (0.70 + 0.30 * smoothstep(-1.0, 0.2, u));
            hoch = 0.0008 + 0.0016 * (1.0 - u * u);
        }
        let da = smoothstep(-0.5 * punkt, 0.5 * punkt, d);
        let da_h = smoothstep(-0.4 * halb_h, 1.6 * halb_h, d);
        if max(da, da_h) > 0.0 {
            let g = frei * da;
            let ton = licht * hell * (1.0 - 0.40 * tief);
            f.hell += g * ton;
            f.welkt += g * welkt;
            f.kraut += g * select(0.0, 1.0, kraut);
            f.schwelle += g * schwelle;
            f.farbe += g * ton * select(stoff_halmfarbe(step(welkt, trocken), eigen), STOFF_KRAUTFARBE, kraut);
            f.dunkel += g * wurf;
            f.hoehe += frei_h * da_h * form_an * (0.0024 * (1.0 - tief) + hoch);
            frei *= 1.0 - da;
            frei_h *= 1.0 - da_h;
            if max(frei, frei_h) < 0.01 { break; }
        }
        licht *= 1.0 - 0.13 * exp(-max(-d, 0.0) / 0.0014);
        // Schatten nur auf das, was tiefer liegt.
        if sonnig { wurf = max(wurf, 0.7 * smoothstep(-0.0008 - punkt, 0.0004 + 0.5 * punkt, d_schatten) * (1.0 - da)); }
    }
    f.hoehe += 0.0016 * huegel;
    f.frei = frei;
    f.frei_h = frei_h;
    f.licht = licht;
    f.wurf = wurf;
    return f;
}

fn stoff_wiese_nah(grund: StoffFlaeche, o: StoffOrt, s: StoffWiese, feld: vec2f) -> StoffFlaeche {
    let achsen = stoff_bodenachsen(o);
    let w = (o.p + o.saat * 23.0) * achsen;
    let weg = 0.0040 * (stoff_weg * achsen);
    var fern = 0.0;
    if STOFF_KACHEL_DA { fern = smoothstep(0.0011, 0.0016, o.punkt); }
    var f: StoffHalme;
    if fern < 1.0 { f = stoff_halmlagen(w + 0.0035 * (stoff_schub(o.p / 0.05, o.punkt / 0.05) * achsen), feld.x, feld.y, s.kraut, weg, 0.0, o.punkt); }
    if fern > 0.0 {
        let k = stoff_halme_aus_kachel(w, feld, s.kraut, weg, o.punkt);
        // Der hoehere Halm gewinnt, ueberblendet laegen zwei Wiesen aufeinander.
        if fern + 260.0 * fern * (1.0 - fern) * (k.hoehe - f.hoehe) > 0.5 {
            let h = f.hoehe;
            let frei_h = f.frei_h;
            f = k;
            f.hoehe = h;
            f.frei_h = frei_h;
        }
        // Die Hoehe wechselt weich, sonst zerfiele die Grenze in Striche.
        f.hoehe = mix(f.hoehe, k.hoehe, fern);
        f.frei_h = mix(f.frei_h, k.frei_h, fern);
    }
    if any(weg != vec2f(0.0)) { stoff_dunkel = max(stoff_dunkel, f.dunkel + 0.6 * f.frei * f.wurf); }
    // Zwischen den Bueschen liegt ein Filz aus altem Stroh auf der Erde.
    let stoppel = stoff_lagen(o.p + 71.0, vec3f(0.010), 3, o.punkt).wert;
    let filz = mix(grund.farbe * (1.0 - 0.35 * feld.x), stoff_halmfarbe(1.0, 0.7) * mix(0.42, 0.78, feld.y) * (1.0 + 1.3 * stoppel), 0.80 * smoothstep(0.20, 0.85, feld.x));
    return StoffFlaeche(f.farbe + f.frei * f.licht * filz, mix(0.85, grund.rauheit, f.frei),
        f.hoehe + f.frei_h * grund.hoehe, f.frei * grund.metall, f.frei * grund.streu + (1.0 - f.frei) * stoff_streu(0.0025, 0.030, stoff_sichtbar(0.030, o.punkt)));
}

// Hoehen der Halme in der Kachel.
const STOFF_HALMHOEHE = vec2f(-0.001, 0.013);
fn stoff_halme_aus_kachel(w: vec2f, feld: vec2f, kraut: f32, weg: vec2f, punkt: f32) -> StoffHalme {
    let lod = log2(max(punkt / STOFF_KACHELPUNKT, 1.0));
    let ort = stoff_kachelort(w, punkt);
    // Eine Neigung braucht mehrere Bildpunkte, sonst bleibt vom Gras ein Raster.
    let ruhig = lod + 2.0 + log2(stoff_flach);
    let form_a = stoff_kachelabruf(ort.a, 7, ruhig);
    let form_b = stoff_kachelabruf(ort.b, 7, ruhig);
    let t = stoff_kachelwahl(ort.hin, form_b.x - form_a.x);
    let form = mix(form_a, form_b, t);
    let bild = mix(stoff_kachelabruf(ort.a, 6, lod), stoff_kachelabruf(ort.b, 6, lod), t);
    let deckt = max(bild.a, 0.02);
    // Fern mischen sich viele Halme im Bildpunkt. Dann zaehlt der Anteil der Halme, deren
    // Schwelle unter dem Wert liegt, statt der mittleren Schwelle.
    let einzeln = 1.0 - smoothstep(0.003, 0.014, punkt);
    var da = feld.x;
    if einzeln > 0.0 { da = mix(feld.x, smoothstep(-0.05, 0.05, feld.x - mix(stoff_kachelabruf(ort.a, 7, lod).z, stoff_kachelabruf(ort.b, 7, lod).z, t) / deckt), einzeln); }
    let da_h = mix(feld.x, smoothstep(-0.2, 0.2, feld.x - form.z / max(form.a, 0.02)), einzeln);
    let stroh = mix(feld.y, smoothstep(-0.05, 0.05, feld.y - bild.g / deckt), einzeln);
    var f: StoffHalme;
    let gras = stoff_halmfarbe(0.0, 0.5) * (1.0 - stroh) + stoff_halmfarbe(1.0, 0.5) * stroh;
    f.farbe = da * bild.r * bild.r * 1.5 * mix(gras, STOFF_KRAUTFARBE, clamp(bild.b / deckt * min(3.0 * kraut, 1.0), 0.0, 1.0));
    f.frei = 1.0 - da * bild.a;
    f.frei_h = 1.0 - da_h * form.a;
    f.hoehe = da_h * mix(STOFF_HALMHOEHE.x, STOFF_HALMHOEHE.y, form.x);
    f.licht = mix(1.0, form.y, da);
    // Schlagschatten sind schmaler als ein Texel, es bleibt ihr Mittel.
    f.wurf = min(0.05 * length(weg) / 0.0040, 0.4);
    f.dunkel = (1.0 - f.frei) * f.wurf;
    f.farbe *= 1.0 + 0.10 * smoothstep(0.004, 0.012, punkt);
    return f;
}

