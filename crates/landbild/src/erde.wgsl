// Erde, wie das Land ringsum und der gerechnete Boden sie gleich zeichnen. Setzt
// gemeinsam, felder und stoffe voraus.

// Regen auf Erde und Laub, im gerechneten Gebiet und draussen gleich, sonst saehe man die
// Grenze. `n` ist die geglaettete Flaeche.
fn erd_regen(ort: vec3f, n: vec3f, breit: f32, krone: f32) -> vec4f {
    return regen_nass_fein(NASS_HUMUS, n, ort, breit, regen_frei(ort, n, krone, 0.2));
}
// Was schon feucht ist, dunkelt der Regen nicht nochmals: Es gilt die staerkere Naesse.
fn erd_beregnet(b: StoffBoden, regen: vec4f) -> StoffBoden {
    var c = b;
    c.feuchte = max(b.feuchte, regen.x);
    return c;
}
// Glanz vom Wasserfilm des Regens.
fn erd_glanz(regen: vec4f, n: vec3f) -> f32 { return 0.55 * regen.y * regen_film(regen.y, 0.5, n); }
// Regenwasser in einer Senke. x Tiefe in m, y wie nass der Rand rundum ist, z Deckkraft der
// Wasserflaeche. `gegraben` ist die Tiefe eines Aushubs, Geschuettetes zaehlt negativ. `steil`
// ist das Gefaelle am Ort: Ueber die Flanke eines Blocks reicht die Senke hinaus, dort steht
// aber kein Wasser.
fn erd_pfuetze(xz: vec2f, gegraben: f32, steil: f32) -> vec3f {
    if steil >= 0.80 { return vec3f(0.0); }
    let p = regen_pfuetze(xz);
    if p.y <= 0.0 { return vec3f(0.0); }
    // Die Senke kennt nur Zellen von 0,5 m. Ihr Ufer folgt kleineren Mulden und Buckeln.
    let buckel = 0.013 * rauschen3(vec3f(xz / 0.62, 23.5)).w + 0.007 * rauschen3(vec3f(xz / 0.21, 24.5)).w
        + 0.003 * rauschen3(vec3f(xz / 0.07, 25.5)).w;
    let tief = max(p.x + gegraben + buckel, 0.0);
    return vec3f(tief, p.y, smoothstep(0.002, 0.012, tief) * (1.0 - smoothstep(0.45, 0.80, steil)));
}
// Am Rand gilt die staerkere Naesse, gedunkelt wird einmal.
fn erd_am_wasser(b: StoffBoden, pfuetze: vec3f) -> StoffBoden {
    var c = b;
    c.feuchte = max(b.feuchte, 0.95 * pfuetze.y);
    return c;
}
// Der Grund durch truebes Wasser, in dem Erde schwebt.
fn erd_unter_wasser(farbe: vec3f, pfuetze: vec3f) -> vec3f {
    return farbe * mix(vec3f(1.0), 0.62 * exp(-pfuetze.x * vec3f(9.0, 15.0, 24.0)), pfuetze.z);
}
// Ebene Flaeche, im Regen mit Ringen.
fn erd_wasserflaeche(n: vec3f, ort: vec3f, pfuetze: vec3f, krone: f32, dx: vec2f, dy: vec2f) -> vec3f {
    if pfuetze.z <= 0.0 { return n; }
    var g = vec2f(0.0);
    if bild.regen.x > 0.02 { g = regen_frei(ort, vec3f(0.0, 1.0, 0.0), krone, 0.0) * regen_ringe(ort.xz, dx, dy).xy; }
    return normalize(mix(n, normalize(vec3f(-g.x, 1.0, -g.y)), pfuetze.z));
}
// Kennung im Bildpuffer: 1 Boden, 7 stehendes Wasser.
fn erd_kennung(pfuetze: vec3f) -> f32 { return select(1.0, 7.0, pfuetze.z > 0.5) / 255.0; }
// Fuer `stoff.g`. Erst ueber 0,55 sucht `glanz.wgsl` ein Spiegelbild, bei Pfuetzen soll es.
fn erd_spiegel(pfuetze: vec3f) -> f32 { return 0.95 * pfuetze.z; }

// Laub liegt nur, wo Baeume stehen, dazu ein paar Meter daneben. Wo es ein Feld fuer den
// Waldboden gibt, sagt dessen Dicke schon, wie viel. Ein Waldstueck hat nicht immer ein
// Kronendach, ohne diese Ausnahme laege dort nur nackte Erde. Auf einer Insel mit beidem
// gilt das Dach, sonst laege Laub auch auf der Wiese.
fn laub_bei(krone: f32) -> f32 { return select(waldanteil(krone), 1.0, hat_waldboden() && !hat_kronen()); }

