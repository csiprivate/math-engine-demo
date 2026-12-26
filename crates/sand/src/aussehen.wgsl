// Netz und Aussehen des Strands. Setzt gemeinsam, felder, zone und relief voraus.

struct Direkt { stufe: u32 }
var<immediate> direkt: Direkt;

// `aushub.x` 1, wenn ein eigener Zug die umgegrabene Erde zeichnet.
// `sand` Ton des trockenen Sands, w Anteil Kalk statt Quarz.
struct Ansicht { auge: vec4f, aushub: vec4f, sand: vec4f }

// xy Ecke, z Quadgroesse in m, w 1 bei gleitender Detailstufe.
@group(2) @binding(0) var<storage, read> stuecke: array<vec4f>;
@group(2) @binding(1) var<uniform> ansicht: Ansicht;
@group(2) @binding(2) var relief_tex: texture_2d_array<f32>;
@group(2) @binding(3) var relief_filter: sampler;
@group(2) @binding(4) var grob_flaeche: texture_2d<f32>;
@group(2) @binding(5) var grob_zone: texture_2d<f32>;
@group(2) @binding(6) var nah_stufen_h: texture_2d<f32>;
@group(2) @binding(7) var nah_stufen_n: texture_2d<f32>;
@group(2) @binding(8) var<storage, read> spur_tafel: array<u32>;
@group(2) @binding(9) var spur_bild: texture_2d<f32>;
@group(2) @binding(10) var nah_zusatz: texture_2d<f32>;
@group(2) @binding(11) var<storage, read> korn: array<u32>;
@group(2) @binding(12) var<storage, read> kacheln: array<u32>;
// Fuenf Zahlen des Zeichenbefehls, dann die Nummern der Stuecke mit Sand auf Stein.
@group(2) @binding(13) var<storage, read> decken: array<u32>;
@group(2) @binding(14) var spur_grobbild: texture_2d<f32>;
// Hoehe der unberuehrten Oberflaeche je grober Zelle.
@group(2) @binding(15) var<storage, read> ruhe: array<f32>;
// Anteil Erde, dann Humus, Eisen und Laub, siehe grob.rs.
@group(2) @binding(16) var f_erde: texture_2d<f32>;
// Tiefste Grabung und Humus der Schuettung, siehe umgraben.wgsl.
@group(2) @binding(17) var<storage, read> misch: array<u32>;

fn erde_bei(xz: vec2f) -> vec4f { return textureSampleLevel(f_erde, feld_ring, feld_uv_fest(xz, 256.0, bild.bereich.xy), 0.0); }

// Gibt `n` zurueck, ohne dass der Treiber es beim Uebersetzen weiss. Schleifen mit
// fester Zahl rollt er aus. Fuer die vielen Fragen an `decke_bei` uebersetzte er so
// ueber eine Sekunde laenger, schneller zeichnet die Karte dadurch nicht. In
// `sand_bild` lohnt es sich nicht, dort kostet es Zeit auf der Karte.
fn laufzeit(n: i32) -> i32 { return select(n, 0, bild.aufloesung.x <= 0.0); }

// Wert wie `rausch2(p, s).z`, aus der gerechneten Raumtextur und darum viel billiger. Nur
// fuer Farbe, die Form muss mit dem Feld uebereinstimmen. `eng` ist die Breite des
// Bildpunkts in Zellen.
fn farbwert(p: vec2f, s: u32, eng: f32) -> f32 { return 1.29 * stoff_wert(vec3f(p, 0.5 + 1.7 * f32(s % 37u)), eng); }

// --- Form -------------------------------------------------------------------

// Dieselbe Form, die das Land der Insel nebenan zeichnet. `feld_ferne` hat Zellen von 1 m und
// liegt fest um den Nullpunkt, an einem Hang stand darum am Rand des Bereichs eine Stufe.
fn spline_land(xz: vec2f) -> Makro {
    let e = vec2f(0.25, 0.0);
    let g = vec2f(land_hoehe(xz + e) - land_hoehe(xz - e), land_hoehe(xz + e.yx) - land_hoehe(xz - e.yx));
    return Makro(g / (2.0 * e.x), land_hoehe(xz));
}
fn spline_fern(xz: vec2f) -> Makro {
    if hat_blatt() { return spline_land(xz); }
    let t = duenen_anteil(xz);
    if t >= 1.0 { return spline_duenen(xz); }
    let a = spline_weit(xz);
    if t <= 0.0 { return a; }
    let b = spline_duenen(xz);
    return Makro(mix(a.g, b.g, t), mix(a.h, b.h, t));
}
fn spline_duenen(xz: vec2f) -> Makro {
    let zahl = vec2f(1024.0, 512.0);
    let q = duenen_uv(xz) * zahl - 0.5;
    let i = vec2i(floor(q));
    let f = q - floor(q);
    let u = b_spline(f.x); let v = b_spline(f.y);
    let du = b_spline_ab(f.x); let dv = b_spline_ab(f.y);
    var m = vec3f(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let p = clamp(i + vec2i(x, y) - 1, vec2i(0), vec2i(zahl) - 1);
            m += textureLoad(feld_duenen, p, 0).x * vec3f(du[x] * v[y], u[x] * dv[y], u[x] * v[y]);
        }
    }
    return Makro(m.xy * zahl / DUENEN, m.z);
}
fn spline_weit(xz: vec2f) -> Makro {
    let q = (xz / FERNE + 0.5) * 1024.0 - 0.5;
    let i = vec2i(floor(q));
    let f = q - floor(q);
    let u = b_spline(f.x); let v = b_spline(f.y);
    let du = b_spline_ab(f.x); let dv = b_spline_ab(f.y);
    var m = vec3f(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let p = clamp(i + vec2i(x, y) - 1, vec2i(0), vec2i(1023));
            m += textureLoad(feld_ferne, p, 0).x * vec3f(du[x] * v[y], u[x] * dv[y], u[x] * v[y]);
        }
    }
    return Makro(m.xy * 1024.0 / FERNE, m.z);
}
// Anteil des Fernfelds, geht am Rand des Gebiets weich ueber.
fn fernanteil(xz: vec2f) -> f32 {
    return 1.0 - smoothstep(0.2, 3.0, bis_rand(xz, bild.bereich.xy));
}
// Wie `spline_grob`, mit vier Abrufen zu je vier Zellen statt sechzehn.
fn spline_schnell(xz: vec2f) -> Makro {
    let q = grob_zelle(xz);
    let i = floor(q);
    let f = q - i;
    let lo = textureGather(0, grob_flaeche, feld_ring, i / 2048.0);
    let ro = textureGather(0, grob_flaeche, feld_ring, (i + vec2f(2.0, 0.0)) / 2048.0);
    let lu = textureGather(0, grob_flaeche, feld_ring, (i + vec2f(0.0, 2.0)) / 2048.0);
    let ru = textureGather(0, grob_flaeche, feld_ring, (i + 2.0) / 2048.0);
    // Gegen eine Hoehe in der Mitte bleibt das Gefaelle auch hoch ueber dem Meer genau.
    let h0 = lo.y;
    let z = mat4x4f(vec4f(lo.wz, ro.wz) - h0, vec4f(lo.xy, ro.xy) - h0, vec4f(lu.wz, ru.wz) - h0, vec4f(lu.xy, ru.xy) - h0);
    let u = b_spline(f.x);
    let v = b_spline(f.y);
    let ab = b_spline_ab(f.x);
    let mitte = vec4f(dot(z[0], u), dot(z[1], u), dot(z[2], u), dot(z[3], u));
    let quer = vec4f(dot(z[0], ab), dot(z[1], ab), dot(z[2], ab), dot(z[3], ab));
    return Makro(vec2f(dot(quer, v), dot(mitte, b_spline_ab(f.y))) * 2048.0 / GEBIET, h0 + dot(mitte, v));
}
fn makro(xz: vec2f) -> Makro {
    let t = fernanteil(xz);
    if t <= 0.0 { return spline_schnell(xz); }
    let b = spline_fern(xz);
    if t >= 1.0 { return b; }
    let a = spline_schnell(xz);
    return Makro(mix(a.g, b.g, t), mix(a.h, b.h, t));
}
// Ort im gerechneten Feld, dessen Wellen auch hier gelten: gespiegelt entlang des
// Ufers und auf gleicher Hoehe ueber dem Meer, sonst laege der nasse Saum daneben.
fn wellenort(xz: vec2f, y: f32) -> vec2f {
    let v = vertreter(xz).xz;
    let uv = feld_uv(v);
    let h = textureSampleLevel(feld_grund, feld_ring, uv, 0.0).x + textureSampleLevel(feld_sand, feld_ring, uv, 0.0).x;
    // Der Strand steigt rund 8 cm je Meter.
    return vec2f(v.x, clamp(v.y + clamp((y - h) / 0.08, -4.0, 4.0), -31.9, 31.9));
}
fn bueschelwind(xz: vec2f) -> f32 {
    let t = duenen_anteil(xz);
    if t <= 0.0 { return 0.0; }
    return t * textureSampleLevel(feld_duenen, feld_filter, duenen_uv(xz), 0.0).y;
}
fn zone_bei(xz: vec2f, y: f32) -> vec4f {
    let t = fernanteil(xz);
    if t <= 0.0 { return textureSampleLevel(grob_zone, feld_ring, feld_uv(xz), 0.0); }
    // Spuren bleiben, wo sie sind. Nur was Wellen ebnen, gilt auch draussen.
    var fern = ruhezone(y, xz, bueschelwind(xz), erde_bei(xz).x);
    if y < 0.8 && !hat_blatt() {
        let z = textureSampleLevel(grob_zone, feld_ring, feld_uv(wellenort(xz, y)), 0.0);
        fern = vec4f(min(fern.x, z.x), z.y, 0.0, max(fern.w, z.w));
    }
    if t >= 1.0 { return fern; }
    return mix(textureSampleLevel(grob_zone, feld_ring, feld_uv(xz), 0.0), fern, t);
}

// Wie weit das grobe Bild der Spuren (8 mm) das feine (2 mm) ersetzt. Es haengt an
// der Breite eines Bildpunkts in m, nicht am Abstand. So liegt der Wechsel immer dort,
// wo ihn niemand sieht.
//
// Dazu kommt der Abstand vom Nahfeld: Bis 7 m sind alle Seiten auf der Karte, weiter weg
// fehlen welche. Ohne den weichen Wechsel davor staende an deren Rand eine Kante.
fn spur_ferne(xz: vec2f, breite: f32) -> f32 {
    let weit = distance(xz, nah_lage.ecke + 0.5 * NAH) * nah_lage.gueltig;
    return max(smoothstep(0.005, 0.009, breite), smoothstep(6.0, 6.8, weit));
}
fn spur_punkt(platz: u32, innen: vec2f) -> f32 {
    return textureSampleLevel(spur_bild, feld_filter, (vec2f(spur_ecke(platz)) + innen) / vec2f(8192.0, 4096.0), 0.0).x;
}
// Ausgelagerte Seiten zeigt das grobe Bild.
fn spur_grob(xz: vec2f) -> f32 { return textureSampleLevel(spur_grobbild, feld_ring, feld_uv(xz), 0.0).x; }
fn spur_ersatz(t: vec2i) -> f32 {
    return spur_grob((vec2f(t - spur_bereich() * 128) + 0.5) * SPUR_PUNKT - GEBIET * 0.5 + feldmitte());
}
// Im Innern einer Seite genuegt der Filter der Karte. Naeher als einen halben Punkt an
// ihrem Rand braucht es die Nachbarseite.
fn spur_bei(xz: vec2f) -> Spur {
    if !im_gebiet(xz) { return Spur(0.0, 0.0, 0.0); }
    let q = (xz - feldmitte() + GEBIET * 0.5) / SPUR_PUNKT;
    let innen = q - floor(q / 128.0) * 128.0;
    if all(abs(innen - 64.0) <= vec2f(63.5)) {
        let wort = spur_tafel[spur_stelle(spur_bereich() + (vec2i(q) >> vec2u(7u)))];
        if wort == 0u { return Spur(spur_grob(xz), 0.0, 0.0); }
        let form = spur_punkt((wort & 0xffffu) - 1u, innen);
        if wort < 0x10000u || spur_punkt((wort >> 16u) - 1u, innen) <= 0.0 { return Spur(form, 0.0, 0.0); }
    }
    let t = q - 0.5;
    return spur_genau(spur_bereich() * 128 + vec2i(floor(t)), fract(t));
}
// Dasselbe fuer Licht und Schatten: Auf Steinen zaehlt die sichtbare Oberflaeche,
// sonst stuende um jede Lage eine Kante.
fn spur_sicht(xz: vec2f) -> f32 {
    let s = spur_bei(xz);
    return select(s.offen, s.decke, s.auf > 0.0);
}
fn spur_form(xz: vec2f, ferne: f32) -> f32 {
    var fein = 0.0;
    if ferne < 1.0 { fein = spur_sicht(xz); }
    if ferne <= 0.0 { return fein; }
    if !im_gebiet(xz) { return 0.0; }
    return mix(fein, spur_grob(xz), ferne);
}

