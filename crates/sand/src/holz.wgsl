// Brett und Stock im Bild. Die Lage kommt aus dem Nahfeld, einmal je Bild samt der
// vorigen fuer die Bewegungsvektoren. Setzt gemeinsam.wgsl, felder.wgsl und
// zone.wgsl voraus.

struct Direkt { stufe: u32 }
var<immediate> direkt: Direkt;

// Anfang von `Zustand` in nah_bindung.wgsl.
struct Zustand {
    kopf: array<vec4u, 1>,
    vorn: array<vec4f, 9>,
    brett_ort: vec4f,
    brett_lage: vec4f,
    brett_weg: vec4f,
    brett_stein: vec4f,
    stock_ort: vec4f,
    stock_alt: vec4f,
    stock_weg: vec4f,
    stock_vor: vec4f,
}
// Brett: Ort und halbe Laenge, Richtung quer, Neigung laengs und quer, Naesse.
// Stock: Spitze und halbe Dicke, Richtung zur Hand.
struct Lage { brett: vec4f, brett_lage: vec4f, stock: vec4f, stock_achse: vec4f }

@group(2) @binding(0) var<storage, read_write> lagen: array<Lage, 2>;
@group(2) @binding(1) var<storage, read> zustand: Zustand;
@group(2) @binding(0) var<storage, read> zeigen: array<Lage, 2>;

const STOCKLANG = 1.55;

@compute @workgroup_size(1) fn stellen() {
    let alt = lagen[0];
    var neu: Lage;
    neu.brett = zustand.brett_ort;
    neu.brett_lage = vec4f(zustand.brett_lage.xy, zustand.brett_lage.z + zustand.brett_stein.w, zustand.brett_lage.w);
    let s = zustand.stock_ort;
    neu.stock = vec4f(s.xyz, select(0.0, clamp(1.15 * s.w, 0.007, 0.038), s.w > 0.0));
    // Die Hand haelt den Stock rechts unter dem Auge. In Bewegung eilt sie voraus
    // und die Spitze schleift nach.
    let auge = bild.auge_zeit.xyz;
    let vor = normalize(vec3f(s.x - auge.x, 0.0, s.z - auge.z) + vec3f(0.0, 0.0, 1e-5));
    let v = zustand.stock_weg.xy;
    let zug = v * min(0.10, 0.22 / max(length(v), 1e-3));
    let hand = auge + vor * 0.10 + vec3f(-vor.z, 0.0, vor.x) * 0.34 - vec3f(0.0, 0.55, 0.0) + vec3f(zug.x, 0.0, zug.y);
    var achse = normalize(hand - s.xyz);
    if alt.stock.w > 0.0 { achse = normalize(mix(alt.stock_achse.xyz, achse, 1.0 - exp(-22.0 * min(bild.sonne_dt.w, 0.05)))); }
    neu.stock_achse = vec4f(achse, zustand.brett_weg.z);
    var vorher = alt;
    if alt.brett.w <= 0.0 || distance(alt.brett.xyz, neu.brett.xyz) > 0.6 { vorher.brett = neu.brett; vorher.brett_lage = neu.brett_lage; }
    if alt.stock.w <= 0.0 || distance(alt.stock.xyz, neu.stock.xyz) > 0.9 { vorher.stock = neu.stock; vorher.stock_achse = neu.stock_achse; }
    lagen[1] = vorher;
    lagen[0] = neu;
}

struct Punkt { ort: vec3f, normale: vec3f }

// --- Brett --------------------------------------------------------------------

const BL = 48u;
const BQ = 10u;
const HALB_DICK = 0.010;
const HALB_BREIT = 0.060;

// Gleichmaessig verteilt, an beiden Enden dichter, damit die Rundung aufgeht.
fn rand_dicht(k: u32, n: u32, halb: f32) -> f32 {
    let r = min(0.008, 0.5 * halb);
    if k <= 3u { return -halb + r * f32(k) / 3.0; }
    if k >= n - 3u { return halb - r * f32(n - k) / 3.0; }
    return mix(-halb + r, halb - r, f32(k - 3u) / f32(n - 6u));
}

