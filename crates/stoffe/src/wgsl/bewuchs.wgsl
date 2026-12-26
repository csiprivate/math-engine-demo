
// --- Bewuchs ------------------------------------------------------------------
// Krusten, Flechten und Moos als Schichten in dieser Reihenfolge. Wo sie sitzen,
// folgt aus Neigung, Feuchte, Licht, Salz und Alter der Flaeche. Moos ueber rund
// 10 mm braucht echte Form, hier entsteht nur der Belag.

// Eigene Naesse der Flechten, wie im Katalog.
const STOFF_FLECHTE_NASS = vec3f(0.5, 0.58, 0.5);
const STOFF_ORANGE_NASS = vec3f(0.55, 0.6, 0.5);

struct StoffStandort {
    // Hoehenanteil der Weltnormale, 1 liegt nach oben, -1 haengt ueber.
    oben: f32,
    // 0..1: mittlere Feuchte, Licht im Jahr, Salz aus der Gischt.
    feuchte: f32,
    licht: f32,
    salz: f32,
    // 0 frischer Bruch, 1 seit Jahrzehnten ungestoert.
    alter: f32,
}

// Glockenkurve um `mitte`, 1 im besten Bereich.
fn stoff_glocke(x: f32, mitte: f32, breite: f32) -> f32 {
    let t = (x - mitte) / breite;
    return exp(-t * t);
}

struct StoffEignung { kruste: f32, grau: f32, orange: f32, moos: f32 }

// Unter rund 0,12 blieben von Flechten nur einzelne Punkte, dafuer lohnt die Suche
// nach Nachbarzellen nicht.
fn stoff_genug(eignung: f32) -> f32 { return eignung * smoothstep(0.10, 0.22, eignung); }
fn stoff_eignung(s: StoffStandort) -> StoffEignung {
    var e: StoffEignung;
    let liegt = smoothstep(-0.3, 0.8, s.oben);
    // Blaualgen folgen dem Wasser, auch an steilen Waenden.
    e.kruste = smoothstep(0.25, 0.7, s.feuchte) * mix(1.0, 0.6, liegt) * mix(1.0, 0.7, s.licht) * s.alter;
    e.grau = stoff_genug(stoff_glocke(s.feuchte, 0.45, 0.30) * smoothstep(0.15, 0.5, s.licht) * (1.0 - 0.7 * s.salz) * s.alter);
    e.orange = stoff_genug(stoff_glocke(s.feuchte, 0.35, 0.25) * smoothstep(0.4, 0.8, s.licht) * smoothstep(0.05, 0.4, s.salz) * s.alter);
    e.moos = smoothstep(0.45, 0.8, s.feuchte) * mix(0.35, 1.0, liegt) * (1.0 - 0.75 * s.licht * s.licht)
        * (1.0 - smoothstep(0.05, 0.35, s.salz)) * smoothstep(0.1, 0.6, s.alter);
    return e;
}

struct StoffFlechte {
    da: f32,
    // Dunkle Linie, an der zwei Flechten aneinanderstossen.
    linie: f32,
    // Heller Zuwachsring aussen.
    saum: f32,
    zufall: f32,
}

// Runde Flechten mit buchtigem Umriss. Alte brechen in der Mitte aus.
fn stoff_flechte(p: vec3f, weite: f32, eignung: f32, punkt: f32, saat: i32) -> StoffFlechte {
    if eignung <= 0.01 { return StoffFlechte(0.0, 0.0, 0.0, 0.0); }
    let an = stoff_sichtbar(weite, punkt) * stoff_nah(punkt);
    // Kugeln mit Halbmesser r je Zelle, davon ein Anteil besetzt.
    let mittel = 0.5 * eignung * eignung * eignung * (0.25 + 0.7 * eignung);
    if an <= 0.0 { return StoffFlechte(mittel, 0.0, 0.0, 0.5); }
    let lappen = 0.10 * stoff_schub(p / (0.22 * weite), punkt / (0.22 * weite)) + 0.03 * stoff_schub(p / (0.07 * weite), punkt / (0.07 * weite));
    let z = stoff_zellen(p / weite + lappen, saat);
    // Lager zerfallen in Broeckchen.
    let krume = stoff_lagen(p + 3.0, vec3f(0.0075), 3, punkt);
    let b = max(0.5 * punkt / weite, 0.012);
    let r = (0.20 + 0.55 * z.wahl.y) * eignung;
    var da = (1.0 - smoothstep(r - b, r + b, z.mitte + 0.35 * krume.wert)) * step(z.wahl.x, 0.25 + 0.7 * eignung);
    let luecke = step(0.55, z.wahl.y) * (1.0 - smoothstep(0.25, 0.32, z.mitte / r));
    da *= (1.0 - 0.8 * luecke) * stoff_deckung(krume, -0.27, 0.03);
    let saum = da * (1.0 - smoothstep(0.0012, 0.0025, (r - z.mitte) * weite)) * stoff_sichtbar(0.004, punkt);
    let linie = da * stoff_linie(z.rand * weite, 0.0005, punkt);
    return StoffFlechte(mix(mittel, da, an), an * linie, saum, z.wahl.z);
}

