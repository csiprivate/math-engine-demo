// Haufenwolken im Passat. Koerper aus acht vorgerechneten Formen (haufenform.rs) stehen
// frei verteilt (haufenfeld.rs), ein Gitter dient nur zum Finden. Je Bild laeuft ein Viertel der Strahlen, geglaettet ueber vier
// Bilder. Laengen in m.
//
// «Wolkenort» heisst: Weltort minus Weg der Luft, gezaehlt ab der Ecke des Fensters um
// das Auge. Dort steht das Feld still, nur Wachsen und Zerfallen aendert es. «Formort» heisst: in den Massen der Form, deren
// Kante GROSS m misst, y ab der Unterseite.

struct Passat {
    lage: vec4f, // Dicke der geschlossenen Decke 0..1, Unterseite, Streckung in die Hoehe, Bedeckung
    weg: vec4f,  // Weg der Luft xz, sein Zuwachs seit dem letzten Bild xz
    lauf: vec4u, // Bildnummer, Teil der Reihe, Form fuers Licht, erste Zeile des Schattens
    neigung: vec4f, // xy: Meter zur Seite entlang x und z je Meter Hoehe
    feld: vec4f, // Menge, Wandel, Ecke des Fensters in der Kachel xz
}

const KACHEL = 16384.0;
// Fenster aus ZELLEN x ZELLEN Zellen, wie in passat.rs.
const ZELLEN = 128;
const ZELLE = 1000.0;
const GROSS = 900.0;
const FORMEN = 8.0;
// Jede Form in vier Vierteldrehungen, jede mit eigenem Licht.
const LAGEN = 32.0;
// Hoeher ragt keine Wolke ueber die Unterseite, solange sie nicht gestreckt ist.
const HOCH = 750.0;
// Ausloeschung im Kern je m.
const DICHT = 0.09;
// Das Lichtfeld speichert exp(-LICHT_MASS * tau), so reichen 8 Bit weit genug.
const LICHT_MASS = 0.12;
const LICHT_N = vec3u(48u, 24u, 48u);
// Teile, in denen Schatten und Rundbild entstehen. Wie `TEILE` in passat.rs.
const TEILE = 32u;
// Halbkugel ueber dem Horizont, unten feiner. Das Rundbild gehoert himmel.rs.
const RUND = vec2u(4096u, 256u);
const WEIT = 60000.0;
// Ab hier stehen die Wolken im fernen Rundbild, wie `FERN_AB` in passat.rs.
const FERN_AB = 20500.0;
// Zeilen des fernen Rundbilds, es sind die untersten des ganzen.
const FERN_ZEILEN = 64u;
const KRUEMMUNG = 1.0 / (2.0 * ERDE * 1000.0);

@group(3) @binding(1) var<uniform> passat: Passat;
@group(3) @binding(2) var t_formen: texture_3d<f32>;
@group(3) @binding(3) var t_rand: texture_3d<f32>;
@group(3) @binding(4) var rundum: sampler;
// Zuerst je Zelle Anfang * 1024 + Zahl ihrer Koerper, vier Zellen je vec4. Dahinter die
// Koerper: Ort xz, Kante in ganzen m plus Rang, Form plus 8 mal Vierteldrehung plus Los.
// Einer steht in jeder Zelle, die er beruehrt.
@group(3) @binding(5) var<storage, read> feld: array<vec4u>;

fn koerper_lesen(nr: u32) -> vec4f { return bitcast<vec4f>(feld[nr]); }

fn oben_hoch() -> f32 { return passat.lage.y + HOCH * passat.lage.z; }
// Anfang und Zahl der Koerper einer Zelle.
fn zelle_lesen(c: vec2i) -> vec2u {
    let nr = u32(c.y * ZELLEN + c.x);
    let v = feld[nr / 4u][nr & 3u];
    return vec2u(v >> 10u, v & 1023u);
}
fn im_fenster(c: vec2i) -> bool { return all(c >= vec2i(0)) && all(c < vec2i(ZELLEN)); }

// --- Eine Wolke ----------------------------------------------------------------------

struct Ort {
    p: vec3f,     // Formort
    mass: f32,    // Weltmeter je Formmeter
    form: f32,
    dreh: f32,    // Vierteldrehungen
    lee: vec2f,   // Richtung des Winds im Mass der Form
    leben: f32,   // 0..1, junge und zerfallende Wolken sind duenn und zerfetzt
    tief: f32,    // Tiefe unter der Oberflaeche in Formmetern
    weit: f32,    // so weit ist entlang des Strahls sicher nichts, in Weltmetern
}

fn form_lesen(form: f32, p: vec3f) -> f32 {
    let u = vec3f(p.x / GROSS + 0.5, (p.y / GROSS + 0.02) * 2.0, p.z / GROSS + 0.5);
    let z = clamp(u.z, 0.006, 0.994);
    return textureSampleLevel(t_formen, rundum, vec3f(clamp(u.xy, vec2f(0.006), vec2f(0.994)), (form + z) / FORMEN), 0.0).r
        * 128.0 - 48.0;
}
fn drehen(v: vec3f, viertel: f32) -> vec3f {
    let w = select(v, vec3f(v.z, v.y, -v.x), fract(viertel * 0.5) > 0.2);
    return select(w, vec3f(-w.x, w.y, -w.z), viertel > 1.5);
}
// Mit der Hoehe neigen sich alle in dieselbe Richtung. Die Form selbst steht gerade.
fn scheren(v: vec3f) -> vec3f { return v - vec3f(passat.neigung.x, 0.0, passat.neigung.y) * v.y; }