// Oberkante des Steins ausserhalb des Nahfelds, wo in der Naehe Sand auf Steinen liegt, sonst
// -1000. Zwischen zwei verschieden hohen Steinen steht eine Kante wie im Nahfeld.
fn stein_unter_lage(xz: vec2f) -> f32 {
    if !im_gebiet(xz) { return -1000.0; }
    let seite = spur_bereich() + vec2i((xz - feldmitte() + GEBIET * 0.5) / (128.0 * SPUR_PUNKT));
    if spur_tafel[spur_stelle(seite)] < 0x10000u { return -1000.0; }
    let n = textureGather(0, steinhoch, feld_ring, feld_uv(xz));
    if min(min(n.x, n.y), min(n.z, n.w)) < -900.0 { return -1000.0; }
    let f = fract(feld_uv(xz) * 2048.0 - 0.5);
    let w = vec4f((1.0 - f.x) * f.y, f.x * f.y, f.x * (1.0 - f.y), (1.0 - f.x) * (1.0 - f.y));
    let k = max(max(w.x, w.y), max(w.z, w.w));
    let hier = select(select(select(n.w, n.z, w.z == k), n.y, w.y == k), n.x, w.x == k);
    let mit = w * vec4f(abs(n - hier) < vec4f(0.07));
    return dot(n, mit) / dot(mit, vec4f(1.0));
}

// Unter einer Lage auf einem Stein bleibt der freie Sand unten wie im Nahfeld. Stiege er mit
// hinauf, hinge er neben ihr als Tuch vor der Wand des Steins.
fn spur_boden(xz: vec2f, ferne: f32) -> f32 {
    var fein = 0.0;
    if ferne < 1.0 { fein = spur_bei(xz).offen; }
    if ferne <= 0.0 || !im_gebiet(xz) { return fein; }
    return mix(fein, spur_grob(xz), ferne);
}

fn sand_hoehe(xz: vec2f, breite: f32) -> f32 {
    if im_nahfeld(xz) {
        let uv = nah_uv(xz);
        // Grobe Stufen enden vor der Kante des Felds. Eine Ecke des Netzes genau darauf
        // bekaeme die Hoehe von weiter innen, und an ihr klaffte eine Fuge.
        let rand = min(uv, 1.0 - uv) * NAH;
        let stufe = log2(max(min(breite, min(rand.x, rand.y)), 0.001) / 0.001);
        let grob = textureSampleLevel(nah_stufen_h, feld_filter, uv, max(stufe - 1.0, 0.0)).x;
        if stufe >= 1.0 { return grob; }
        return mix(textureSampleLevel(feld_nah_hoehe, feld_filter, uv, 0.0).x, grob, stufe);
    }
    let m = makro(xz);
    let zone = zone_bei(xz, m.h);
    // Breitere Quadrate mitteln Rippeln und Spuren ohnehin weg.
    if breite > 0.04 { return m.h; }
    let h = m.h + relief_hoehe(xz, relief_kraft(zone, m.h, erde_bei(xz).x), breite) + spur_boden(xz, spur_ferne(xz, breite)) * zone.z;
    // Was im Stein steckt, bleibt unter ihm, was darueber steht, zeigt die Lage.
    let stein = stein_unter_lage(xz);
    return select(h, min(h, stein - 0.03), stein > -900.0);
}

// Form fuer die Schattenkarten. Den Schatten der Rippeln rechnet der Bildshader,
// deshalb liegt die Flaeche hier so tief wie deren Taeler. Sonst fiele der
// Schatten der glatten Form auf sie.
fn schatten_hoehe(xz: vec2f, breite: f32) -> f32 {
    if breite < 0.1 {
        // Sand auf einem Stein wirft selbst Schatten.
        let d = decke_bei(xz);
        if d.y > 0.002 {
            // Am Rand einer Stufe haenge sonst ein Tuch bis zum Boden herab.
            var eben = true;
            for (var k = 0; k < 4; k++) {
                let o = array<vec2f, 4>(vec2f(1.0, 0.0), vec2f(-1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, -1.0))[k];
                let n = decke_bei(xz + o * max(breite, 0.02));
                // Am Rand laeuft die Lage aus, siehe `decke_rand`. Ihr Schatten laege dort als
                // schwarze Flecken auf dem Stein.
                eben = eben && abs(n.x - d.x) < 0.02 + 1.5 * breite && (n.y < 0.0 || n.y > 0.002);
            }
            if eben && im_nahfeld(xz) { return d.x - 0.004 - min(0.8 * d.y, 0.03); }
            if eben { return d.x - 0.004 - max(decke_rand(xz, d, breite).y, 0.5 * d.y); }
        }
    }
    var nah = vec2f(0.0);
    if im_nahfeld(xz) {
        // Ringsum liegt die Flaeche so tief wie die Taeler. Ohne Uebergang wuerfe die Kante
        // des feinen Felds einen geraden Schatten.
        let uv = nah_uv(xz);
        let rand = min(uv, 1.0 - uv) * NAH;
        nah = vec2f(sand_hoehe(xz, breite) - 0.002, smoothstep(0.0, 0.15, min(rand.x, rand.y)));
        if nah.y >= 1.0 { return nah.x; }
    }
    let m = makro(xz);
    if breite > 0.6 { return mix(m.h, nah.x, nah.y); }
    let zone = zone_bei(xz, m.h);
    let k = relief_kraft(zone, m.h, erde_bei(xz).x);
    let tal = m.h + min(spur_form(xz, spur_ferne(xz, breite)), 0.02) * zone.z - 0.5 * k.x - 0.6 * k.y - 0.45 * k.z - 0.5 * dellenkraft(k, 1.0);
    // Eine Grube am Rand bleibt dabei offen.
    return mix(min(tal, select(tal, nah.x, nah.y > 0.0)), nah.x, nah.y);
}

// So weit in m muss sich der Boden ueber zwei Quadrate nach oben biegen, bevor sein Durchhang
// zaehlt. Darunter bleibt er im Abstand, den die Schattenkarte ohnehin haelt.
const KNICK = 0.008;
// Wie weit die Ecke eines Schattenquadrats der Kante `q` sinken muss, damit keine seiner Kanten
// ueber dem Boden haengt. Es sinkt nur das tiefere Ende: Sonst verloeren Grubenrand und Kuppe
// ihren Schatten. Rippeln und Spuren zaehlen nicht, die verfolgt der Bildshader selbst.
fn durchhang(xz: vec2f, q: f32) -> f32 {
    // Fast ueberall ist der Boden zwischen den Nachbarecken eben genug. Das zeigen sieben
    // einfache Abrufe, erst an einem Knick folgen die teuren.
    let uv = feld_uv(xz);
    let u = q / GEBIET;
    let hier = 2.0 * textureSampleLevel(grob_flaeche, feld_ring, uv, 0.0).x;
    var knick = 0.0;
    for (var k = 0; k < 3; k++) {
        let o = array<vec2f, 3>(vec2f(u, 0.0), vec2f(0.0, u), vec2f(u, -u))[k];
        knick = max(knick, textureSampleLevel(grob_flaeche, feld_ring, uv + o, 0.0).x + textureSampleLevel(grob_flaeche, feld_ring, uv - o, 0.0).x - hier);
    }
    if knick < KNICK { return 0.0; }
    let h = makro(xz).h;
    var s = 0.0;
    for (var k = 0; k < laufzeit(6); k++) {
        // Die Diagonale laeuft wie in `ecken` in netz.rs.
        let o = array<vec2f, 3>(vec2f(q, 0.0), vec2f(0.0, q), vec2f(q, -q))[k / 2] * f32(1 - 2 * (k & 1));
        let hinauf = makro(xz + o).h - h;
        if hinauf <= 0.002 { continue; }
        // Sinkt nur ein Ende, braucht die Mitte das Doppelte.
        s = max(s, min(2.0 * (h + 0.5 * hinauf - makro(xz + 0.5 * o).h), hinauf));
    }
    return s;
}

// --- Netz -------------------------------------------------------------------

const REICHWEITE = 190.0;

// Kurz vor der naechsten Stufe gleiten ungerade Ecken auf die geraden.
fn netz_gleiten(quadrate: f32) -> f32 { return clamp((quadrate / REICHWEITE - 0.72) / 0.26, 0.0, 1.0); }
// x, z und die Breite, ueber die eine Ecke mittelt.
fn netz_ort(ecke: u32, k: u32) -> vec3f {
    let s = stuecke[k];
    var v = vec2f(f32(ecke % 17u), f32(ecke / 17u));
    var breite = s.z;
    if s.w > 0.5 {
        let p = s.xy + v * s.z;
        let d = length(vec3f(p.x - ansicht.auge.x, ansicht.auge.w, p.y - ansicht.auge.z));
        let m = netz_gleiten(d / s.z);
        v -= fract(v * 0.5) * 2.0 * m;
        breite *= 1.0 + m;
    }
    return vec3f(s.xy + v * s.z, breite);
}

// Wo das Land der Insel anschliesst, taucht die Kante darunter, siehe `unter_sand` in
// landbild/src/land.wgsl. Auch ein Haufen reicht bis dorthin hinab, sonst stuende er offen.
fn am_rand(xz: vec2f, h: f32) -> f32 {
    if !hat_blatt() || bis_rand(xz, bild.bereich.xy) > 0.001 { return h; }
    return min(h, land_hoehe(xz)) - 0.3;
}

// Zwei Zuege zeichnen dasselbe Netz und vergleichen die Tiefe.
struct SandAus { @builtin(position) @invariant pos: vec4f, @location(0) ort: vec3f }