// Felder, nach denen das Moos waechst, noch ohne die Mulden des Grunds.
struct StoffMoosfeld {
    eignung: StoffEignung,
    gross: StoffRausch,
    mittel: StoffRausch,
    feucht: StoffRausch,
    schwelle: f32,
    weich: f32,
    // Gewicht der Mulden. 0, wo das Moos auch auf jedem Grat geschlossen steht.
    mulden: f32,
}
fn stoff_moosfeld(o: StoffOrt, s: StoffStandort) -> StoffMoosfeld {
    let ort = o.p + o.saat * 41.0;
    var m: StoffMoosfeld;
    m.eignung = stoff_eignung(s);
    m.gross = stoff_lagen(ort, vec3f(0.45), 3, o.punkt);
    m.mittel = stoff_lagen(ort + 3.0, vec3f(0.035), 3, o.punkt);
    let rand = stoff_lagen(ort + 40.0, vec3f(0.0110), 3, o.punkt);
    m.feucht = StoffRausch(m.gross.wert + 0.6 * m.mittel.wert + 0.60 * rand.wert, m.gross.fehlt + 0.36 * m.mittel.fehlt + 0.36 * rand.fehlt, 0.0);
    m.schwelle = mix(0.85, -0.45, m.eignung.moos);
    // Am Rand steht das Moos duenn, der Grund scheint durch.
    m.weich = mix(0.05, 0.16, smoothstep(-0.15, 0.2, m.mittel.wert));
    let halb = sqrt(m.weich * m.weich + 3.2 * m.feucht.fehlt) + 1e-5;
    m.mulden = 1.0 - smoothstep(0.0, halb, m.feucht.wert - 0.22 - m.schwelle) * step(0.15, m.eignung.moos);
    return m;
}

