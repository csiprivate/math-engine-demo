// Ufer und Seegang rund um das ganze Blatt. Gefuellt von szene::uferfeld.

// x Strecke entlang des Ufers, y Abstand zum Ufer, im Land positiv, beides in m.
@group(1) @binding(22) var ufer_karte: texture_2d<f32>;
// Wie eindeutig das naechste Ufer ist, Anteile von Fels und Klippe, Seegang.
@group(1) @binding(23) var ufer_art: texture_2d<f32>;
// Hoehenfaktor je Laufrichtung, vier in jeder Schicht.
@group(1) @binding(24) var ufer_schutz: texture_2d_array<f32>;

// Nach so vielen Metern wiederholt sich die Brandung. Der Umfang ist ein Vielfaches.
const UFER_WIEDERHOLUNG = 2.0 * GEBIET;

struct UferLage {
    // 0 bis `UFER_WIEDERHOLUNG`, laeuft mit dem Land rechts um die Insel.
    strecke: f32,
    // In m, im Land positiv.
    abstand: f32,
    // Zum Meer hin, Laenge 1.
    see: vec2f,
    // 0, wo die Strecke springt, weil zwei Uferstuecke gleich nah liegen.
    eindeutig: f32,
    // Anteile, der Rest ist Strand.
    fels: f32,
    klippe: f32,
    // Seegang am Ufer im heutigen Passat, 0 bis 1.
    kraft: f32,
}

fn ufer_uv(xz: vec2f) -> vec2f {
    let blatt = ringlage.ringe[ringlage.zahl - 1u];
    return (xz - blatt.null_ort) / (blatt.weite * f32(ringlage.zellen));
}

// Nur mit Blatt, siehe `hat_blatt`. Ausserhalb gilt der Rand weiter.
fn ufer_bei(xz: vec2f) -> UferLage {
    let n = ringlage.zellen;
    let uv = ufer_uv(xz);
    let q = clamp(uv * f32(n) - 0.5, vec2f(0.0), vec2f(f32(n) - 1.001));
    let c = vec2i(floor(q));
    let f = q - floor(q);
    let a = textureLoad(ufer_karte, c, 0).xy;
    var b = textureLoad(ufer_karte, c + vec2i(1, 0), 0).xy;
    var d = textureLoad(ufer_karte, c + vec2i(0, 1), 0).xy;
    var e = textureLoad(ufer_karte, c + vec2i(1, 1), 0).xy;
    // An der Naht liegen Nachbarn einen Umfang auseinander.
    b.x -= round((b.x - a.x) / UFER_WIEDERHOLUNG) * UFER_WIEDERHOLUNG;
    d.x -= round((d.x - a.x) / UFER_WIEDERHOLUNG) * UFER_WIEDERHOLUNG;
    e.x -= round((e.x - a.x) / UFER_WIEDERHOLUNG) * UFER_WIEDERHOLUNG;
    let m = mix(mix(a, b, f.x), mix(d, e, f.x), f.y);
    let g = vec2f(mix(b.y - a.y, e.y - d.y, f.y), mix(d.y - a.y, e.y - b.y, f.x));
    let art = textureSampleLevel(ufer_art, feld_filter, uv, 0.0);
    return UferLage(m.x - floor(m.x / UFER_WIEDERHOLUNG) * UFER_WIEDERHOLUNG, m.y,
        -g / max(length(g), 1e-4), art.x, art.y, art.z, art.w);
}

// Wie das Meer den Fels an einer Stelle erreicht.
struct Meeresrand {
    // So hoch ueber das ruhende Meer steigen Flut und Wellen zusammen, in m, ueber 0.
    steigt: f32,
    // So hoch reicht das Spritzwasser, in m.
    spritzt: f32,
    // 1 im Meer und am Ufer, 0 im Land, auf einer Welt ohne Blatt ueberall 0.
    nah: f32,
}

// Ueber dem hoechsten Spritzwasser lohnt die Suche nach dem Ufer nicht. `hoch` ueber dem Meer in m.
fn meeresrand(xz: vec2f, hoch: f32) -> Meeresrand {
    let tide = bild.meer.z;
    let welle = bild.meer.w;
    if !hat_blatt() || bild.meer.y < 0.5 || hoch > 1.8 * max(1.3 * tide + 2.2 * welle, 0.07) { return Meeresrand(1.0, 1.0, 0.0); }
    let u = ufer_bei(xz);
    let h = welle * u.kraft;
    // An rauhem Fels laeuft eine Welle etwa so hoch auf, wie sie ist, ihre Gischt gut doppelt so hoch.
    return Meeresrand(max(tide + h, 0.05), max(1.3 * tide + 2.2 * h, 0.07), 1.0 - smoothstep(15.0, 40.0, u.abstand));
}

// Hoehe einer Welle gegenueber der offenen See, 0 bis 1. `lauf` zeigt dorthin,
// wohin sie laeuft, Laenge 1.
fn ufer_schutz_bei(xz: vec2f, lauf: vec2f) -> f32 {
    let acht = atan2(lauf.x, lauf.y) / 6.2831853 * 8.0;
    let i = i32(floor(acht));
    let t = acht - floor(acht);
    let uv = ufer_uv(xz);
    let a = (i + 16) % 8;
    let b = (i + 17) % 8;
    let wa = textureSampleLevel(ufer_schutz, feld_filter, uv, a / 4, 0.0)[a % 4];
    let wb = textureSampleLevel(ufer_schutz, feld_filter, uv, b / 4, 0.0)[b % 4];
    return mix(wa, wb, t);
}