@vertex fn sand_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> SandAus {
    let e = netz_ort(i, k);
    let p = vec3f(e.x, am_rand(e.xy, netz_hoehe(i, k, e, e.z)), e.y);
    return SandAus(bild.proj_sicht * vec4f(p, 1.0), p);
}
// Ein Dreieck ueber das ganze Bild fuer den zweiten Zug.
// `ZUGTIEFE` ist die Tiefe, unter der `zug_tiefe` die Bildpunkte dieses Zugs ablegt.
override ZUGTIEFE: f32 = 0.5;
@vertex fn sand_voll(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, ZUGTIEFE, 1.0);
}
@vertex fn sand_schatten(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> @builtin(position) vec4f {
    let e = netz_ort(i, k);
    var h = schatten_hoehe(e.xy, e.z);
    // Am Fuss eines Buckels spannen sich die Quadrate ueber den Boden und beschatteten ihn in
    // Zacken. Dort sinken ihre Ecken um den Durchhang.
    // Auch Sand auf Steinen bleibt, seine Hoehe hat mit dem Boden darunter nichts zu tun.
    if e.z < 0.3 && im_gebiet(e.xy) && bis_rand(e.xy, bild.bereich.xy) > e.z {
        let d = durchhang(e.xy, e.z);
        if d > 0.0 && decke_bei(e.xy).y <= 0.002 { h -= d; }
    }
    return bild.schatten[direkt.stufe] * vec4f(e.x, am_rand(e.xy, h), e.y, 1.0);
}

// --- Neigung im Bildpunkt ---------------------------------------------------

// Neigung, Hoehe des Reliefs (0..1) und Streuung der weggefilterten Neigungen.
struct Neigung { g: vec2f, streuung: f32, relief: f32 }

fn relief_schicht(xz: vec2f, dx: vec2f, dy: vec2f, achse: vec2f, s: u32, schicht: i32, kraft: f32) -> Neigung {
    let o = relief_ort(xz, achse, s);
    let t = textureSampleGrad(relief_tex, relief_filter, o.p / RELIEF_KACHEL, schicht,
        (o.dx * dx.x + o.dz * dx.y) / RELIEF_KACHEL, (o.dx * dy.x + o.dz * dy.y) / RELIEF_KACHEL);
    return Neigung(vec2f(dot(t.yz, o.dx), dot(t.yz, o.dz)) * kraft,
        max(t.w - dot(t.yz, t.yz), 0.0) * kraft * kraft, t.x);
}

fn relief_neigung(xz: vec2f, dx: vec2f, dy: vec2f, kraft: vec3f) -> Neigung {
    var n = Neigung(vec2f(0.0), 0.0, 0.5);
    if kraft.x > 1e-5 {
        let r = relief_schicht(xz, dx, dy, WIND_RICHTUNG, 0u, 0, kraft.x);
        n.g += r.g; n.streuung += r.streuung;
        n.relief = mix(n.relief, r.relief, kraft.x / HOEHE_WIND);
    }
    if kraft.y > 1e-5 {
        let r = relief_schicht(xz, dx, dy, WELLENRICHTUNG, 2u, 1, kraft.y);
        n.g += r.g; n.streuung += r.streuung;
        n.relief = mix(n.relief, r.relief, kraft.y / HOEHE_WELLE);
    }
    if kraft.z > 1e-5 {
        let m = RELIEF_KACHEL * MULDEN_MASS;
        let t = textureSampleGrad(relief_tex, relief_filter, xz / m, 2, dx / m, dy / m);
        let k = kraft.z / MULDEN_MASS;
        n.g += t.yz * k;
        n.streuung += max(t.w - dot(t.yz, t.yz), 0.0) * k * k;
        let fein = RELIEF_KACHEL * DELLEN_MASS;
        let d = textureSampleGrad(relief_tex, relief_filter, xz / fein, 2, dx / fein, dy / fein);
        let kd = dellenkraft(kraft, t.x) / DELLEN_MASS;
        n.g += d.yz * kd;
        n.streuung += max(d.w - dot(d.yz, d.yz), 0.0) * kd * kd;
    }
    return n;
}

fn spur_neigung(xz: vec2f, w: f32) -> vec2f {
    let ferne = spur_ferne(xz, w);
    let d = max(w, mix(0.002, 0.008, ferne));
    return vec2f(spur_form(xz + vec2f(d, 0.0), ferne) - spur_form(xz - vec2f(d, 0.0), ferne),
        spur_form(xz + vec2f(0.0, d), ferne) - spur_form(xz - vec2f(0.0, d), ferne)) / (2.0 * d);
}

// Neigung der Abweichung von der Grundform. Bei weniger als 2 mm je Bildpunkt
// zaehlt die volle Hoehe auf 1 mm, `ganz` ist dann die ganze Neigung.
struct Nahform { ab: vec2f, streuung: f32, ganz: vec2f, fein: f32 }
fn nah_neigung(xz: vec2f, dx: vec2f, dy: vec2f, breit: f32) -> Nahform {
    let uv = nah_uv(xz);
    // Der Filter des Reliefs laeuft um. An der Kante des Felds mischte er die Neigung von
    // der Seite gegenueber hinein, das gab eine dunkle Fuge.
    let rand = vec2f(min(breit / NAH + 1.0 / 2560.0, 0.5));
    let t = textureSampleGrad(nah_stufen_n, relief_filter, clamp(uv, rand, 1.0 - rand), dx / NAH, dy / NAH);
    var n = Nahform(t.xy, max(t.z - dot(t.xy, t.xy), 0.0), vec2f(0.0), clamp(2.0 - breit / 0.001, 0.0, 1.0));
    if n.fein > 0.0 {
        let e = vec2f(1.0 / 2560.0, 0.0);
        n.ganz = vec2f(
            textureSampleLevel(feld_nah_hoehe, feld_filter, uv + e.xy, 0.0).x - textureSampleLevel(feld_nah_hoehe, feld_filter, uv - e.xy, 0.0).x,
            textureSampleLevel(feld_nah_hoehe, feld_filter, uv + e.yx, 0.0).x - textureSampleLevel(feld_nah_hoehe, feld_filter, uv - e.yx, 0.0).x) / 0.002;
    }
    return n;
}
// Mittlerer Betrag der Abweichung in der Umgebung, in m.
fn nah_abweichung(xz: vec2f, stufe: f32) -> f32 {
    return textureSampleLevel(nah_stufen_n, feld_filter, nah_uv(xz), stufe).w;
}

// Ob hier oder in Richtung Sonne etwas im Nahfeld liegt, das Schatten wirft.
fn nah_gestoert(xz: vec2f) -> bool {
    let zur_sonne = bild.sonne_dt.xz / max(length(bild.sonne_dt.xz), 1e-3);
    return max(max(nah_abweichung(xz, 5.0), nah_abweichung(xz + zur_sonne * 0.09, 5.0)),
        max(nah_abweichung(xz + zur_sonne * 0.20, 5.0), nah_abweichung(xz + zur_sonne * 0.34, 5.0))) > 5e-5;
}

// Eigenschatten des Reliefs. Die Schattenkarten loesen Rippeln und Spurkanten bei
// tiefer Sonne nicht auf. Verfolgt den hoechsten Horizont in Sonnenrichtung.
fn relief_sicht(xz: vec2f, h0: f32, breit: f32, nah: bool, makro_g: vec2f, kraft: vec3f, spur: f32, ferne: f32) -> f32 {
    let s = bild.sonne_dt.xyz;
    let flach = length(s.xz);
    if s.y > 0.8 || flach < 1e-3 { return 1.0; }
    let r = s.xz / flach;
    let steil = s.y / flach;
    let anstieg = dot(makro_g, r);
    // Der Kachelraum ist ueber die paar Zentimeter fast gerade, eine Lage und
    // ihre Richtung genuegen fuer alle Proben.
    var a: ReliefOrt; var b: ReliefOrt;
    if !nah && kraft.x > 1e-5 { a = relief_ort(xz, WIND_RICHTUNG, 0u); }
    if !nah && kraft.y > 1e-5 { b = relief_ort(xz, WELLENRICHTUNG, 2u); }
    let ra = a.dx * r.x + a.dz * r.y;
    let rb = b.dx * r.x + b.dz * r.y;
    let tief = nah || spur > 0.0;
    // Sand liegt nirgends steiler als rund 35 Grad auf der Grundform. Steht die Sonne hoeher,
    // wirft kein Kamm einen Schatten.
    if !tief && steil - max(anstieg, 0.0) > 0.75 { return 1.0; }
    // Die grossen Mulden aendern sich ueber den kurzen Strahl kaum.
    var dellen = 0.0;
    if !nah && kraft.z > 1e-5 {
        dellen = dellenkraft(kraft, textureSampleLevel(relief_tex, relief_filter, xz / (RELIEF_KACHEL * MULDEN_MASS), 2, 0.0).x);
    }
    let n = select(7, 13, tief);
    var t = max(0.004, breit);
    let faktor = pow(select(0.13, 0.42, tief) / t, 1.0 / f32(n - 1));
    var hoch = -1.0;
    for (var i = 0; i < n; i++) {
        let w = max(breit, t * 0.12);
        var h = -h0;
        if nah {
            h += sand_hoehe(xz + r * t, w);
        } else {
            let stufe = log2(max(w, RELIEF_TEXEL) / RELIEF_TEXEL);
            h += anstieg * t;
            if kraft.x > 1e-5 { h += kraft.x * (textureSampleLevel(relief_tex, relief_filter, (a.p + ra * t) / RELIEF_KACHEL, 0, stufe).x - 0.5); }
            if kraft.y > 1e-5 { h += kraft.y * (textureSampleLevel(relief_tex, relief_filter, (b.p + rb * t) / RELIEF_KACHEL, 1, stufe).x - 0.4); }
            if kraft.z > 1e-5 {
                h += kraft.z * (textureSampleLevel(relief_tex, relief_filter,
                    (xz + r * t) / (RELIEF_KACHEL * MULDEN_MASS), 2, max(stufe - 1.38, 0.0)).x - 0.45);
                h += dellen * (textureSampleLevel(relief_tex, relief_filter,
                    (xz + r * t) / (RELIEF_KACHEL * DELLEN_MASS), 2, stufe + 1.69).x - 0.45);
            }
            if spur > 0.0 { h += spur_form(xz + r * t, ferne) * spur; }
        }
        hoch = max(hoch, h / t - steil);
        // Ganz im Schatten, dunkler wird es nicht.
        if hoch >= 0.035 { return 0.0; }
        t *= faktor;
    }
    return 1.0 - smoothstep(-0.035, 0.035, hoch);
}

// --- Koerner ----------------------------------------------------------------

fn streu3(p: vec3i) -> vec3u { return streuen(bitcast<vec3u>(p)); }
fn teil(u: vec3u) -> vec3f { return vec3f(u >> vec3u(8u)) / 16777216.0; }

// Ungeordnete Helligkeit der Koernung in der Groesse eines Bildpunkts. Die Zellen
// liegen fest in der Welt, zwei benachbarte Groessen werden ueberblendet. Jede
// Groesse ist anders gedreht, sonst zeichnen flache Blicke das Raster nach.
fn sprenkel(xz: vec2f, breit: f32, schmal: f32) -> f32 {
    let mittel = max(sqrt(breit * schmal), breit * 0.2);
    let l = log2(max(mittel * 1.3, 0.0006) / 0.0006);
    let k = floor(l);
    var summe = 0.0;
    for (var i = 0; i < 2; i++) {
        let nr = k + f32(i);
        let zelle = 0.0006 * exp2(nr);
        let w0 = 0.6 + 2.4 * nr;
        let q = vec2f(xz.x * cos(w0) + xz.y * sin(w0), xz.y * cos(w0) - xz.x * sin(w0)) / zelle;
        let c = vec2i(floor(q));
        let f = smoothstep(vec2f(0.0), vec2f(1.0), fract(q));
        let s = i32(nr) + 100;
        let a = zufall3(vec3i(c, s)).x; let b = zufall3(vec3i(c + vec2i(1, 0), s)).x;
        let d = zufall3(vec3i(c + vec2i(0, 1), s)).x; let e = zufall3(vec3i(c + vec2i(1, 1), s)).x;
        let w = mix(mix(a, b, f.x), mix(d, e, f.x), f.y) * 2.0 - 1.0;
        summe += w * exp2(-0.62 * nr) * select(1.0 - fract(l), fract(l), i == 1);
    }
    return summe * sqrt(mittel / breit);
}

// Farbe eines Korns als Vielfaches der Sandfarbe: Quarz, Feldspat, Muschel,
// Eisenhaut und dunkle Schwerminerale. In Kalksand Koralle, Schalen, rosa Splitter und
// wenig Graues. Im Mittel 1.
fn kornfarbe(z: vec3f) -> vec3f {
    if sand_dunkel <= 0.0 { return kornfarbe_hell(z); }
    if fract(5.3 * z.x + 3.1 * z.y) < sand_dunkel { return vec3f(0.051, 0.050, 0.049) * (0.6 + 0.8 * z.y) / sand_grundton; }
    return kornfarbe_hell(z) * ansicht.sand.xyz * (1.0 - 0.4 * sand_dunkel) / sand_grundton;
}
// 1 am Meer, 0 weiter im Land. Nur wo Wellen auflaufen, gibt es Spuelsaeume, Rinnen und
// Hochwasserlinien.
var<private> sand_meer: f32 = 1.0;
// Anteil dunkler Lavakoerner am Ort und mittlerer Ton des trockenen Sands dort.
var<private> sand_dunkel: f32 = 0.0;
var<private> sand_grundton: vec3f = vec3f(1.0);
fn kornfarbe_hell(z: vec3f) -> vec3f {
    if ansicht.sand.w > 0.5 {
        if z.x < 0.45 { return vec3f(1.02, 1.00, 0.98) * (0.70 + 0.55 * z.y); }
        if z.x < 0.70 { return vec3f(1.14, 1.16, 1.19) * (0.80 + 0.35 * z.y); }
        if z.x < 0.90 { return vec3f(1.12, 0.91, 0.84) * (0.65 + 0.60 * z.y); }
        if z.x < 0.97 { return vec3f(1.24, 1.30, 1.36); }
        return vec3f(0.55, 0.52, 0.50) * (0.6 + 0.8 * z.y);
    }
    if z.x < 0.42 { return vec3f(1.00, 1.03, 1.08) * (0.60 + 0.75 * z.y); }
    if z.x < 0.62 { return vec3f(1.34, 1.42, 1.62) * (0.80 + 0.45 * z.y); }
    if z.x < 0.80 { return vec3f(1.10, 0.82, 0.55) * (0.55 + 0.70 * z.y); }
    if z.x < 0.88 { return vec3f(1.75, 1.98, 2.45) * (0.85 + 0.25 * z.y); }
    return vec3f(0.30, 0.29, 0.31) * (0.6 + 1.0 * z.y);
}

// Wie weit die Oberflaeche ueber oder unter der unberuehrten liegt, in m. Die
// Grundform des Nahfelds sinkt beim Umzug mit einer Grube mit und verraet das nicht.
fn verlegt(xz: vec2f, h: f32) -> f32 {
    let n = i32(textureDimensions(grob_flaeche).x);
    let g = feld_uv(xz) * f32(n) - 0.5;
    let c = vec2i(floor(g));
    let f = g - floor(g);
    var y = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let q = (c + vec2i(k & 1, k >> 1)) & vec2i(n - 1);
        y[k] = ruhe[q.y * n + q.x];
    }
    let reihen = mix(y.xz, y.yw, f.x);
    return abs(h - mix(reihen.x, reihen.y, f.y));
}

// Umkehrlinien frueherer Auflaeufe: Bogen neben Bogen, der juengste zuunterst. Ein
// hoeherer juengerer Auflauf hat die aelteren unter sich weggewischt. x Linie, y
// dunkles Mineralband dahinter, z Anteil an Tang.
fn umkehrlinien(xz: vec2f, h: f32) -> vec3f {
    var a = vec3f(0.0);
    if h < 0.22 || h > 0.70 { return a; }
    var weg = 1.0;
    for (var i = 0; i < 5; i++) {
        let s = 90u + u32(i) * 3u;
        let x = xz.x + 13.7 * f32(i);
        // Zungen sind breite Boegen mit spitzen Kehlen dazwischen.
        let zunge = 1.0 - abs(farbwert(vec2f(x / 2.9, 0.5 * f32(i)), s, 0.0)) * 1.6;
        // Liegt die Stelle sicher ueber oder unter der Linie, erspart das zwei
        // Rauschwerte. Unter ihr ist alles Aeltere weggewischt.
        let grob = h - (0.285 + 0.050 * f32(i) + 0.055 * zunge);
        if grob > 0.037 { continue; }
        if grob < -0.037 { break; }
        let hoch = 0.285 + 0.050 * f32(i) + 0.055 * zunge + 0.012 * farbwert(vec2f(x / 0.55, xz.y / 2.0), s + 1u, 0.0);
        let d = h - hoch;
        let dicht = smoothstep(-0.30, 0.25, farbwert(vec2f(x / 1.3, f32(i)), s + 2u, 0.0));
        a.x = max(a.x, weg * dicht * exp(-pow(d / 0.0042, 2.0)));
        a.y = max(a.y, weg * dicht * smoothstep(-0.013, -0.003, d) * (1.0 - smoothstep(-0.003, 0.002, d)));
        a.z = max(a.z, weg * step(3.0, f32(i)) * dicht * exp(-pow(d / 0.004, 2.0)));
        weg *= smoothstep(-0.002, 0.003, d);
        if weg <= 0.0 { break; }
    }
    return a;
}

// Anteil eines Steins am Ort, der aus dem Sand ragt, weich ueber eine Zelle.
fn stein_da(xz: vec2f, h: f32) -> f32 {
    let uv = feld_uv(xz);
    let f = fract(uv * 2048.0 - 0.5);
    let g = step(vec4f(h + 0.006), textureGather(0, feld_hindernis, feld_ring, uv));
    return mix(mix(g.w, g.z, f.x), mix(g.x, g.y, f.x), f.y);
}

