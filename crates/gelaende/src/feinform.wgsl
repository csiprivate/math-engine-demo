// Feinform des Bodens unter der Rasterweite der Karte: Rinnen, Absaetze,
// Bloecke und Koernung, dazu die Wahl der Bodenart an Raendern.
//
// Dieselbe Rechnung wie in feinform.rs, Zeile fuer Zeile. Eine Pruefung fuehrt
// diese Datei auf dem Prozessor aus und vergleicht beide. Der Ort steht als
// ganze Zelle zu 0,25 m und Rest von 0 bis 1, darum bleibt alles auch weit
// weg vom Nullpunkt genau.

const FEIN_EINHEIT = 0.25;
const FEIN_TAU = 6.2831853;

const FEIN_RICHTUNG = array<vec2f, 16>(
    vec2f(1.0, 0.0),
    vec2f(0.9238795, 0.38268343),
    vec2f(0.70710677, 0.70710677),
    vec2f(0.38268343, 0.9238795),
    vec2f(0.0, 1.0),
    vec2f(-0.38268343, 0.9238795),
    vec2f(-0.70710677, 0.70710677),
    vec2f(-0.9238795, 0.38268343),
    vec2f(-1.0, 0.0),
    vec2f(-0.9238795, -0.38268343),
    vec2f(-0.70710677, -0.70710677),
    vec2f(-0.38268343, -0.9238795),
    vec2f(0.0, -1.0),
    vec2f(0.38268343, -0.9238795),
    vec2f(0.70710677, -0.70710677),
    vec2f(0.9238795, -0.38268343),
);

// Platz in einem Gitter: ganze Masche und Lage darin.
struct FeinPlatz {
    masche: vec2i,
    lage: vec2f,
}

struct FeinRinne {
    hoehe: f32,
    gefaelle: vec2f,
}

struct FeinBoden {
    a: u32,
    b: u32,
    mischung: f32,
}

fn fein_streuen(x: i32, y: i32, saat: u32) -> u32 {
    var h = saat ^ (bitcast<u32>(x) * 0x8da6b343u);
    h ^= bitcast<u32>(y) * 0xd8163841u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}

// Zahl von 0 bis 1 aus acht Bit ab `ab`.
fn fein_teil(h: u32, ab: u32) -> f32 {
    return f32((h >> ab) & 255u) / 255.0;
}

fn fein_weich(von: f32, bis: f32, x: f32) -> f32 {
    let t = clamp((x - von) / (bis - von), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn fein_abrunden(a: i32, b: i32) -> i32 {
    let rest = ((a % b) + b) % b;
    return (a - rest) / b;
}

// Gitter mit `weite` Einheiten je Masche, gedreht um den Winkel des
// 3-4-5-Dreiecks. So bleibt auch die Drehung ganzzahlig.
fn fein_gedreht(zelle: vec2i, rest: vec2f, weite: i32) -> FeinPlatz {
    let p = 5 * weite;
    let nx = 4 * zelle.x - 3 * zelle.y;
    let ny = 3 * zelle.x + 4 * zelle.y;
    let kx = fein_abrunden(nx, p);
    let ky = fein_abrunden(ny, p);
    let tx = (f32(nx - kx * p) + (4.0 * rest.x - 3.0 * rest.y)) / f32(p);
    let ty = (f32(ny - ky * p) + (3.0 * rest.x + 4.0 * rest.y)) / f32(p);
    let fx = floor(tx);
    let fy = floor(ty);
    return FeinPlatz(vec2i(kx + i32(fx), ky + i32(fy)), vec2f(tx - fx, ty - fy));
}

fn fein_gerade(zelle: vec2i, rest: vec2f, weite: i32) -> FeinPlatz {
    let kx = fein_abrunden(zelle.x, weite);
    let ky = fein_abrunden(zelle.y, weite);
    let tx = (f32(zelle.x - kx * weite) + rest.x) / f32(weite);
    let ty = (f32(zelle.y - ky * weite) + rest.y) / f32(weite);
    return FeinPlatz(vec2i(kx, ky), vec2f(tx, ty));
}

fn fein_ecke(p: FeinPlatz, dx: i32, dy: i32, saat: u32) -> f32 {
    let r = FEIN_RICHTUNG[fein_streuen(p.masche.x + dx, p.masche.y + dy, saat) >> 28u];
    return r.x * (p.lage.x - f32(dx)) + r.y * (p.lage.y - f32(dy));
}

// Glattes Rauschen in etwa -1..1.
fn fein_rauschen(p: FeinPlatz, saat: u32) -> f32 {
    let u = p.lage.x * p.lage.x * p.lage.x * (p.lage.x * (p.lage.x * 6.0 - 15.0) + 10.0);
    let v = p.lage.y * p.lage.y * p.lage.y * (p.lage.y * (p.lage.y * 6.0 - 15.0) + 10.0);
    let oben = fein_ecke(p, 0, 0, saat) * (1.0 - u) + fein_ecke(p, 1, 0, saat) * u;
    let unten = fein_ecke(p, 0, 1, saat) * (1.0 - u) + fein_ecke(p, 1, 1, saat) * u;
    return (oben * (1.0 - v) + unten * v) * 1.4142135;
}

// Rinnen entlang des Gefaelles `hang`. Jede Masche traegt einen Wellenzug quer
// zum Hang, benachbarte Zuege gehen ineinander ueber und verzweigen sich.
fn fein_rinne(p: FeinPlatz, weite: i32, gedreht: bool, hang: vec2f, laenge: f32, saat: u32) -> FeinRinne {
    let steil = max(sqrt(hang.x * hang.x + hang.y * hang.y), 0.0001);
    let quer = vec2f(-hang.y / steil, hang.x / steil);
    var q = quer;
    if gedreht {
        q = vec2f(0.8 * quer.x - 0.6 * quer.y, 0.6 * quer.x + 0.8 * quer.y);
    }
    let masche = f32(weite) * FEIN_EINHEIT;
    let zahl = 1.0 / laenge;
    var summe = 0.0;
    var c = 0.0;
    var s = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let h = fein_streuen(p.masche.x + i, p.masche.y + j, saat);
            let dx = p.lage.x - f32(i) - (0.25 + 0.5 * fein_teil(h, 0u));
            let dy = p.lage.y - f32(j) - (0.25 + 0.5 * fein_teil(h, 8u));
            let w = max(1.0 - (dx * dx + dy * dy) / 1.5625, 0.0);
            let g = w * w * w;
            // Umlaeufe auf -0,5..0,5 gefaltet, nur dort sind sin und cos auf
            // jeder Karte genau.
            let lauf = (dx * q.x + dy * q.y) * masche * zahl + fein_teil(h, 16u);
            let phase = FEIN_TAU * (lauf - floor(lauf + 0.5));
            summe += g;
            c += g * cos(phase);
            s += g * sin(phase);
        }
    }
    c = c / max(summe, 0.0001);
    s = s / max(summe, 0.0001);
    // Scharfe Kerbe unten, runder Ruecken oben.
    let wurzel = sqrt(0.5 * (1.0 + c) + 0.02);
    let steigung = -0.25 * s / wurzel * zahl * FEIN_TAU;
    return FeinRinne(wurzel - 1.0, quer * steigung);
}

