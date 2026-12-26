// Schaumbild aus Dichte und mitgefuehrtem Muster.

@group(3) @binding(11) var schaum_muster: texture_2d<f32>;
@group(3) @binding(13) var schaum_netz: texture_2d<f32>;

const NETZ_KANTE = 2.3;
const LAGE_TAKTE = 1024u;

struct Schaumlage {
    // Anteil des Bildpunkts unter Schaum und dessen Rueckstrahlung.
    deckung: f32,
    weiss: vec3f,
    neigung: vec2f,
    // Wie viel Himmel die Stelle sieht: Kuppen fast 1, Kerben zwischen den Ballen
    // rund 0,4. In der Ferne laeuft der Wert auf sein Mittel zu.
    offen: f32,
    // Anteil des Sonnenlichts, den benachbarter Schaum abhaelt.
    schatten: f32,
    // Glanzpunkte auf den Kuppeln einzelner Blasen: Staerke und Gefaelle.
    glanz: f32,
    kuppel: vec2f,
    // Wie viel kleiner der Glanzpunkt ist als ein Bildpunkt, als Verhaeltnis der
    // Flaechen und mindestens 1.
    punkt: f32,
    blasen: f32,
    schweb: f32,
    // Wie sehr der schmale Blasenrand an der Kante das Bild bestimmt.
    rand: f32,
}

struct Netzstelle {
    // Wie lange die Stelle dem Zerfall widersteht, 0..1.
    halt: f32,
    // Dicke des Schaums ohne Einfluss der Dichte, 0..1.
    wolke: f32,
    // Kuppel einer Blase: Durch die Mitte sieht man hinab, der Rand ist hell.
    blase: f32,
}

fn netz_lesen(p: vec2f, dx: vec2f, dy: vec2f, mass: f32) -> vec4f {
    let s = mass / NETZ_KANTE;
    return textureSampleGrad(schaum_netz, wellen_filter, p * s, dx * s, dy * s);
}

fn gedreht(p: vec2f) -> vec2f { return vec2f(0.8 * p.x + 0.6 * p.y, -0.6 * p.x + 0.8 * p.y); }

// Erst oeffnen sich einzelne Loecher, dann wachsen sie zusammen, zuletzt bleiben
// Faeden und Fetzen. Dasselbe Muster 3,3-mal groesser verbirgt die Wiederholung.
fn netzstelle(p: vec2f, dx: vec2f, dy: vec2f) -> Netzstelle {
    let a = netz_lesen(p, dx, dy, 1.0);
    let b = netz_lesen(gedreht(p) + 0.37, gedreht(dx), gedreht(dy), 0.30);
    // Das kleinere von beiden, wieder gleich verteilt.
    let m = min(min(a.w, 1.6 * b.w), 1.0);
    return Netzstelle(1.0 - (1.0 - m) * (1.0 - m / 1.6), 0.55 * a.y + 0.45 * b.y, a.z);
}

// Gewicht der ersten Musterlage. Die meiste Zeit traegt eine allein, der Wechsel
// dauert knapp eine Sekunde. Jede beginnt neu, waehrend sie nichts zaehlt.
fn lage_a() -> f32 {
    let lauf = f32(netz.takt % LAGE_TAKTE) / f32(LAGE_TAKTE);
    return smoothstep(0.28, 0.72, 1.0 - abs(2.0 * lauf - 1.0));
}

// Hoehe des Schaums fuer sein Relief, 0..1. In der Walze steht er koernig auf.
fn polster(p: vec2f, dx: vec2f, dy: vec2f, gischt: f32) -> f32 {
    let a = netz_lesen(p, dx, dy, 1.0);
    let flach = 0.65 * a.y + 0.25 * smoothstep(0.0, 0.5, a.w) + 0.10 * a.z;
    if gischt < 0.05 { return flach; }
    let korn = 0.62 * a.x + 0.30 * netz_lesen(p.yx, dx.yx, dy.yx, 2.8).x + 0.10 * a.z;
    return mix(flach, korn, smoothstep(0.05, 0.4, gischt));
}