// Wie nahe Wasser steht, 1 am Rand bis 0 in rund 25 cm. So weit saugt sich der Sand
// voll und spuelen die letzten Zungen, der Rand ist zackig.
fn wasser_da(xz: vec2f) -> bool {
    if hat_blatt() {
        // Die Felder liegen hier, wo sie rechnen, und nirgends sonst. Ein Vertreter am
        // Nullpunkt traefe eine fremde Stelle, und der Strand waere als Rechteck nass.
        if bis_rand(xz, bild.bereich.xy) < 0.0 { return land_wasserlage(xz) > 0.0 || land_hoehe(xz) < 0.0; }
        let uv = feld_uv(xz);
        return max(textureSampleLevel(feld_wasser, feld_ring, uv, 0.0).x, 4.0 * textureSampleLevel(feld_feuchte, feld_ring, uv, 0.0).y) > 0.0006;
    }
    let v = vertreter(xz);
    let uv = feld_uv(v.xz);
    // Die Zunge laeuft in einen Film aus, den nur noch der Sand fuehrt.
    let wasser = mix(textureSampleLevel(feld_wasser, feld_ring, uv, 0.0).x, textureSampleLevel(feld_wasser_fern, feld_ring, uv, 0.0).x, v.fern);
    return max(wasser, 4.0 * textureSampleLevel(feld_feuchte, feld_ring, uv, 0.0).y) > 0.0006;
}
fn wassersaum(xz: vec2f, hang: vec2f) -> f32 {
    // Jedes Korn sucht in etwas anderer Richtung. Mit einer einzigen stuende neben
    // jeder Zunge ein gerader Strich, wo der Blick an ihr vorbeigeht.
    let gerade = normalize(-hang + vec2f(0.0, -0.05));
    let dreh = 0.9 * farbwert(xz / 0.007, 94u, 0.0) + 0.4 * farbwert(xz / 0.06, 95u, 0.0);
    let hinab = vec2f(gerade.x * cos(dreh) - gerade.y * sin(dreh), gerade.x * sin(dreh) + gerade.y * cos(dreh));
    let uneben = 1.0 + 0.9 * farbwert(xz / 0.42, 92u, 0.0) + 0.5 * farbwert(xz / 0.11, 93u, 0.0);
    var trocken = 0.0;
    for (var i = 0; i < 4; i++) {
        var wasser = array<f32, 4>(0.02, 0.07, 0.14, 0.24)[i];
        if !wasser_da(xz + hinab * wasser * uneben) { trocken = wasser; continue; }
        // Den Rand genau suchen. Aus den Proben allein entstuenden Stufen, die ihn wie
        // Hoehenlinien nachzeichnen.
        for (var k = 0; k < 4; k++) {
            let mitte = 0.5 * (trocken + wasser);
            if wasser_da(xz + hinab * mitte * uneben) { wasser = mitte; } else { trocken = mitte; }
        }
        return 1.0 - smoothstep(0.0, 0.24, wasser);
    }
    return 0.0;
}

const ABLAUF_STAERKE = 1.0;
// Rinnen des ablaufenden Wassers, rund einen Millimeter tief: xy Neigung, z Hoehe
// etwa -1..1. Jedes Feld von 0,7 m hat eigene Richtung um das Gefaelle, Breite und
// Laenge. Ein einziges gestrecktes Muster saehe gezogen aus.
fn ablauf(xz: vec2f, hang: vec2f, h: f32, breit: f32) -> vec3f {
    let bergab = normalize(-hang + vec2f(0.0, -0.16));
    let quer = vec2f(-bergab.y, bergab.x);
    // An einem Stein teilt sich der Strom. Dahinter liegt eine stille Schleppe, an
    // ihren Raendern graebt er tiefer.
    var schleppe = 0.0;
    var rand = 0.0;
    for (var i = 0; i < 3; i++) {
        let weit = 0.05 + 0.085 * f32(i);
        let oben = xz - bergab * weit;
        let a = stein_da(oben + quer * 0.028, h);
        let b = stein_da(oben - quer * 0.028, h);
        let k = 1.0 - 0.30 * f32(i);
        schleppe = max(schleppe, min(a, b) * k);
        if abs(a - b) * k > abs(rand) { rand = (a - b) * k; }
    }
    let q = (xz + 0.10 * rausch2(xz / 0.5, 74u).xy) / 0.7;
    let c = vec2i(floor(q));
    let f = smoothstep(vec2f(0.0), vec2f(1.0), fract(q));
    var summe = vec3f(0.0);
    var gewicht = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let z = zufall3(vec3i(c + o, 751));
        let y = zufall3(vec3i(c + o, 752));
        let g = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        let w = (z.x - 0.5) * 0.7;
        let r = vec2f(bergab.x * cos(w) - bergab.y * sin(w), bergab.x * sin(w) + bergab.y * cos(w));
        let s = vec2f(-r.y, r.x);
        // Um die Feldmitte gemessen, sonst scherte eine kleine Drehung das Muster.
        let d = xz - (vec2f(c + o) + 0.5) * 0.7;
        let l = dot(d, r);
        let b = dot(d, s) + 0.030 * sin(l * (5.0 + 6.0 * y.y) + 6.3 * y.z);
        let breite = mix(0.020, 0.075, z.y * z.y);
        let laenge = mix(0.16, 0.60, z.z);
        let scharf = 1.0 - smoothstep(0.30 * breite, 1.1 * breite, breit);
        let n = rausch2(vec2f(b / breite, l / laenge) + z.xy * 97.0, 76u);
        let stark = g * scharf * (0.35 + 0.9 * y.x);
        // Breite Rinnen sind auch tiefer, die Neigung bleibt aehnlich.
        summe += stark * vec3f((s * n.x + r * n.y * breite / laenge) * 0.024, n.z);
        gewicht += g * g;
    }
    let still = 1.0 - 0.85 * schleppe;
    let a = summe / sqrt(gewicht) * still;
    return vec3f(a.xy + quer * rand * 0.050 * (1.0 - smoothstep(0.008, 0.025, breit)), 1.5 * a.z - 0.7 * abs(rand)) * ABLAUF_STAERKE;
}

struct Korn { farbe: vec3f, neigung: vec2f, tief: f32 }

// Einzelne Koerner als naechste Punkte in einem gestreuten Raster. Die Schicht
// haengt an der Hoehe: Wo Sand abgetragen wird, kommen andere Koerner hervor.
fn koerner(p: vec3f, groesse: f32) -> Korn {
    let q = p.xz / groesse;
    let lage = i32(floor(p.y / 0.0021));
    let c = vec2i(floor(q));
    var best = 9.0;
    var zweit = 9.0;
    var wer = vec3u(0u);
    var weg = vec2f(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let u = streu3(vec3i(c + vec2i(i, j), lage));
            let z = teil(u);
            let d = vec2f(c + vec2i(i, j)) + 0.12 + 0.76 * z.xy - q;
            // Verschieden grosse Koerner: Abstand mit eigenem Mass.
            let a = length(d) - 0.42 * z.z * z.z;
            if a < best { zweit = best; best = a; wer = u; weg = d; } else { zweit = min(zweit, a); }
        }
    }
    let z = teil(streuen(wer));
    let rand = clamp((zweit - best) * 2.2, 0.0, 1.0);
    // Kugelige Oberseite plus eigene Kippung.
    let kippen = (teil(wer.yzx).xy - 0.5) * 0.9;
    return Korn(kornfarbe(z), weg * 1.5 * (1.0 - 0.4 * rand) + kippen, rand);
}

// Muschelgrus, Steinchen und Pflanzenreste. Jede Zelle traegt hoechstens ein Stueck.
struct Stueck { drin: f32, farbe: vec3f, neigung: vec2f, hoehe: f32 }
fn grus(xz: vec2f, zelle: f32, dichte: f32, saat: i32) -> Stueck {
    let q = xz / zelle;
    let c = vec2i(floor(q));
    let u = streu3(vec3i(c, saat));
    let z = teil(u);
    var s = Stueck(0.0, vec3f(1.0), vec2f(0.0), 0.0);
    if z.x > dichte { return s; }
    let y = teil(streuen(u));
    let r = 0.10 + 0.17 * y.x * y.x;
    let w = z.y * 2.0 * PI;
    let d = (fract(q) - (0.32 + 0.36 * vec2f(z.z, y.z)));
    var v = vec2f(d.x * cos(w) + d.y * sin(w), -d.x * sin(w) + d.y * cos(w)) / r;
    let sorte = teil(streuen(u.zxy)).x;
    // Halme und Bruchstuecke sind lang, Schalen breit, Steinchen rund.
    let lang = select(select(1.0, 1.5, sorte < 0.62), 3.6, sorte > 0.86);
    v.y *= lang;
    v += 0.12 * sin(vec2f(v.y, v.x) * 5.0 + z.z * 9.0);
    let a = length(v);
    if a > 1.0 { s.hoehe = a; return s; }
    s.drin = 1.0;
    if sorte < 0.62 {
        // Schalen: weiss bis rosa, mit Zuwachsstreifen.
        let ton = mix(vec3f(0.80, 0.76, 0.68), vec3f(0.62, 0.42, 0.34), step(0.72, y.y));
        s.farbe = ton * (0.80 + 0.05 * sin(a * a * 21.0) + 0.2 * y.z);
    } else if sorte < 0.86 {
        s.farbe = mix(vec3f(0.10, 0.10, 0.11), vec3f(0.36, 0.31, 0.26), y.y);
    } else {
        s.farbe = mix(vec3f(0.055, 0.035, 0.020), vec3f(0.17, 0.11, 0.055), y.y);
    }
    // Neigung der Kuppel im Weltraum.
    let k = v * vec2f(1.0, lang) * (0.35 + 0.75 * smoothstep(0.55, 1.0, a));
    s.neigung = vec2f(k.x * cos(w) - k.y * sin(w), k.x * sin(w) + k.y * cos(w));
    s.hoehe = 0.0;
    return s;
}

// Glitzern: Wie viele gluecklich gekippte Kornflaechen liegen im Bildpunkt?
// Zelle und Halbvektor werden gerastert, damit derselbe Fleck dieselbe Antwort
// gibt. `m` ist die Neigung gegen die Oberflaeche, bei der eine Flaeche die Sonne
// ins Auge wirft. Liefert die Glanzstaerke im Verhaeltnis zur Einstrahlung.
fn glitzern(xz: vec2f, breit: f32, m: vec2f) -> f32 {
    let feld = 0.0045;
    let l = max(log2(breit * 1.4 / feld), 0.0);
    let zelle = feld * exp2(floor(l));
    let c = vec2i(floor(xz / zelle));
    let u = streu3(vec3i(c, 7001 + i32(floor(l))));
    let z = teil(u);
    let ort = (fract(xz / zelle) - (0.2 + 0.6 * z.xy)) * zelle;
    let schritt = 0.050;
    let r = m / schritt + z.yz * 7.0;
    let kiste = floor(r);
    let nah = 1.0 - 2.0 * length(fract(r) - 0.5);
    if nah <= 0.0 { return 0.0; }
    let anzahl = zelle * zelle / (feld * feld);
    let streuung = 0.30;
    let p = exp(-dot(m, m) / (2.0 * streuung)) / (2.0 * PI * streuung) * schritt * schritt;
    let y = teil(streu3(vec3i(vec2i(kiste) + c * 31, i32(u.x & 0xffffu))));
    if y.x > 1.0 - exp(-anzahl * p * 2.6) { return 0.0; }
    // Ein Korn von 0,4 mm fuellt nur einen Teil des Bildpunkts.
    let korn = 0.00042 * (0.7 + 0.8 * y.y);
    let fleck = max(breit, korn);
    if max(abs(ort.x), abs(ort.y)) > max(korn, breit * 0.75) { return 0.0; }
    return 26.0 * (korn * korn) / (fleck * fleck) * smoothstep(0.0, 0.5, nah);
}

// --- Oberflaeche ------------------------------------------------------------

// Ein Wasserfilm wirft gestreutes Licht zum Teil zurueck, das dunkelt und saettigt.
// Wie stark ein Korn dunkelt, haengt an seiner Helligkeit. Der Farbton kommt aus
// `mittel`, der Farbe ohne einzelne Koerner: Das Licht geht im Film durch viele
// Koerner. Rechnete man beides je Korn, leuchteten helle orange.
fn nassfarbe(a: vec3f, mittel: vec3f, p: f32) -> vec3f {
    let grau = vec3f(0.2126, 0.7152, 0.0722);
    let korn = (1.0 - p * dot(mittel, grau)) / (1.0 - p * min(dot(a, grau), 1.0));
    return 0.98 * (1.0 - p) * a / (1.0 - p * mittel) * korn;
}

fn normale_aus(g: vec2f) -> vec3f { return normalize(vec3f(-g.x, 1.0, -g.y)); }

// Dreht die Normale so, dass genau der Anteil `sicht` des Sonnenlichts bleibt.
// So erreicht der feine Eigenschatten das Licht ueber den gemeinsamen Bildpuffer.
fn beschatten(n: vec3f, sicht: f32) -> vec3f {
    let l = bild.sonne_dt.xyz;
    let c = dot(n, l);
    if c <= 0.0 || sicht > 0.999 { return n; }
    let quer = n - l * c;
    let laenge = length(quer);
    if laenge < 1e-3 { return n; }
    let neu = c * sicht;
    return quer / laenge * sqrt(1.0 - neu * neu) + l * neu;
}

