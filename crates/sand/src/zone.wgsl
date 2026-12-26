// Gemeinsame Regeln fuer Strandzonen, Masse und Relief. Setzt gemeinsam.wgsl voraus.

// Koerper mit groesserer Huellkugel, in m, sind gefaellte Staemme. Hier wird mit Kugeln
// um die Mitte gerechnet, ein Stamm von 20 m weckte alles weit herum. Er drueckt darum
// vorerst nichts ein.
const LANGER_KOERPER = 2.0;

const RUHE_GRUNDWASSER = 0.05;
// Unter Laub bleibt Erde das Jahr ueber feucht. Porenfuellung, geschaetzt.
const ERDFEUCHTE = 0.45;
// Dieselbe aus der Dauerfeuchte des Waldbodens, auch in grob.rs.
fn erdfeuchte(dauer: f32) -> f32 { return 0.08 + 0.90 * dauer; }
// Wasser, das die oberen 50 mm Sand aufnehmen, in Mikrometern (Porenraum 42 %).
const PORENRAUM = 21000.0;
// Groesste Setzung durch Verdichten in m: von Kornanteil 0,58 auf 0,64.
const SETZUNG = 0.0047;

const HOEHE_WIND = 0.0082;
const HOEHE_WELLE = 0.0095;
const HOEHE_MULDEN = 0.020;

// Gradientenrauschen in der Ebene: xy Ableitung, z Wert in etwa -1..1.
fn rausch2(p: vec2f, s: u32) -> vec3f {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let c = vec2i(i);
    let a = zufall3(vec3i(c, i32(s))).xy * 2.0 - 1.0;
    let b = zufall3(vec3i(c + vec2i(1, 0), i32(s))).xy * 2.0 - 1.0;
    let d = zufall3(vec3i(c + vec2i(0, 1), i32(s))).xy * 2.0 - 1.0;
    let e = zufall3(vec3i(c + vec2i(1, 1), i32(s))).xy * 2.0 - 1.0;
    let wa = dot(a, f); let wb = dot(b, f - vec2f(1.0, 0.0));
    let wd = dot(d, f - vec2f(0.0, 1.0)); let we = dot(e, f - 1.0);
    let g = mix(mix(a, b, u.x), mix(d, e, u.x), u.y);
    let ab = vec2f(mix(wb - wa, we - wd, u.y), mix(wd - wa, we - wb, u.x));
    return vec3f(g + du * ab, mix(mix(wa, wb, u.x), mix(wd, we, u.x), u.y)) * 1.4;
}

// Porenfeuchte im Gleichgewicht: gesaettigt am Grundwasser, darueber der
// Kapillarsaum, oben ein trockener Rest.
// `erde` ist der Anteil Erde statt Sand und deren Feuchte ohne Regen, siehe grob.rs.
fn ruhefeuchte(y: f32, xz: vec2f, erde: vec2f) -> f32 {
    // Zungen vergangener Auflaeufe geben dem Rand grosse Boegen.
    let n = rausch2(xz / 3.1, 5u).z * 0.050 + rausch2(xz / 0.8, 6u).z * 0.014;
    let h = y + n - RUHE_GRUNDWASSER;
    // Der Saum stuft sich vom Grundwasser bis zum trockenen Sand in einem Zug ab.
    let sand = clamp(1.0 - smoothstep(0.02, 0.12, h) * 0.40 - smoothstep(0.08, 0.20, h) * 0.30 - smoothstep(0.17, 0.30, h) * 0.27, 0.03, 1.0);
    return mix(sand, max(sand, erde.y), erde.x);
}

// Feuchte zu Beginn: Fruehere Auflaeufe haben den Saum schon benetzt. Danach
// trocknet er wie jede andere Stelle.
fn startfeuchte(y: f32, xz: vec2f, erde: vec2f) -> f32 {
    let n = rausch2(xz / 3.1, 5u).z * 0.050 + rausch2(xz / 0.8, 6u).z * 0.014;
    return max(ruhefeuchte(y, xz, erde), 0.58 * (1.0 - smoothstep(0.36, 0.52, y + n)));
}