// Umgesunkenes Altgras ueber der Erde: straehnige Lagen in drei Richtungen, dazwischen
// dunkle Luecken. x Helligkeit, y Hoehe in m.
fn erd_altgras(p: vec3f, punkt: f32) -> vec2f {
    // Ab hier sind Straehnen feiner als ein Bildpunkt, es bleibt ihr Mittel.
    const FERN = vec2f(0.65, 0.0026);
    if punkt > 0.020 { return FERN; }
    let dreh = 1.6 * stoff_wert(p / 0.47, punkt / 0.47);
    var oben = -1.0;
    for (var k = 0; k < 3; k++) {
        let w = 0.4 + 1.05 * f32(k) + dreh;
        let q = vec3f(cos(w) * p.x + sin(w) * p.z, 3.7 * f32(k), cos(w) * p.z - sin(w) * p.x);
        oben = max(oben, stoff_lagen(q, vec3f(0.150, 1.0, 0.0100), 3, punkt).wert + 0.10 * f32(k));
    }
    let hell = smoothstep(-0.05, 0.50, oben);
    return mix(vec2f(hell, 0.004 * hell), FERN, smoothstep(0.010, 0.020, punkt));
}

// Auch auf Pfad und Kuppe bleiben zertretene Reste liegen: so viel Laub, Moder und Zweige
// mindestens.
const ERD_RESTE = vec3f(0.44, 0.78, 0.30);

fn erd_laub(boden: StoffBoden, streu: f32, mittel: f32, punkt: f32, lage: vec4f, regen: vec4f) -> StoffBoden {
    var b = boden;
    b.streu = streu * clamp(1.0 + 1.5 * mittel * stoff_laubruhe(punkt), 0.0, 1.5);
    // Die oberste Lage trocknet zuerst, nass glaenzte sie im Gegenlicht weiss.
    b.feuchte = min(b.feuchte, mix(0.25, 0.05, duerre()));
    if hat_waldboden() {
        // Wie viel liegt, sagt das Feld. Das Rauschen franst nur noch die Raender aus.
        b.streu = 1.25 * streu * smoothstep(0.08, 0.62, lage.x) * (0.70 + 0.45 * lage.x) * clamp(1.0 + 0.5 * mittel * stoff_laubruhe(punkt), 0.0, 1.5);
        b.streu = max(b.streu, ERD_RESTE.x * min(streu, 1.0));
        // In nassen Mulden trocknet auch die oberste Lage nicht.
        b.feuchte = max(b.feuchte, 0.90 * smoothstep(0.28, 0.80, lage.y) * (1.0 - 0.8 * duerre()));
    }
    b.feuchte = max(b.feuchte, 0.9 * regen.x);
    return b;
}

// Feucht ist dunkel, aber nicht blank: Das Wasser steckt in Blatt und Humus. Glanz bringt
// erst der Film des Regens, sonst spiegelten die Mulden den Himmel weiss.
fn erd_laub_auf(f: StoffFlaeche, o: StoffOrt, laub: StoffBoden) -> StoffFlaeche {
    var g = stoff_laub_auf(f, o, laub);
    if hat_waldboden() { g.rauheit = max(g.rauheit, 0.78); }
    return g;
}

// Halb zersetztes Laub und Zweige unter dem frischen. `streu` ist der Anteil Streu der
// Bodenart, ausserhalb des Walds liegt nichts davon.
fn erd_moderlage(o: StoffOrt, streu: f32, lage: vec4f) -> StoffModerlage {
    if !hat_waldboden() || streu <= 0.05 { return stoff_moderlage(o, 0.0, 0.0); }
    // Unter einer geschlossenen Laubdecke sieht es niemand, `erd_laub` deckt dort ganz.
    let wald = smoothstep(0.05, 0.6, streu) * (1.0 - smoothstep(0.62, 0.78, 1.25 * streu * lage.x));
    return stoff_moderlage(o, wald * max(lage.z, ERD_RESTE.y), wald * max(lage.w, ERD_RESTE.z));
}
// Erde, die im Wald zwischen Moder und Laub hervorschaut. Nur Krumen und Korn: Die ganze
// `stoff_erde` kostete dicht am Boden rund 0,45 ms und war kaum zu sehen.
fn erd_waldgrund(o: StoffOrt, b: StoffBoden, lage: StoffModerlage) -> StoffFlaeche {
    var f = stoff_erde_fern(o, b, lage.fleck);
    let korn = stoff_lagen(o.p + o.saat * 23.0 + 12.0, vec3f(0.0052), 2, o.punkt);
    f.farbe *= (1.0 + 0.9 * lage.krume.wert + 0.8 * korn.wert) * (1.0 + 1.2 * smoothstep(0.30, 0.42, korn.wert));
    f.hoehe = 0.0040 * lage.krume.glatt + 0.0012 * korn.glatt;
    return f;
}
fn erd_moder(f: StoffFlaeche, o: StoffOrt, lage: StoffModerlage, feuchte: f32) -> StoffFlaeche {
    if lage.da <= 0.0 && lage.zweige <= 0.0 { return f; }
    return stoff_moder_auf(f, o, lage, max(feuchte, o.nass));
}

