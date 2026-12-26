// Gemeinsame Bausteine aller Shader. Gruppe 0 gehoert den Bilddaten.

struct Bild {
    proj_sicht: mat4x4f,
    proj_sicht_invers: mat4x4f,
    proj_sicht_ruhig: mat4x4f,
    proj_sicht_vorher: mat4x4f,
    // Sieben Stufen der Sonne, dahinter die Auswahl um ein Feuer, siehe `FEUERSICHT` in bild.rs.
    schatten: array<mat4x4f, 8>,
    auge_zeit: vec4f,
    sonne_dt: vec4f,
    aufloesung: vec4f,
    versatz_nr_schnitt: vec4f,
    // x: ein Bit je Stufe, die in diesem Bild neu entsteht, y: Stufen, ueber deren
    // Ruhendes in diesem Bild Bewegtes kommt.
    schatten_faellig: vec4u,
    // Mittlerer Wind xz in 10 m Hoehe und Weg der Boeen, siehe wind.wgsl.
    wind: vec4f,
    // Regen in mm/h, mittlerer Tropfendurchmesser in mm.
    regen: vec4f,
    // Naesse durch Regen je Klasse, siehe regen.wgsl.
    nass: array<vec4f, 9>,
    // x: wie trocken Pflanzen und Holz sind, 0 nass, 0,5 gewoehnlich, 1 Duerre.
    // y: Regen seit Beginn in mm, z: Wasser im obersten Millimeter in mm.
    // w: Feinstoff im gemalten Bach in kg/m3.
    boden: vec4f,
    // Von der Welt in `regenkarte`, ganz 0 ohne Karte.
    in_regenkarte: mat4x4f,
    // Fenster der Pfuetzen: Ecke xy, Kante in m, wie voll sie stehen.
    pfuetzen: vec4f,
    // Wie vollgesogen die Rinde von totem Holz ist: gesund im Schatten und in der Sonne,
    // dann morsch ebenso.
    holz: vec4f,
    // Wasser im Moos: xy im Schatten und in der Sonne, 0,55 im gewoehnlichen Wetter.
    // z: wie voll hohle Struenke mit Regen stehen.
    moos: vec4f,
    // xy Ecke des gerechneten Bereichs in Umzugsschritten, siehe bereich.rs.
    bereich: vec4i,
    // Umgebung in der Mitte des Bereichs: Schwere xyz in m/s2, w Dichte der Luft in kg/m3.
    // Beides darf 0 sein.
    schwere_luft: vec4f,
    // x Hoehe des ruhenden Meers in m, y 1, wo es eines gibt, sonst 0. z halber Tidenhub,
    // w Hoehe der Duenung auf offener See, beides in m.
    meer: vec4f,
    // xy Wind am Auge in m/s, der den Regen mitnimmt, mit Land und Wald, ohne Boeen.
    regenwind: vec4f,
}
@group(0) @binding(0) var<uniform> bild: Bild;
// Tiefe der ersten Flaeche aus Sicht des Regens, siehe regen.wgsl.
@group(0) @binding(1) var tiefe_im_regen: texture_depth_2d;
// x Tiefe einer Senke bis zum Ueberlauf, y ihre groesste Tiefe, siehe szene::pfuetzen.
@group(0) @binding(2) var senken: texture_2d<f32>;

const FEUERSICHT = 7u;
const FEUERWEITE = 20.0;
fn stufe_faellig(i: u32) -> bool { return ((bild.schatten_faellig.x >> i) & 1u) == 1u; }
fn bewegt_faellig(i: u32) -> bool { return ((bild.schatten_faellig.y >> i) & 1u) == 1u; }

// Duerre von 0 im gewoehnlichen Wetter bis 1.
fn duerre() -> f32 { return clamp(2.0 * bild.boden.x - 1.0, 0.0, 1.0); }
// Wie frisch Gras und Kraut stehen: 1 nach Wochen voller Regen, 0,6 im gewoehnlichen Wetter,
// 0 kurz vor der Duerre.
fn frische() -> f32 { return clamp(1.25 - 1.30 * bild.boden.x, 0.0, 1.0); }
// Gruenes wird strohbraun, jedes Blatt zu seiner Zeit: `los` 0 zuerst, 1 zuletzt. Was
// nicht gruen ist, bleibt. Im gewoehnlichen Wetter genau die Farbe von vorher. `zaeh` ist
// die Duerre, bis zu der eine Pflanze gruen bleibt: Kraut 0, Baeume rund 0,5.
fn verdorrt(a: vec3f, los: f32, zaeh: f32) -> vec3f {
    let d = (duerre() - zaeh) / (1.0 - zaeh);
    if d <= 0.0 { return a; }
    let gruen = smoothstep(0.02, 0.25, (a.g - a.r) / max(a.g, 1e-3));
    let hell = dot(a, vec3f(0.3, 0.6, 0.1));
    return mix(a, hell * vec3f(1.50, 1.03, 0.45), 0.85 * gruen * smoothstep(0.9 * los, 0.9 * los + 0.5, (1.15 - 0.6 * zaeh) * d));
}

const PI = 3.14159265358979;
const FERNE = 1024.0;

// --- Felder ---------------------------------------------------------------