// Kantige Bloecke, je Masche hoechstens einer. `menge` 0 bis 1.
fn fein_bloecke(p: FeinPlatz, weite: i32, menge: f32, saat: u32) -> f32 {
    let masche = f32(weite) * FEIN_EINHEIT;
    var hoch = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let h = fein_streuen(p.masche.x + i, p.masche.y + j, saat);
            let g = fein_streuen(p.masche.y + j, p.masche.x + i, saat ^ 0x5bd1e995u);
            let da = fein_weich(fein_teil(h, 0u) * 0.95, fein_teil(h, 0u) * 0.95 + 0.2, menge);
            if da <= 0.0 {
                continue;
            }
            let r = FEIN_RICHTUNG[h >> 28u];
            let dx = p.lage.x - f32(i) - (0.2 + 0.6 * fein_teil(h, 8u));
            let dy = p.lage.y - f32(j) - (0.2 + 0.6 * fein_teil(h, 16u));
            // Viele kleine, wenige grosse.
            let z = fein_teil(g, 0u);
            let gross = 0.16 + 0.40 * z * z;
            let x = (dx * r.x + dy * r.y) / gross;
            let y = (dy * r.x - dx * r.y) / (gross * (0.6 + 0.4 * fein_teil(g, 8u)));
            let rand = 1.0 - (x * x * x * x + y * y * y * y);
            if rand > 0.0 {
                let schief = 0.4 * (x * (fein_teil(g, 16u) - 0.5) + y * (fein_teil(g, 24u) - 0.5));
                let koerper = min(rand * 2.2, 1.0) * (1.0 + schief);
                hoch = max(hoch, koerper * gross * masche * (0.45 + 0.5 * fein_teil(g, 4u)) * da);
            }
        }
    }
    return hoch;
}

// Waagrechte Baenke im Fels. Gibt den Abstand zur glatten Flaeche in m.
fn fein_absatz(hoch: f32, stufe: f32) -> f32 {
    let u = hoch / stufe;
    let t = u - floor(u);
    return stufe * (fein_weich(0.45, 1.0, t) - t + 0.22);
}