// Ballen in vier Groessen von 60 bis 4 cm, etwa gleichmaessig zwischen 0 und 1
// verteilt. `ort` zaehlt in Musterlaengen, `punkt` ist ein Bildpunkt darin.
fn schaumballen(ort: vec2f, punkt: f32) -> f32 {
    let q = vec3f(ort, 3.5);
    let schub = vec3f(wuerfel_rauschen(q * 0.9), wuerfel_rauschen(q * 0.9 + 23.0), 0.0);
    // Staerker verzogen faltete sich das Muster zu Wischern.
    let p = q + 0.25 * schub;
    let da = 1.0 - smoothstep(vec3f(0.12, 0.05, 0.022), vec3f(0.40, 0.17, 0.075), vec3f(punkt));
    var h = 0.46 * wuerfel_rauschen(p * 0.8) + 0.30 * wuerfel_rauschen(p * vec3f(2.0, 2.0, 1.0) + 7.0);
    // Kuppen sind rund, die Kerben dazwischen eng.
    if da.x > 0.0 { h += da.x * 0.40 * (abs(wuerfel_rauschen(p * vec3f(4.7, 4.7, 1.0) + 13.0)) - 0.12); }
    if da.y > 0.0 { h += da.y * 0.30 * (abs(wuerfel_rauschen(p * vec3f(11.0, 11.0, 1.0) + 29.0)) - 0.12); }
    if da.z > 0.0 { h += da.z * 0.18 * (abs(wuerfel_rauschen(p * vec3f(26.0, 26.0, 1.0) + 41.0)) - 0.12); }
    return smoothstep(-0.55, 0.55, h);
}

// Der Rand einer ruhigen Zunge: wenige Zentimeter breit, eine Schnur einzelner Blasen
// mit Luecken dazwischen. `abstand` ist der Weg bis zur trockenen Kante in m, `tiefer`
// zeigt von ihr weg ins Wasser.
fn mit_saum(lage: Schaumlage, v: Vertreter, abstand: f32, tiefer: vec2f, punkt: f32) -> Schaumlage {
    var s = lage;
    if v.see > 0.0 || abstand > 0.06 { return s; }
    // Die vorderste Zelle hat zu wenig Wasser, um den Saum zu tragen. Er steht ein bis
    // zwei Zellen dahinter.
    var nah = v;
    nah.xz += 0.06 * tiefer;
    var weit = v;
    weit.xz += 0.12 * tiefer;
    let saum = smoothstep(0.12, 0.45, max(schaum_an(v).y, max(schaum_an(nah).y, schaum_an(weit).y)));
    if saum <= 0.0 { return s; }
    // Die Zunge schiebt ihre Blasen vor sich her. Das Muster haengt darum an der Kante:
    // eine Richtung laengs, die andere von ihr weg.
    let ort = vec2f(select(v.xz.x, v.xz.y, abs(tiefer.x) > abs(tiefer.y)), abstand);
    let n = wuerfel_rauschen(vec3f(ort * 11.0, 4.5)) + 0.5 * wuerfel_rauschen(vec3f(ort * 37.0, 9.5));
    let schmal = 0.012 * (1.0 + 0.8 * n);
    // Schmaler als ein Bildpunkt deckt er nur einen Teil davon.
    let breit = max(schmal, punkt);
    // Die Blasen haengen in Haeufchen aneinander, dazwischen reisst die Schnur ab. Von weitem
    // laege sie sonst als glattes Band auf dem Sand.
    let haufen = wuerfel_rauschen(vec3f(ort * vec2f(70.0, 120.0), 21.5));
    let da = saum * smoothstep(-0.35, 0.25, n + 0.8 * haufen) * (1.0 - smoothstep(0.55 * breit, 1.1 * breit, abstand)) * schmal / breit;
    if da <= 0.01 { return s; }
    s.rand = da;
    // Von weitem bleibt eine feine, halb deckende Linie.
    var deckung = 0.42;
    var hell = 0.80;
    if punkt < 0.005 {
        var gross = 0.0042;
        var b = blase_bei(ort, 0.014, 0.55, 0.16, 0.46, 13u);
        if dot(b.lage, b.lage) > 1.0 { b = blase_bei(ort.yx + 0.37, 0.006, 0.75, 0.25, 0.49, 17u); gross = 0.0022; }
        let r2 = min(dot(b.lage, b.lage), 1.0);
        let scharf = 1.0 - smoothstep(0.4, 1.3, punkt / gross);
        let drin = step(r2, 0.999) * scharf;
        // Hell sind nur die Waende der Blasen, durch die Kuppel sieht man den Sand.
        deckung = mix(deckung, 0.10 + 0.75 * drin * r2 * r2, scharf);
        hell = mix(hell, 0.95, drin);
        if da * drin > s.glanz {
            s.kuppel = b.lage * drin / sqrt(max(1.0 - 0.92 * r2, 0.05));
            s.glanz = da * drin;
            s.punkt = 1.0 + pow(punkt / (0.10 * gross), 2.0);
        }
    }
    let neu = da * deckung;
    let anteil = neu * (1.0 - s.deckung);
    s.weiss = mix(s.weiss, vec3f(0.86, 0.88, 0.89) * hell, anteil / max(anteil + s.deckung, 1e-4));
    s.deckung += anteil;
    return s;
}

