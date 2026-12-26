// Blick unter Wasser: Truebung auf dem Weg, Lichtbahnen, Schwebeteilchen, die
// Flaeche von unten und die Wasserlinie, wenn das Auge halb eintaucht.

// x Spiegel am Auge in m, -1000 ohne Wasser, yz Neigung, w Grund. Siehe auge.wgsl.
@group(3) @binding(22) var<uniform> auge_stand: vec4f;

// Das Auge sitzt hinter einer Linse von 5 cm. Auf ihr verlaeuft die Wasserlinie.
const LINSE = 0.05;

fn blick(uv: vec2f) -> vec3f {
    return normalize(welt_aus_tiefe(uv, 0.5) - bild.auge_zeit.xyz);
}
// Hoehe der Linse ueber dem Wasser in Blickrichtung r, unter 0 im Wasser.
fn linse_ueber(r: vec3f) -> f32 {
    let p = r * LINSE;
    return bild.auge_zeit.y + p.y - auge_stand.x - dot(auge_stand.yz, p.xz);
}

// --- Licht im Wasser ----------------------------------------------------------

struct Truebung { schluckt: vec3f, streut: vec3f }
fn truebung(xz: vec2f) -> Truebung {
    let v = vertreter(xz);
    let s = schaum_an(v) * (1.0 - v.see);
    // Feiner Sand haengt in der Brandung und faerbt gruenbraun.
    let sand = min(s.z, 2.5);
    return Truebung(ABSORPTION + sand * vec3f(0.05, 0.10, 0.22), vec3f(0.17, 0.19, 0.19) + sand * vec3f(0.42, 0.34, 0.22));
}
// Anteil des Sonnen- und Himmelslichts, das in `tiefe` unter der Flaeche ankommt.
fn sonne_nach(k: vec3f, tiefe: f32, ls: vec3f) -> vec3f { return exp(-k * tiefe / max(ls.y, 0.3)); }

// Vorwaerts gerichtete Streuung nach Henyey und Greenstein samt einem
// gleichmaessigen Rest aus mehrfacher Streuung.
fn streuphase(mu: f32) -> f32 {
    let g = 0.78;
    let q = 1.0 + g * g - 2.0 * g * mu;
    return (0.62 * (1.0 - g * g) / (q * sqrt(q)) + 0.38) / (4.0 * PI);
}

struct Wasserweg { durch: vec3f, licht: vec3f }
fn wasserweg(start: vec3f, r: vec3f, lang: f32, punkt: vec2f) -> Wasserweg {
    var w = Wasserweg(vec3f(1.0), vec3f(0.0));
    let l = bild.sonne_dt.xyz;
    let ls = -refract(-l, vec3f(0.0, 1.0, 0.0), 1.0 / BRECHZAHL);
    let sonne = sonne_einstrahlung() * (1.0 - 0.02 - 0.98 * pow(1.0 - l.y, 5.0)) * max(l.y, 0.0) / ls.y;
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)) * 0.94;
    let phase = streuphase(dot(ls, r));
    let t = truebung(start.xz + r.xz * min(0.4 * lang, 2.0));
    let gesamt = t.schluckt + t.streut;
    // Weiter hinten traegt nichts mehr bei.
    let weit = min(lang, 16.0);
    let n = 16;
    let zufall = streumuster(punkt);
    var schatten = 1.0;
    var davor = 0.0;
    for (var i = 0; i < n; i++) {
        // Nahe am Auge dichter, dort sind die Lichtbahnen am deutlichsten.
        let ende = weit * pow(f32(i + 1) / f32(n), 1.6);
        let schritt = ende - davor;
        let p = start + r * (davor + schritt * zufall);
        davor = ende;
        let v = vertreter(p.xz);
        let f = select(textureSampleLevel(flaeche, licht_filter, meer_uv(v.xz), 0.0),
            textureSampleLevel(flaeche_fern, licht_filter, meer_uv(v.xz), 0.0), v.fern > 0.5);
        let tief = max(mix(f.x, 0.0, v.see) - p.y, 0.0);
        if i % 3 == 0 { schatten = sonne_sicht(p, vec3f(0.0, 1.0, 0.0)); }
        // Die Karte am Grund zeigt, wohin Wellen das Licht buendeln. Rueckwaerts
        // entlang der Strahlen gelesen, stehen die Bahnen im Wasser.
        let grund = p.y - (p.y - (f.x - f.y)) * step(v.see, 0.5);
        let bahn = kaustik_bei(p.xz - ls.xz / ls.y * max(p.y - grund, 0.0));
        let buendel = mix(1.0, min(bahn, 3.5), 0.75 * smoothstep(0.05, 0.7, tief) * exp(-0.12 * davor));
        // Unter Walzen steht eine weisse Wolke aus Blasen.
        let wirbel = schaum_an(v).w * (1.0 - v.see);
        let blasen = 3.5 * wirbel * wirbel * exp(-tief / 0.3);
        let k = t.schluckt + 0.35 * t.streut;
        let hell = sonne * schatten * buendel * sonne_nach(k, tief, ls) * phase + himmel * exp(-k * tief * 1.2) / (4.0 * PI);
        let dichte = gesamt + blasen;
        let bleibt = exp(-dichte * schritt);
        w.licht += w.durch * hell * 1.35 * (t.streut + blasen) * (1.0 - bleibt) / dichte;
        w.durch *= bleibt;
    }
    w.durch *= exp(-gesamt * (lang - weit));
    return w;
}