// Wie weit neben dem gerechneten Meer noch die Naesse seiner Auflaeufe liegt, 0 bis 1. `rand`
// nennt kleinstes x und z, groesstes x und z dessen, was gerade gerechnet wird, `genetzt`, wie
// weit es den Strand schon genetzt hat, siehe `meer_genetzt` in felder.wgsl. Wo keine Wellen hinkommen, bleibt es bei 0.
const SAUMWEITE = 16.0;
fn auflaufsaum(xz: vec2f, genetzt: f32, rand: vec4f) -> f32 {
    let d = min(xz - rand.xy, rand.zw - xz);
    return genetzt * smoothstep(-SAUMWEITE, 0.0, min(d.x, d.y));
}
// Feuchte, wo der Bereich eben erst hinkommt und wo nur das Fernbild steht. Beide muessen
// dasselbe zeigen, sonst liegt zwischen ihnen eine Kante im Strand.
fn randfeuchte(y: f32, xz: vec2f, erde: vec2f, saum: f32) -> f32 {
    return mix(ruhefeuchte(y, xz, erde), startfeuchte(y, xz, erde), saum);
}

// Unter dem Grundwasser steht jede Mulde von selbst voll. Ein Film von 5 mm
// genuegt, darunter sieht man die Tiefe nicht mehr.
fn grundwasserfilm(y: f32) -> f32 { return clamp(RUHE_GRUNDWASSER - y, 0.0, 0.005); }

// Wie stark der Wind den trockenen Sand ausblaest, etwa -1..1, in langen Zuegen in
// Windrichtung. Wo er viel holt, bleibt grobes, dunkleres Korn mit hohen Rippeln,
// wo er ablegt, liegt feiner, heller Sand fast glatt. `bueschel` ist `feld_duenen.y`.
fn ausgeblasen(xz: vec2f, bueschel: f32) -> f32 {
    let l = vec2f(dot(xz, WIND_RICHTUNG), dot(xz, vec2f(-WIND_RICHTUNG.y, WIND_RICHTUNG.x)));
    let frei = rausch2(l / vec2f(17.0, 6.5), 88u).z + 0.22 * rausch2(l / vec2f(6.5, 2.9), 89u).z;
    return mix(frei, select(-0.35, 0.7, bueschel > 0.0), abs(bueschel));
}

// Deckkraft der Reliefs zu Beginn: Windrippeln, Wellenrippeln, Spuren, Grus.
fn ruhezone(y: f32, xz: vec2f, bueschel: f32, erde: f32) -> vec4f {
    let gross = rausch2(xz / 7.3, 1u).z;
    let mittel = rausch2(xz / 1.7, 2u).z;
    // Wo Auflaeufe regelmaessig hinkommen, ist der Sand glatt gespuelt.
    // Unmittelbar vor einem Bueschel fegt der Wind die Rippeln flacher.
    let wind = smoothstep(0.44, 0.62, y + 0.07 * mittel + 0.05 * gross) * mix(0.62, 1.0, smoothstep(-0.8, 0.10, ausgeblasen(xz, bueschel)))
        * (1.0 - 0.45 * max(bueschel, 0.0));
    let welle = (1.0 - smoothstep(-0.26, -0.10, y + 0.05 * mittel)) * mix(0.55, 1.0, smoothstep(-0.4, 0.3, gross));
    // Zwei Hochwasserstaende haben je eine Linie aus Grus und Treibgut hinterlassen.
    let lauf = 0.035 * gross + 0.018 * mittel + 0.008 * rausch2(xz / 0.4, 3u).z;
    let linie = exp(-pow((y - 0.36 + lauf) / 0.016, 2.0)) + 0.8 * exp(-pow((y - 0.62 - lauf) / 0.022, 2.0));
    let luecken = smoothstep(-0.35, 0.35, rausch2(xz / 0.9, 4u).z + 0.4 * gross);
    // Erde weht nicht zu Rippeln und traegt keinen Grus.
    return vec4f(wind, welle, 0.0, clamp(0.06 + 0.9 * linie * luecken, 0.0, 1.0)) * (1.0 - erde);
}

// Abfluss eines freien Films in m/s: dicke laufen schnell ab, duenne kriechen.
fn film_abfluss(film: f32) -> f32 { return film * film * 900.0 + film * 0.10 + 6e-6; }

fn muldenkraft(y: f32) -> f32 { return smoothstep(0.50, 1.15, y); }