const NIE = 1e9;
// Wo ein Strahl den Kasten eines Koerpers betritt und verlaesst, in m ab hier.
struct Kasten { ort: vec3f, mass: f32, hoch: f32, leben: f32, ein: f32, aus: f32 }
fn kasten_bei(q: vec3f, w: vec4f, r: vec3f) -> Kasten {
    let kante = floor(w.z);
    let los = fract(w.w) / 0.99;
    // Jeder entsteht, waechst und vergeht, kleine doppelt so schnell. Der Rang sagt, ab
    // welcher Menge er ueberhaupt da ist.
    let alter = fract(los + passat.feld.y * select(1.0, 2.0, kante < 500.0));
    let leben = smoothstep(0.0, 0.10, alter) * (1.0 - smoothstep(0.90, 1.0, alter))
        * smoothstep(0.0, 0.15, passat.feld.x - fract(w.z) / 0.99 * 4.0);
    var k = Kasten(vec3f(0.0), kante * (0.55 + 0.45 * leben) / GROSS, 1.0, leben, NIE, -1.0);
    if leben <= 0.01 { return k; }
    // Jeder ist etwas anders gestreckt. Die Unterseite haben alle gemeinsam, denn sie
    // liegt, wo der Dampf kondensiert.
    k.hoch = passat.lage.z * mix(0.62, 1.0, fract(los * 57.0));
    k.ort = scheren(vec3f(q.x - w.x, (q.y - passat.lage.y) / k.hoch, q.z - w.y) / k.mass)
        + vec3f(passat.neigung.x, 0.0, passat.neigung.y) * 120.0;
    let richtung = scheren(vec3f(r.x, r.y / k.hoch, r.z)) / k.mass;
    let invers = 1.0 / select(richtung, vec3f(1e-7), abs(richtung) < vec3f(1e-7));
    let a = (vec3f(-0.47, 0.0, -0.47) * GROSS - k.ort) * invers;
    let b = (vec3f(0.47, 0.46, 0.47) * GROSS - k.ort) * invers;
    let nah = min(a, b);
    let weit = max(a, b);
    let ein = max(nah.x, max(nah.y, nah.z));
    let aus = min(weit.x, min(weit.y, weit.z));
    if ein < aus && aus > 0.0 { k.ein = max(ein, 0.0); k.aus = aus; }
    return k;
}
// Der Koerper an einem Ort in seinem Kasten.
fn ort_in(k: Kasten, w: vec4f) -> Ort { return ort_an(k.ort, k.mass, k.hoch, floor(w.w), k.leben); }
fn ort_an(ort: vec3f, mass: f32, hoch: f32, nr: f32, leben: f32) -> Ort {
    var o = Ort(vec3f(0.0), mass, 0.0, 0.0, vec2f(0.0), leben, -48.0, 0.0);
    o.dreh = floor(nr / FORMEN);
    o.form = nr - o.dreh * FORMEN;
    o.p = drehen(ort, o.dreh);
    let wind = passat.neigung.xy / max(length(passat.neigung.xy), 1e-4);
    o.lee = drehen(vec3f(wind.x, 0.0, wind.y), o.dreh).xz;
    o.tief = form_lesen(o.form, o.p);
    // Bis 6 m vor der Oberflaeche kann der feine Rand noch reichen.
    o.weit = max(-o.tief - 6.0, 0.0) * 0.7 * o.mass * min(hoch, 1.0);
    return o;
}

// Abzug am Rand in Formmetern, x oben durch Blasen, y unten durch Fetzen.
fn rand_lesen(p: vec3f) -> vec2f { return textureSampleLevel(t_rand, rundum, p, 0.0).rg * 80.0 - 8.0; }