// Feiner Kies, zu klein fuer Koerper: dicht liegende runde Steinchen in Zellen der Kante
// `kante` in m. xy Gefaelle, z Hoehe 0 bis 1, w Zufall des Steinchens.
fn kieslage(xz: vec2f, kante: f32, saat: i32) -> vec4f {
    let q = xz / kante;
    let zelle = vec2i(floor(q));
    var aus = vec4f(0.0);
    for (var k = 0; k < 9; k++) {
        let c = zelle + vec2i(k % 3, k / 3) - 1;
        let z = zufall3(vec3i(c, saat));
        let wurf = zufall3(vec3i(c, saat + 1));
        let d = q - vec2f(c) - 0.15 - 0.7 * z.xy;
        // Laengliche Steinchen, jedes anders gedreht.
        let r = vec2f(cos(6.283 * wurf.x), sin(6.283 * wurf.x));
        let lang = 0.42 + 0.30 * z.z;
        let schmal = lang * (0.62 + 0.3 * wurf.y);
        let p = vec2f(dot(d, r) / lang, dot(d, vec2f(-r.y, r.x)) / schmal);
        let innen = 1.0 - dot(p, p);
        if innen <= 0.0 { continue; }
        // Eine Kugelkappe. Der hoechste Stein liegt oben.
        let hoch = sqrt(innen) * (0.7 + 0.3 * wurf.z);
        if hoch > aus.z {
            let g = -p / max(sqrt(innen), 0.35) * schmal * 0.7;
            aus = vec4f(g.x / lang * r + g.y / schmal * vec2f(-r.y, r.x), hoch, z.z);
        }
    }
    return aus;
}

// In tieferem, ruhigem Wasser setzt sich Feines auf dem Sand ab, er wird dunkler und
// gruenlicher. Ab 0,5 m bleibt es gleich, tiefer kennt das gerechnete Gebiet die Lage nicht.
fn erd_grundton(lage: f32) -> vec3f { return mix(vec3f(1.0), vec3f(0.74, 0.82, 0.68), smoothstep(0.08, 0.50, lage)); }

// Neben Bach und Lagune zieht das Wasser eine Handbreit in den Boden hoch.
fn erd_ufernass(lage: f32, mittel: f32, klein: f32) -> f32 { return smoothstep(-0.14, -0.03, lage + 0.04 * mittel + 0.02 * klein); }
// Um so viel dunkelt Erde am und unter Wasser, zusaetzlich zur Naesse im Stoff.
const UFERDUNKEL = vec3f(0.62, 0.58, 0.54);

// Nasskanal des Bildpuffers fuer den Film auf Schlamm. Das Licht liest daraus
// `smoothstep(0.55, 0.95, x)` als Deckkraft einer glatten Wasserschicht.
// Nur gleich ueber der Wasserlinie steht wirklich Wasser in den Mulden. Hoeher am Ufer ist
// die Erde nass, schimmert aber matt. Dort spiegelte sich sonst der Himmel violett.
fn erd_schlammglanz(frei: f32, lage: f32) -> f32 {
    let da = stoff_schlammfilm * frei * smoothstep(-0.045, -0.010, lage);
    return select(0.0, 0.55 + 0.40 * da, da > 0.0);
}