// Stoff samt Bewuchs. Unter geschlossenem Moos wird der Stoff nicht gerechnet,
// darum billiger als `stoff_muster` und `stoff_bewuchs` nacheinander.
fn stoff_bewachsen(stoff: Stoffwerte, o: StoffOrt, s: StoffStandort) -> StoffFlaeche {
    let feld = stoff_moosfeld(o, s);
    var f = StoffFlaeche(vec3f(0.05), 0.9, 0.0, 0.0, 0.0);
    if feld.mulden > 0.0 { f = stoff_muster(stoff, o); }
    return stoff_bewuchs_mit(f, o, feld);
}
fn stoff_bewuchs(f: StoffFlaeche, o: StoffOrt, s: StoffStandort) -> StoffFlaeche {
    return stoff_bewuchs_mit(f, o, stoff_moosfeld(o, s));
}
fn stoff_bewuchs_mit(f: StoffFlaeche, o: StoffOrt, feld: StoffMoosfeld) -> StoffFlaeche {
    let e = feld.eignung;
    if max(max(e.kruste, e.grau), max(e.orange, e.moos)) <= 0.01 { return f; }
    var g = f;
    let ort = o.p + o.saat * 41.0;
    let gross = feld.gross;
    let mittel = feld.mittel;
    let trocken = 1.0 - o.nass;
    // Mulden halten Feuchte, Grate trocknen aus.
    let mulde = clamp(-f.hoehe / 0.006, -1.0, 1.0);
    // Moos zuerst in Fugen und auf Absaetzen, dann als Teppich.
    let feucht = StoffRausch(feld.feucht.wert + 0.22 * mulde * feld.mulden, feld.feucht.fehlt, 0.0);
    let schwelle = feld.schwelle;
    let m = stoff_deckung(feucht, schwelle, feld.weich) * smoothstep(0.02, 0.15, e.moos);

    if m < 0.99 {
        // Schwarze Kruste, duenn, der Grund schimmert durch.
        let k = stoff_deckung(StoffRausch(gross.wert + 0.5 * mittel.wert + 0.10 * mulde, gross.fehlt + 0.25 * mittel.fehlt, 0.0),
            mix(0.75, -0.45, e.kruste), 0.10) * smoothstep(0.0, 0.15, e.kruste);
        g.farbe = mix(g.farbe, g.farbe * 0.15 + mix(vec3f(0.05, 0.05, 0.042), vec3f(0.027, 0.027, 0.021), o.nass), 0.85 * k);
        g.rauheit = mix(g.rauheit, 0.88, k);
        g.metall *= 1.0 - k;

        // Krustenflechten in zwei Groessen, frische Brueche bleiben frei.
        let grau_gross = stoff_flechte(ort, 0.11, e.grau * smoothstep(-0.30, 0.15, gross.wert + 0.1), o.punkt, 91);
        let grau_klein = stoff_flechte(ort + 1.3, 0.032, e.grau, o.punkt, 92);
        let orange = stoff_flechte(ort + 2.9, 0.055, e.orange * smoothstep(-0.10, 0.20, gross.wert), o.punkt, 93);
        let flechte = max(grau_gross.da, max(grau_klein.da, orange.da));
        if flechte > 0.0 {
            // Felderung durch Risse, die Lager sind innen koernig.
            let feld = stoff_rausch(ort, vec3f(0.0024), o.punkt).wert;
            let felder = stoff_netz(ort, vec3f(0.0016), 0.0001, o.punkt, 94).fuge;
            let korn = (1.0 + 0.6 * feld) * (1.0 - 0.5 * felder);
            let grau = korn * mix(vec3f(1.0), STOFF_FLECHTE_NASS, o.nass);
            let ton_g = mix(vec3f(0.42, 0.43, 0.38), vec3f(0.30, 0.36, 0.26), grau_gross.zufall) * grau;
            let ton_k = mix(vec3f(0.45, 0.47, 0.42), vec3f(0.38, 0.40, 0.10), step(0.7, grau_klein.zufall)) * grau;
            let ton_o = vec3f(0.55, 0.18, 0.02) * korn * mix(vec3f(1.0), STOFF_ORANGE_NASS, o.nass);
            g.farbe = mix(g.farbe, ton_k * (1.0 + 0.25 * grau_klein.saum), 0.85 * grau_klein.da);
            g.farbe = mix(g.farbe, ton_g * (1.0 + 0.25 * grau_gross.saum), 0.92 * grau_gross.da);
            g.farbe = mix(g.farbe, ton_o * (1.0 + 0.25 * orange.saum), 0.90 * orange.da);
            g.farbe *= 1.0 - 0.75 * max(grau_gross.linie, max(grau_klein.linie, orange.linie));
            g.rauheit = mix(g.rauheit, 0.85, flechte);
            g.metall *= 1.0 - flechte;
            g.hoehe += flechte * (0.0004 + 0.0003 * feld - 0.0002 * felder);
        }
    }

    if m > 0.0 {
        // Polster von 3 bis 8 cm, jedes mit eigenem Ton, dazwischen dunkle Furchen.
        let polster_an = stoff_sichtbar(0.030, o.punkt);
        var kuppe = 0.70;
        var sorte = 0.5;
        if polster_an > 0.0 {
            let z = stoff_zellen(ort / 0.058 + 0.30 * stoff_schub(ort / 0.040, o.punkt / 0.040), 95);
            let innen = 1.0 - clamp(z.rand / (0.22 + 0.25 * z.wahl.y), 0.0, 1.0);
            kuppe = mix(kuppe, 1.0 - innen * innen, polster_an);
            sorte = mix(sorte, z.wahl.x, polster_an);
        }
        // Triebkoepfe von 3 mm als kleine Kuppen, dazwischen ist es dunkel.
        var kopf = 0.52;
        if stoff_sichtbar(0.0032, o.punkt) > 0.0 { kopf = 1.0 - stoff_naepfe(ort + 6.0 + 0.0008 * stoff_schub(ort / 0.004, o.punkt / 0.004), 0.0032, o.punkt) / 0.5; }
        let busch = stoff_lagen(ort + 8.0, vec3f(0.014), 3, o.punkt).wert;
        let dick = smoothstep(0.0, 0.70, feucht.wert - schwelle);
        var gruen = mix(vec3f(0.16, 0.17, 0.06), vec3f(0.06, 0.13, 0.02), o.nass);
        gruen *= mix(vec3f(0.62, 0.78, 0.60), vec3f(1.50, 1.38, 0.75), sorte);
        gruen = mix(gruen, vec3f(0.19, 0.14, 0.06), 0.55 * smoothstep(0.12, 0.40, mittel.wert - 0.4 * dick + 0.6 * busch) * trocken);
        gruen *= (0.70 + 0.35 * dick) * (0.45 + 1.05 * kopf) * (1.0 + 1.1 * busch) * mix(1.0, 0.30 + 0.85 * kuppe, dick);
        g.farbe = mix(g.farbe, gruen, m);
        g.rauheit = mix(g.rauheit, 0.95, m);
        g.metall *= 1.0 - m;
        g.hoehe += m * (0.002 + dick * (0.002 + 0.011 * kuppe) + 0.0010 * kopf + 0.0035 * busch);
        g.streu += m * stoff_streu(0.0012, 0.0024, stoff_sichtbar(0.0024, o.punkt));
    }
    return g;
}