// Hoehe ueber der Rasterflaeche in m.
//
// `hang` ist das Gefaelle der Rasterflaeche in x und z, `hoch` ihre Hoehe in m.
// `mass` nennt Tiefe der Rinnen in m, Anteil der Absaetze, Menge der Bloecke
// und Hoehe der Koernung in m, gemischt aus den Bodenarten der Zellen ringsum.
fn feinform(zelle: vec2i, rest: vec2f, hang: vec2f, hoch: f32, mass: vec4f, saat: u32) -> f32 {
    if mass.x + mass.y + mass.z + mass.w <= 0.0 {
        return 0.0;
    }
    let steil = sqrt(hang.x * hang.x + hang.y * hang.y);
    let gross = fein_gedreht(zelle, rest, 21);
    let mittel = fein_gerade(zelle, rest, 10);
    let klein = fein_gedreht(zelle, rest, 5);
    let welle = fein_rauschen(gross, saat ^ 0x11u);
    let unruhe = fein_rauschen(mittel, saat ^ 0x12u);
    var h = 0.0;

    // Rinnen in drei Groessen, die kleinen laufen in die grossen hinein.
    let rinnen = mass.x * fein_weich(0.18, 0.75, steil) * (0.75 + 0.5 * welle);
    if rinnen > 0.0 {
        let a = fein_rinne(gross, 21, true, hang, 3.1, saat ^ 0x21u);
        let hang2 = hang + a.gefaelle * (0.8 * rinnen);
        let b = fein_rinne(mittel, 10, false, hang2, 1.35, saat ^ 0x22u);
        let hang3 = hang2 + b.gefaelle * (0.35 * rinnen);
        let c = fein_rinne(klein, 5, true, hang3, 0.6, saat ^ 0x23u);
        h += rinnen * (a.hoehe + 0.5 * b.hoehe + 0.24 * c.hoehe);
    }

    // Absaetze nur fleckenweise, sonst sieht der Fels wie eine Treppe aus. An
    // fast senkrechten Waenden kann eine Hoehe je Ort keine Stufen zeigen.
    let baenke = mass.y * fein_weich(0.45, 1.1, steil) * fein_weich(2.4, 1.2, steil) * fein_weich(-0.35, 0.25, welle + 0.4 * unruhe);
    if baenke > 0.0 {
        let lage = hoch + h + 0.9 * welle + 0.35 * unruhe;
        h += baenke * (fein_absatz(lage, 2.7) + 0.55 * fein_weich(1.3, 0.7, steil) * fein_absatz(lage + 0.4, 0.85));
    }

    // Bloecke, Schutt und Steine in drei Groessen, in Gruppen.
    let menge = mass.z * (0.7 + 0.6 * welle);
    if menge > 0.0 {
        h += fein_bloecke(fein_gedreht(zelle, rest, 12), 12, menge * 0.8, saat ^ 0x31u);
        h += fein_bloecke(klein, 5, menge, saat ^ 0x32u);
        h += fein_bloecke(fein_gerade(zelle, rest, 2), 2, menge * 1.2, saat ^ 0x33u);
    }

    if mass.w > 0.0 {
        let fein = fein_rauschen(fein_gerade(zelle, rest, 2), saat ^ 0x41u);
        let feiner = fein_rauschen(fein_gedreht(zelle, rest, 1), saat ^ 0x42u);
        h += mass.w * (unruhe + 0.55 * fein_rauschen(klein, saat ^ 0x43u) + 0.4 * fein + 0.25 * feiner);
    }
    return h;
}

// Um so viele Meter versetzt wird die Bodenart gelesen. Raender zwischen
// zwei Arten bekommen dadurch Zungen und Buchten.
fn fein_versatz(zelle: vec2i, rest: vec2f, saat: u32) -> vec2f {
    let a = fein_gedreht(zelle, rest, 9);
    let b = fein_gerade(zelle, rest, 4);
    return vec2f(
        1.5 * fein_rauschen(a, saat ^ 0x51u) + 0.7 * fein_rauschen(b, saat ^ 0x52u),
        1.5 * fein_rauschen(a, saat ^ 0x53u) + 0.7 * fein_rauschen(b, saat ^ 0x54u),
    );
}

// Waehlt aus vier Zellen die zwei staerksten Bodenarten. `arten` traegt je
// Zelle die erste und zweite Art (unter 16), `mischung` den Anteil der
// zweiten, `gewicht` das lineare Gewicht der Zelle, zusammen 1.
fn fein_boden(
    arten: array<vec2u, 4>,
    mischung: vec4f,
    gewicht: vec4f,
    zelle: vec2i,
    rest: vec2f,
    saat: u32,
) -> FeinBoden {
    var liste = arten;
    var anteil = array<f32, 16>();
    for (var i = 0u; i < 4u; i++) {
        anteil[liste[i].x & 15u] += gewicht[i] * (1.0 - mischung[i]);
        anteil[liste[i].y & 15u] += gewicht[i] * mischung[i];
    }
    let a = fein_gedreht(zelle, rest, 6);
    let b = fein_gerade(zelle, rest, 2);
    var erste = 0u;
    var zweite = 0u;
    var stark = -1.0;
    var schwach = -1.0;
    for (var i = 0u; i < 16u; i++) {
        if anteil[i] <= 0.0 {
            continue;
        }
        let w = anteil[i] + min(anteil[i], 0.5) * (0.8 * fein_rauschen(a, saat ^ (0x61u + i)) + 0.5 * fein_rauschen(b, saat ^ (0x81u + i)));
        if w > stark {
            zweite = erste;
            schwach = stark;
            erste = i;
            stark = w;
        } else if w > schwach {
            zweite = i;
            schwach = w;
        }
    }
    if schwach < 0.0 {
        return FeinBoden(erste, erste, 0.0);
    }
    let breit = select(0.16, 0.5, erste < 3u || zweite < 3u);
    return FeinBoden(erste, zweite, 0.5 * fein_weich(breit, 0.0, stark - schwach));
}