// Farbe des offenen Wassers, wo kein Weg gerechnet wird, etwa im Spiegelbild.
fn wasserfarbe(ort: vec3f, tief: f32) -> vec3f {
    let t = truebung(ort.xz);
    let k = t.schluckt + 0.35 * t.streut;
    let ein = sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    return ein * exp(-k * (tief + 0.6)) * t.streut / (t.schluckt + t.streut) * 1.35 / (4.0 * PI);
}

// Was am Grund ankommt gegenueber dem Bild ohne Wasser.
fn licht_am_grund(o: vec3f, spiegel: f32) -> vec3f {
    let tief = max(spiegel - o.y, 0.0);
    if tief <= 0.0 { return vec3f(1.0); }
    let l = bild.sonne_dt.xyz;
    let ls = -refract(-l, vec3f(0.0, 1.0, 0.0), 1.0 / BRECHZAHL);
    let t = truebung(o.xz);
    let k = t.schluckt + 0.35 * t.streut;
    let sonne = sonne_einstrahlung() * max(l.y, 0.0) * sonne_sicht(o + vec3f(0.0, 0.03, 0.0), vec3f(0.0, 1.0, 0.0));
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let anteil = sonne / max(sonne + himmel, vec3f(1e-6));
    return anteil * (0.98 - 0.98 * pow(1.0 - l.y, 5.0)) * sonne_nach(k, tief, ls) * mix(1.0, min(kaustik_bei(o.xz), 5.0), exp(-0.6 * tief))
        + (1.0 - anteil) * 0.94 * exp(-k * tief * 1.2);
}

// Schwebeteilchen: Koerner und Flocken, die mit der Stroemung treiben. Jede
// Schale vor dem Auge zeigt die Teilchen der Zellen, die sie schneidet.
fn teilchen(auge: vec3f, r: vec3f, weit: f32) -> f32 {
    let v = vertreter(auge.xz);
    let d = textureSampleLevel(schaum_muster, licht_filter, meer_uv(v.xz), 0.0).xy * (1.0 - v.fern) * (1.0 - v.see);
    let zeit = bild.auge_zeit.w;
    let punkt = 2.0 / (bild.aufloesung.y * bild.proj_sicht_ruhig[1][1] + 1e-6);
    var summe = 0.0;
    var abstand = 0.22;
    for (var i = 0; i < 5 && abstand < weit; i++) {
        let mass = 0.16 * abstand + 0.02;
        let drift = vec3f(d.x, 0.02 * sin(zeit * 0.6 + abstand * 9.0) - 0.004 * zeit, d.y);
        let q = (auge + r * abstand + drift) / mass;
        let zelle = floor(q);
        let z = zufall3(vec3i(zelle) + vec3i(0, 0, i * 57));
        let ort = (zelle + 0.2 + 0.6 * z) * mass - drift - auge;
        let laengs = dot(ort, r);
        if laengs > 0.05 {
            let quer = length(ort - r * laengs);
            let keim = fract(z.x * 17.3 + z.y * 5.1);
            let gross = mix(0.0002, 0.0008, keim * keim * keim * keim);
            // Kleiner als ein Bildpunkt wird es blasser statt schmaler.
            let halb = max(gross, 0.8 * punkt * laengs);
            summe += step(0.35, z.z) * exp(-quer * quer / (halb * halb)) * pow(min(gross / halb, 1.0), 1.5) * exp(-0.5 * laengs);
        }
        abstand *= 1.5;
    }
    return summe;
}