// x Dichte 0..1 am Formort, y wie weit der Ort in einer Kerbe liegt. `tief` ist ohne den
// feinen Rand, `lee` zeigt im Mass der Form dorthin, wohin der Wind weht.
fn dichte(p: vec3f, tief: f32, leben: f32, lee: vec2f, fein: bool) -> vec2f {
    if tief <= -6.0 || p.y <= 0.0 { return vec2f(0.0); }
    // Blasen quellen nur, solange Luft aufsteigt. Danach zerfasert alles.
    let frisch = smoothstep(0.15, 0.6, leben);
    var oben = smoothstep(0.0, 70.0, p.y) * frisch;
    var d = tief;
    var weich = mix(26.0, 9.0, oben);
    var kerbe = 0.0;
    if d < 60.0 {
        if fein {
            // Grosse Beulen brechen die Kugeln auf. Im Lee trocknet die Wolke ab, dort
            // franst der Rand aus und wird durchsichtig. Wo sie quillt, bleibt er fest.
            let g = textureSampleLevel(t_rand, rundum, p / 260.0 + 0.31, 0.0).rg;
            let trocken = smoothstep(0.02, 0.38, dot(p.xz, lee) / GROSS + (g.y - 0.46) * 0.9 - 0.10 * smoothstep(120.0, 300.0, p.y));
            oben *= 1.0 - 0.8 * trocken;
            weich = mix(26.0, 9.0, oben) + 22.0 * trocken;
            let r = rand_lesen(p / 96.0);
            // Weiter als 5 m waechst nichts nach aussen, sonst loesen sich Kruemel ab.
            let ab = max(mix(r.y, r.x, oben) + (g.x * 80.0 - 15.0) * 1.8, -5.0);
            d -= ab;
            kerbe = smoothstep(2.0, 26.0, ab) * smoothstep(60.0, 25.0, tief);
        } else {
            d -= mix(29.0, 7.0, oben);
        }
        if d <= 0.0 { return vec2f(0.0); }
    }
    // Eben liegt die Unterseite dort, wo der Dampf kondensiert, nur leicht gewellt.
    var boden = 1.0;
    if p.y < 34.0 {
        let welle = 7.0 * (textureSampleLevel(t_rand, rundum, vec3f(p.x, 260.0, p.z) / 520.0, 0.0).g * 1.6 - 0.2);
        boden = smoothstep(0.0, 16.0, p.y - welle);
    }
    return vec2f(smoothstep(0.0, 1.0, d / weich) * boden * mix(0.6, 1.0, oben) * mix(0.12, 1.0, frisch), kerbe);
}
fn dichte_neben(o: Ort, p: vec3f, fein: bool) -> f32 {
    if max(abs(p.x), abs(p.z)) > GROSS * 0.47 || p.y > GROSS * 0.46 { return 0.0; }
    return dichte(p, form_lesen(o.form, p), o.leben, o.lee, fein).x;
}

// --- Geschlossene Decke ------------------------------------------------------------------

// x Tiefe in m, y Dicke der Decke an diesem Ort.
fn decke_bei(q: vec3f) -> vec2f {
    let k = passat.lage.x;
    if k <= 0.0 { return vec2f(-100.0, 0.0); }
    let grob = textureSampleLevel(t_rand, rundum, vec3f(q.x + passat.feld.z, 1000.0, q.z + passat.feld.w) / 2730.67, 0.0).g;
    let klein = textureSampleLevel(t_rand, rundum, vec3f(q.z + passat.feld.w, 200.0, q.x + passat.feld.z) / 910.22, 0.0).g;
    let dick = mix(-190.0, 330.0, k) + ((grob - 0.45) * 520.0 + (klein - 0.45) * 200.0) * mix(1.0, 0.6, k);
    // Zum Rand hin wird die Decke rasch duenn, sonst zoege er sich als Schleier hin. Eine
    // duenne Decke schrumpft bis auf nichts, ihre letzten Flecken verschwinden nicht auf einmal.
    let ab = dick - 50.0 - 200.0 * (1.0 - smoothstep(0.0, 0.26, k));
    let hoch = select(ab, 300.0 * (1.0 - exp(-ab / 90.0)), ab > 0.0);
    let y = q.y - passat.lage.y;
    return vec2f(min(hoch - y, y + 20.0), hoch);
}
fn decke_dichte(q: vec3f, tief: f32, fein: bool) -> f32 {
    if tief <= 0.0 { return 0.0; }
    let y = q.y - passat.lage.y;
    let oben = smoothstep(20.0, 120.0, y);
    var d = tief;
    if d < 110.0 {
        if fein {
            let a = q + vec3f(passat.feld.z, 0.0, passat.feld.w);
            let r = rand_lesen(a / 256.0);
            let f = rand_lesen(a / 102.4 + 0.37);
            d -= mix(r.y * 0.9 + f.y * 0.35, r.x * 1.9 + f.x * 0.9, oben);
        } else { d -= 22.0; }
    }
    return smoothstep(0.0, 1.0, d / 26.0) * smoothstep(-10.0, 50.0, y);
}

// Alles zusammen, fuer den Schatten.
fn dichte_hier(q: vec3f) -> f32 {
    var d = 0.0;
    let c = vec2i(floor(q.xz / ZELLE));
    if im_fenster(c) {
        let z = zelle_lesen(c);
        for (var j = z.x; j < z.x + z.y; j++) {
            let w = koerper_lesen(j);
            // Erst grob: Liegt der Ort ueberhaupt in der Naehe?
            if max(abs(q.x - w.x), abs(q.z - w.y)) > w.z * 0.62 { continue; }
            let k = kasten_bei(q, w, vec3f(0.0, 1.0, 0.0));
            if k.ein > 0.0 { continue; }
            let o = ort_in(k, w);
            d = max(d, dichte(o.p, o.tief, o.leben, o.lee, false).x);
        }
    }
    let decke = decke_bei(q);
    return max(d, decke_dichte(q, decke.x, false));
}

// --- Licht im Raum: wie viel eigene Wolke zwischen einem Ort und der Sonne liegt ------------

@group(3) @binding(6) var aus_licht: texture_storage_3d<r8unorm, write>;

fn sonnenweg() -> vec3f {
    let s = bild.sonne_dt.xyz;
    return normalize(scheren(vec3f(s.x, max(s.y, 0.03) / passat.lage.z, s.z)));
}