// Der gerechnete Bereich folgt dem Spieler. Eine Weltzelle liegt immer am selben Platz,
// darum braucht `feld_uv` die Ecke nicht. Es liegt immer in 0 bis 1.
fn feld_uv(xz: vec2f) -> vec2f { return fract(xz / GEBIET + 0.5); }
// Platz der Weltzelle in einem Feld mit `n` Zellen je Kante. Ueber `feld_uv` ginge es knapp
// daneben: `fract` rundet dicht unter einer ganzen Zahl auf 1.
fn feld_platz(xz: vec2f, n: u32) -> vec2i {
    return vec2i(floor((xz / GEBIET + 0.5) * f32(n))) & vec2i(i32(n) - 1);
}
fn feld_ort(platz: vec2u, n: u32) -> vec2f { return ort_im_bereich(platz, n, bild.bereich.xy); }
fn im_gebiet(xz: vec2f) -> bool { return im_bereich(xz, bild.bereich.xy); }

// Schubspannung am Grund in Pa, `rauheit` nach Manning in s/m^(1/3), Tiefe in m, Tempo in
// m/s. Ein Film unter 1 mm schiebt nichts. Auf der Boeschung eines Damms, der gerade
// ueberlaeuft, stehen nur etwa 3 mm, und dort beginnt die Bresche.
fn sohlschub(tiefe: f32, tempo: f32, rauheit: f32, schwere: f32) -> f32 {
    if tiefe < 0.001 { return 0.0; }
    return 1000.0 * schwere * rauheit * rauheit * tempo * tempo / pow(tiefe, 0.33333);
}

// Rechteck mit dem feineren Feld der Duenen.
const DUENEN_ECKE = vec2f(-96.0, 14.0);
const DUENEN = vec2f(192.0, 96.0);
fn duenen_uv(xz: vec2f) -> vec2f { return (xz - DUENEN_ECKE) / DUENEN; }
// 1 ueber den Duenen, zum Rand des feinen Felds hin 0.
fn duenen_anteil(xz: vec2f) -> f32 {
    let d = min(xz - DUENEN_ECKE, DUENEN_ECKE + DUENEN - xz);
    return smoothstep(0.5, 3.0, min(d.x, d.y));
}

// --- Bildpuffer -----------------------------------------------------------

struct BildAus {
    @location(0) farbe: vec4f,
    @location(1) normale: vec2f,
    @location(2) stoff: vec4f,
    @location(3) bewegung: vec2f,
}

fn okta_packen(n: vec3f) -> vec2f {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    let vz = select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
    return select((1.0 - abs(p.yx)) * vz, p, n.z >= 0.0);
}
fn okta_lesen(e: vec2f) -> vec3f {
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n = vec3f(n.xy - select(vec2f(-t), vec2f(t), n.xy >= vec2f(0.0)), n.z);
    return normalize(n);
}

// Weltort aus Bildkoordinate (0..1, oben links) und gespeicherter Tiefe.
fn welt_aus_tiefe(uv: vec2f, tiefe: f32) -> vec3f {
    let h = bild.proj_sicht_invers * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, tiefe, 1.0);
    return h.xyz / h.w;
}

// Bildverschiebung: wohin ein Punkt im Vorbild gehoerte, uv_jetzt - uv_vorher.
fn bewegung_von(jetzt: vec3f, vorher: vec3f) -> vec2f {
    let a = bild.proj_sicht_ruhig * vec4f(jetzt, 1.0);
    let b = bild.proj_sicht_vorher * vec4f(vorher, 1.0);
    return (a.xy / a.w - b.xy / b.w) * vec2f(0.5, -0.5);
}

// --- Zufall und Rauschen --------------------------------------------------

fn streuen(v: vec3u) -> vec3u {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return x;
}
fn zufall3(p: vec3i) -> vec3f { return vec3f(streuen(bitcast<vec3u>(p)) >> vec3u(8u)) / 16777216.0; }

// Gradientenrauschen, xyz Ableitung, w Wert in etwa -1..1.
fn rauschen3(p: vec3f) -> vec4f {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    var w: array<f32, 8>;
    var r: array<vec3f, 8>;
    for (var k = 0; k < 8; k++) {
        let e = vec3i(k & 1, (k >> 1) & 1, (k >> 2) & 1);
        r[k] = zufall3(vec3i(i) + e) * 2.0 - 1.0;
        w[k] = dot(r[k], f - vec3f(e));
    }
    let x00 = mix(w[0], w[1], u.x); let x10 = mix(w[2], w[3], u.x);
    let x01 = mix(w[4], w[5], u.x); let x11 = mix(w[6], w[7], u.x);
    let y0 = mix(x00, x10, u.y); let y1 = mix(x01, x11, u.y);
    let g = mix(mix(mix(r[0], r[1], u.x), mix(r[2], r[3], u.x), u.y),
                mix(mix(r[4], r[5], u.x), mix(r[6], r[7], u.x), u.y), u.z);
    let d = vec3f(
        mix(mix(w[1] - w[0], w[3] - w[2], u.y), mix(w[5] - w[4], w[7] - w[6], u.y), u.z),
        mix(x10 - x00, x11 - x01, u.z),
        y1 - y0);
    return vec4f(g + du * d, mix(y0, y1, u.z));
}

// --- Oberflaechenlicht ----------------------------------------------------

fn ggx_verteilung(nh: f32, rauheit: f32) -> f32 {
    let a = rauheit * rauheit;
    let d = nh * nh * (a * a - 1.0) + 1.0;
    return a * a / max(PI * d * d, 1e-7);
}
fn ggx_sicht(nv: f32, nl: f32, rauheit: f32) -> f32 {
    let a2 = pow(rauheit, 4.0);
    return 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 1e-5);
}
fn fresnel(cos_t: f32, f0: vec3f) -> vec3f {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cos_t, 0.0, 1.0), 5.0);
}