// Ein Quader mit abgenutzten Kanten: ungleich rund, an den Ecken am meisten.
// Unterkante bei y 0.
fn brett_form(i: u32, halb: f32) -> Punkt {
    let h = vec3f(halb, HALB_DICK, HALB_BREIT);
    let seite = i / (BL * BQ * 6u);
    let rest = i % (BL * BQ * 6u);
    let zelle = rest / 6u;
    let o = array<vec2u, 6>(vec2u(0u, 0u), vec2u(1u, 0u), vec2u(0u, 1u), vec2u(0u, 1u), vec2u(1u, 0u), vec2u(1u, 1u))[rest % 6u];
    let k = vec2u(zelle % BL, zelle / BL) + o;
    let achse = seite / 2u;
    let sinn = select(-1.0, 1.0, (seite & 1u) == 1u);
    var p: vec3f;
    if achse == 0u { p = vec3f(rand_dicht(k.x, BL, h.x), sinn * h.y, rand_dicht(k.y, BQ, h.z)); }
    else if achse == 1u { p = vec3f(rand_dicht(k.x, BL, h.x), rand_dicht(k.y, BQ, h.y), sinn * h.z); }
    else { p = vec3f(sinn * h.x, rand_dicht(k.y, BQ, h.y), rand_dicht(k.x, BL, h.z)); }
    let ecke = smoothstep(0.75, 1.0, abs(p.x) / h.x);
    let r = clamp(0.0030 + 0.0022 * rausch2(vec2f(p.x / 0.045, sign(p.z) * 3.0 + sign(p.y)), 91u).z + 0.0030 * ecke, 0.0015, 0.0075);
    let kern = clamp(p, -(h - r), h - r);
    let weg = p - kern;
    var n = vec3f(0.0);
    if achse == 0u { n.y = sinn; } else if achse == 1u { n.z = sinn; } else { n.x = sinn; }
    if length(weg) > 1e-6 { n = normalize(weg); }
    // Leicht verzogen, wie Holz, das oft nass war.
    let q = kern + n * r;
    return Punkt(q + vec3f(0.0, HALB_DICK + 0.0012 * cos(q.x * 5.0), 0.0), n);
}

fn brett_welt(p: vec3f, l: Lage) -> vec3f {
    let v = l.brett_lage.xy;
    let laengs = normalize(vec3f(-v.y, l.brett_lage.z, v.x));
    let quer = normalize(vec3f(v.x, l.brett_lage.w, v.y));
    let hoch = normalize(cross(quer, laengs)) * select(-1.0, 1.0, cross(quer, laengs).y > 0.0);
    return laengs * p.x + hoch * p.y + quer * p.z;
}

struct HolzAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    @location(1) vorher: vec3f,
    @location(2) normale: vec3f,
    // Ort im Holz, x laengs der Faser.
    @location(3) holz: vec3f,
    @location(4) @interpolate(flat) art: vec2f,
}

@vertex fn brett_ecken(@builtin(vertex_index) i: u32) -> HolzAus {
    var o: HolzAus;
    let l = zeigen[0];
    if l.brett.w <= 0.0 { o.pos = vec4f(0.0, 0.0, -1.0, 1.0); return o; }
    let p = brett_form(i, l.brett.w);
    o.ort = l.brett.xyz + brett_welt(p.ort, l);
    o.vorher = zeigen[1].brett.xyz + brett_welt(p.ort, zeigen[1]);
    o.normale = brett_welt(p.normale, l);
    o.holz = p.ort;
    o.art = vec2f(0.0, l.stock_achse.w);
    o.pos = bild.proj_sicht * vec4f(o.ort, 1.0);
    return o;
}
@vertex fn brett_schatten(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let l = zeigen[0];
    if l.brett.w <= 0.0 { return vec4f(0.0, 0.0, -1.0, 1.0); }
    return bild.schatten[direkt.stufe] * vec4f(l.brett.xyz + brett_welt(brett_form(i, l.brett.w).ort, l), 1.0);
}

// --- Stock ----------------------------------------------------------------------

const SL = 64u;
const SR = 12u;