@compute @workgroup_size(8, 8, 4) fn licht_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let nr = f32(passat.lauf.z);
    let viertel = floor(nr / FORMEN);
    let s = drehen(sonnenweg(), viertel);
    let u = (vec3f(i) + 0.5) / f32(LICHT_N.x);
    let p = vec3f(u.x - 0.5, u.y - 0.02, u.z - 0.5) * GROSS;
    let o = Ort(p, 1.0, nr - viertel * FORMEN, viertel, vec2f(0.0), 1.0, 0.0, 0.0);
    // Die ersten 60 m rechnet jeder Strahl selbst und genauer.
    var ab = 60.0;
    var lang = 20.0;
    var tau = 0.0;
    for (var k = 0; k < 9; k++) {
        tau += dichte_neben(o, p + s * (ab + lang * 0.5), false) * lang;
        ab += lang;
        lang *= 1.35;
    }
    textureStore(aus_licht, i + vec3u(0u, 0u, LICHT_N.z * passat.lauf.z), vec4f(exp(-LICHT_MASS * DICHT * tau)));
}

// --- Strahlen ------------------------------------------------------------------------

@group(3) @binding(6) var t_licht: texture_3d<f32>;
@group(3) @binding(7) var p_tiefe: texture_depth_2d;
@group(3) @binding(8) var aus_neu: texture_storage_2d<rgba8unorm, write>;

fn keule(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * c, 1.5));
}
// Streuung in drei Lagen: Jede steht fuer mehrfach gestreutes Licht, das tiefer
// eindringt und seine Richtung vergisst.
fn phasen(c: f32) -> vec3f {
    return vec3f(1.7 * mix(keule(c, 0.90), keule(c, -0.12), 0.65), 0.85 * mix(keule(c, 0.3), keule(c, -0.15), 0.4),
        1.05 * mix(keule(c, 0.15), 1.0 / (4.0 * PI), 0.5));
}
const TIEFER = vec3f(1.0, 0.42, 0.075);

// Welcher der vier Punkte je Strahlengruppe in diesem Bild dran ist.
fn reihe(nr: u32) -> vec2u {
    let k = array<u32, 4>(0u, 3u, 1u, 2u)[nr & 3u];
    return vec2u(k & 1u, k >> 1u);
}
fn weg_bis(hoehe: f32, ry: f32) -> f32 {
    let c = hoehe - bild.auge_zeit.y;
    return 2.0 * c / (ry + sqrt(ry * ry + 4.0 * KRUEMMUNG * c));
}
fn gitter(p: vec2f) -> f32 { return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))); }

// Was ein Koerper weiter als 60 m zwischen den Ort und die Sonne stellt.
fn tau_fern(o: Ort) -> f32 {
    let u = vec3f(o.p.x / GROSS + 0.5, (o.p.y / GROSS + 0.02) * 2.0, clamp(o.p.z / GROSS + 0.5, 0.011, 0.989));
    let fern = textureSampleLevel(t_licht, rundum, vec3f(u.xy, (o.form + o.dreh * FORMEN + u.z) / LAGEN), 0.0).r;
    return -log(max(fern, 0.004)) / LICHT_MASS * mix(0.12, 1.0, smoothstep(0.15, 0.6, o.leben)) * o.mass;
}
// Koerper zwischen dem Ort und der Sonne.
fn tau_wolke(o: Ort, sonne: vec3f, fein: bool) -> f32 {
    let s = drehen(sonne, o.dreh);
    var nah = dichte_neben(o, o.p + s * 27.0, false) * 24.0 + dichte_neben(o, o.p + s * 49.0, false) * 22.0;
    nah += dichte_neben(o, o.p + s * 8.0, fein) * 14.0;
    return nah * DICHT * o.mass + tau_fern(o);
}
// Wie viel Himmel ein Ort sieht, 0..1, aus der Wolke ueber ihm.
fn himmel_ueber(o: Ort) -> f32 {
    let nah = clamp(0.5 - form_lesen(o.form, o.p + vec3f(0.0, 28.0, 0.0)) / 56.0, 0.0, 1.0);
    let weit = clamp(0.5 - form_lesen(o.form, o.p + vec3f(0.0, 90.0, 0.0)) / 180.0, 0.0, 1.0);
    return 0.55 * nah + 0.45 * weit;
}

struct Wolke { sonne: f32, himmel: f32, durch: f32, tiefe: f32 }

// Koerper dieses Bilds, in Kacheln zu 16 x 16 Strahlen sortiert, siehe haufenkachel.rs.
@group(3) @binding(5) var<storage, read> liste: array<u32>;
const TREFFER = 24u;

