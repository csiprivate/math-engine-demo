// Lesender Zugriff auf die Weltfelder, Gruppe 1. Setzt gemeinsam.wgsl voraus.

struct NahLage { ecke: vec2f, gueltig: f32, frei: f32 }
struct Koerper {
    ort_radius: vec4f,
    vorher_masse: vec4f,
    lage: vec4f,
    groesse_id: vec4f,
    tempo: vec4f,
    drehung: vec4f,
}
struct Eingriff { ort_radius: vec4f, weg_art: vec4f }
// Bedeutung der Werte siehe szene::felder.
struct Gefuehrt { ort: vec4f, lage: vec4f, halb: vec4f, tempo: vec4f, drehung: vec4f }
struct Rueckkraft { kraft: vec4f, moment: vec4f }

@group(1) @binding(0) var feld_grund: texture_2d<f32>;
@group(1) @binding(1) var feld_sand: texture_2d<f32>;
@group(1) @binding(2) var feld_feuchte: texture_2d<f32>;
@group(1) @binding(3) var feld_hindernis: texture_2d<f32>;
@group(1) @binding(4) var feld_wasser: texture_2d<f32>;
@group(1) @binding(5) var feld_schaum: texture_2d<f32>;
@group(1) @binding(6) var feld_ferne: texture_2d<f32>;
@group(1) @binding(7) var feld_nah_hoehe: texture_2d<f32>;
@group(1) @binding(8) var feld_nah_feuchte: texture_2d<f32>;
@group(1) @binding(9) var<uniform> nah_lage: NahLage;
@group(1) @binding(10) var<storage, read> koerper: array<Koerper>;
@group(1) @binding(11) var<uniform> eingriff: Eingriff;
@group(1) @binding(12) var feld_filter: sampler;
@group(1) @binding(13) var feld_sohle: texture_2d<f32>;
@group(1) @binding(14) var feld_wasser_fern: texture_2d<f32>;
@group(1) @binding(15) var feld_schaum_fern: texture_2d<f32>;
@group(1) @binding(16) var<uniform> uferlinie: array<vec4f, 70>;
@group(1) @binding(17) var<uniform> gefuehrt: array<Gefuehrt, 32>;
@group(1) @binding(18) var feld_duenen: texture_2d<f32>;
// Wiederholt, nur fuer Felder mit `feld_uv`. `feld_filter` klemmt.
@group(1) @binding(29) var feld_ring: sampler;
// Gerechnetes Bachstueck. Wasser wie `feld_wasser`, Schaum: x Dichte,
// y Hoehenverlust in m/s, z Tiefe wie `land_wasserlage`, w Hoehe des Spiegels.
@group(1) @binding(30) var feld_bach: texture_2d<f32>;
@group(1) @binding(31) var feld_bachschaum: texture_2d<f32>;
// Oberkante und Decke wie `feld_sohle`.
@group(1) @binding(32) var feld_bachsohle: texture_2d<f32>;
@group(1) @binding(33) var feld_bachneigung: texture_2d<f32>;
// Feinstoff aus abgetragenem Boden in kg/m^3, Zellen wie `feld_wasser`.
@group(1) @binding(34) var feld_schwebstoff: texture_2d<f32>;
// Was das Bachstueck verlassen hat, je Weltzelle am Platz modulo 1024: x Tiefe, yz Tempo, w
// Nummer des Gebiets, in dem die Zelle liegt, 0 ohne Eintrag. Dazu das Bett samt Steinen.
@group(1) @binding(39) var feld_bachgemerkt: texture_2d<f32>;
// x Bett in m, y Zufluss, bei dem es dort zuletzt floss.
@group(1) @binding(40) var feld_bachgemerkt_bett: texture_2d<f32>;
// Nummer des Gebiets zu 1024 Zellen, in dem diese Weltzelle liegt
fn bachgebiet(z: vec2i) -> f32 {
    let g = (z >> vec2u(10u)) + 2048;
    return f32(1 + g.x + 4096 * g.y);
}
// xy Ecke, z Kante in m, 0 ohne Bachstueck, w 1, sobald es etwas verlassen hat. Steht hinter der Uferlinie, ein eigener Puffer
// uebersteigt die Grenze der Karte.
fn bachlage() -> vec4f { return uferlinie[65]; }
// Mitte des gerechneten Bereichs in m, fuer Rechenschritte ohne Bilddaten.
fn feldmitte() -> vec2f { return uferlinie[66].xy; }
// Wie weit das gerechnete Meer gilt. Es folgt dem Ufer, an dem der Spieler ist, mit ihm
// `feld_schaum`. Fern davon ruht es, und im Bild steht die offene See.
fn meer_gilt() -> f32 { return uferlinie[66].z; }
// Wie weit seine Wellen den Strand schon genetzt haben, 0 bis 1. Wer eben erst ans Ufer kommt,
// findet trockenen Sand.
fn meer_genetzt() -> f32 { return uferlinie[67].z; }
// Mitte des gerechneten Meers in m. Welt zu Meer geht nur hier und in `meer_uv`.
fn meermitte() -> vec2f { return uferlinie[67].xy; }
fn meer_uv(xz: vec2f) -> vec2f { return (xz - meermitte()) / GEBIET + 0.5; }
fn im_meer(xz: vec2f) -> bool { return meer_gilt() > 0.0 && all(abs(xz - meermitte()) < vec2f(0.5 * GEBIET - 0.1)); }
// Abstand zum Rand dessen, was das Bild vom gerechneten Meer zeigt, innen positiv: x zum
// naechsten der vier Raender, y zum Rand auf See. Er gleitet, waehrend das Meer in Schritten
// umzieht.
fn meerrand(xz: vec2f) -> vec2f {
    let r = uferlinie[68];
    let d = min(xz - r.xy, r.zw - xz);
    return vec2f(min(d.x, d.y), xz.y - r.y);
}