// Anteil Kies am Boden, 0 bis 1: `korn` ist die Kruemelgroesse der Bodenart, von 2 mm im
// Sand bis 14 mm in der Kiesart. `lage` ist die Hoehe des Wassers von Bach oder Lagune ueber
// dem Boden in m.
fn erd_kiesanteil(korn: f32, lage: f32) -> f32 {
    return clamp((korn - 0.002) / 0.012, 0.0, 1.0) * smoothstep(-0.45, -0.20, lage);
}
struct ErdKies { f: StoffFlaeche, g: vec2f }
// Nah verdecken Koerner und Halme die Raender zwischen den Boeden. Weit weg stuenden sie als
// harte Flecken da, dort laufen die Boeden ineinander. 1 heisst weit weg.
fn erd_weich(punkt: f32) -> f32 { return smoothstep(0.015, 0.055, punkt); }
fn erd_kieston(zufall: f32, hoch: f32) -> vec3f {
    return mix(vec3f(0.070, 0.068, 0.066), vec3f(0.185, 0.135, 0.095), zufall * zufall) * (0.65 + 0.5 * hoch);
}
// Was kleiner als ein Bildpunkt wird, geht in den Mittelton ueber. Ohne ihn bliebe von weitem
// glatter Sand uebrig. Im Bett liegen auch faustgrosse Steine, und die Stroemung waescht den
// Sand aus.
fn erd_kies(grund: StoffFlaeche, xz: vec2f, breit: f32, kies: f32, lage: f32, mittel: f32, klein: f32, nass: f32) -> ErdKies {
    var f = grund;
    let bett = smoothstep(-0.12, 0.03, lage);
    // Mit sinkendem Anteil zerfaellt die Decke in Zungen und einzelne Flecken.
    let rand = 0.30 + 0.35 * erd_weich(breit);
    let da = smoothstep(-rand, rand, mittel + 0.6 * klein + 0.45 * bett + 0.25 - 1.6 * (1.0 - kies));
    if da <= 0.0 { return ErdKies(f, vec2f(0.0)); }
    let naesse = max(nass, bett);
    let sicht = 1.0 - smoothstep(vec3f(0.004, 0.012, 0.030), vec3f(0.010, 0.030, 0.075), vec3f(breit));
    // Der hoechste Stein liegt oben.
    var s = vec4f(0.0);
    if sicht.x > 0.0 { s = kieslage(xz, 0.013, 73) * vec4f(sicht.xx, 0.45, 1.0); }
    if sicht.y > 0.0 {
        let l = kieslage(xz, 0.034, 71);
        // Wo wenig liegt, ist es feiner.
        if l.z > 0.25 && l.w < 0.2 + 0.8 * kies { s = l * vec4f(sicht.yy, 1.0, 1.0); }
    }
    var klar = sicht.y;
    if bett > 0.0 && sicht.z > 0.0 {
        let l = kieslage(xz, 0.105, 75);
        // Nur jeder dritte Platz ist besetzt.
        if l.z > 0.30 && l.w < 0.36 * bett * smoothstep(0.4, 0.9, kies) { s = vec4f(l.xy * sicht.z, l.z, l.w / 0.36); klar = max(klar, sicht.z); }
    }
    let deckt = smoothstep(0.02, 0.16, s.z);
    // Zwischen den Steinchen ist es dunkel.
    let nah = mix(f.farbe * (1.0 - 0.35 * da), erd_kieston(s.w, s.z), da * deckt);
    let fern = mix(f.farbe, erd_kieston(0.58, 0.45), 0.82 * da);
    f.farbe = mix(fern, nah, klar) * (1.0 - 0.45 * naesse * da);
    // Fern mittelt ein Bildpunkt ueber viele nasse Steinchen, die in alle Richtungen glaenzen.
    f.rauheit = mix(f.rauheit, mix(0.75, mix(0.68, 0.40, klar), naesse), da * mix(0.82, deckt, klar));
    return ErdKies(f, 0.8 * da * deckt * s.xy);
}