struct Wolkenteil { ort: vec3f, mass: f32, hoch: f32, nummer: f32, leben: f32 }
fn koerper_aus(nr: u32) -> Wolkenteil {
    let a = liste[1] + 8u * nr;
    let v = bitcast<vec4f>(vec4u(liste[a], liste[a + 1u], liste[a + 2u], liste[a + 3u]));
    let w = bitcast<vec3f>(vec3u(liste[a + 4u], liste[a + 5u], liste[a + 6u]));
    return Wolkenteil(v.xyz, v.w, w.x, w.y, w.z);
}
// Ort eines Strahls nach t Metern im Mass der Form.
fn formort(k: Wolkenteil, r: vec3f, t: f32, quer: f32) -> vec3f {
    let y = r.y * t + t * t * quer * KRUEMMUNG;
    return scheren(vec3f(r.x * t - k.ort.x, (y - k.ort.y) / k.hoch, r.z * t - k.ort.z) / k.mass)
        + vec3f(passat.neigung.x, 0.0, passat.neigung.y) * 120.0;
}
// Von wo bis wo der Strahl durch den Kasten laeuft, in m ab dem Auge.
fn strahl_durch(k: Wolkenteil, r: vec3f, quer: f32) -> vec2f {
    // Ueber einen Koerper hinweg ist die Kruemmung der Erde ein gerades Stueck.
    let t = length(k.ort.xz) / sqrt(max(quer, 1e-4));
    let ort = formort(k, r, t, quer);
    let richtung = scheren(vec3f(r.x, (r.y + 2.0 * t * quer * KRUEMMUNG) / k.hoch, r.z)) / k.mass;
    let invers = 1.0 / select(richtung, vec3f(1e-7), abs(richtung) < vec3f(1e-7));
    let a = (vec3f(-0.47, 0.0, -0.47) * GROSS - ort) * invers;
    let b = (vec3f(0.47, 0.46, 0.47) * GROSS - ort) * invers;
    let nah = min(a, b);
    let weit = max(a, b);
    return vec2f(max(t + max(nah.x, max(nah.y, nah.z)), 0.0), t + min(weit.x, min(weit.y, weit.z)));
}
fn ort_auf(k: Wolkenteil, r: vec3f, t: f32, quer: f32) -> Ort { return ort_an(formort(k, r, t, quer), k.mass, k.hoch, k.nummer, k.leben); }

// Ein Strahl durch die Schicht. `grob` streckt die Schritte.
fn wolke_entlang(r: vec3f, kachel: vec2u, wuerfeln: f32, grob: f32, fein_bis: f32, reicht: f32, schritte: i32) -> Wolke {
    let ab = weg_bis(passat.lage.y, r.y);
    // Die geschlossene Decke hat kein fernes Bild.
    let bis = min(weg_bis(oben_hoch(), r.y), select(reicht, WEIT, passat.lage.x > 0.0));
    let auge = bild.auge_zeit.xyz - vec3f(passat.weg.x, 0.0, passat.weg.y);
    let ph = phasen(dot(r, bild.sonne_dt.xyz));
    let quer = 1.0 - r.y * r.y;
    let s = sonnenweg();
    var t = ab + 9.0 * wuerfeln;
    var w = Wolke(0.0, 0.0, 1.0, 0.0);
    // Die Koerper dieser Kachel, die der Strahl trifft, ungefaehr von nah nach fern. Mehr
    // als TREFFER hintereinander laesst kein Licht mehr durch.
    var treffer: array<vec2f, TREFFER>;
    var nummer: array<u32, TREFFER>;
    var zahl = 0u;
    let kopf = 4u + 2u * (kachel.y * liste[0] + kachel.x);
    let anfang = liste[kopf];
    let ende = anfang + liste[kopf + 1u];
    for (var j = anfang; j < ende && zahl < TREFFER; j++) {
        let b = strahl_durch(koerper_aus(liste[j]), r, quer);
        if b.x < b.y {
            treffer[zahl] = b;
            nummer[zahl] = liste[j];
            zahl++;
        }
    }
    if zahl == 0u && passat.lage.x <= 0.0 { return Wolke(0.0, 0.0, 1.0, 0.0); }
    for (var k = 0; k < schritte && t < bis; k++) {
        let p = auge + r * t;
        let q = vec3f(p.x, p.y + t * t * quer * KRUEMMUNG, p.z);
        // Weit weg genuegen lange Schritte, dort sind auch die Bildpunkte gross.
        let genau = t * 0.0045 * grob;
        let fein = t < fein_bis;
        var o = Ort(vec3f(0.0), 1.0, 0.0, 0.0, vec2f(0.0), 1.0, -48.0, 0.0);
        var bester = NIE;
        var innen = 0;
        var weit = NIE;
        for (var j = 0u; j < zahl; j++) {
            let b = treffer[j];
            if t >= b.y { continue; }
            if t < b.x { weit = min(weit, b.x - t + 0.5); continue; }
            let x = ort_auf(koerper_aus(nummer[j]), r, t, quer);
            innen++;
            weit = min(weit, x.weit);
            if -x.tief * x.mass < bester { bester = -x.tief * x.mass; o = x; }
        }
        if weit >= NIE && passat.lage.x <= 0.0 { break; }
        let dk = dichte(o.p, o.tief, o.leben, o.lee, fein);
        var d = dk.x;
        var schritt = max(9.0 * min(o.mass, 1.0) * grob, genau);
        var decke = vec2f(-100.0, 0.0);
        var dd = 0.0;
        if passat.lage.x > 0.0 {
            decke = decke_bei(q);
            dd = decke_dichte(q, decke.x, fein);
        }
        if max(d, dd) <= 0.0 {
            if passat.lage.x > 0.0 { weit = min(weit, max(-decke.x * 0.35, 0.0)); }
            t += max(schritt * (0.9 + 0.2 * wuerfeln), weit);
            continue;
        }
        // Unter einer Decke gilt fuer alles darin dasselbe Licht, sonst haengen die
        // Haufen als dunkle Flecken davor.
        let ueber = max(decke.y - (q.y - passat.lage.y), 0.0);
        var tau = ueber * DICHT * 0.5 / max(bild.sonne_dt.y, 0.15);
        var frei = mix(0.22, 1.0, exp(-ueber * 0.008));
        if d >= dd {
            var eigen_tau = tau_wolke(o, s, t < 0.5 * fein_bis && w.durch > 0.25);
            // In einem Verband steht auch der Nachbar vor der Sonne.
            if innen > 1 {
                for (var j = 0u; j < zahl; j++) {
                    if t < treffer[j].x || t >= treffer[j].y { continue; }
                    let x = ort_auf(koerper_aus(nummer[j]), r, t, quer);
                    if any(x.p != o.p) || x.form != o.form { eigen_tau += tau_fern(x); }
                }
            }
            tau += eigen_tau * (1.0 - smoothstep(0.0, 250.0, ueber));
            let eigen = mix(0.16, 1.0, himmel_ueber(o)) * mix(0.45, 1.0, smoothstep(0.0, 350.0, o.p.y));
            frei = mix(eigen, frei, smoothstep(0.0, 150.0, ueber));
        } else {
            d = dd;
            schritt = max(18.0 * grob, genau);
        }
        // Flaches Licht streift Nachbarwolken, je tiefer der Ort, desto eher. Darum
        // bleiben Unterseiten am Abend dunkel.
        let streifen = max(400.0 - (q.y - passat.lage.y), 0.0) / (1200.0 * max(bild.sonne_dt.y, 0.03));
        // Mehrfach gestreutes Licht und Himmel kommen von allen Seiten, in Kerben weniger.
        let offen = 1.0 - 0.5 * dk.y * f32(d == dk.x);
        frei *= offen;
        let hell = dot(ph * vec3f(1.0, offen, offen), exp(-tau * TIEFER)) / dot(ph, vec3f(1.0)) * exp(-passat.lage.w * streifen);
        // Je weniger noch durchkommt, desto groeber darf es weitergehen.
        schritt *= 2.2 - 1.2 * w.durch;
        let rest = exp(-d * DICHT * schritt);
        let teil = w.durch * (1.0 - rest);
        w.sonne += teil * hell;
        w.himmel += teil * frei;
        w.tiefe += teil * t;
        w.durch *= rest;
        if w.durch < 0.015 { w.durch = 0.0; break; }
        t += schritt;
    }
    if w.durch < 1.0 { w.tiefe /= 1.0 - w.durch; }
    // Ganz weit weg laufen sie aus, sonst endeten sie an einer geraden Kante.
    let da = 1.0 - smoothstep(0.30, 0.85, w.tiefe / WEIT);
    return Wolke(w.sonne * da, w.himmel * da, mix(1.0, w.durch, da), w.tiefe);
}