// Vielfaches des gewoehnlichen Abflusses aller Baeche, wie es das Bild gerade zeigt
fn bach_zufluss() -> f32 { return uferlinie[66].w; }

fn bach_uv(xz: vec2f) -> vec2f { return (xz - bachlage().xy) / bachlage().z; }
fn im_bach(xz: vec2f) -> bool {
    let bachlage = bachlage();
    if bachlage.z <= 0.0 { return false; }
    let d = min(xz - bachlage.xy, bachlage.xy + bachlage.z - xz);
    return min(d.x, d.y) > 0.10;
}
// 0 am Rand des Bachstuecks, 1 ab 2,5 m darin. Dazwischen geht das Gerechnete im Bild in die
// Landkarte ueber, sonst saehe man, wo das Stueck gerade liegt.
fn bach_gilt(xz: vec2f) -> f32 {
    let lage = bachlage();
    let d = min(xz - lage.xy, lage.xy + lage.z - xz);
    return uferlinie[69].x * smoothstep(0.10, 2.5, min(d.x, d.y));
}
// Oberkante des Steins an dieser Stelle des Bachstuecks, ohne Stein -1000.
fn bachstein(xz: vec2f) -> f32 {
    return textureLoad(feld_bachsohle, vec2i(bach_uv(xz) * vec2f(textureDimensions(feld_bachsohle))), 0).x;
}

const NAH = 2.56;

fn nah_uv(xz: vec2f) -> vec2f { return (xz - nah_lage.ecke) / NAH; }
fn im_nahfeld(xz: vec2f) -> bool {
    let uv = nah_uv(xz);
    return nah_lage.gueltig > 0.5 && all(uv > vec2f(0.0)) && all(uv < vec2f(1.0));
}

// Sandoberflaeche an jedem Ort der Welt, mit dem feinsten vorhandenen Feld.
fn boden_hoehe(xz: vec2f) -> f32 {
    if im_nahfeld(xz) {
        return textureSampleLevel(feld_nah_hoehe, feld_filter, nah_uv(xz), 0.0).x;
    }
    if im_gebiet(xz) {
        let uv = feld_uv(xz);
        return textureSampleLevel(feld_grund, feld_ring, uv, 0.0).x
            + textureSampleLevel(feld_sand, feld_ring, uv, 0.0).x;
    }
    if hat_blatt() { return land_hoehe(xz); }
    let ferne = textureSampleLevel(feld_ferne, feld_filter, xz / FERNE + 0.5, 0.0).x;
    let t = duenen_anteil(xz);
    if t <= 0.0 { return ferne; }
    return mix(ferne, textureSampleLevel(feld_duenen, feld_filter, duenen_uv(xz), 0.0).x, t);
}

fn ufer(x: f32) -> f32 {
    let s = clamp((x + 512.0) / 4.0, 0.0, 255.99);
    let i = u32(s);
    return mix(uferlinie[i / 4u][i % 4u], uferlinie[(i + 1u) / 4u][(i + 1u) % 4u], fract(s));
}