// --- Lage im wandernden Bereich, siehe docs/Schnittstellen.md
//
// Gerechnet wird in Zellen ab der Ecke des Bereichs, 0 bis n - 1. So liegt die Grenze des
// Felds immer am Rand des Bereichs, und ueber sie fliesst nichts. Erst der Zugriff auf
// Puffer und Texturen nimmt den Platz.
fn weltzelle(l: vec2i, n: i32, ecke: vec2i) -> vec2i { return l + (ecke - MITTIG) * (n / 16); }
fn platz_von(l: vec2i, n: i32, ecke: vec2i) -> vec2i { return weltzelle(l, n, ecke) & vec2i(n - 1); }
fn ab_ecke(platz: vec2i, n: i32, ecke: vec2i) -> vec2i { return (platz - (ecke - MITTIG) * (n / 16)) & vec2i(n - 1); }
// Fuer Filter, die umlaufen. Am Rand gilt die letzte Zelle, sonst mischte sich dort die
// Zelle von der anderen Seite des Bereichs ein. `n` Zellen je Kante hat das gelesene Feld.
fn feld_uv_fest(xz: vec2f, n: f32, ecke: vec2i) -> vec2f {
    let mitte = vec2f(ecke - MITTIG) * UMZUG;
    let weit = vec2f(GEBIET * (0.5 - 0.5 / n));
    return feld_uv(clamp(xz, mitte - weit, mitte + weit));
}
// Dasselbe aus dem Anteil 0 bis 1 ab der Ecke.
fn platz_uv(ab: vec2f, n: f32, ecke: vec2i) -> vec2f {
    return fract(clamp(ab, vec2f(0.5 / n), vec2f(1.0 - 0.5 / n)) + vec2f(ecke - MITTIG) / 16.0);
}

// Liste wacher Kacheln, in Zeilen zu `LISTENZEILE`. 0 heisst leer, das kommt nur in der
// letzten Zeile vor.
const LISTENZEILE = 32768u;
fn listenplatz(gruppe: vec3u) -> u32 { return gruppe.y * LISTENZEILE + gruppe.x; }
fn kachel_packen(k: vec2u) -> u32 { return (k.x | (k.y << 16u)) + 1u; }
fn kachel_lesen(e: u32) -> vec2u { return vec2u((e - 1u) & 0xffffu, (e - 1u) >> 16u); }

// Zelle eines Feldes aus Weltkoordinaten.
fn grob_zelle(xz: vec2f) -> vec2f { return feld_uv(xz) * 2048.0 - 0.5; }

fn b_spline(t: f32) -> vec4f {
    let a = 1.0 - t;
    return vec4f(a * a * a, 3.0 * t * t * t - 6.0 * t * t + 4.0, 3.0 * a * a * a - 6.0 * a * a + 4.0, t * t * t) / 6.0;
}
fn b_spline_ab(t: f32) -> vec4f {
    let a = 1.0 - t;
    return vec4f(-a * a, 3.0 * t * t - 4.0 * t, -3.0 * a * a + 4.0 * a, t * t) * 0.5;
}

// Umgegrabene Erde je grober Zelle: tiefste Grabung unter der unberuehrten
// Oberflaeche in m, Anteil Humus der Schuettung und deren Dicke in m. `gestochen` heisst,
// dass dort nicht nur Fuesse die Oberflaeche gesenkt haben.
struct Misch { tief: f32, humus: f32, dick: f32, gestochen: bool }
fn misch_lesen(u: u32) -> Misch {
    return Misch(unpack2x16float(u).x, f32((u >> 16u) & 31u) / 31.0, f32(u >> 22u) * 0.001, (u & 0x200000u) != 0u);
}
fn misch_packen(m: Misch) -> u32 {
    return (pack2x16float(vec2f(m.tief, 0.0)) & 0xffffu) | (u32(clamp(m.humus, 0.0, 1.0) * 31.0 + 0.5) << 16u) | select(0u, 0x200000u, m.gestochen)
        | (u32(clamp(m.dick * 1000.0, 0.0, 1023.0)) << 22u);
}
// Ueber diese Tiefe klingt der Humus ab, in m. `humus` ist sein Anteil ganz oben.
fn humus_dick(humus: f32) -> f32 { return 0.04 + 0.14 * humus; }