// --- Fernes Rundbild ---------------------------------------------------------------------

@group(3) @binding(7) var aus_fern: texture_storage_2d<rgba8unorm, write>;
@group(3) @binding(8) var t_fern_rund: texture_2d<f32>;
@group(3) @binding(9) var t_fern: texture_2d<f32>;

fn rund_richtung(i: vec2u) -> vec3f {
    let uv = (vec2f(i) + 0.5) / vec2f(RUND);
    let hoehe = uv.y * uv.y * PI * 0.5;
    let a = (uv.x - 0.5) * 2.0 * PI;
    return vec3f(sin(a) * cos(hoehe), sin(hoehe), -cos(a) * cos(hoehe));
}
@compute @workgroup_size(8, 8) fn fern_rechnen(@builtin(global_invocation_id) g: vec3u) {
    let i = vec2u(g.x + passat.lauf.y * (RUND.x / TEILE), g.y);
    // Jeder Umlauf trifft etwas anders, sonst staenden die Schritte als Stufen im Bild.
    let wuerfeln = fract(gitter(vec2f(i)));
    let w = wolke_entlang(rund_richtung(i), i / 16u, wuerfeln, 1.0, 0.0, WEIT, 256);
    textureStore(aus_fern, i, vec4f(sqrt(w.sonne), sqrt(w.himmel), w.durch, sqrt(w.tiefe / WEIT)));
}
fn fern_lesen(t: texture_2d<f32>, r: vec3f) -> Wolke {
    let zeile = sqrt(max(asin(clamp(r.y, -1.0, 1.0)), 0.0) / (PI * 0.5)) * f32(RUND.y);
    if zeile >= f32(FERN_ZEILEN) - 1.0 { return Wolke(0.0, 0.0, 1.0, 0.0); }
    let uv = vec2f(atan2(r.x, -r.z) / (2.0 * PI) + 0.5, max(zeile, 0.5) / f32(FERN_ZEILEN));
    let v = textureSampleLevel(t, rundum, uv, 0.0);
    return Wolke(v.x * v.x, v.y * v.y, v.z, v.w * v.w * WEIT);
}
// Die nahe Wolke vor der fernen.
fn davor(nah: Wolke, fern: Wolke) -> Wolke {
    let durch = nah.durch * fern.durch;
    let a = 1.0 - nah.durch;
    let b = nah.durch * (1.0 - fern.durch);
    return Wolke(nah.sonne + nah.durch * fern.sonne, nah.himmel + nah.durch * fern.himmel, durch,
        (nah.tiefe * a + fern.tiefe * b) / max(a + b, 1e-4));
}

