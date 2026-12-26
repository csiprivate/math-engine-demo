// Netz der Wasserflaeche: Ringe um die Kamera, nah dicht und bis zum Horizont
// immer weiter.

struct NetzAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    // Ort auf dem ruhenden Wasser, dort liegen alle Felder.
    @location(1) ruhe: vec2f,
    // Anteil des Brechers an der Flaeche.
    @location(2) brecher: f32,
    // So viel liegt die Flaeche tiefer, weil sie ueber ein Schanzkleid faellt, in m.
    @location(3) faellt: f32,
}

// Der Brecher am vertretenden Ort `xz` nahe `v`, am Rand aus beiden Loesern.
fn brecher_an(v: Vertreter, xz: vec2f, ohne: f32, zeit: f32) -> Brecher {
    if fronten_von_fern != (v.fern >= 1.0) { kamm_k = -1; }
    fronten_von_fern = v.fern >= 1.0;
    var a = brecher_bei(xz, ohne, zeit);
    if hat_blatt() && v.see > 0.0 {
        // Neben dem Gebiet einer Insel folgt offene See. Die Walze laeuft davor aus,
        // sonst stuende ihr Ende dort als Balken.
        let t = 1.0 - v.see;
        a = Brecher(a.versatz * t, mix(ohne, a.hoehe, t), a.gewicht * t, mix(1.0, a.dicke, t), mix(1.0, a.frei, t),
            a.weiss * t, a.bogen * t, a.glatt * t, a.milch * t);
    }
    if v.fern <= 0.0 || v.fern >= 1.0 { return a; }
    fronten_von_fern = true;
    kamm_k = -1;
    let b = brecher_bei(xz, ohne, zeit);
    let t = v.fern;
    return Brecher(mix(a.versatz, b.versatz, t), mix(a.hoehe, b.hoehe, t), mix(a.gewicht, b.gewicht, t),
        mix(a.dicke, b.dicke, t), mix(a.frei, b.frei, t), mix(a.weiss, b.weiss, t), mix(a.bogen, b.bogen, t),
        mix(a.glatt, b.glatt, t), mix(a.milch, b.milch, t));
}

// Kachel der langen Wellen starker Winde. Sie liegt ungedreht, denn Loeser und Schiff
// rechnen mit denselben Einzelwellen.
const LANGE_KACHEL = 1024.0;
// Hoehe und Seitenversatz. `weite` ist der Abstand zum naechsten Netzpunkt.
fn lange_wellen(xz: vec2f, weite: f32) -> vec3f {
    let stufe = log2(max(weite * 256.0 / LANGE_KACHEL, 1.0));
    return textureSampleLevel(wellen_hoehe, wellen_filter, xz / LANGE_KACHEL, KACHELN, stufe).xyz;
}

fn lange_neigung(xz: vec2f, dx: vec2f, dy: vec2f) -> Windwellen {
    let n = textureSampleGrad(wellen_neigung, wellen_filter, xz / LANGE_KACHEL, KACHELN, dx / LANGE_KACHEL, dy / LANGE_KACHEL);
    return Windwellen(n.xy, max(n.zw - n.xy * n.xy, vec2f(0.0)));
}

// Punkt der Wasserflaeche ueber dem ruhenden Ort `xz`, samt Seitenversatz.
// `weite` ist der Abstand zum naechsten Netzpunkt.
struct Flaechenpunkt { p: vec3f, brecher: f32, da: f32 }
fn flaechenpunkt(xz: vec2f, weite: f32) -> Flaechenpunkt {
    let b = bildflaeche(xz);
    let v = b.v;
    let f = b.f;
    if v.see <= 0.0 && f.w < 0.004 { return Flaechenpunkt(vec3f(xz.x, -1000.0, xz.y), 0.0, 0.0); }
    var p = vec3f(xz.x, f.x, xz.y);
    var tief = f.y;
    if v.see > 0.0 {
        let d = duenung(xz, netz.takt, 0.4 * weite);
        p.y = mix(p.y, d.hoehe + stau_bei(xz), v.see);
        p += vec3f(d.schub.x, 0.0, d.schub.y) * v.see;
        let da = lange_da(xz) * v.see;
        if da > 0.0 { p += lange_wellen(xz, weite).yxz * da; }
        // Schiffswellen sind einen bis vier Meter lang.
        p.y += kielwasser_bei(xz).x * v.see * (1.0 - smoothstep(0.4, 1.2, weite));
        tief = mix(tief, 2.0, v.see);
    }
    let anteil = wellen_anteil(tief);
    for (var k = 0; k < 2; k++) {
        if anteil[k] < 0.004 { continue; }
        let stufe = log2(max(weite * 256.0 / KACHEL[k], 1.0));
        let w = textureSampleLevel(wellen_hoehe, wellen_filter, kachel_uv(xz, k), k, stufe);
        let s = kachel_zurueck(w.yz, k);
        p += vec3f(s.x, w.x, s.y) * anteil[k];
    }
    var brecher = 0.0;
    if v.see < 1.0 {
        // Korn von 10 cm loest das Netz nicht auf, die Neigung kommt je Bildpunkt.
        brecher_nah = false;
        ballen_da = vec2f(1.0 - smoothstep(0.05, 0.12, weite), 0.0);
        let b = brecher_an(v, v.xz, f.x, bild.auge_zeit.w);
        // Alte Walzen haben keine eigene Form mehr, sind aber noch weiss.
        if b.gewicht > 0.0 || b.weiss > 0.0 || dot(b.versatz, b.versatz) > 0.0 {
            brecher = max(b.gewicht, 0.01);
            p += vec3f(b.versatz.x * v.seite, 0.0, b.versatz.y);
            p.y = mix(p.y, b.hoehe, step(1e-4, b.gewicht) * smoothstep(0.0, 0.15, b.gewicht))
                + (b.hoehe - f.x) * (1.0 - smoothstep(0.0, 0.15, b.gewicht));
        }
    }
    if v.fern > 0.0 && tief < 0.30 {
        // Draussen kommt das Wasser vom gespiegelten Strand. Der wirkliche liegt
        // etwas hoeher oder tiefer, und ohne Ausgleich endete jede Zunge samt
        // Schaum an der Grenze des Gebiets unter dem Sand.
        let anders = clamp(boden_hoehe(xz) - (f.x - f.y), -0.6, 0.6);
        p.y += anders * v.fern * (1.0 - v.see) * (1.0 - smoothstep(0.05, 0.30, tief));
    }
    // Ein Film liegt auf Hoehe des Sands. Etwas angehoben gewinnt er den
    // Tiefenvergleich sicher, seine Dicke rechnet der Bildteil aus der Tiefe.
    p.y += 0.012 * (1.0 - smoothstep(0.01, 0.05, tief));
    return Flaechenpunkt(p, brecher, 1.0);
}