// Erster Zug. Die Netzquadrate sind in der Ferne flacher als ein Bildpunkt. Rechnete
// jedes gleich seine Farbe, liefe sie je Vierergruppe mehrfach. Hier entsteht nur, was
// `sand_farbe` danach je Bildpunkt braucht.
const VORAB = 1.0;
@fragment fn sand_lage(e: SandAus) -> BildAus {
    // Kein fertiger Stoff laesst alles Licht durch, daran ist der Sand erkennbar.
    // Daneben steht, welcher Zug ihn zeichnet. So pruefen die Zuege das nicht jeder selbst.
    let zug = f32(zug_bei(e.ort, dpdx(e.ort.xz), dpdy(e.ort.xz))) / 255.0;
    return BildAus(vec4f(0.0), vec2f(0.0), vec4f(0.0, zug, VORAB, 1.0 / 255.0), bewegung_von(e.ort, e.ort));
}

@group(3) @binding(0) var vorab_tiefe: texture_depth_2d;
@group(3) @binding(1) var vorab_stoff: texture_2d<f32>;

fn vorab_sand(p: vec2i) -> bool { return ist_vorab(textureLoad(vorab_stoff, p, 0)); }
fn ist_vorab(s: vec4f) -> bool {
    return s.z == VORAB && s.w > 0.5 / 255.0 && s.w < 1.5 / 255.0;
}
fn vorab_ort(p: vec2i) -> vec3f {
    return welt_aus_tiefe((vec2f(p) + 0.5) * bild.aufloesung.zw, textureLoad(vorab_tiefe, p, 0));
}
// Weg auf dem Sand bis zum naechsten Bildpunkt in Richtung `o`. Von beiden Nachbarn
// gilt der naehere, hinter einer Kuppe geht es sonst weit weg weiter.
fn vorab_schritt(p: vec2i, hier: vec3f, o: vec2i) -> vec2f {
    var weg = vec3f(1e6);
    if vorab_sand(p - o) { weg = hier - vorab_ort(p - o); }
    if vorab_sand(p + o) {
        let b = vorab_ort(p + o) - hier;
        if dot(b, b) < dot(weg, weg) { weg = b; }
    }
    if weg.x < 1e6 { return weg.xz; }
    // Zwischen zwei Halmen liegt nebenan kein Sand. Dann gilt ebener Boden.
    let auge = bild.auge_zeit.xyz;
    let r = welt_aus_tiefe((vec2f(p + o) + 0.5) * bild.aufloesung.zw, 0.01) - auge;
    return r.xz * (hier.y - auge.y) / min(r.y, -1e-3) + auge.xz - hier.xz;
}

struct SandBildAus { @location(0) farbe: vec4f, @location(1) normale: vec2f, @location(2) stoff: vec4f }
// Fuer Nachbarn im Viererblock, die kein Sand sind. Geschrieben wird davon nichts.
const DANEBEN = SandBildAus(vec4f(0.0), vec2f(0.0), vec4f(0.0));
// Ob der Nachbar im Viererblock auch Boden ist, waagrecht und senkrecht. Wer keiner ist, kehrt
// frueh zurueck, und seine Werte sind danach unbestimmt.
var<private> nachbar: vec2<bool> = vec2<bool>(true);
fn nachbarn_merken(da: bool) {
    nachbar = vec2<bool>(da && dpdxFine(f32(da)) == 0.0, da && dpdyFine(f32(da)) == 0.0);
}

// Sortiert die Bildpunkte vor: Jeder bekommt als Tiefe den Zug, der ihn zeichnet. Danach
// laesst die Karte alle anderen weg, bevor ein Shader beginnt, und rechnet in vollen Gruppen.
// Verwirft erst der Shader, rechnen die verworfenen Punkte mit.
// Die Werte stehen auch in `ZUEGE` in aussehen.rs und sind ohne Rundung darstellbar.
@fragment fn zug_tiefe(@builtin(position) pos: vec4f) -> @builtin(frag_depth) f32 {
    let p = vec2i(pos.xy);
    let vorab = textureLoad(vorab_stoff, p, 0);
    if !ist_vorab(vorab) { return 0.0; }
    let zug = u32(vorab.y * 255.0 + 0.5);
    if zug == DECKE || zug == DECKE_HAENGT { return 0.5; }
    // `FELSZUG` in erde_bild.wgsl. Auch freigelegter Fels gehoert dazu.
    if zug == 64u { return 0.875; }
    if ansicht.aushub.x > 0.0 && umgegraben_bei(vorab_ort(p)) { return 0.625; }
    return select(0.375, 0.75, zug == 8u);
}

@fragment fn sand_farbe(@builtin(position) pos: vec4f) -> SandBildAus {
    let p = vec2i(pos.xy);
    let vorab = textureLoad(vorab_stoff, p, 0);
    let da = ist_vorab(vorab);
    nachbarn_merken(da);
    if !da { return DANEBEN; }
    let ort = vorab_ort(p);
    let dx = vorab_schritt(p, ort, vec2i(1, 0));
    let dy = vorab_schritt(p, ort, vec2i(0, 1));
    let b = boden_bild(ort, dx, dy, Lage(0.0, vec2f(0.0), vec4f(0.0)));
    return SandBildAus(b.farbe, b.normale, b.stoff);
}

// Umkehrung der Schwelle in glanz.wgsl: Dort gilt `smoothstep(0.55, 0.95, x)`.
fn spiegelstufe(s: f32) -> f32 {
    if s <= 0.0 { return 0.0; }
    return 0.55 + 0.40 * (0.5 - sin(asin(clamp(1.0 - 2.0 * s, -1.0, 1.0)) / 3.0));
}

// Bei Steinen gilt zum Teil `an` die Neigung der sichtbaren Oberflaeche. Was sonst
// aus dem Nahfeld kommt, kennt nur den Sand unter dem Stein.
struct Lage { an: f32, g: vec2f, nass: vec4f }

// Was ueber dem Sand liegt, Kies oder Gras, siehe `sand_obenauf`.
struct Obenauf { f: StoffFlaeche, g: vec2f, offen: f32 }