@compute @workgroup_size(8, 8) fn strahlen(@builtin(global_invocation_id) i: vec3u) {
    let mass = vec2f(textureDimensions(aus_neu));
    if any(vec2f(i.xy) >= mass) { return; }
    let nr = passat.lauf.x;
    let uv = (vec2f(i.xy * 2u + reihe(nr)) + 0.5) / (mass * 2.0);
    // Ganz hinter Land oder Schiff rechnet niemand.
    let voll = vec2i(bild.aufloesung.xy) - 1;
    let ecke = vec2i(vec2f(i.xy) / mass * bild.aufloesung.xy);
    var frei = false;
    for (var k = 0; k < 9; k++) {
        frei = frei || textureLoad(p_tiefe, min(ecke + vec2i(k % 3, k / 3) * 2 - 1, voll), 0) <= 0.0;
    }
    let r = normalize(blick_strahl(uv));
    if !frei || r.y < -0.004 {
        textureStore(aus_neu, i.xy, vec4f(0.0, 0.0, 1.0, 0.0));
        return;
    }
    let wuerfeln = fract(gitter(vec2f(i.xy)) + f32(nr & 63u) * 0.61803399);
    let nah = wolke_entlang(r, i.xy / 16u, wuerfeln, 1.0, 16000.0, FERN_AB, 256);
    let w = davor(nah, fern_lesen(t_fern, r));
    // Acht Bit genuegen, wenn der Rundungsfehler gestreut ist.
    let korn = (wuerfeln - 0.5) / 255.0;
    textureStore(aus_neu, i.xy, vec4f(sqrt(w.sonne), sqrt(w.himmel), w.durch, sqrt(w.tiefe / WEIT)) + korn * vec4f(1.0, 1.0, 1.0, 0.0));
}

// --- Glaettung ueber vier Bilder ---------------------------------------------------------

@group(3) @binding(2) var t_neu: texture_2d<f32>;
@group(3) @binding(3) var t_alt: texture_2d<f32>;
@group(3) @binding(4) var aus_jetzt: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8) fn glaetten(@builtin(global_invocation_id) i: vec3u) {
    let mass = textureDimensions(aus_jetzt);
    if any(i.xy >= mass) { return; }
    let klein = vec2i(textureDimensions(t_neu));
    let uv = (vec2f(i.xy) + 0.5) / vec2f(mass);
    let hier = vec2i(i.xy / 2u);
    let dran = all((i.xy & vec2u(1u)) == reihe(passat.lauf.x));
    let neu = textureLoad(t_neu, min(hier, klein - 1), 0);
    var tief = vec4f(1.0);
    var hoch = vec4f(0.0);
    var weit = 0.0;
    for (var k = 0; k < 9; k++) {
        let v = textureLoad(t_neu, clamp(hier + vec2i(k % 3, k / 3) - 1, vec2i(0), klein - 1), 0);
        tief = min(tief, v);
        hoch = max(hoch, v);
        weit = max(weit, v.a);
    }
    // Wo stand dieses Stueck Wolke im letzten Bild? Die Strahlen sind um ihren Punkt
    // versetzt, darum verschiebt sich auch das Ablesen des neuen Bilds.
    let versatz = (vec2f(reihe(passat.lauf.x)) - 0.5) / vec2f(mass);
    let ersatz = textureSampleLevel(t_neu, licht_filter, uv - versatz, 0.0);
    let r = normalize(blick_strahl(uv));
    let t = select(20000.0, weit * weit * WEIT, weit > 0.0);
    let p = bild.auge_zeit.xyz + r * t - vec3f(passat.weg.z, 0.0, passat.weg.w);
    let b = bild.proj_sicht_vorher * vec4f(p, 1.0);
    let alt_uv = b.xy / b.w * vec2f(0.5, -0.5) + 0.5;
    var aus = ersatz;
    if eigen.lauf.x > 0.5 && b.w > 0.0 && all(alt_uv > vec2f(0.0)) && all(alt_uv < vec2f(1.0)) {
        let spiel = (hoch - tief) * 0.15 + 0.004;
        let alt = clamp(textureSampleLevel(t_alt, licht_filter, alt_uv, 0.0), tief - spiel, hoch + spiel);
        aus = select(alt, mix(alt, neu, 0.35), dran);
    }
    // Ausserhalb der Wolke gilt die Entfernung ihres Nachbarn. Beim Mitteln mit null
    // stuende der Rand sonst vor dem Dunst und zeichnete sich dunkel ab.
    aus.a = max(aus.a, select(0.0, weit, aus.z > 0.9));
    let korn = (fract(gitter(vec2f(i.xy) + 17.0) + f32(passat.lauf.x & 63u) * 0.61803399) - 0.5) / 255.0;
    textureStore(aus_jetzt, i.xy, aus + korn * vec4f(1.0, 1.0, 1.0, 0.0));
}

// --- Vor den Himmel setzen ------------------------------------------------------------------

@group(3) @binding(2) var t_jetzt: texture_2d<f32>;
@group(3) @binding(3) var e_tiefe: texture_depth_2d;
@group(3) @binding(4) var hell: texture_storage_2d<rgba16float, read_write>;
@group(3) @binding(5) var t_luftschein: texture_2d<f32>;

