// Schaum, Schwebstoff und Musterkoordinaten, 60-mal je Sekunde.

@group(0) @binding(0) var wasser: texture_2d<f32>;
@group(0) @binding(1) var filter_linear: sampler;
@group(0) @binding(2) var strom_ziel: texture_storage_2d<rgba16float, write>;
// Belegt dieselbe Stelle, weil `fuehren` das Ziel von `mitteln` nur liest.
@group(0) @binding(2) var fronten: texture_2d<f32>;

@group(0) @binding(3) var hindernis: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> einschlaege: Einschlaege;

@group(1) @binding(0) var strom: texture_2d<f32>;
@group(1) @binding(1) var schaum_alt: texture_2d<f32>;
@group(1) @binding(2) var muster_alt: texture_2d<f32>;
@group(1) @binding(3) var schaum_neu: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var muster_neu: texture_storage_2d<rgba32float, write>;
@group(1) @binding(5) var schaum_feld: texture_storage_2d<rgba16float, write>;

const DT = 1.0 / 60.0;
// So lange traegt eine Musterlage, bis die naechste sie abloest.
const LAGE_TAKTE = 1024u;
// x Takt, yz Mitte des Felds in m
var<immediate> direkt: vec4u;
fn feld_mitte() -> vec2f { return bitcast<vec2f>(direkt.yz); }
fn front_mitte() -> f32 { return feld_mitte().x; }

fn front_lesen(spalte: i32, zeile: i32) -> vec4f {
    return textureLoad(fronten, vec2i(spalte, zeile), 0);
}

// Mittlere Stroemung ueber 0,5 m. Das Schaumnetz folgt ihr und zerreisst
// dadurch nicht in Faeden.
@compute @workgroup_size(8, 8) fn mitteln(@builtin(global_invocation_id) i: vec3u) {
    var s = vec3f(0.0);
    for (var y = 0u; y < 8u; y += 2u) {
        for (var x = 0u; x < 8u; x += 2u) {
            let uv = (vec2f(i.xy * 8u + vec2u(x, y)) + 1.0) / vec2f(textureDimensions(wasser));
            s += textureSampleLevel(wasser, filter_linear, uv, 0.0).xyz;
        }
    }
    textureStore(strom_ziel, i.xy, vec4f(s.yz / max(s.x, 0.05), s.x / 16.0, 0.0));
}

// Wassertiefe zwei Zellen landwaerts.
fn davor_land(p: vec2i, n: vec2i) -> f32 { return textureLoad(wasser, min(p + vec2i(0, 2), n - 1), 0).x; }

fn tempo(c: vec4f) -> vec2f { return c.yz / max(c.x, 0.004); }