fn sand_bild(ort: vec3f, dx: vec2f, dy: vec2f, lage: Lage) -> BildAus {
    let xz = ort.xz;
    let art = sandart_bei(xz);
    sand_dunkel = 0.0;
    if art.x > 0.0 { sand_dunkel = stoff_sandzungen(StoffOrt(ort, vec3f(0.0, 1.0, 0.0), sqrt(length(dx) * length(dy)), 0.37, 0.6, 0.0, vec3f(0.0, -1.0, 0.0)), art.x); }
    sand_grundton = stoff_sandmittel(sand_dunkel, ansicht.sand.xyz);
    let breit = max(length(dx), length(dy));
    let schmal = min(length(dx), length(dy));
    let mittel = sqrt(breit * max(schmal, 1e-6));
    let abstand = distance(ort, bild.auge_zeit.xyz);
    let blick = (bild.auge_zeit.xyz - ort) / abstand;

    let fern = fernanteil(xz);
    let nah = im_nahfeld(xz);
    let m = makro(xz);
    var zone = zone_bei(xz, m.h);
    var nass = vec4f(0.0);
    if fern > 0.0 {
        if hat_blatt() {
            // Wie ein neuer Streifen, siehe `anfangen` in grob.wgsl.
            let saum = auflaufsaum(xz, meer_genetzt(), uferlinie[68]);
            nass = vec4f(randfeuchte(m.h, xz, vec2f(erde_bei(xz).x, ERDFEUCHTE), saum), grundwasserfilm(m.h), 0.0, 0.0);
        } else if m.h < 0.9 {
            nass = textureSampleLevel(feld_feuchte, feld_ring, feld_uv(wellenort(xz, m.h)), 0.0);
        } else {
            nass = vec4f(startfeuchte(m.h, xz, vec2f(erde_bei(xz).x, ERDFEUCHTE)), grundwasserfilm(m.h), 0.0, 0.0);
        }
    }
    if fern < 1.0 {
        nass = mix(textureSampleLevel(feld_feuchte, feld_ring, feld_uv(xz), 0.0), nass, fern);
    }
    if nah {
        nass.x = textureSampleLevel(feld_nah_feuchte, feld_filter, nah_uv(xz), 0.0).x;
        nass.y = max(nass.y + textureSampleLevel(nah_zusatz, feld_filter, nah_uv(xz), 0.0).x, 0.0);
    }
    // Zwischen Erde und Sand mischt das Feld die Feuchte beider. Der Sand dazwischen ist
    // trocken, solange nur die Erde feucht ist.
    let daneben = erde_bei(xz).x * select(ERDFEUCHTE, erdfeuchte(waldboden_bei(xz).y), hat_waldboden());
    nass.x = max(nass.x - daneben, 0.0) / max(1.0 - daneben, 0.1);
    // Regen naesst ueberall, es zaehlt der groessere Wert.
    var regen = vec4f(0.0);
    var im_regen = 0.0;
    if bild.nass[NASS_SAND].x + bild.nass[NASS_SAND].y > 0.0 {
        let hinauf = normalize(vec3f(-m.g.x, 1.0, -m.g.y));
        im_regen = regen_frei(ort, hinauf, 0.0, 0.2);
        regen = regen_nass_fein(NASS_SAND, hinauf, ort, breit, im_regen);
    }
    // Benetzter Sand haelt gut die Haelfte seines Porenwassers, unter dem Film mehr.
    nass.x = max(nass.x, (0.58 + 0.85 * regen.y) * regen.x);
    nass = mix(nass, lage.nass, lage.an);
    // Form und Schatten rechnen ganz und mischen erst am Ende. Halb abgeschwaecht
    // beschattete sich die Form selbst.
    zone.w *= 1.0 - lage.an;

    // Form
    var kraft = relief_kraft(zone, m.h, erde_bei(xz).x);
    // Neben dem Gebiet geht der Strand der Insel ohne gerechnete Rippeln weiter.
    if hat_blatt() { kraft *= smoothstep(0.0, 7.0, bis_rand(xz, bild.bereich.xy)); }
    var spur = 0.0;
    var gestoert = 0.0;
    var form = relief_neigung(xz, dx, dy, kraft);
    form.g += m.g;
    if nah {
        let n = nah_neigung(xz, dx, dy, breit);
        form.g = mix(form.g + n.ab, n.ganz, n.fein);
        form.streuung += n.streuung;
        gestoert = smoothstep(0.0006, 0.004, nah_abweichung(xz, 1.0));
        form.relief = mix(form.relief, 0.5, gestoert);
    } else {
        spur = zone.z * (1.0 - smoothstep(0.010, 0.025, mittel));
        if spur > 0.0 { form.g += spur_neigung(xz, mittel) * spur; }
    }
    // Saeume, Rinnen und die Toenung der Windrippeln gehoeren zur alten Oberflaeche.
    // Am Grund einer Grube und auf einem Haufen liegt frischer Sand.
    var versatz = 0.0;
    if fern < 1.0 { versatz = verlegt(xz, m.h) * (1.0 - fern); }
    let frisch = smoothstep(0.012, 0.035, versatz);
    form.relief = mix(form.relief, 0.5, frisch * zone.x);
    form.g = mix(form.g, lage.g, lage.an);
    form.streuung *= 1.0 - lage.an;
    // Einschlaege der Tropfen, solange kein Film sie fuellt.
    if bild.boden.z > 0.0 {
        let offen = (1.0 - lage.an) * (1.0 - smoothstep(0.00005, 0.0004, nass.y));
        let krater = regen_krater(xz, breit) * offen * im_regen;
        form.g += krater.xy;
        form.streuung += krater.z;
    }
    // Regenwasser steht zuerst in den Taelern der Rippeln und in flachen Mulden.
    if regen.y > 0.0 {
        let mulden = 0.65 * farbwert(xz / 0.85, 88u, breit / 0.85) + 0.35 * farbwert(xz / 0.19, 89u, breit / 0.19);
        nass.y = max(nass.y, regen_stand(regen.y, form.relief, length(m.g), mulden) * (1.0 - lage.an));
    }

    // Feuchte: Kaemme und Koerner trocknen zuerst, der Rand wird unregelmaessig.
    // An steilen Waenden laufen die Koerner mit der Hoehe weiter, sonst zoegen sie
    // sich zu Streifen.
    let steil = length(form.g);
    let kornort = xz + form.g / max(steil, 1e-3) * (ort.y - m.h) * smoothstep(0.8, 1.6, steil);
    let korn_z = sprenkel(kornort, breit, schmal);
    if m.h > -0.2 && m.h < 0.8 && breit < 0.08 && am_wasser() {
        // Durchnaessten Sand unter Wasser macht der Saum nicht nasser.
        var saum = 0.0;
        if lage.an < 1.0 && (nass.x < 0.97 || nass.y < 0.00030) { saum = wassersaum(xz, m.g) * (1.0 - lage.an); }
        // Im Kolk am Stein steht das letzte Wasser.
        var kolk = 0.0;
        if zone.z > 0.0 && zone.x < 0.2 && nass.x > 0.20 && (nass.x < 0.85 || nass.y < 0.00022) {
            kolk = clamp(-spur_form(xz, spur_ferne(xz, mittel)) * zone.z / 0.006, 0.0, 1.0) * (1.0 - smoothstep(0.0, 0.2, zone.x)) * smoothstep(0.20, 0.50, nass.x);
        }
        nass.x = max(nass.x, max(0.97 * smoothstep(0.05, 0.75, saum), 0.85 * kolk));
        nass.y = max(nass.y, max(0.00030 * smoothstep(0.55, 0.95, saum), 0.00022 * smoothstep(0.45, 1.0, kolk)));
    }
    let feucht = clamp(nass.x + 0.05 * korn_z - 0.06 * (form.relief - 0.5) * step(0.06, nass.x), 0.0, 1.0);
    let feuchtkraft = 0.42 * smoothstep(0.05, 0.16, feucht) + 0.58 * smoothstep(0.12, 0.58, feucht);
    let sattkraft = smoothstep(0.72, 0.98, feucht);
    // Der Film deckt zuerst die Zwischenraeume, dann die Koerner.
    let film = smoothstep(0.00005, 0.00042, nass.y * (1.0 + 0.5 * korn_z));
    // Ist jede Pore voll, steht das Wasser zwischen den Koernern fast buendig. Auch
    // ohne freien Film spiegelt der Sand dann, etwas weicher. Laeuft er leer, werden die
    // Kaemme zuerst stumpf, in flachen Mulden haelt sich der Glanz.
    // Je Abruf drei Lagen, jede halb so weit: 0,88 bis 0,22 m und 3,7 bis 0,93 m.
    let fein_lagen = 1.29 * stoff_abruf(vec3f(xz / 0.88, 3.3), breit / 0.88).xyz;
    let grob_lagen = 1.29 * stoff_abruf(vec3f(xz / 3.7, 5.7), breit / 3.7).xyz;
    let lagen = 0.6 * fein_lagen.x + 0.4 * fein_lagen.z;
    let voll = smoothstep(0.80, 0.97, nass.x - 0.10 * (form.relief - 0.5) - 0.07 * lagen) * (1.0 - smoothstep(0.12, 0.35, length(form.g)));
    let spiegel = max(film, 0.62 * voll);

    // Koernung
    // Hell und dunkel, dazu ein Hauch Farbe aus einer zweiten, versetzten Lage.
    let bunt = sprenkel(kornort + 7.31, breit, schmal);
    // Die Streuung ist schief wie im Foto: viele mittlere, wenige sehr dunkle und
    // helle Koerner. Der Abzug haelt das Mittel.
    // Der Wind traegt feines Korn fort: Kaemme und ausgeblasene Flecken sind grob,
    // Taeler und Verwehungen fein.
    // Wie `ausgeblasen`, hier nur fuer Farbe und Korn.
    let gefangen = bueschelwind(xz);
    let laengs = vec2f(dot(xz, WIND_RICHTUNG), dot(xz, vec2f(-WIND_RICHTUNG.y, WIND_RICHTUNG.x)));
    let wind = mix(farbwert(laengs / vec2f(17.0, 6.5), 88u, breit / 6.5), select(-0.35, 0.7, gefangen > 0.0), abs(gefangen));
    let sorte = clamp(0.5 + 0.9 * (form.relief - 0.5) * step(1e-4, kraft.x) + 0.7 * wind + 0.5 * grob_lagen.y + 0.5 * fein_lagen.y, 0.0, 1.0);
    // Unter Wasser brechen Koerner und Zwischenraeume das Licht fast gleich.
    let kalk = ansicht.sand.w;
    let streu = (1.0 - 0.4 * kalk) * mix(1.0, 1.62, sorte) * (1.0 + 0.2 * feuchtkraft) * (1.0 - 0.45 * spiegel) * korn_z;
    var ton = vec3f(exp(streu - 0.10 * (1.0 - 0.6 * kalk))) * (1.0 + 0.34 * bunt * vec3f(0.6, -0.1, -1.0));
    var kornneigung = vec2f(0.0);
    let einzeln = 1.0 - smoothstep(0.00022, 0.00065, breit);
    if einzeln > 0.0 {
        let k = koerner(vec3f(kornort.x, ort.y, kornort.y), 0.00062);
        ton = mix(ton, k.farbe * mix(0.45, 1.12, k.tief), einzeln);
        kornneigung = k.neigung * einzeln;
    }
    // Grobe Koerner von rund 1,5 mm bleiben laenger einzeln sichtbar.
    let grob = (1.0 - smoothstep(0.0006, 0.0022, breit)) * smoothstep(-0.15, 0.55, sorte);
    if grob > 0.0 {
        let q = xz / 0.0040;
        let z = zufall3(vec3i(vec2i(floor(q)), i32(floor(ort.y / 0.004)) + 900));
        let d = fract(q) - (0.3 + 0.4 * z.yz);
        let y = zufall3(vec3i(vec2i(floor(q)), 901));
        let r = 0.12 + 0.12 * y.x;
        if z.x < 0.20 + 0.25 * zone.w && dot(d, d) < r * r {
            ton = mix(ton, kornfarbe(vec3f(0.45 + 0.55 * y.y, y.z, 0.0)) * 1.05, grob);
            kornneigung += d / r * 0.9 * grob;
        }
    }
    // Flecken und Schlieren von Zentimetern bis Metern.
    let f1 = farbwert(xz / 0.11, 61u, breit / 0.11);
    let f2 = grob_lagen.z;
    let f3 = grob_lagen.x;
    let f4 = farbwert(xz / 23.0, 64u, breit / 23.0);
    // Trockener Sand zeigt vor allem Form und Korn, weiche Farbwolken saehen aufgemalt
    // aus.
    let trocken = (1.0 - feuchtkraft) * smoothstep(0.44, 0.75, m.h) * (1.0 - gestoert) * (1.0 - frisch);
    let wolken = 1.0 - 0.75 * trocken;
    let fleck = 1.0 + ((0.035 * f1 + 0.05 * f2) * (1.0 - smoothstep(0.1, 0.6, breit)) + 0.07 * f3 + 0.07 * f4) * wolken;
    // In den Mulden der Rippeln sammeln sich dunkle Schwerminerale.
    let tal = mix(0.90, 1.045, smoothstep(0.05, 0.75, form.relief));
    var farbe = sand_grundton * ton * fleck * tal;
    farbe *= vec3f(1.0) - clamp(wind, -0.8, 0.8) * trocken * vec3f(0.07, 0.08, 0.10);
    farbe *= mix(1.05, 0.93, sorte);
    farbe *= mix(vec3f(1.0), vec3f(1.04, 1.0, 0.94), clamp(f3 + f2, -1.0, 1.0) * wolken);
    // Strandhafer auf den Duenen. Naeher zeichnet ihn `pflanzenbild` Halm fuer
    // Halm und blendet ueber denselben Abstand aus.
    let hafer = smoothstep(1.7, 3.4, m.h + 0.9 * f4 + 0.5 * f3) * smoothstep(55.0, 85.0, abstand);
    if hafer > 0.0 {
        let horst = rausch2(xz / 1.45, 65u);
        let halme = rausch2(vec2f(xz.x / 0.23, xz.y / 0.23), 66u);
        let dicht = hafer * smoothstep(-0.05, 0.30, horst.z + 0.45 * f3 + 0.30 * halme.z * (1.0 - smoothstep(0.1, 0.4, schmal)));
        farbe = mix(farbe, mix(vec3f(0.115, 0.120, 0.052), vec3f(0.25, 0.215, 0.105), clamp(0.5 + halme.z + 0.5 * f2, 0.0, 1.0)), 0.85 * dicht);
        form.g += (horst.xy * 0.22 + halme.xy * 0.5 * (1.0 - smoothstep(0.1, 0.4, schmal))) * dicht;
    }

    // Muschelgrus und Treibgut
    var auflage = 0.0;
    var linien = vec3f(0.0);
    let ganz = (1.0 - gestoert) * (1.0 - frisch) * (1.0 - lage.an);
    let frei = ganz * (1.0 - film);
    if am_meer() && frei * sand_meer > 0.0 { linien = umkehrlinien(xz, m.h) * frei * sand_meer; }
    // Das Band ist duenn und fleckig, breit und glatt saehe es wie ein Schatten aus.
    if linien.y > 0.0 {
        farbe *= 1.0 - 0.34 * (1.0 - 0.7 * kalk) * linien.y * smoothstep(-0.25, 0.45, farbwert(xz / vec2f(0.16, 0.05), 84u, breit / 0.05) + 0.35 * korn_z) * vec3f(1.0, 0.98, 0.94);
    }
    let dichte = clamp(zone.w * (0.65 + 0.35 * f1) + 0.85 * linien.x + 0.13 * trocken * smoothstep(-0.2, 0.6, wind + 0.8 * f1), 0.0, 1.0);
    if linien.z > 1e-4 {
        farbe = mix(farbe, vec3f(0.085, 0.060, 0.035), 0.75 * linien.z * smoothstep(0.05, 0.35, farbwert(xz / vec2f(0.05, 0.02), 85u, breit / 0.02)));
    }
    let lose_sicht = 1.0 - smoothstep(0.004, 0.012, breit);
    if lose_sicht > 0.0 && dichte > 0.01 {
        let nach = bild.sonne_dt.xz * 0.0016 / max(bild.sonne_dt.y, 0.15);
        for (var i = 0; i < 3; i++) {
            let zelle = array<f32, 3>(0.031, 0.012, 0.0055)[i];
            let sicht = 1.0 - smoothstep(zelle * 0.16, zelle * 0.42, breit);
            let menge = dichte * array<f32, 3>(0.16, 0.42, 0.62)[i];
            let s = grus(xz, zelle, menge, 300 + i);
            if s.drin > 0.0 && auflage == 0.0 {
                farbe = mix(farbe, s.farbe, sicht);
                kornneigung = mix(kornneigung, s.neigung, sicht);
                auflage = sicht;
            } else if auflage == 0.0 && i < 2 {
                let h = grus(xz + nach * zelle / 0.031, zelle, menge, 300 + i);
                farbe *= 1.0 - 0.55 * h.drin * sicht;
            }
        }
    }
    // Aus der Ferne bleibt von der Auflage nur ihr mittlerer Ton.
    farbe = mix(farbe, mix(vec3f(0.33, 0.27, 0.205), 0.8 * ansicht.sand.xyz, kalk), 0.55 * clamp(dichte, 0.0, 1.0) * (1.0 - 0.75 * lose_sicht));

    // An den Landzungen der alten Bucht steht der Untergrund an: Fels statt Sand. Auf der
    // Insel sagt das Blatt, wo Fels ist.
    let zunge = select(1.0, 0.0, hat_blatt()) * smoothstep(95.0, 150.0, abs(xz.x)) * smoothstep(-60.0, 10.0, xz.y);
    if zunge > 0.02 {
        let schicht = rausch2(vec2f(ort.y * 0.9 + 0.12 * xz.x, 0.06 * xz.y), 71u).z;
        let r = rausch2(xz / 4.1, 72u);
        let q = rausch2(xz / 1.3, 73u);
        let fels = smoothstep(0.05, 0.12, zunge * (1.0 + 0.6 * r.z + length(m.g)));
        let stein = mix(vec3f(0.155, 0.135, 0.115), vec3f(0.30, 0.265, 0.215), clamp(0.5 + schicht + 0.4 * q.z, 0.0, 1.0));
        farbe = mix(farbe, stein * (1.0 + 0.4 * korn_z), fels);
        form.g += (r.xy * 0.30 + q.xy * 0.22) * fels;
    }

    // Der Ruecklauf graebt feine Rinnen hangabwaerts. In ihnen liegen die schweren
    // dunklen Koerner frei, das Licht zeichnet vor allem die Form.
    let gespuelt = smoothstep(0.06, 0.36, feucht) * (1.0 - smoothstep(0.05, 0.2, breit)) * (1.0 - clamp(zone.x + zone.y, 0.0, 1.0))
        * (1.0 - gestoert) * (1.0 - lage.an) * (1.0 - 0.6 * film);
    if am_meer() && gespuelt * sand_meer > 0.01 {
        let c = rausch2(xz / 0.27, 69u);
        form.g += c.xy / 0.27 * 0.0016 * gespuelt;
        // Die Brandung selbst verlegt den Strand um wenige Zentimeter, dort bleiben sie.
        let hier = gespuelt * sand_meer * smoothstep(-0.12, -0.02, m.h) * (1.0 - smoothstep(0.32, 0.47, m.h)) * (1.0 - smoothstep(0.06, 0.15, versatz));
        if hier > 0.0 {
            let gebiet = mix(0.25, 1.0, smoothstep(-0.25, 0.35, farbwert(xz / vec2f(0.75, 0.95), 79u, breit / 0.75) + 0.4 * f2));
            let a = ablauf(xz, m.g, m.h, breit) * gebiet * hier;
            form.g += a.xy;
            farbe *= vec3f(1.0) + clamp(a.z, -1.0, 0.6) * vec3f(0.30, 0.295, 0.28);
        }
    }

    // Naesse
    // Gemessen an `kante-nass-trocken.jpg`: Unter Wasser bleibt vom Licht des feuchten
    // Sands daneben gut die Haelfte, in Blau ein Drittel. Erst stehendes Wasser macht
    // ihn so satt.
    // Ein duenner Film dunkelt nicht weiter als volle Poren.
    let stehend = smoothstep(0.003, 0.025, textureSampleLevel(feld_wasser, feld_ring, feld_uv(xz), 0.0).x);
    let nassgrad = 0.43 * feuchtkraft + 0.22 * sattkraft + 0.14 * stehend;
    farbe = nassfarbe(farbe, min(sand_grundton * fleck * tal, vec3f(1.0)), nassgrad);

    // Neigung: Der Film gleicht die Koerner und kleine Formen aus.
    let glatt = max(spiegel, 0.45 * sattkraft);
    var g = form.g;
    g = mix(g, m.g, spiegel * 0.7 * (1.0 - gestoert) * (1.0 - lage.an));
    // Die Ringe laufen im Wasser. Den Sand darunter sieht man durch sie nur wenig verzerrt.
    if bild.regen.x > 0.02 && film > 0.0 { g += 0.3 * film * im_regen * regen_ringe(xz, dx, dy).xy; }
    var rauh = 0.93;
    rauh = mix(rauh, 0.74, feuchtkraft);
    rauh = mix(rauh, 0.42, sattkraft);
    // Der Film selbst steht als Naesse im Bildpuffer, das Licht gibt ihm eine
    // eigene glatte Schicht. Hier bleibt der Sand darunter.
    let a = rauh * rauh;
    let weg = form.streuung * (1.0 - film);
    rauh = pow(clamp(a * a + 2.0 * weg, 0.0, 1.0), 0.25);
    let auf = sand_obenauf(StoffFlaeche(farbe, rauh, 0.0, 0.0, 0.0), ort, normale_aus(m.g), breit, mittel, art.y, max(feuchtkraft, film), ganz, frei);
    farbe = auf.f.farbe;
    rauh = auf.f.rauheit;
    g += auf.g;

    var n = normale_aus(g - kornneigung * mix(0.55, 0.05, glatt));
    let form_n = normale_aus(g);

    // Eigenschatten, nur solange die Formen im Bild aufgeloest sind.
    let klein = 1.0 - smoothstep(0.008, 0.022, breit);
    var hell = 1.0;
    // Tiefe Formen im Nahfeld verfolgt der Strahl auf 1 mm, alles andere wie aussen.
    let tief = klein > 0.0 && nah && nah_gestoert(xz);
    if klein > 0.0 && dot(form_n, bild.sonne_dt.xyz) > 0.0 && (tief || kraft.x + kraft.y + kraft.z > 1e-4 || spur > 0.0) {
        var h0: f32;
        if tief {
            h0 = sand_hoehe(xz, max(breit, 0.001));
        } else {
            h0 = relief_hoehe(xz, kraft, max(breit, 0.003));
            if spur > 0.0 { h0 += spur_form(xz, spur_ferne(xz, mittel)) * spur; }
        }
        hell = mix(1.0, relief_sicht(xz, h0, max(breit, 0.001), tief, m.g, kraft, spur, spur_ferne(xz, mittel)), klein * (1.0 - min(lage.an * 6.0, 1.0)));
    }

    // Umgebungsverdeckung aus der Lage im Relief.
    var offen = mix(0.80, 1.0, smoothstep(0.0, 0.6, form.relief));
    if nah {
        let uv = nah_uv(xz);
        let h = textureSampleLevel(nah_stufen_h, feld_filter, uv, 0.0).x;
        var mulde = 1.0;
        for (var i = 3; i < 6; i++) {
            let rund = textureSampleLevel(nah_stufen_h, feld_filter, uv, f32(i)).x;
            mulde -= clamp((rund - h) / (0.002 * exp2(f32(i))), 0.0, 1.0) * 0.30;
        }
        offen = mix(offen, mulde, smoothstep(0.0004, 0.004, nah_abweichung(xz, 4.0)));
    }
    offen = mix(offen, 0.97, lage.an) * auf.offen;

    // Glitzern
    if film < 0.6 && hell > 0.4 && breit < 0.023 {
        let halb = normalize(blick + bild.sonne_dt.xyz);
        let glanz = glitzern(xz, breit, -halb.xz / max(halb.y, 0.05) - g) * (1.0 - 0.6 * feuchtkraft);
        if glanz > 0.02 {
            // Uebersetzt die gewuenschte Helligkeit in Rauheit und Normale.
            let nv = max(dot(halb, blick), 0.1);
            let d = glanz * 4.0 * nv / 0.04;
            rauh = clamp(pow(1.0 / (PI * d), 0.25), 0.11, rauh);
            n = halb;
        }
    }

    n = beschatten(n, hell);
    return BildAus(vec4f(clamp(farbe, vec3f(0.0), vec3f(1.0)), clamp(offen, 0.2, 1.0)), okta_packen(n),
        // Das Licht liest daraus Deckung und Glaette der Wasserschicht, siehe glanz.wgsl.
        vec4f(rauh, max(spiegelstufe(spiegel), 0.35 * smoothstep(0.35, 0.95, feucht)), 0.0, 1.0 / 255.0), bewegung_von(ort, ort));
}