// Wiese ueber fertigem Boden. Wo Halme als Koerper stehen, liegt darunter Altgras, weiter
// weg malt sie der Boden selbst.
struct ErdWiese {
    f: StoffFlaeche,
    // Anteil unter gemaltem Gras und Licht, das zwischen den Halmen ankommt.
    deckt: f32, offen: f32,
    // Neigung der Bodenwellen.
    g: vec2f,
}
// Was an einem Ort fuer jeden Boden gleich gilt. Wo Sand und Erde ineinander laufen, rechnet
// man es so nur einmal.
struct ErdUmfeld {
    // Flecken gross, mittel und klein, dann Pflanzendecke und Feuchte aus dem ganzen Blatt.
    lagen: vec3f, decke: vec2f,
    krone: f32,
    // Hoehe des Wassers von Bach oder Lagune ueber dem Boden in m.
    wasserlage: f32,
    // `wiese_bei` und wie weit Halme als Koerper stehen.
    steht: vec4f, halme: f32,
    // Altgras: Anteil, Helligkeit und Hoehe.
    alt: f32, filz: vec2f,
}
fn erd_umfeld(ort: vec3f, punkt: f32, lagen: vec3f, decke: vec2f, krone: f32, wasserlage: f32) -> ErdUmfeld {
    var u = ErdUmfeld(lagen, decke, krone, wasserlage, wiese_bei(ort.xz, bild.auge_zeit.xz), 0.0, 0.0, vec2f(0.0));
    // Rasen und Kraeuter enden schon bei 35 bis 60 m, hohes Gras bei `FERN_BIS`. Darum kommt
    // das gemalte frueh dazu und steht bei `FERN_VON` schon zu zwei Dritteln da.
    u.halme = u.steht.w * (1.0 - smoothstep(0.5 * FERN_VON, FERN_BIS - 10.0, distance(ort, bild.auge_zeit.xyz)));
    // Unter dichtem Gras liegt Altgras, nackt ist die Erde nur, wo wenig waechst.
    u.alt = u.halme * smoothstep(0.30, 0.90, u.steht.x + 0.20 * lagen.z + 0.12 * lagen.y);
    if u.alt > 0.0 { u.filz = erd_altgras(ort, punkt); }
    return u;
}
// Wahr, wo Altgras die Erde bis auf einen Rest zudeckt. Dort genuegt ihre Fernfassung.
fn erd_verdeckt(u: ErdUmfeld, ganz: f32) -> bool { return ganz * u.alt > 0.95; }