// Mittellinie: krumm, mit einem Knick. An der Spitze genau auf der Achse.
fn stock_mitte(t: f32) -> vec2f {
    return vec2f(0.030 * sin(t * 3.4) + 0.012 * sin(t * 9.1 + 0.6) - 0.012 * sin(0.6),
        0.022 * sin(t * 2.3) * t + 0.016 * smoothstep(0.55, 0.62, t));
}
fn stock_dicke(t: f32, w: f32, r: f32) -> f32 {
    let spitz = mix(0.42, 1.0, smoothstep(0.0, 0.06, t));
    let ast = 0.45 * exp(-pow((t - 0.36) / 0.012, 2.0)) * max(cos(w - 1.0), 0.0) + 0.5 * exp(-pow((t - 0.71) / 0.014, 2.0)) * max(cos(w - 3.6), 0.0);
    let ende = sqrt(clamp((1.0 - t) / 0.008, 0.0, 1.0));
    return r * spitz * (1.0 + 0.30 * t + 0.10 * rausch2(vec2f(t * 14.0, cos(w) * 1.3), 92u).z + 0.06 * sin(w * 2.0 + t * 7.0) + ast) * ende;
}
fn stock_ort(t: f32, w: f32, r: f32, a: vec3f) -> vec3f {
    let x = normalize(cross(a, vec3f(0.0, 1.0, 0.01)));
    let y = cross(x, a);
    let m = stock_mitte(t);
    let d = stock_dicke(t, w, r);
    return a * t * STOCKLANG + x * (m.x + d * cos(w)) + y * (m.y + d * sin(w));
}
fn stock_teil(i: u32) -> vec2f {
    let o = array<vec2u, 6>(vec2u(0u, 0u), vec2u(1u, 0u), vec2u(0u, 1u), vec2u(0u, 1u), vec2u(1u, 0u), vec2u(1u, 1u))[i % 6u];
    let z = i / 6u;
    let k = f32(z / SR + o.x) / f32(SL);
    // Unten und oben enger, dort biegt sich der Umriss am staerksten.
    let t = mix(k, smoothstep(0.0, 1.0, k), 0.8);
    return vec2f(t, f32((z % SR + o.y) % SR) / f32(SR) * 2.0 * PI);
}
@vertex fn stock_ecken(@builtin(vertex_index) i: u32) -> HolzAus {
    var o: HolzAus;
    let l = zeigen[0];
    if l.stock.w <= 0.0 { o.pos = vec4f(0.0, 0.0, -1.0, 1.0); return o; }
    let e = stock_teil(i);
    let a = l.stock_achse.xyz;
    let p = stock_ort(e.x, e.y, l.stock.w, a);
    o.ort = l.stock.xyz + p;
    o.vorher = zeigen[1].stock.xyz + stock_ort(e.x, e.y, zeigen[1].stock.w, zeigen[1].stock_achse.xyz);
    let laengs = stock_ort(min(e.x + 0.004, 0.999), e.y, l.stock.w, a) - stock_ort(max(e.x - 0.004, 0.0), e.y, l.stock.w, a);
    let rund = stock_ort(e.x, e.y + 0.1, l.stock.w, a) - stock_ort(e.x, e.y - 0.1, l.stock.w, a);
    o.normale = normalize(cross(rund, laengs) + a * select(0.0, 1e-4, e.x > 0.99));
    let m = stock_mitte(e.x);
    let d = stock_dicke(e.x, e.y, l.stock.w);
    o.holz = vec3f(e.x * STOCKLANG, d * cos(e.y), d * sin(e.y));
    o.art = vec2f(1.0, 0.0);
    o.pos = bild.proj_sicht * vec4f(o.ort, 1.0);
    return o;
}
@vertex fn stock_schatten(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let l = zeigen[0];
    if l.stock.w <= 0.0 { return vec4f(0.0, 0.0, -1.0, 1.0); }
    let e = stock_teil(i);
    return bild.schatten[direkt.stufe] * vec4f(l.stock.xyz + stock_ort(e.x, e.y, l.stock.w, l.stock_achse.xyz), 1.0);
}

// --- Holz -----------------------------------------------------------------------

