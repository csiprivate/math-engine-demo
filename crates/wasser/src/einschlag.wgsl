// Einschlaege von Koerpern ins Wasser. Der Aufrufer bindet `einschlaege`.
//
// Ein Stein wirft beim Eintauchen eine Haut aus Wasser hoch. Jedes Stueck davon
// fliegt frei weiter: Der Rand loest sich zuerst und am schnellsten, was spaeter
// folgt, ist langsamer. Oben reisst die Haut zu Fingern und Tropfen auf. Wenn das
// Loch zufaellt, schiesst in der Mitte ein Strahl hoch.

struct Einschlag {
    // Ort auf dem Wasserspiegel in m, w Halbmesser des Koerpers in m.
    ort: vec4f,
    // Waagrechtes Tempo x und z, senkrechtes Tempo nach unten, alles in m/s.
    tempo: vec3f,
    takt: u32,
}
struct Einschlaege {
    zahl: u32,
    // Takt des juengsten Einschlags plus 1, 0 ohne.
    juengster: u32,
    frei: vec2u,
    liste: array<Einschlag, 8>,
}
const EINSCHLAEGE = 8u;
const EINSCHLAG_UMLAUF = 262144u;
// So lange wirkt ein Einschlag in s, am laengsten in den Ringen. Danach muss sein
// Platz leer sein: Nach einem Umlauf waere er sonst wieder neu.
const EINSCHLAG_LEBEN = 5.0;

// Sekunden seit einem Takt.
fn seit(jetzt: u32, takt: u32) -> f32 {
    return f32((jetzt + EINSCHLAG_UMLAUF - takt) % EINSCHLAG_UMLAUF) / 240.0;
}
// Unregelmaessige Zacken rundherum, etwa -1 bis 1.
fn finger(phi: f32, keim: f32) -> f32 {
    let f = 0.30 * sin(phi * 3.0 + keim) + 0.26 * sin(phi * 7.0 + keim * 2.3)
        + 0.24 * sin(phi * 13.0 + keim * 4.1) + 0.20 * sin(phi * 22.0 + keim * 1.7);
    // Mal draengen sich die Zacken, mal fehlen sie.
    return f * (1.0 + 0.6 * sin(phi * 2.0 + keim * 3.3)) * 1.2;
}
// So lange speist der Koerper die Haut in s.
fn krone_dauer(e: Einschlag) -> f32 { return clamp(1.8 * e.ort.w / max(e.tempo.z, 0.5), 0.03, 0.14); }

// So lange fliegt der Rand der Haut in s. Mit 0,5 m Steighoehe sind es 0,64 s.
fn krone_flug(e: Einschlag) -> f32 {
    let v = min(e.tempo.z + 0.25 * length(e.tempo.xy), 7.0);
    return clamp(2.0 * 0.68 * v / 9.81, 0.22, 1.0);
}

struct Flug { ort: vec3f, tempo: vec3f }
// Stueck der Haut in Richtung `phi`, `s` von 0 am Rand bis 1 am Fuss.
fn krone(e: Einschlag, phi: f32, s: f32, t: f32) -> Flug {
    let nach = vec2f(cos(phi), sin(phi));
    let keim = f32(e.takt % 977u);
    let a = e.ort.w;
    let v = min(e.tempo.z + 0.25 * length(e.tempo.xy), 7.0);
    let ab = s * krone_dauer(e);
    let flug = max(t - ab, 0.0);
    // Kein Stein trifft eben auf: Eine Seite wirft hoeher als die andere.
    let seite = 1.0 + 0.32 * sin(phi + keim * 1.9) + 0.16 * sin(2.0 * phi + keim * 0.7);
    // Schraeg geworfen steigt die Haut vorn hoeher und kippt nach vorn.
    let vor = dot(nach, e.tempo.xy) / max(length(vec3f(e.tempo.xy, e.tempo.z)), 0.1);
    let hoch = v * 0.68 * (1.0 - 0.72 * s) * (1.0 + 0.30 * finger(phi, keim) * (1.0 - s) * (1.0 - s)) * (1.0 + 0.55 * vor) * seite;
    let weit = v * 0.30 * (1.0 - 0.60 * s) * (1.0 + 0.10 * finger(phi + 1.3, keim) + 0.12 * sin(phi + keim));
    let fuss = a * (0.95 + 0.75 * sqrt(s)) * (1.0 + 0.10 * finger(phi, keim + 2.0) + 0.10 * sin(2.0 * phi + keim));
    let tempo = vec3f(nach.x * weit + 0.16 * e.tempo.x, hoch - 9.81 * flug, nach.y * weit + 0.16 * e.tempo.y);
    let weg = vec3f(nach.x * weit + 0.16 * e.tempo.x, hoch - 4.905 * flug, nach.y * weit + 0.16 * e.tempo.y) * flug;
    return Flug(e.ort.xyz + vec3f(nach.x * fuss, 0.0, nach.y * fuss) + weg, tempo);
}
// Beginn, Anfangstempo des Rueckstrahls.
fn strahl_beginn(e: Einschlag) -> f32 { return 1.5 * sqrt(e.ort.w / 9.81) + krone_dauer(e); }
fn strahl_tempo(e: Einschlag) -> f32 { return min(0.42 * e.tempo.z + 2.0 * sqrt(e.ort.w), 3.2); }