@compute @workgroup_size(8, 8) fn fuehren(@builtin(global_invocation_id) i: vec3u) {
    let n = vec2i(textureDimensions(wasser));
    let p = vec2i(i.xy);
    let c = textureLoad(wasser, p, 0);
    let west = textureLoad(wasser, max(p - vec2i(1, 0), vec2i(0)), 0);
    let ost = textureLoad(wasser, min(p + vec2i(1, 0), n - 1), 0);
    let sued = textureLoad(wasser, max(p - vec2i(0, 1), vec2i(0)), 0);
    let nord = textureLoad(wasser, min(p + vec2i(0, 1), n - 1), 0);
    let dx = GEBIET / f32(n.x);

    let nass = smoothstep(0.002, 0.008, c.x);
    var u = tempo(c) * nass;
    let uv = (vec2f(p) + 0.5) / vec2f(n);
    // Schaum folgt vor allem der mittleren Stroemung. Feine Scherung zoege seine
    // Dichte zu Faeden aus.
    let fern = textureSampleLevel(strom, filter_linear, uv, 0.0).xy * nass;
    let zurueck = uv - mix(u, fern, 0.8) * DT / GEBIET;
    let s = textureSampleLevel(schaum_alt, filter_linear, zurueck, 0.0);

    // Wo Wasser zusammenlaeuft und dabei steil steht, bricht die Welle.
    let enge = -(tempo(ost).x - tempo(west).x + tempo(nord).y - tempo(sued).y) / (2.0 * dx);
    let steil = length(vec2f(ost.x + ost.w - west.x - west.w, nord.x + nord.w - sued.x - sued.w)) / (2.0 * dx);
    // Walzen legen den Teppich. Solange die Lippe noch faellt, bleibt die Front
    // glatt.
    let xz = (uv - 0.5) * GEBIET + feld_mitte();
    var ruhig = 1.0;
    var walze = 0.0;
    for (var bits = fronten_bei(xz.x); bits != 0u; bits &= bits - 1u) {
        let k = i32(firstTrailingBit(bits));
        let f = front_bei(xz.x, k);
        if f.staerke < 0.02 { continue; }
        let d = (xz.y - f.z) / (sqrt(1.0 + f.steigung * f.steigung) * f.hoehe);
        if abs(d) > 3.0 { continue; }
        let auf = smoothstep(mix(0.5, 0.95, f.wurf), mix(0.8, 1.2, f.wurf), f.phase);
        ruhig = min(ruhig, 1.0 - f.staerke * (1.0 - auf) * (1.0 - smoothstep(1.5, 2.5, abs(d))));
        let lappen = max(wuerfel_rauschen(vec3f(xz.x * 1.3, f.z * 0.2, f32(direkt.x) / 90.0))
            + 0.6 * wuerfel_rauschen(vec3f(xz.x * 4.1, f.z * 0.3 + 7.0, f32(direkt.x) / 50.0)), 0.0);
        walze = max(walze, f.staerke * auf * smoothstep(-1.2, -0.3, d) * (1.0 - smoothstep(0.4, 0.8, d - 0.8 * lappen))
            // Kleine Wellen legen nur einen duennen Schleier. Taeten sie es wie
            // die grossen, bliebe zwischen den Gruppen nie freies Wasser.
            * smoothstep(0.05, 0.34, f.hoehe) * mix(1.0, 0.8, smoothstep(3.0, 9.0, f.phase)));
    }
    let bruch = max(smoothstep(1.2, 5.0, enge) * smoothstep(0.12, 0.5, steil) * smoothstep(0.015, 0.08, c.x) * ruhig, walze);

    var wirbel = max(s.w * exp(-DT / 0.25), bruch);
    // Rings um einen Stein, der aus dem Wasser ragt, wirbelt jede Stroemung.
    let spiegel_hier = c.x + c.w;
    let r = 3.0 / f32(n.x);
    var am_stein = 0.0;
    for (var k = 0; k < 4; k++) {
        let q = vec2f(select(-r, r, (k & 1) == 1), select(-r, r, k > 1));
        am_stein += 0.25 * step(spiegel_hier - 0.03, textureSampleLevel(hindernis, filter_linear, uv + q, 0.0).x);
    }
    let kranz = smoothstep(0.0, 0.5, am_stein) * nass * smoothstep(0.35, 1.3, length(u));
    if c.x < 0.004 && am_stein > 0.6 {
        // Trockener Stein merkt sich den letzten Schlag, damit das Wasser an ihm
        // danach noch einige Sekunden weiss ablaeuft.
        var rand = s.w;
        for (var k = 0; k < 4; k++) {
            let q = p + vec2i(select(0, k * 2 - 1, k < 2), select(0, k * 2 - 5, k >= 2));
            rand = max(rand, textureLoad(schaum_alt, clamp(q, vec2i(0), n - 1), 0).w - 0.05);
        }
        wirbel = rand * exp(-DT / 2.8);
    }
    var dichte = s.x;
    // Die Walze legt keinen gleichmaessigen Teppich: Wo sie kraeftig stuerzt,
    // bleibt eine dichte Decke zurueck, daneben nur ein paar Fetzen. Die Bahnen
    // sind quer zum Ufer gestreckt, so wie sie laeuft.
    let fleck = wuerfel_rauschen(vec3f(xz.x * 0.42, xz.y * 0.16, f32(direkt.x) / 700.0))
        + 0.55 * wuerfel_rauschen(vec3f(xz.x * 1.25, xz.y * 0.55, f32(direkt.x) / 600.0 + 5.0));
    let dicht = mix(0.42, 1.0, smoothstep(-0.55, 0.35, fleck));
    dichte += max(dicht - dichte, 0.0) * (1.0 - exp(-DT * 9.0 * wirbel * wirbel));
    // Schaum schiebt nur Wasser vor sich her, das kurz davor aufgewuehlt war. Der
    // Schwebsand merkt es sich einige Sekunden. Ruhiger Auslauf bleibt klar und
    // endet im schmalen Saum.
    let wuehlt = smoothstep(0.06, 0.25, s.z);
    // Die Zunge schiebt beim Auflaufen einen Wulst aus Schaum vor sich her.
    let davor = textureLoad(wasser, clamp(p + vec2i(round(normalize(u + vec2f(0.0, 1e-4)) * 2.5)), vec2i(0), n - 1), 0).x;
    let zunge = smoothstep(0.25, 0.8, length(u)) * (1.0 - smoothstep(0.001, 0.006, davor)) * smoothstep(0.001, 0.004, c.x) * step(0.0, u.y);
    dichte += (1.0 - dichte) * (1.0 - exp(-DT * 5.0 * zunge * wuehlt));
    // Am hoechsten Stand bleibt die Kante einen Augenblick stehen und legt eine
    // Linie aus Blasen ab, die auf dem Sand liegen bleibt.
    let wende = (1.0 - smoothstep(0.10, 0.30, length(u))) * (1.0 - smoothstep(0.0004, 0.002, davor_land(p, n)))
        * smoothstep(0.0006, 0.002, c.x) * (1.0 - smoothstep(0.012, 0.03, c.x)) * step(0.02, c.w);
    dichte += (0.75 - min(dichte, 0.75)) * (1.0 - exp(-DT * 6.0 * wende * wuehlt));
    dichte += (1.0 - dichte) * (1.0 - exp(-DT * 4.0 * kranz));
    // Geeicht an einer senkrechten Drohnenaufnahme: nach 0, 1, 2, 4 und 8 s noch
    // 82, 53, 46, 29 und 6 %. Die Decke reisst rasch auf, das Netz haelt, und
    // seine letzten Faeden vergehen wieder schnell. Auf dem Sand dauert es am
    // laengsten.
    // Manche Stellen halten doppelt so lange wie ihre Nachbarn. So stehen immer
    // alte und junge Flecken nebeneinander.
    let zaeh = 1.0 + 0.6 * wuerfel_rauschen(vec3f(xz.x * 0.7 + 31.0, xz.y * 0.4, f32(direkt.x) / 2400.0));
    let halt = mix(9.0, mix(mix(2.0, 6.0, smoothstep(0.08, 0.35, dichte)), 2.2, smoothstep(0.5, 0.8, dichte)), nass) * zaeh;
    // Auf Stein laeuft das Wasser darunter weg und die Blasen platzen.
    let stein = textureSampleLevel(hindernis, filter_linear, uv, 0.0).x;
    let auf_stein = step(c.w - 0.1, stein) * (1.0 - smoothstep(0.04, 0.12, c.x));
    dichte *= exp(-DT * mix((1.0 - min(wirbel, 1.0)) / (halt * (1.0 + 0.8 * am_stein)), 1.6, auf_stein));
    // Ein eintauchender Koerper reisst den Teppich auf und schiebt ihn zu einem
    // Ring zusammen. Das Loch schliesst sich erst, wenn neuer Schaum kommt.
    if einschlaege.juengster != 0u && seit(direkt.x, einschlaege.juengster - 1u) < 0.6 {
        for (var k = 0u; k < EINSCHLAEGE; k++) {
            let e = einschlaege.liste[k];
            let t = seit(direkt.x, e.takt);
            if e.ort.w <= 0.0 || t > 0.6 { continue; }
            let weit = e.ort.w * (1.4 + 2.6 * smoothstep(0.0, 0.4, t)) + 0.04;
            let d = distance(xz, e.ort.xz) * (1.0 + 0.12 * finger(atan2(xz.y - e.ort.z, xz.x - e.ort.x), f32(e.takt % 977u)));
            dichte *= mix(1.0 - 0.35 * smoothstep(0.0, 0.1, t), 1.0, smoothstep(0.75, 1.0, d / weit));
            let ring = exp(-pow((d / weit - 1.12) * 6.0, 2.0)) * min(e.tempo.z / 3.0, 1.0);
            dichte += (1.0 - dichte) * (1.0 - exp(-DT * 7.0 * ring));
        }
    }
    // Vorn schiebt die Zunge einen schmalen dichten Saum vor sich her. Kehrt das
    // Wasser um, bleibt er als Linie liegen, im Film dahinter loest er sich auf.
    let land = textureLoad(wasser, min(p + vec2i(0, 1), n - 1), 0).x;
    let kante = (1.0 - smoothstep(0.0008, 0.003, min(land, davor))) * smoothstep(0.0006, 0.002, c.x) * step(0.02, c.w)
        * smoothstep(-0.12, 0.05, u.y);
    var saum = s.y * exp(-DT / mix(4.0, 0.45, nass));
    // Laeuft eine Zunge steil auf fast trockenen Grund, ist ihre Spitze zerrissen
    // und voller Luft, auch wo die Verfolgung der Fronten abreisst, etwa hinter
    // einem Fels. Sie laeuft zu schnell ueber eine Zelle, als dass sich dort
    // Dichte aufbauen koennte. Stufen mitten im Wasser, wo Wellen einander
    // kreuzen, bleiben klar: Weiss standen sie als Schlaufen und Kreuze da.
    let voraus = textureLoad(wasser, clamp(p + vec2i(round(normalize(u + vec2f(0.0, 1e-4)) * 4.0)), vec2i(0), n - 1), 0).x;
    let stufe = smoothstep(0.13, 0.32, steil) * smoothstep(0.4, 1.6, enge) * smoothstep(0.004, 0.02, c.x)
        * (1.0 - smoothstep(0.010, 0.035, voraus)) * smoothstep(0.35, 0.9, length(u)) * smoothstep(0.0, 0.3, u.y) * ruhig;
    // Als Dichte, denn `saum` zeichnet nur den duennen Rand.
    dichte += max(0.9 - dichte, 0.0) * (1.0 - exp(-DT * 14.0 * stufe));
    wirbel = max(wirbel, 0.8 * stufe);
    saum = max(saum, kante * smoothstep(-0.55, 0.15, wuerfel_rauschen(vec3f(xz.x * 1.7, xz.y * 0.5, f32(direkt.x) / 800.0 + 2.0))));

    // Wirbel und schnelle Stroemung heben Sand auf, in tiefem Wasser weniger.
    // Ein grosser Koerper reisst Luft mit hinunter, die noch eine Weile aufsteigt.
    if einschlaege.juengster != 0u && seit(direkt.x, einschlaege.juengster - 1u) < 1.6 {
        for (var k = 0u; k < EINSCHLAEGE; k++) {
            let e = einschlaege.liste[k];
            let t = seit(direkt.x, e.takt);
            if e.ort.w < 0.12 || t < 0.12 || t > 1.6 { continue; }
            let d = distance(xz, e.ort.xz) / (e.ort.w * (1.6 + 1.2 * t));
            wirbel = max(wirbel, (1.0 - smoothstep(0.4, 1.0, d)) * (1.0 - smoothstep(0.6, 1.6, t)) * min(e.tempo.z / 4.0, 1.0));
        }
    }
    let grundnah = exp(-1.6 * c.x);
    let auf = (0.5 * wirbel + 0.05 * smoothstep(0.5, 2.0, length(u))) * grundnah;
    let schweb = (s.z + DT * 1.2 * auf) * exp(-DT * 0.35);

    // Zwei Lagen desselben Musters treiben mit und beginnen abwechselnd neu.
    // Das Feld wird dabei staendig geglaettet: Es darf sich verschieben, aber
    // nicht verzerren, sonst zieht die Stroemung den Schaum zu Straehnen.
    // Auch vor der Zunge treibt das Muster mit. Bliebe es auf trockenem Sand stehen,
    // dehnte es sich an ihrem Rand zu Strichen.
    let treibt = textureSampleLevel(strom, filter_linear, uv, 0.0).xy;
    let quelle = uv - treibt * DT / GEBIET;
    var m = textureSampleLevel(muster_alt, filter_linear, quelle, 0.0);
    // Halbe Zellen: Ganze liessen Spruenge von Zelle zu Zelle stehen.
    let w = 4.5 / f32(n.x);
    let mo = textureSampleLevel(muster_alt, filter_linear, quelle + vec2f(w, 0.0), 0.0);
    let mw = textureSampleLevel(muster_alt, filter_linear, quelle - vec2f(w, 0.0), 0.0);
    let mn = textureSampleLevel(muster_alt, filter_linear, quelle + vec2f(0.0, w), 0.0);
    let ms = textureSampleLevel(muster_alt, filter_linear, quelle - vec2f(0.0, w), 0.0);
    // Ein Wirbel wickelte das Muster zu Ringen auf. Wo es sich um mehr als rund ein
    // Drittel dehnt, loest es sich von der Stroemung und laeuft zurueck.
    let gx = (mo - mw) / (2.0 * w * GEBIET);
    let gz = (mn - ms) / (2.0 * w * GEBIET);
    let dehnt = vec2f(max(length(gx.xy), length(gz.xy)), max(length(gx.zw), length(gz.zw)));
    let bleibt = exp(-DT * 14.0 * smoothstep(vec2f(0.30), vec2f(0.80), dehnt));
    m = (mix(m, 0.25 * (mo + mw + mn + ms), 0.35) - (treibt * DT).xyxy) * bleibt.xxyy;
    // Beide Haelften wechseln, wenn ihr Gewicht im Bild null ist.
    let lage = direkt.x % LAGE_TAKTE;
    if lage < 4u { m = vec4f(0.0, 0.0, m.zw); }
    if (lage + LAGE_TAKTE / 2u) % LAGE_TAKTE < 4u { m = vec4f(m.xy, 0.0, 0.0); }

    let neu = vec4f(clamp(dichte, 0.0, 1.0), saum, min(schweb, 4.0), wirbel);
    textureStore(schaum_neu, p, neu);
    textureStore(schaum_feld, p, neu);
    textureStore(muster_neu, p, m);
}