// Verwittertes Treibholz. Die Jahrringe liegen als Roehren im Koerper, darum
// passen Flaechen, Kanten und Hirnholz von selbst zusammen.
@fragment fn holz_farbe(e: HolzAus) -> BildAus {
    let stock = e.art.x > 0.5;
    let p = e.holz;
    let breit = max(length(fwidth(p)), 1e-5);
    let schlaengeln = 0.006 * rausch2(vec2f(p.x / 0.17, p.z / 0.09), 93u).z;
    // Zwei Aeste druecken die Ringe zur Seite.
    var ast = 0.0;
    var schub = 0.0;
    for (var k = 0; k < 2; k++) {
        let c = select(vec2f(0.13, -0.022), vec2f(-0.19, 0.030), k == 1);
        let d = length((p.xz - c) / vec2f(1.7, 1.0));
        schub += 0.010 * exp(-d * d / 0.0004) * sign(p.z - c.y);
        ast = max(ast, 1.0 - smoothstep(0.004, 0.008, d));
    }
    if stock { ast = 0.0; schub = 0.0; }
    let mitte = select(vec2f(-0.045, 0.012), vec2f(0.002, 0.001), stock);
    let ringweite = select(0.0046, 0.0021, stock);
    let ring = length(vec2f(p.y, p.z + schlaengeln + schub) - mitte) / ringweite;
    let f = fract(ring);
    // Fruehholz hell, Spaetholz dunkel mit scharfer Kante nach aussen.
    let spaet = smoothstep(0.35, 0.88, f) * (1.0 - smoothstep(0.93, 1.0, f));
    let ringe = mix(0.38, spaet, 1.0 - smoothstep(0.3, 1.0, breit / ringweite));
    let faser = rausch2(vec2f(p.x / 0.035, (p.z * 1.7 + p.y) / 0.0011), 94u);
    let fein = 1.0 - smoothstep(0.0006, 0.0025, breit);
    let fleck = rausch2(vec2f(p.x / 0.11, p.z / 0.035 + p.y / 0.02), 95u).z;
    var farbe = mix(vec3f(0.34, 0.215, 0.115), vec3f(0.150, 0.080, 0.038), ringe * 0.85);
    // Breite Maserung, die auch aus Augenhoehe zu lesen ist.
    let winkel = select(p.z / 0.007, atan2(p.z, p.y) * 1.6, stock);
    let maser = rausch2(vec2f(p.x / select(0.24, 0.13, stock), winkel + 3.0 * schlaengeln / 0.006), 98u).z
        + 0.6 * rausch2(vec2f(p.x / 0.07, winkel * 2.3 + 5.0), 99u).z;
    farbe *= exp(0.75 * maser - 0.05);
    // Sonne und Salz bleichen grau aus.
    let grau = clamp((select(0.16, 0.42, stock)) + 0.5 * fleck, 0.0, 0.8);
    farbe = mix(farbe, vec3f(dot(farbe, vec3f(0.3, 0.55, 0.15))) * vec3f(1.12, 1.06, 0.97), grau);
    farbe *= 1.0 + 0.30 * faser.z * fein;
    farbe = mix(farbe, vec3f(0.105, 0.062, 0.036), 0.8 * ast);
    if stock {
        // Reste der Rinde.
        let rinde = smoothstep(0.10, 0.28, rausch2(vec2f(p.x / 0.16, atan2(p.z, p.y) * 0.8), 90u).z + 0.12);
        farbe = mix(farbe, vec3f(0.085, 0.060, 0.042) * (1.0 + 0.5 * faser.z), 0.8 * rinde);
    }
    // Trocknungsrisse laufen mit der Faser.
    let riss = 1.0 - smoothstep(0.012, 0.05, abs(rausch2(vec2f(p.x / 0.12, (p.z + p.y * 1.3 + schlaengeln) / 0.011), 96u).z));
    let rissig = riss * smoothstep(0.10, 0.35, rausch2(vec2f(p.x / 0.09, p.z / 0.03), 97u).z + 0.1) * fein;
    farbe *= 1.0 - 0.65 * rissig;
    var n = normalize(e.normale);
    if dot(n, bild.auge_zeit.xyz - e.ort) < 0.0 { n = -n; }
    // Kanten sind blank gescheuert.
    let kante = select(smoothstep(0.75, 0.55, max(abs(n.y), max(abs(dot(n, normalize(vec3f(zeigen[0].brett_lage.x, 0.0, zeigen[0].brett_lage.y)))), 0.0))), 0.0, stock);
    farbe *= 1.0 + 0.22 * kante;
    // Nasses Holz dunkelt, unten haftet feuchter Sand.
    var nass = e.art.y;
    var sand = 0.0;
    let korn = zufall3(vec3i(floor(p * 1400.0))).x;
    if stock {
        nass = 0.5 * (1.0 - smoothstep(0.03, 0.09, p.x));
        sand = (1.0 - smoothstep(0.015, 0.060, p.x)) * 0.75;
    } else {
        sand = (1.0 - smoothstep(0.002, 0.009, p.y)) * 0.8;
    }
    farbe *= mix(1.0, 0.52, nass);
    let belag = smoothstep(1.0 - sand, 1.12 - sand, korn + 0.25 * fleck) * step(0.01, sand);
    farbe = mix(farbe, vec3f(0.47, 0.37, 0.25) * (0.6 + 0.7 * korn) * mix(1.0, 0.55, nass), belag);
    // Die Fasern stehen leicht vor, quer dazu bricht das Licht.
    let quer = normalize(cross(n, normalize(dpdx(e.ort) + dpdy(e.ort) * 0.37)));
    n = normalize(n + quer * (faser.y * 0.10 + (korn - 0.5) * 0.5 * belag) * fein);
    let rauh = mix(mix(0.78, 0.42, nass), 0.9, belag);
    let offen = mix(0.62, 1.0, smoothstep(0.0, 0.03, e.ort.y - boden_hoehe(e.ort.xz)));
    return BildAus(vec4f(farbe, offen), okta_packen(n), vec4f(rauh, 0.25 * nass, 0.0, 3.0 / 255.0), bewegung_von(e.ort, e.vorher));
}