// Ort in den Wasserfeldern, der diesen Punkt vertritt. `see` sagt, wie weit die
// offene See gilt, `fern`, wie weit statt `feld_wasser` und `feld_schaum` die
// Felder `feld_wasser_fern` und `feld_schaum_fern` zaehlen. Diese kennen keine
// Steine und setzen sich ausserhalb des Gebiets gespiegelt entlang des Ufers
// fort. Beide treibt dieselbe Duenung, deshalb blendet der Rand weich ueber.
struct Vertreter { xz: vec2f, seite: f32, see: f32, fern: f32 }
fn vertreter(xz: vec2f) -> Vertreter {
    if hat_blatt() {
        // Der Loeser rechnet nur ein Stueck Ufer. Ringsum steht vorerst die offene See
        // bis an den Strand, ohne Brandung.
        let rand = meerrand(xz);
        let see = 1.0 - min(smoothstep(0.5, 7.0, rand.x), smoothstep(1.0, 7.0, rand.y)) * meer_gilt();
        let innen = vec2f(0.5 * GEBIET - 0.1);
        return Vertreter(meermitte() + clamp(xz - meermitte(), -innen, innen), 1.0, see, 0.0);
    }
    var v = Vertreter(xz, 1.0, 0.0, smoothstep(0.5 * GEBIET - 6.0, 0.5 * GEBIET - 0.5, abs(xz.x)));
    if abs(xz.x) > 0.5 * GEBIET {
        let u = (xz.x + 0.5 * GEBIET) - 2.0 * GEBIET * floor((xz.x + 0.5 * GEBIET) / (2.0 * GEBIET));
        v.xz.x = select(1.5 * GEBIET - u, u - 0.5 * GEBIET, u < GEBIET);
        v.seite = select(-1.0, 1.0, u < GEBIET);
        v.xz.y = xz.y - ufer(xz.x) + ufer(v.xz.x);
    }
    v.see = 1.0 - smoothstep(1.0 - 0.5 * GEBIET, 7.0 - 0.5 * GEBIET, v.xz.y);
    v.xz.y = clamp(v.xz.y, 0.1 - 0.5 * GEBIET, 0.5 * GEBIET - 0.1);
    return v;
}

const GEFUEHRT_MAX = 32u;
// Art eines Platzes, hinter dem keiner mehr belegt ist.
const GEFUEHRT_ENDE = -1.0;
const GEFUEHRT_QUADER = 1.0;
const GEFUEHRT_KAPSEL = 2.0;

// Sekunden seit dem Stand eines gefuehrten Koerpers, `nr` ist der Schritt.
fn gefuehrt_alter(g: Gefuehrt, nr: u32) -> f32 {
    return f32((nr + 4096u - u32(g.drehung.w)) % 4096u) / 120.0;
}
fn gefuehrt_drehen(q: vec4f, v: vec3f) -> vec3f {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}
// Richtung von der Oberflaeche weg und Abstand dazu, d ab der Mitte. Innen negativ.
fn gefuehrt_flaeche(g: Gefuehrt, d: vec3f) -> vec4f {
    let p = gefuehrt_drehen(vec4f(-g.lage.xyz, g.lage.w), d);
    var n: vec3f;
    var a: f32;
    if g.ort.w == GEFUEHRT_QUADER {
        let q = abs(p) - g.halb.xyz;
        let aussen = max(q, vec3f(0.0));
        let l = length(aussen);
        if l > 0.0 {
            n = aussen / l * sign(p);
            a = l;
        } else {
            a = max(q.x, max(q.y, q.z));
            n = select(vec3f(0.0), sign(p + vec3f(1e-9)), q == vec3f(a));
        }
    } else if g.ort.w == GEFUEHRT_KAPSEL {
        let r = p - vec3f(0.0, clamp(p.y, -g.halb.y, g.halb.y), 0.0);
        let l = max(length(r), 1e-5);
        n = r / l;
        a = l - g.halb.x;
    } else {
        let e = p / g.halb.xyz;
        let l = max(length(e), 1e-4);
        let s = e / g.halb.xyz;
        let steil = max(length(s), 1e-4);
        n = s / steil;
        a = (l - 1.0) * l / steil;
    }
    return vec4f(gefuehrt_drehen(g.lage, n), a);
}

// Dahinter steht kein Koerper mehr, davor duerfen Luecken sein, dort ist der Radius 0.
// Die Zahl steht im letzten Eintrag, der nie ein Koerper ist.
fn koerper_zahl() -> u32 { return u32(koerper[arrayLength(&koerper) - 1u].ort_radius.x); }