@fragment fn unterwasser_farbe(e: FilmAus) -> WasserAus {
    let r = blick(e.uv);
    if auge_stand.x < -900.0 || linse_ueber(r) >= 0.0 { discard; }
    let auge = bild.auge_zeit.xyz;
    let t = textureLoad(szene_tiefe, vec2u(e.pos.xy), 0);
    if auge_im_schiff() { return WasserAus(vec4f(unter_deck_getaucht(e.uv, t), 1.0), vec2f(0.0)); }
    var lang = 80.0;
    var hell = vec3f(0.0);
    if t > 0.0 {
        let o = welt_aus_tiefe(e.uv, t);
        lang = distance(o, auge);
        let v = vertreter(o.xz);
        hell = hell_bei(e.uv);
        // Nasser Sand glaenzt im Bild ohne Wasser zur Sonne hin. Unter Wasser gibt
        // es diesen Glanz nicht, er stand als greller Fleck am Grund.
        let matt = 0.5 / PI * dot(sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)), vec3f(0.33));
        hell *= min(1.0, matt / max(dot(hell, vec3f(0.33)), 1e-6));
        hell *= licht_am_grund(o, mix(flaeche_bei(v).x, 0.0, v.see));
    }
    let w = wasserweg(auge, r, lang, e.pos.xy);
    let korn = teilchen(auge, r, lang) * (0.35 + 3.0 * streuphase(dot(r, bild.sonne_dt.xyz)) * 4.0 * PI * 0.2);
    let tief = max(auge_stand.x - auge.y, 0.0);
    let ein = sonne_einstrahlung() * bild.sonne_dt.y + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let farbe = hell * w.durch + w.licht + ein * exp(-0.3 * tief) * 0.055 * korn;
    return WasserAus(vec4f(farbe, 1.0), vec2f(0.0));
}

// --- Die Flaeche von unten ----------------------------------------------------