// --- Sand auf Steinen ---------------------------------------------------------

const AUFLAGE = 13107200u;
const STEIN = 32768000u;
const ZELLEN = 6553600u;

// Oberste Flaeche in m und Dicke der Auflage. Unter 0 liegt dort kein Stein.
fn decke_zelle(p: vec2i) -> vec2f {
    let q = clamp(p, vec2i(0), vec2i(2559));
    let k = u32(q.y * 2560 + q.x);
    let st = korn[k + STEIN];
    if st == 0u { return vec2f(textureLoad(feld_nah_hoehe, q, 0).x, -1.0); }
    let auf = f32(korn[k + AUFLAGE + kacheln[(q.y >> 4u) * 160 + (q.x >> 4u)] * ZELLEN]) * 1e-9;
    return vec2f(f32(st >> 10u) * 1e-5 - 12.0 + auf, auf);
}
// Abstand der Hoehe `h` zur naechsten der vier Steinhoehen um `xz`, ueber 900 ohne Stein.
fn stein_abstand(xz: vec2f, h: f32) -> f32 {
    let n = abs(textureGather(0, steinhoch, feld_ring, feld_uv(xz)) - h);
    return min(min(n.x, n.y), min(n.z, n.w));
}
fn decke_bei(xz: vec2f) -> vec2f {
    if im_nahfeld(xz) {
        let q = nah_uv(xz) * 2560.0 - 0.5;
        let c = vec2i(floor(q));
        let f = q - floor(q);
        let a = decke_zelle(c); let b = decke_zelle(c + vec2i(1, 0));
        let d = decke_zelle(c + vec2i(0, 1)); let e = decke_zelle(c + 1);
        if min(min(a.y, b.y), min(d.y, e.y)) >= 0.0 || max(max(a.y, b.y), max(d.y, e.y)) < 0.0 {
            return mix(mix(a, b, f.x), mix(d, e, f.x), f.y);
        }
        return select(select(a, b, f.x > 0.5), select(d, e, f.x > 0.5), f.y > 0.5);
    }
    let m = makro(xz);
    let zone = zone_bei(xz, m.h);
    let g = m.h + relief_hoehe(xz, relief_kraft(zone, m.h, erde_bei(xz).x), 0.0);
    let s = spur_bei(xz);
    // Beim Verlassen lag der Block vielleicht noch nicht still oder an anderer Stelle. Darum
    // gilt wie beim Laden des Nahfelds: Was ueber dem Stein steht, liegt auf ihm.
    let stein = stein_unter_lage(xz);
    if stein > -900.0 && (s.auf <= 0.0 || abs(g + s.decke - s.auf - stein) > 0.03) {
        let frei = g + s.offen * zone.z - stein;
        // Ist der Stein nur ein wenig gesunken, hat der Sand die Mulde ueber ihm gefuellt.
        let gesunken = g + s.decke - s.auf - stein < 0.10;
        let auf = select(frei, select(min(g + s.decke - stein, s.auf), g + s.decke - stein, gesunken), s.auf > 0.0);
        // Flacher ist es nur der Fehler der groben Steinhoehe.
        return select(vec2f(stein, 0.0), vec2f(stein + auf, auf), auf > 0.01);
    }
    var fehlt = 1000.0;
    if s.auf > 0.0 {
        fehlt = stein_abstand(xz, g + s.decke - s.auf);
        // Mit 32 mm endet der Stein in der Draufsicht oft vor seinem wahren Rand.
        for (var k = 0; k < 4 && fehlt > 900.0; k++) {
            fehlt = min(fehlt, stein_abstand(xz + (vec2f(f32(k & 1), f32(k >> 1)) * 2.0 - 1.0) * GEBIET / 2048.0, g + s.decke - s.auf));
        }
    }
    // Wurde der Stein inzwischen weggetragen, haengt nichts in der Luft.
    if fehlt > 0.04 { return vec2f(g + s.offen * zone.z, -1.0); }
    let auf = s.auf * zone.z;
    return vec2f(g + s.decke - s.auf + auf, auf);
}

// Dasselbe wie `decke_bei(xz).y >= 0.0`. Im Nahfeld entscheidet dort die naechste Zelle,
// eine Abfrage statt vier samt Hoehe.
fn auf_stein(xz: vec2f) -> bool {
    if !im_nahfeld(xz) { return decke_bei(xz).y >= 0.0; }
    let q = clamp(vec2i(floor(nah_uv(xz) * 2560.0)), vec2i(0), vec2i(2559));
    return korn[u32(q.y * 2560 + q.x) + STEIN] != 0u;
}

// Dicke des obersten Steins. Ausserhalb des Nahfelds weiss sie niemand, dort gilt ein Block
// ueblicher Groesse.
fn stein_dicke(xz: vec2f) -> f32 {
    if !im_nahfeld(xz) { return 0.24; }
    let q = clamp(vec2i(floor(nah_uv(xz) * 2560.0)), vec2i(0), vec2i(2559));
    return f32(korn[u32(q.y * 2560 + q.x) + STEIN] & 0x3ffu) * 0.001;
}

// Zwischen welchen Hoehen der freie Sand im Netz liegt. Je Ort kennt der Sand nur den obersten
// Stein. Unter einem Ueberhang fehlt darum, was von der Seite nachrutscht oder auf einem tieferen
// Stein liegt, und der Haufen davor endete als senkrechte Wand. Er laeuft mit seiner Boeschung
// unter den Stein weiter. Wo beide sich schneiden, entscheidet die Tiefe. Neben dem Nahfeld steht
// umgekehrt noch der Abdruck von Steinen, die inzwischen weitergerollt sind. Auch dort gilt
// ueberall die Boeschung.
fn boeschung(xz: vec2f) -> vec2f {
    let offen = vec2f(-1000.0, 1000.0);
    if !im_gebiet(xz) { return offen; }
    let d = decke_bei(xz);
    let frei = d.y < 0.0;
    if frei && (im_nahfeld(xz) || !lage_nahe(xz, 0.1)) { return offen; }
    let stein = d.x - d.y;
    // Nur wer tiefer liegt als die Mitte des Steins, reicht unter ihn. Sand auf ihm selbst oder
    // oben auf einem Nachbarn zoege sonst einen Vorhang herab.
    let bauch = stein - max(0.5 * stein_dicke(xz), 0.06);
    var grenzen = offen;
    // Feste Richtungen und kleine Schritte: Benachbarte Ecken finden so denselben Haufen, sonst
    // staende unter dem Stein ein Kamm.
    for (var a = 0; a < laufzeit(8); a++) {
        let w = f32(a) * PI * 0.25 + 0.2;
        let hin = vec2f(cos(w), sin(w));
        for (var k = 1; k <= 12; k++) {
            let weit = 0.02 * f32(k);
            let n = decke_bei(xz + hin * weit);
            if frei {
                if n.y < 0.0 { grenzen.y = min(grenzen.y, n.x + 0.9 * weit); }
                k += 1;
                continue;
            }
            if (n.y >= 0.0 && n.y < BLANK) || n.x > bauch { continue; }
            grenzen.x = max(grenzen.x, n.x - 0.7 * weit);
            break;
        }
    }
    if !frei { grenzen.x = min(grenzen.x, stein - 0.03); }
    return grenzen;
}

// Die Grenzen je Ecke eines Netzstuecks, gerechnet in netzhoehe.wgsl. Je Stufe liegen 32 x 32
// Stuecke im Umlauf, so weit reicht keine.
@group(3) @binding(0) var netz_grenzen: texture_2d<f32>;
// Groebere Quadrate traegt die Lage auf Steinen nicht, siehe decke_wahl.wgsl.
const NETZ_GROB = 0.15;
fn netz_kachel(s: vec4f) -> vec2i { return vec2i(round(s.xy / (s.z * 16.0))); }
fn netz_stufe(s: vec4f) -> u32 { return u32(round(log2(s.z * 1000.0))); }
fn netz_platz(s: vec4f) -> u32 {
    let p = vec2u(netz_kachel(s) & vec2i(31));
    return netz_stufe(s) * 1024u + p.y * 32u + p.x;
}
fn netz_texel(s: vec4f) -> vec2u {
    let n = netz_stufe(s);
    return (vec2u(n & 3u, n >> 2u) * 32u + vec2u(netz_kachel(s) & vec2i(31))) * 17u;
}
// Hoehe des Netzes fuer den freien Sand an Ecke `i` des Stuecks `k`, `e` aus `netz_ort`.
fn netz_hoehe(i: u32, k: u32, e: vec3f, breite: f32) -> f32 {
    let h = sand_hoehe(e.xy, breite);
    let s = stuecke[k];
    if breite > 0.04 || s.z > NETZ_GROB { return h; }
    let grenzen = textureLoad(netz_grenzen, netz_texel(s) + vec2u(i % 17u, i / 17u), 0).xy;
    return min(max(h, grenzen.x), grenzen.y);
}

const STEINIG = 179200u;
// Ob im Umkreis `weit` Sand auf einem Stein liegen kann. Ein Netzstueck reicht weit ueber
// den Block hinaus, der freie Sand dort steht schon im Bild.
fn lage_nahe(xz: vec2f, weit: f32) -> bool {
    for (var k = 0; k < 9; k++) {
        let o = xz + (vec2f(f32(k % 3), f32(k / 3)) - 1.0) * weit;
        if im_nahfeld(o) {
            let t = clamp(vec2i(nah_uv(o) * 160.0), vec2i(0), vec2i(159));
            if kacheln[STEINIG + u32(t.y * 160 + t.x)] != 0u { return true; }
        } else if im_gebiet(o) {
            let s = min(vec2u(feld_uv(o) * 256.0), vec2u(255u));
            if spur_tafel[s.y * 256u + s.x] >= 0x10000u { return true; }
        }
    }
    return false;
}

// Duenner als so gilt der Stein als blank.
const BLANK = 0.0005;