// `o.n` ist die glatte Flaeche, `sand` der Anteil Sand. `ganz` ist 0, wo jemand gegraben hat.
fn erd_wiese_auf(grund: StoffFlaeche, o: StoffOrt, breit: f32, u: ErdUmfeld, sand: f32, ganz: f32) -> ErdWiese {
    var aus = ErdWiese(grund, 0.0, 1.0, vec2f(0.0));
    if ganz <= 0.0 { return aus; }
    let xz = o.p.xz;
    let lagen = u.lagen;
    let mittel = lagen.y;
    let klein = lagen.z;
    let decke = u.decke;
    let steht = u.steht;
    let halme = u.halme;
    // Am Meer und am Ufer von Bach und Lagune laeuft sie in Bueschen aus, weit weg weicher.
    let weich = erd_weich(o.punkt);
    let trocken = smoothstep(0.35, 0.80, o.p.y + 0.12 * mittel + 0.08 * klein)
        * (1.0 - smoothstep(-0.30 - 0.15 * weich, -0.08 + 0.08 * weich, u.wasserlage + 0.10 * mittel + 0.08 * klein));
    if steht.x <= 0.0 && (trocken <= 0.0 || decke.x <= 0.02) { return aus; }
    var f = grund;
    if u.alt > 0.0 {
        let filz = u.filz;
        let deckt = ganz * u.alt * (1.0 - 0.75 * sand);
        let ton = mix(vec3f(0.046, 0.036, 0.020), mix(vec3f(0.330, 0.255, 0.140), vec3f(0.215, 0.195, 0.085), clamp(0.5 + mittel, 0.0, 1.0)), filz.x);
        f.farbe = mix(f.farbe, ton, 0.92 * deckt) * (1.0 - 0.25 * steht.x * halme);
        f.rauheit = mix(f.rauheit, 0.92, deckt);
        f.hoehe = mix(f.hoehe, f.hoehe * 0.3 + filz.y, deckt);
    }
    aus.f = f;
    // Dicht vor dem Auge steht jeder Halm als Koerper.
    if halme >= 1.0 { return aus; }
    let steil = sqrt(max(1.0 - o.n.y * o.n.y, 0.0)) / max(o.n.y, 1e-3);
    let weit = flecken(o.p, 130.0, 10.5, breit);
    let zum_auge = normalize(bild.auge_zeit.xyz - o.p);
    // Gras braucht Licht. Unter geschlossenen Kronen kommen 1 bis 2 % an.
    var dicht = 0.90 * smoothstep(0.22, 0.78, decke.x + 0.34 * mittel + 0.30 * lagen.x + 0.22 * klein + 0.18 * weit - 0.75 * max(steil - 0.45, 0.0))
        * smoothstep(0.30, 0.75, kronen_bodenlicht(u.krone) + 0.12 * mittel + 0.08 * lagen.x) * trocken;
    // Die Karte der Wiese endet bei 120 m. Schon ab 60 m geht sie in die Schaetzung ueber,
    // auf den letzten 20 m allein stuende dort flach gesehen ein Strich.
    let weg = distance(o.p, bild.auge_zeit.xyz);
    let karte = steht.w * (1.0 - smoothstep(0.5 * WIESE_REICHT, WIESE_REICHT - 5.0, weg));
    // Auf der Boeschung am Wasser stehen die Halme so aufrecht wie daneben. Nach ihrer Neigung
    // gerechnet leuchtete sie als heller Streifen.
    let auf = max(mix(dot(zum_auge, o.n), zum_auge.y, smoothstep(-1.2, -0.5, u.wasserlage)), 0.0);
    let feucht = clamp((erd_feuchte(decke.y, u.krone) - 0.45) / 0.9 + 0.45 * weit + 0.35 * lagen.x + 0.15 * mittel, 0.0, 1.0);
    // Im Feld zaehlt, was wirklich dasteht, umgekehrt gerechnet wie `stoff_wiesendeckung`.
    // Flach geht der Blick durch mehrere Horste hintereinander, bis er den Boden trifft:
    // Hoehe durch Steigung, alle 0,35 m einer.
    // Ohne Karte gilt eine Hoehe von 0,3 m.
    let hinter = 1.0 + min(mix(0.3, steht.y, karte) / (0.35 * max(auf, 0.02)), 7.0);
    dicht = ganz * (1.0 - exp(-1.6 * hinter * mix(dicht, -log(max(1.0 - steht.x, 0.01)) / 2.7, karte))) * (1.0 - halme);
    if dicht <= 0.0 { return aus; }
    let welk = mix(0.54 - 0.60 * feucht, steht.z, karte);
    f = stoff_wiese_auf(f, o, StoffWiese(dicht, mix(welk, 1.0, 0.85 * duerre()), 0.25 * feucht * (1.0 - duerre())));
    // Flach gesehen zeigen Halme ihre Seiten: mit der Sonne im Ruecken fast so hell wie die
    // Flaeche, gegen sie viel dunkler. Ausgleich durch fuenf Bildstellen, Halme in 60 bis
    // 80 m gegen das Gemalte dahinter bei 48 und 15 Grad Sonne, auf rund 0,2 genau.
    let gegen = -dot(zum_auge.xz, bild.sonne_dt.xz) / max(length(zum_auge.xz), 1e-3);
    let streifend = 1.0 - smoothstep(0.12, 0.60, auf);
    f.farbe *= mix(1.0, clamp(0.58 - 0.46 * gegen, 0.15, 1.0), streifend * smoothstep(0.0, 0.5, dicht));
    // Von etwas weiter oben schaut man zwischen die Horste, dort liegt Schatten, und das Licht
    // kommt gruen durch die Halme. Nah am Auge steht das alles als Koerper da. Es setzt mit
    // dem Winkel langsam ein, sonst stuende am Fuss jedes Huegels eine Linie.
    let tief = min(1.2 * auf / (auf + 0.05), 1.0) * smoothstep(0.0, 0.5, dicht) * smoothstep(0.3 * FERN_VON, FERN_VON, weg);
    // Duerre Halme lassen kein gruenes Licht durch.
    f.farbe *= mix(vec3f(1.0), mix(vec3f(0.70, 0.80, 0.70), vec3f(0.73), duerre()), tief);
    // Horste und Gruppen von Horsten, jede Lage bis zwei Bildpunkte klein.
    f.farbe *= max(1.0 + dicht * smoothstep(0.3 * FERN_VON, FERN_VON, weg) * (0.45 * mittel + 0.45 * klein + 0.25 * lagen.x), 0.35);
    // Eben erst verdorrt ist das Stroh gelb und heller als altes.
    f.farbe *= mix(vec3f(1.0), vec3f(1.30, 1.20, 0.80), dicht * duerre());
    aus.f = f;
    aus.deckt = dicht;
    aus.offen = mix(1.0, 0.88, dicht);
    // Bodenwellen von einem bis zwei Metern
    if breit < 0.8 { aus.g = 0.06 * dicht * stoff_schub(vec3f(xz / 1.7, 8.5), breit / 1.7).xy * (1.0 - smoothstep(0.25, 0.8, breit)); }
    return aus;
}