// `n` zeigt nach oben, `r` laeuft vom Auge zur Flaeche.
fn unterseite(ort: vec3f, n_auf: vec3f, r: vec3f, sigma2: f32, lage: Schaumlage, punkt: vec2f) -> vec3f {
    var n = -n_auf;
    // Abgewandte Flanken stehen fuer ihre sichtbaren Nachbarn.
    let nv0 = dot(n, -r);
    if nv0 < 0.03 { n = normalize(n - r * (0.03 - nv0)); }
    let nv = max(dot(n, -r), 0.03);
    // Ab rund 48 Grad kommt kein Licht von draussen, dort spiegelt die Flaeche
    // den Grund. Darin liegt der ganze Himmel als Kreis von 97 Grad.
    let sin2 = BRECHZAHL * BRECHZAHL * (1.0 - nv * nv);
    // Unaufgeloeste Wellen verwischen den Rand des Kreises.
    let weich = 0.015 + 1.2 * sqrt(sigma2);
    let ct = sqrt(max(1.0 - sin2, 0.0));
    let rs = (BRECHZAHL * nv - ct) / (BRECHZAHL * nv + ct);
    let rp = (nv - BRECHZAHL * ct) / (nv + BRECHZAHL * ct);
    let innen = 1.0 - smoothstep(1.0 - weich, 1.0 + 0.5 * weich, sin2);
    let fr = mix(1.0, 0.5 * (rs * rs + rp * rp), innen);

    var draussen = vec3f(0.0);
    if fr < 0.995 {
        var d = refract(r, n, BRECHZAHL);
        if dot(d, d) < 0.5 { d = normalize(r - n * dot(r, n)); }
        d = normalize(vec3f(d.x, max(d.y, 0.004), d.z));
        draussen = himmel_strahl(d);
        // Felsen und Ufer erscheinen zusammengedrueckt am Rand des Kreises.
        let treffer = spiegelung(ort + vec3f(0.0, 0.02, 0.0), d, 0.10, false);
        draussen = mix(draussen, treffer.rgb, treffer.a);
        // Die Sonne, von den Wellen zu einem flackernden Fleck verschmiert.
        let breit = 2.0e-4 + 0.6 * sigma2;
        let ab = 1.0 - max(dot(d, bild.sonne_dt.xyz), 0.0);
        let frei = sonne_sicht(ort, vec3f(0.0, 1.0, 0.0));
        draussen += sonne_einstrahlung() * frei * min(exp(-ab / breit) / (2.0 * PI * breit), 300.0);
    }

    var gespiegelt = vec3f(0.0);
    if fr > 0.02 {
        let s = reflect(r, n);
        let v = vertreter(ort.xz);
        let f = flaeche_bei(v);
        let tief = mix(f.y, max(-boden_hoehe(ort.xz), 0.0), v.see);
        let weg = tief / max(-s.y, 0.12);
        let t = truebung(ort.xz);
        let durch = exp(-(t.schluckt + t.streut) * weg);
        let ziel = ort + s * weg;
        let wasser = wasserfarbe(ort, 0.5 * tief);
        // Sand, wo das Bild den gespiegelten Grund nicht zeigt.
        var grund = (sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)))
            * vec3f(0.30, 0.24, 0.17) / PI;
        let c = bild_uv(ziel);
        if c.z > 0.0 && all(c.xy > vec2f(0.0)) && all(c.xy < vec2f(1.0)) {
            let q = welt_aus_tiefe(c.xy, max(tiefe_bei(c.xy), 1e-7));
            let rand = smoothstep(vec2f(0.0), vec2f(0.08), c.xy) * smoothstep(vec2f(0.0), vec2f(0.08), 1.0 - c.xy);
            // Unscharf, sonst flimmert der Sand im gekraeuselten Spiegelbild.
            let w = vec2f(bild.aufloesung.y / bild.aufloesung.x, 1.0) * (0.004 + 0.02 * sqrt(sigma2));
            let weich_hell = 0.25 * (hell_bei(c.xy + w) + hell_bei(c.xy - w)
                + hell_bei(c.xy + vec2f(w.x, -w.y)) + hell_bei(c.xy + vec2f(-w.x, w.y)));
            grund = mix(grund, weich_hell, rand.x * rand.y * (1.0 - smoothstep(0.3, 1.2, distance(q, ziel))));
        }
        grund *= licht_am_grund(vec3f(ziel.x, ort.y - tief, ziel.z), ort.y);
        gespiegelt = grund * durch + wasser * (1.0 - durch);
    }
    var farbe = draussen * (1.0 - fr) + gespiegelt * fr;

    // Schaum haelt den Himmel ab, laesst aber viel zerstreutes Licht durch.
    let ein = sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) * sonne_sicht(ort, vec3f(0.0, 1.0, 0.0))
        + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let dick = clamp(dot(lage.weiss, vec3f(0.33)), 0.0, 1.0);
    farbe = mix(farbe, ein / PI * mix(0.62, 0.26, dick) * vec3f(0.93, 1.0, 1.0), lage.deckung);

    let auge = bild.auge_zeit.xyz;
    let w = wasserweg(auge, r, distance(auge, ort), punkt);
    return farbe * w.durch + w.licht;
}

// --- Wasserlinie --------------------------------------------------------------

// Wo die Flaeche die Linse schneidet, zieht sich das Wasser an ihr hoch. Der
// gewoelbte Saum wirkt als umgekehrte Linse: unten dunkel, oben eine helle Kante.
@fragment fn wasserlinie_farbe(e: FilmAus) -> WasserAus {
    if auge_stand.x < -900.0 { discard; }
    let r = blick(e.uv);
    let hoch = linse_ueber(r);
    // Streift der Blick flach ueber die Flaeche, bliebe der Saum sonst nicht schmal.
    let breit = clamp(0.022 * bild.aufloesung.y * fwidth(hoch), 1e-5, 0.0042);
    if hoch < -0.2 * breit || hoch > breit { discard; }
    let s = clamp(hoch / breit, 0.0, 1.0);
    var himmel = himmel_strahl(normalize(vec3f(r.x, abs(r.y) + 0.35, r.z)));
    if auge_im_schiff() { himmel = licht_im_raum(e.uv) * HOLZ_HELL / PI; }
    let farbe = select(wasserfarbe(bild.auge_zeit.xyz, 0.1), 0.5 * himmel, auge_im_schiff()) * mix(0.45, 1.1, smoothstep(0.0, 0.6, s))
        + himmel * (0.55 * exp(-pow((s - 0.78) * 8.0, 2.0)) + 0.10 * s);
    let a = smoothstep(-0.2 * breit, 0.05 * breit, hoch) * (1.0 - smoothstep(0.85, 1.0, s));
    return WasserAus(vec4f(farbe * a, a), vec2f(0.0));
}