// Eine kniehohe Front ist im Loeser eine glatte Rampe mit gerader Kante. In
// Wirklichkeit rollt sie als Wulst aus Ballen, siehe aussehen.wgsl. Nur fuers Bild,
// das Auge misst ohne sie.
fn wulst(xz: vec2f, weite: f32) -> f32 {
    if weite > 0.12 { return 0.0; }
    let b = bildflaeche(xz);
    let tief = b.f.y;
    if b.v.see >= 1.0 || tief < 0.04 || tief > 0.8 { return 0.0; }
    let steil = smoothstep(0.30, 0.65, length(gefaelle_bei(b.v).xy)) * (1.0 - b.v.see)
        * smoothstep(0.04, 0.12, tief) * (1.0 - smoothstep(0.35, 0.8, tief))
        * (1.0 - smoothstep(0.06, 0.12, weite));
    if steil <= 0.0 { return 0.0; }
    let q = vec3f(xz.x, 1.5 * bild.auge_zeit.w, xz.y);
    return steil * min(0.30 * tief, 0.08) * (wuerfel_rauschen(q * 5.0) + 0.6 * wuerfel_rauschen(q * 12.0 + 7.0));
}

// Steht hier Suesswasser deutlich ueber dem Meer? Das Netz laeuft unter dem Land durch, und
// bei Wind stiegen seine Kaemme sonst durch den Spiegel einer Lagune. An der Muendung liegt
// der Spiegel tiefer, dort deckt das Meer ihn zu.
fn unter_suesswasser(xz: vec2f) -> bool {
    let tief = land_wasser(xz);
    return tief > 0.0 && land_hoehe(xz) + tief > 0.2;
}

@vertex fn netz_ecken(@builtin(vertex_index) i: u32) -> NetzAus {
    let ring = i / (netz.sektoren + 1u);
    let r = netz_ringe[ring];
    let a = netz.winkel + netz.schritt * f32(i % (netz.sektoren + 1u));
    let xz = netz.mitte + r * vec2f(sin(a), -cos(a));
    let weite = netz_ringe[min(ring + 1u, netz.ringe - 1u)] - r;
    var q = flaechenpunkt(xz, weite);
    var aus: NetzAus;
    // Weit weg vom Wasser faellt das Netz aus.
    if q.da == 0.0 || (hat_blatt() && unter_suesswasser(xz)) {
        aus.pos = vec4f(0.0, 0.0, -1.0, -1.0);
        return aus;
    }
    q.p.y += wulst(xz, weite);
    q.p.y -= eigene_zu_hoch(q.p, kielwasser_bei(xz).x * (1.0 - smoothstep(0.4, 1.2, weite)));
    let faellt = ueberschwappen(q.p);
    q.p.y -= faellt;
    var p = q.p;
    // Vom Berg aus zaehlt die Kruemmung der Erde, sonst laege der Horizont zu hoch.
    if hat_blatt() { p.y -= r * r / (2.0 * 6.371e6); }
    aus.pos = bild.proj_sicht * vec4f(p, 1.0);
    aus.ort = q.p;
    aus.ruhe = xz;
    aus.brecher = q.brecher;
    aus.faellt = faellt;
    return aus;
}