fn wolken_farbe(r: vec3f, sonne: f32, himmel: f32) -> vec3f {
    let ph = phasen(dot(r, bild.sonne_dt.xyz));
    var oben = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let unten = (oben + sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0)) * vec3f(0.065, 0.085, 0.11);
    // Flaches Licht kommt durch viel mehr Dunst zur Wolke als senkrecht zum Boden, es
    // wird orange, und der Himmel gegenueber leuchtet eher violett als blau.
    let tief = 1.0 - smoothstep(0.04, 0.32, bild.sonne_dt.y);
    let warm = mix(vec3f(0.98, 1.0, 1.04), vec3f(1.10, 0.86, 0.68), tief);
    oben *= mix(vec3f(1.0), vec3f(1.12, 0.94, 1.04), tief);
    return sonne_einstrahlung() * warm * sonne * dot(ph, vec3f(1.0)) + (oben * 0.9 + unten) / PI * himmel;
}
fn wolken_luft(weg: f32) -> vec3f {
    return dunst_durchlass(bild.auge_zeit.y * 0.001, passat.lage.y * 0.0012, weg * 0.001);
}

@compute @workgroup_size(8, 8) fn einsetzen(@builtin(global_invocation_id) i: vec3u) {
    if any(vec2f(i.xy) >= bild.aufloesung.xy) || textureLoad(e_tiefe, i.xy, 0) > 0.0 { return; }
    let uv = (vec2f(i.xy) + 0.5) * bild.aufloesung.zw;
    let w = textureSampleLevel(t_jetzt, licht_filter, uv, 0.0);
    let deckt = 1.0 - w.z;
    if deckt < 0.003 { return; }
    let r = normalize(blick_strahl(uv));
    let l = wolken_farbe(r, w.x * w.x, w.y * w.y);
    let luft = wolken_luft(w.w * w.w * WEIT);
    let hinten = textureLoad(hell, i.xy);
    // Vom Feuer beleuchtete Luft liegt vor der Wolke, sie steht schon im Bild.
    let feuer = feuer_in_der_luft(t_luftschein, i.xy);
    let klar = max(hinten.rgb - feuer, vec3f(0.0));
    // Was die Luft vor der Wolke streut, ist der Anteil des klaren Himmels, den
    // sie auf diesem Weg schon hat.
    let davor = min(klar, himmel_strahl(r) * 1.3) * (1.0 - luft) * deckt;
    textureStore(hell, i.xy, vec4f(klar * w.z + davor + l * luft + feuer, hinten.a));
}

// --- Schatten auf Land und Meer ----------------------------------------------------------------

@group(3) @binding(6) var aus_schatten: texture_storage_2d<r8unorm, write>;

// Licht der Sonne je Fusspunkt auf Meereshoehe, am Wolkenort. Wer hoeher steht, geht am
// Sonnenstrahl entlang hinunter und liest dort, siehe `wolken_sonne`.
@group(3) @binding(7) var schatten_alt: texture_2d<f32>;

@compute @workgroup_size(8, 8) fn schatten_rechnen(@builtin(global_invocation_id) g: vec3u) {
    let i = vec2u(g.x, g.y + passat.lauf.w);
    let s = bild.sonne_dt.xyz;
    let je_hoehe = s.xz / max(s.y, 0.04);
    // Die Karte wiederholt sich alle 16 km. Gemeint ist das Stueck rund um das Auge.
    let in_kachel = (vec2f(i) + 0.5) / 1024.0 * KACHEL - passat.feld.zw;
    let auge = bild.auge_zeit.xz - passat.weg.xy;
    let fuss = in_kachel + round((auge - in_kachel) / KACHEL) * KACHEL;
    let n = 28;
    var tau = 0.0;
    let dick = HOCH * passat.lage.z / f32(n);
    let lang = dick / max(s.y, 0.04);
    for (var k = 0; k < n; k++) {
        let y = passat.lage.y + (f32(k) + 0.5) * dick;
        let xz = fuss + je_hoehe * y;
        tau += dichte_hier(vec3f(xz.x, y, xz.y)) * lang;
    }
    // Duenne Raender streuen das meiste Licht nur wenig zur Seite.
    let neu = exp(-0.3 * DICHT * tau);
    // Rund um das Auge zieht der Schatten weich nach, wenn jemand am Wetter dreht.
    textureStore(aus_schatten, i, vec4f(mix(textureLoad(schatten_alt, i, 0).r, neu, passat.neigung.z)));
}

// --- Rundbild fuer Himmelslicht und Spiegelung ----------------------------------------------------

@group(3) @binding(7) var aus_rund: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8) fn rund_rechnen(@builtin(global_invocation_id) g: vec3u) {
    let i = vec2u(g.x + passat.lauf.y * (RUND.x / TEILE), g.y);
    let r = rund_richtung(i);
    let nah = wolke_entlang(r, i / 16u, 0.5, 3.0, 0.0, FERN_AB, 128);
    let w = davor(nah, fern_lesen(t_fern_rund, r));
    let luft = wolken_luft(w.tiefe);
    // Der Himmel davor bleibt stehen, darum zaehlt sein Anteil zum Durchlass.
    let durch = w.durch + (1.0 - w.durch) * (1.0 - luft.g);
    textureStore(aus_rund, i, vec4f(wolken_farbe(r, w.sonne, w.himmel) * luft, durch));
}