// Schmale blanke Stellen und Spalten zwischen Sand auf beiden Seiten schliesst der
// Sand. Liefert seine Hoehe dort oder -1000.
fn bruecke(xz: vec2f, oben: f32) -> f32 {
    // Auf einer steilen Flanke liegt nichts, dort steht der Stein selbst im Bild. Eine
    // Bruecke darueber hinge als Fetzen vor ihm.
    if im_gebiet(xz) && textureLoad(steinhoch, vec2i(floor(feld_uv(xz) * 2048.0)) & vec2i(2047), 0).x > oben + 0.03 { return -1000.0; }
    var a = vec2f(0.0);
    for (var i = 0; i < laufzeit(16); i++) {
        let k = i >> 1;
        let w = f32(k & 3) * PI * 0.25 + 0.3;
        let v = vec2f(cos(w), sin(w)) * select(0.011, 0.026, k > 3);
        let b = decke_bei(xz + select(v, -v, (i & 1) == 1));
        if (i & 1) == 0 { a = b; continue; }
        let da = a.y < 0.0 || a.y > 0.0015;
        let db = b.y < 0.0 || b.y > 0.0015;
        let h = 0.5 * (a.x + b.x);
        // Neben mindestens einer Seite muss ein Stein liegen, sonst ist es eine Rinne.
        if da && db && max(a.y, b.y) > 0.0 && h > oben - 0.007 && min(a.x, b.x) > oben - 0.03 && abs(a.x - b.x) < 0.03 { return max(h, oben); }
    }
    return -1000.0;
}

struct DeckeAus { @builtin(position) pos: vec4f, @location(0) ort: vec4f, @location(1) rand: vec2f }

// Wie voll die Lage hier deckt und um wie viel sie tiefer liegt als gerechnet. Auf den letzten
// Zentimetern vor ihrem Rand laeuft sie aus, und wo es steiler ist, als nasser Sand haelt,
// bleiben nur einzelne Koerner. Ausserhalb des Nahfelds steht noch, was sich beim Weggehen
// gerade erst setzte. Dort liegt sie nirgends steiler als ein ruhender Haufen.
fn decke_rand(xz: vec2f, d: vec2f, breit: f32) -> vec2f {
    if d.y < BLANK { return vec2f(0.0, max(d.y, 0.0)); }
    let nah = im_nahfeld(xz);
    var fehlt = 0.0;
    var hoch = d.x;
    for (var k = 0; k < laufzeit(16); k++) {
        let w = f32(k) * 2.4;
        let weit = max(breit, array<f32, 4>(0.010, 0.025, 0.060, 0.140)[k & 3]);
        let n = decke_bei(xz + vec2f(cos(w), sin(w)) * weit);
        // An einem hoeheren Stein liegt sie voll an.
        if n.x > d.x { continue; }
        if !nah { hoch = min(hoch, n.x + 0.8 * weit); }
        // Daneben liegt blanker Stein, oder es geht hinunter.
        fehlt += 1.5 * f32((k & 3) < 2 && ((n.y >= 0.0 && n.y < BLANK) || n.x < d.x - 0.02 - 1.5 * weit));
    }
    if !nah {
        let dicke = max(hoch - d.x + d.y, 0.0);
        return vec2f(smoothstep(0.0, 0.010, dicke), d.y - dicke);
    }
    let steil = length(decke_neigung(xz, d, max(breit, 0.010)));
    let deckt = (1.0 - smoothstep(0.0, 6.0, fehlt)) * (1.0 - 0.9 * smoothstep(1.3, 2.0, steil));
    return vec2f(deckt, d.y * (1.0 - deckt));
}
// Um jeden bedeckten Stein die ganze sichtbare Oberflaeche in einem Stueck: Sand
// auf dem Stein und freier Sand daneben. Ausgespart wird nur blanker Stein.
@vertex fn decke_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> DeckeAus {
    let stueck = decken[9u + k];
    let e = netz_ort(i, stueck);
    let d = decke_bei(e.xy);
    var y = d.x;
    if d.y < 0.0 && !lage_nahe(e.xy, max(0.045, e.z)) {
        let p = vec3f(e.x, y, e.y);
        return DeckeAus(bild.proj_sicht * vec4f(p, 1.0), vec4f(p, e.z), vec2f(1.0, 0.0));
    }
    var rand = decke_rand(e.xy, d, e.z);
    y -= rand.y;
    if d.y < BLANK {
        // Ueber den Rand der Lage hinaus laeuft die Flaeche waagrecht weiter, sonst
        // haette sie dort Zacken in der Groesse der Netzquadrate.
        var weiter = false;
        for (var r = 0u; r < u32(laufzeit(8)) && !weiter; r++) {
            let w = f32(r) * PI * 0.25;
            let n = decke_bei(e.xy + vec2f(cos(w), sin(w)) * e.z);
            weiter = n.y >= BLANK && (d.y >= 0.0 || n.x - d.x > 0.003 + 1.2 * e.z);
            // Zur Lage auf einer anderen Stufe fuehrt keine Flaeche.
            weiter = weiter && (d.y < 0.0 || abs(n.x - d.x) < 0.02 + 2.0 * e.z);
            if weiter && d.y < 0.0 { y = n.x; }
        }
        // Blanker Stein ohne Sand daneben: unten bleiben, sonst zoege sich der
        // freie Sand daneben am Stein hoch.
        if !weiter && d.y >= 0.0 { y = netz_hoehe(i, stueck, e, 0.0); }
        let steg = bruecke(e.xy, d.x);
        y = max(y, steg);
        if d.y < 0.0 && steg < -900.0 && y < d.x + 0.008 && !im_nahfeld(e.xy) { y = netz_hoehe(i, stueck, e, e.z); }
        // Freier Sand neben dem Stein und eine Bruecke sind ganz da.
        rand.x = f32(steg > -900.0 || d.y < 0.0 && y < d.x + 0.008);
    }
    let p = vec3f(e.x, y, e.y);
    var pos = bild.proj_sicht * vec4f(p, 1.0);
    // Die Form des Steins ist hier nur auf Millimeter bekannt. In der Tiefe rueckt
    // die Lage deshalb 10 mm vor, sonst stachen Buckel des Steins hindurch. Im
    // freien Sand laeuft das aus, eine Stufe gaebe dort einen Schattenstrich.
    var stein = f32(d.y >= 0.0);
    for (var r = 0u; r < u32(laufzeit(12)) && stein < 1.0; r++) {
        let w = f32(r) * 2.4;
        let weit = 0.008 * f32(r % 4u + 1u);
        stein = max(stein, f32(auf_stein(e.xy + vec2f(cos(w), sin(w)) * weit)) * (1.0 - 25.0 * (weit - 0.008)));
    }
    let zum_auge = bild.auge_zeit.xyz - p;
    let vorn = bild.proj_sicht * vec4f(p + zum_auge * min(0.010 * stein / max(length(zum_auge), 0.02), 0.5), 1.0);
    pos.z = vorn.z / vorn.w * pos.w;
    return DeckeAus(pos, vec4f(p, e.z), rand);
}

// Neigung der sichtbaren Flaeche. Ueber die Kante des Steins hinweg gilt nur die Seite, die
// noch liegt.
fn decke_neigung(xz: vec2f, d: vec2f, breit: f32) -> vec2f {
    let w = max(breit, 0.0015);
    var g = vec2f(0.0);
    for (var k = 0; k < laufzeit(2); k++) {
        let v = select(vec2f(0.0, w), vec2f(w, 0.0), k == 0);
        let a = decke_bei(xz + v).x - d.x;
        let b = d.x - decke_bei(xz - v).x;
        g[k] = select(select(b, a, abs(a) < abs(b)), 0.5 * (a + b), max(abs(a), abs(b)) < 2.0 * w) / w;
    }
    return g;
}

// Nahe beim Stein gilt ganz die sichtbare Flaeche, weiter weg wieder der Sand wie ringsum.
// Der Uebergang ist weich.
fn stein_nahe(xz: vec2f) -> f32 {
    var stein = 0.0;
    for (var k = 0; k < laufzeit(12) && stein < 4.0; k++) {
        let q = f32(k) * 2.4;
        stein += f32(auf_stein(xz + vec2f(cos(q), sin(q)) * (0.004 + 0.003 * f32(k))));
    }
    return smoothstep(0.0, 4.0, stein);
}

// Zuege in `vorab.y`: Sand auf Steinen und dessen Rand, der ueber freiem Sand haengt.
const DECKE = 16u;
const DECKE_HAENGT = 32u;
// Erster Zug wie `sand_lage`: nur, was von der Lage zu sehen ist.
@fragment fn decke_lage(e: DeckeAus) -> BildAus {
    let xz = e.ort.xz;
    let breit = max(length(dpdx(xz)), length(dpdy(xz)));
    let d = decke_bei(xz);
    if d.y < 0.0 && !lage_nahe(xz, 0.045) { discard; }
    // Freier Sand, ueber dem nur der Rand der Lage haengt, steht schon im Bild.
    let haengt = d.y < 0.0 && e.ort.y - d.x > 0.008 + 1.2 * e.ort.w;
    if d.y < 0.0 && !haengt && stein_nahe(xz) == 0.0 { discard; }
    // Das Netz spannt auch zwischen zwei Felsstufen Dreiecke. Gezeichnet wird nur,
    // was nahe an einer wirklichen Flaeche liegt. Steile Haufen weichen innerhalb
    // eines Netzquadrats um hoechstens dessen Breite ab.
    let fremd = abs(e.ort.y - d.x + e.rand.y) > min(0.010 + 1.3 * e.ort.w, 0.035);
    if e.rand.x < 0.98 {
        let fleck = 0.25 * rausch2(xz / 0.017, 84u).z + 0.4 * rausch2(xz / 0.005, 85u).z;
        // Fest am Ort und immer gleich gross, sonst schwaemmen die Koerner beim Gehen. Feiner
        // als ein Bildpunkt flimmerten sie.
        let koernig = rausch2(xz / 0.0025, 86u).z * (1.0 - smoothstep(0.0010, 0.0022, breit));
        if e.rand.x < clamp(0.5 + fleck + 0.7 * koernig, 0.03, 0.97) { discard; }
    }
    var duenn = false;
    if d.y >= 0.0 && d.y < 0.012 {
        // Duenner Sand liegt in Flecken, am Rand bis auf einzelne Koerner. Auf
        // steilen Flanken haelt sich hoechstens eine dicke Schuettung.
        let fleck = 0.7 * rausch2(xz / 0.021, 81u).z + 0.6 * rausch2(xz / 0.007, 82u).z;
        let koernig = rausch2(xz / max(0.0019, 1.6 * breit), 83u).z;
        let noetig = max(0.0024 * clamp(0.42 + 0.45 * fleck + 0.75 * koernig, 0.05, 1.6),
            0.012 * smoothstep(0.75, 1.3, length(decke_neigung(xz, d, breit))));
        duenn = d.y < noetig;
    }
    if haengt || fremd || duenn {
        let steg = bruecke(xz, d.x);
        if (haengt || fremd) && abs(e.ort.y - steg) > 0.035 { discard; }
        if duenn && steg < -900.0 { discard; }
    }
    let zug = f32(select(DECKE, DECKE_HAENGT, haengt)) / 255.0;
    return BildAus(vec4f(0.0), vec2f(0.0), vec4f(0.0, zug, VORAB, 1.0 / 255.0), bewegung_von(e.ort.xyz, e.ort.xyz));
}

@fragment fn decke_farbe(@builtin(position) pos: vec4f) -> SandBildAus {
    let p = vec2i(pos.xy);
    let vorab = textureLoad(vorab_stoff, p, 0);
    // Beides vor der Rueckkehr, auch der Nachbar daneben hat einen Ort.
    let ort = vorab_ort(p);
    let quer = cross(dpdx(ort), dpdy(ort));
    let da = ist_vorab(vorab);
    nachbarn_merken(da);
    if !da { return DANEBEN; }
    let zug = u32(vorab.y * 255.0 + 0.5);
    let haengt = zug == DECKE_HAENGT;
    let xz = ort.xz;
    let dx = vorab_schritt(p, ort, vec2i(1, 0));
    let dy = vorab_schritt(p, ort, vec2i(0, 1));
    let d = decke_bei(xz);
    var g = -quer.xz / select(quer.y, 1e-6, abs(quer.y) < 1e-6);
    if !haengt { g = decke_neigung(xz, d, max(length(dx), length(dy))); }

    var an = 1.0;
    if d.y < 0.0 && !haengt { an = stein_nahe(xz); }
    var nass = vec4f(0.05, 0.0, 0.0, 0.0);
    if im_nahfeld(xz) {
        nass = textureSampleLevel(feld_nah_feuchte, feld_filter, nah_uv(xz), 0.0);
    } else if d.y < 0.0 {
        nass = textureSampleLevel(feld_feuchte, feld_ring, feld_uv(xz), 0.0);
    }
    let b = boden_bild(ort, dx, dy, Lage(an, clamp(g, vec2f(-2.5), vec2f(2.5)), nass));
    return SandBildAus(b.farbe, b.normale, b.stoff);
}

// Wie `sichtpunkt_normale` in szene/src/kennung.wgsl, hier ohne deren Puffer.
fn erd_normale(ort: vec3f, rechts: vec3f, unten: vec3f, n: vec3f, hoehe: f32) -> vec3f {
    let hx = select(0.0, dpdxFine(hoehe), nachbar.x && length(dpdxFine(ort) - rechts) <= length(rechts));
    let hy = select(0.0, dpdyFine(hoehe), nachbar.y && length(dpdyFine(ort) - unten) <= length(unten));
    let rx = cross(unten, n);
    let ry = cross(n, rechts);
    let det = dot(rechts, rx);
    let kipp = sign(det) * (hx * rx + hy * ry) / max(abs(det), 1e-12);
    return normalize(n - kipp / sqrt(1.0 + dot(kipp, kipp) / 1.44));
}