fn schaum_bei(v: Vertreter, ort: vec2f, staerke: f32, gischt: f32, kiel: f32, dx: vec2f, dy: vec2f) -> Schaumlage {
    var s: Schaumlage;
    s.offen = 1.0;
    let uv = meer_uv(v.xz);
    var f = schaum_an(v) * staerke;
    f.x = max(f.x, 1.12 * gischt);
    f.x = max(f.x, kiel);
    // In der Walze ist das Wasser zwischen dem Schaum selbst voller Luft.
    s.blasen = max(0.35 * f.w * f.w, 1.6 * gischt * gischt);
    s.schweb = f.z;
    if f.x < 0.01 { return s; }
    var d = textureSampleLevel(schaum_muster, licht_filter, uv, 0.0);
    if v.fern > 0.0 { d = mix(d, textureSampleLevel(muster_fern, licht_filter, uv, 0.0), v.fern); }
    // Auf offener See fuehrt niemand das Muster mit.
    if v.see >= 1.0 { d = vec4f(0.0); }
    var wa = lage_a();
    var gedehnt = 0.0;
    if v.see < 1.0 {
        // Dehnt die Stroemung eine Lage, zoege sie Loecher und Blasen zu Strichen.
        // Dann traegt die andere, die juenger ist.
        let weit = 0.3;
        let r = textureSampleLevel(schaum_muster, licht_filter, meer_uv(v.xz + vec2f(weit, 0.0)), 0.0) - d;
        let o = textureSampleLevel(schaum_muster, licht_filter, meer_uv(v.xz + vec2f(0.0, weit)), 0.0) - d;
        let zug = vec2f(max(length(r.xy), length(o.xy)), max(length(r.zw), length(o.zw))) / weit;
        // Sturmsee zieht das Muster schneller auseinander, als es altert. Dort wird es
        // frueher ausgetauscht, sonst sieht der Schaum aus wie Marmor.
        let sturm = smoothstep(0.3, 2.0, netz.see.x);
        let taugt = 0.02 + 1.0 - smoothstep(vec2f(mix(0.35, 0.12, sturm)), vec2f(mix(0.90, 0.40, sturm)), zug);
        wa = wa * taugt.x / (wa * taugt.x + (1.0 - wa) * taugt.y);
        gedehnt = smoothstep(mix(0.25, 0.10, sturm), mix(0.60, 0.30, sturm), select(zug.y, zug.x, wa > 0.5));
    }
    let wb = 1.0 - wa;
    var a = Netzstelle(0.5, 0.5, 0.0);
    var b = a;
    if wa > 0.03 { a = netzstelle(ort + d.xy, dx, dy); }
    if wa < 0.97 { b = netzstelle(ort + d.zw, dx, dy); }
    // Ueberlagert verliert das Muster Kontrast, aber nur, soweit die Lagen
    // auseinander liegen.
    let fremd = smoothstep(0.02, 0.15, distance(d.xy, d.zw));
    let schaerfe = mix(1.0, 1.0 / sqrt(wa * wa + wb * wb), fremd);
    var halt = 0.5 + (wa * a.halt + wb * b.halt - 0.5) * schaerfe;
    var wolke = 0.5 + (wa * a.wolke + wb * b.wolke - 0.5) * schaerfe;
    let blase = wa * a.blase + wb * b.blase;
    let punkt = max(length(dx), length(dy));
    if gedehnt > 0.0 {
        // Dort ruht das Muster. Gleitender Schaum faellt weniger auf als gezogener.
        let c = netzstelle(ort, dx, dy);
        halt = mix(halt, c.halt, gedehnt);
        wolke = mix(wolke, c.wolke, gedehnt);
    }

    // Aufgewuehlter Schaum hinter einem Schiff liegt in Ballen und Fetzen. Das Netz
    // mit seinen runden Maschen entsteht erst, wenn Schaum ruhig altert.
    let faehrt = (kiel > 0.0 || gischt > 0.0) && v.see >= 1.0;
    if faehrt {
        let b = schaumballen(ort, punkt);
        halt = mix(halt, b, 0.40);
        wolke = mix(wolke, b, 0.5);
    }
    // Dichte 1 heisst geschlossen, darunter reisst der Teppich auf.
    let schwelle = mix(1.06, -0.10, f.x);
    let ueber = halt - schwelle;
    // Das Netz hinter einem Schiff ist duenn. Seine Fetzen laufen weich aus und
    // sind ungleich dick, sonst wirken sie wie ausgestanzt.
    let sanft = select(0.0, 1.0 - smoothstep(0.0, 0.3, gischt), faehrt);
    // Alter Schaum ist duenn und laeuft weiss und durchscheinend aus. Frischer reisst
    // in feine Loecher auf und behaelt seine Kante.
    let alt = (1.0 - smoothstep(0.25, 0.42, f.x)) * (1.0 - smoothstep(0.05, 0.30, max(gischt, f.w)));
    // Loecher, die kleiner sind als ein Bildpunkt, werden zu halber Deckung.
    let weite = mix(mix(0.030, 0.050, alt) + 0.030 * f.x, 0.24, sanft) + 0.45 * smoothstep(0.01, 0.10, punkt);
    let maske = smoothstep(-weite, weite, ueber) * smoothstep(0.01, 0.05, f.x);
    if sanft > 0.0 {
        // Zwischen den Fetzen treiben einzelne Blasen und feiner Schaum.
        // Zwei verdrehte Lagen, sonst saehe man die Wiederholung.
        let q = vec2f(0.6 * ort.x - 0.8 * ort.y, 0.8 * ort.x + 0.6 * ort.y);
        let qx = vec2f(0.6 * dx.x - 0.8 * dx.y, 0.8 * dx.x + 0.6 * dx.y);
        let qy = vec2f(0.6 * dy.x - 0.8 * dy.y, 0.8 * dy.x + 0.6 * dy.y);
        let klein = netz_lesen(ort.yx + 0.3, dx.yx, dy.yx, 2.7).z * netz_lesen(q, qx, qy, 1.9).z;
        s.blasen = sanft * smoothstep(0.05, 0.60, f.x) * smoothstep(0.12, 0.55, klein);
    }
    // Der Schaum treibt einige Millimeter ueber dem Grund und wirft einen Rand.
    if v.see <= 0.0 && punkt < 0.012 {
        let l = bild.sonne_dt.xyz;
        let hin = vec2f(l.x * v.seite, l.z) / max(l.y, 0.25) * 0.008 * mix(0.3, 1.2, wolke);
        let dort = netzstelle(select(select(ort + d.zw, ort + d.xy, wa > 0.5), ort, gedehnt > 0.5) + hin, dx, dy).halt;
        s.schatten = smoothstep(-weite, weite, dort - schwelle) * smoothstep(0.01, 0.05, f.x) * (1.0 - smoothstep(0.006, 0.012, punkt)) * mix(0.35, 0.85, wolke);
    }
    if maske <= 0.0 { return s; }
    // Auch ein geschlossener Teppich ist ungleich dick, duenne Stellen zeigen den
    // Grund. Weiss bleibt er trotzdem, dunkel stand dort ein grauer Saum.
    // Blasen und Relief folgen der staerkeren Lage.
    let ort_h = select(select(ort + d.zw, ort + d.xy, wa > 0.5), ort, gedehnt > 0.5);
    let wolkig = smoothstep(0.30, 0.68, wolke);
    let frisch = max(smoothstep(0.2, 0.7, max(gischt, f.w)), 0.6 * step(1.0, v.see));
    let dick = smoothstep(0.0, 0.60, ueber) * mix(mix(0.12, 0.5, frisch), 1.0, wolkig);
    // Grosse Blasen sitzen in Schwaermen, wo der Schaum duenn ist, und am Rand.
    let schwarm = max(1.0 - wolkig, 1.0 - smoothstep(0.02, 0.25, ueber));
    var drin = 0.0;
    var rand = 0.0;
    if punkt < 0.007 {
        var b = Blase(vec2f(9.0), 0.0);
        var gross = 0.0065;
        b = blase_bei(ort_h, 0.021, 0.45 * schwarm * schwarm, 0.16, 0.44, 3u);
        if dot(b.lage, b.lage) > 1.0 && punkt < 0.0035 { b = blase_bei(ort_h + 0.37, 0.0105, 0.15 + 0.75 * schwarm, 0.20, 0.49, 5u); gross = 0.0033; }
        if dot(b.lage, b.lage) > 1.0 && punkt < 0.0017 { b = blase_bei(ort_h.yx + 0.71, 0.005, 0.55 + 0.4 * schwarm, 0.28, 0.50, 9u); gross = 0.0017; }
        let r2 = min(dot(b.lage, b.lage), 1.0);
        drin = step(r2, 0.999) * (1.0 - smoothstep(0.35, 1.1, punkt / gross));
        rand = r2 * r2 * r2;
        // Auf der Kuppel spiegelt sich die Sonne als Punkt.
        s.kuppel = b.lage * drin / sqrt(max(1.0 - 0.92 * r2, 0.05));
        s.glanz = maske * drin;
        // Der Spiegelpunkt der Sonne misst rund ein Zehntel des Halbmessers. Auf einen ganzen
        // Bildpunkt verteilt bleibt seine Lichtmenge gleich, sonst traefe ihn keiner.
        s.punkt = 1.0 + pow(punkt / (0.10 * gross), 2.0);
    }
    // Zwischen ihnen liegen Blasen von wenigen Millimetern als feines Korn.
    var korn = 0.0;
    if punkt < 0.005 { korn = netz_lesen(ort_h.yx, dx.yx, dy.yx, 3.1).z * (1.0 - smoothstep(0.003, 0.005, punkt)); }
    // Weiter weg bleiben von den Blasen dunkle Tupfen.
    let tupfen = smoothstep(0.45, 0.80, blase) * smoothstep(0.004, 0.007, punkt);
    let loch = max(drin * (1.0 - rand), tupfen);
    var da = mix(mix(0.50, 0.60, frisch * (1.0 - sanft)), mix(0.90, 0.98, frisch), smoothstep(0.05, 0.80, dick));
    // Duenner Schaum ist poroes: Zwischen feinen Loechern bleibt er fast weiss.
    // Eine gleichmaessig durchsichtige Lage saehe aus wie graue Folie.
    let poroes = (1.0 - v.see) * (1.0 - frisch) * (1.0 - smoothstep(0.72, 0.88, da)) * (1.0 - smoothstep(0.003, 0.008, punkt));
    if poroes > 0.0 {
        // Nur die Poren, ohne die Haufen des Musters: Verwischt laegen die als graue
        // Schatten im Weiss.
        let q = ort_h.yx + 0.19;
        let fein = 0.5 + 1.2 * (netz_lesen(q, dx.yx, dy.yx, 4.3).w
            - textureSampleLevel(schaum_netz, wellen_filter, q * 4.3 / NETZ_KANTE, 6.0).w);
        da = mix(da, mix(0.12, 0.94, smoothstep(-0.13, 0.13, fein - 0.90 + max(da, 0.62))), poroes);
    }
    s.deckung = maske * da * (1.0 - loch * mix(0.30, 0.15, dick));
    // Eine Walze ist ein Haufen aus Schaum, kein Teppich mit Loechern.
    s.deckung = mix(s.deckung, 1.0, 0.8 * gischt * gischt * maske);
    s.weiss = vec3f(0.86, 0.88, 0.89) * mix(mix(0.92, 0.80, frisch), 1.0, dick) * (1.0 + 0.20 * drin * rand) * (1.0 - 0.16 * korn);
    // Zwischen dicken Ballen kommt weniger Himmel an.
    s.offen = mix(1.0, mix(0.55, 1.0, smoothstep(0.15, 0.60, wolke)), dick);
    // Aufgewuehltes Wasser liegt in Ballen. Unter bedecktem Himmel zeigen sie sich nur
    // an ihren Kerben, ohne sie waere ein Schwall am Fels eine glatte weisse Flaeche.
    let wuehlt = smoothstep(0.25, 0.75, f.w) * dick * (1.0 - v.see);
    if wuehlt > 0.0 && punkt < 0.05 {
        s.offen *= mix(1.0, smoothstep(-0.35, 0.75, polster(ort_h, dx, dy, 1.0)), 0.8 * wuehlt);
    }
    let e = max(0.012, 1.5 * max(length(dx), length(dy)));
    // Unter einem Bildpunkt je 4 cm bleibt vom Gefaelle nichts uebrig. Die Ballen
    // einer Walze sind 10 bis 40 cm gross und tragen ihr Relief weiter.
    if faehrt {
        let g = max(1.2 * e, 0.03);
        let mitte = schaumballen(ort, g);
        let seiten = vec2f(schaumballen(ort + vec2f(g, 0.0), g), schaumballen(ort + vec2f(0.0, g), g));
        s.neigung = clamp((seiten - mitte) / g * 0.09, vec2f(-0.9), vec2f(0.9)) * smoothstep(0.0, 0.5, maske);
        return s;
    }
    if e > mix(0.06, 0.24, smoothstep(0.2, 0.5, gischt)) { return s; }
    let h0 = polster(ort_h, dx, dy, gischt);
    let h1 = vec2f(polster(ort_h + vec2f(e, 0.0), dx, dy, gischt), polster(ort_h + vec2f(0.0, e), dx, dy, gischt));
    s.neigung = clamp((h1 - h0) / e * mix(0.020, 0.050, gischt), vec2f(-1.3), vec2f(1.3))
        * smoothstep(0.0, 0.5, maske);
    return s;
}
