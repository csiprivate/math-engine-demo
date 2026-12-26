// Bewegte Koerper im Wasser: Druck auf die Umgebung und Spritzer.
//
// Ein Koerper drueckt das Wasser unter sich so weg, als staende der Spiegel dort
// um die eingetauchte Hoehe hoeher. Nur das Tempo aendert sich, die Menge bleibt
// beim Loeser. Liegt der Stein auf dem Grund, uebernimmt das Hindernisfeld.


@group(0) @binding(0) var stand: texture_storage_2d<rgba32float, read_write>;
@group(0) @binding(1) var<storage, read> steine: array<Koerper, KOERPER_FELD>;
@group(0) @binding(2) var<storage, read> gefuehrte: array<Gefuehrt, 32>;
// Je Zelle: 1 bei neuen Stoessen, dann deren Summe fuer Tempo x und z. Abdruecke
// ueberdecken einander. Zoege jeder Koerper seinen Stoss selbst vom Stand ab,
// gingen Stoesse je nach Reihenfolge verloren, und kein Lauf gliche dem anderen.
// Ganze Zahlen, denn deren Summe haengt nicht von der Reihenfolge ab.
@group(0) @binding(3) var<storage, read_write> stoesse: array<atomic<i32>>;
@group(1) @binding(0) var<storage, read_write> tropfen: array<Tropfen>;
@group(1) @binding(1) var<storage, read_write> kopf: Tropfenkopf;
@group(1) @binding(2) var<storage, read_write> einschlaege: Einschlaege;
// 1, solange ein Koerper im Wasser liegt. Ab KOERPER_FELD stehen die gefuehrten.
@group(1) @binding(3) var<storage, read_write> getaucht: array<u32, ALLE>;
// Eine Welle trifft einen stehenden Koerper, oder er faellt um.
struct Anprall {
    // w Breite des Koerpers quer zur Stroemung in m.
    ort: vec4f,
    // Tempo des Wassers gegen den Koerper in m/s, w eingetauchte Hoehe in m.
    tempo: vec4f,
    kraft: f32,
    sturz: f32,
    frei: vec2f,
}
struct Eben {
    // Einschlaege dieses Schritts, je Koerper einer. Gueltig mit seinem Bit in treffer.
    liste: array<Einschlag, ALLE>,
    treffer: array<atomic<u32>, TREFFERWORTE>,
    // Steht hier, weil ein Durchlauf nur acht Speicherpuffer binden darf.
    anprall: Anprall,
}
@group(1) @binding(4) var<storage, read_write> eben: Eben;
// x Saat, y Takt des Loesers, z Ecke des Wassers in Umzugsschritten, w Zahl der bewegten
// Koerper, in `anprallen` die Schritte seit dem Treffer.
var<immediate> saat: vec4u;

const DX = WASSER_ZELLE;
const DT = 1.0 / 120.0;
const KANTE = 24;
// Platz des Rumpfs in `Felder::gefuehrt`, siehe spiel/src/gefuehrt.rs.
const RUMPF = 6u;

// Einheiten je m/s in `stoesse`.
const FEIN = 1048576.0;

var<workgroup> taucht: array<f32, 576>;

fn anstossen(p: vec2i, v: vec2f) {
    let i = 3 * (p.y * N + p.x);
    atomicStore(&stoesse[i], 1);
    atomicAdd(&stoesse[i + 1], i32(round(v.x * FEIN)));
    atomicAdd(&stoesse[i + 2], i32(round(v.y * FEIN)));
}

fn drehen_zurueck(q: vec4f, v: vec3f) -> vec3f {
    let t = 2.0 * cross(-q.xyz, v);
    return v + q.w * t + cross(-q.xyz, t);
}

// Eingetauchte Hoehe des Ellipsoids ueber einer Zelle in m.
fn tauchtiefe(k: Koerper, p: vec2i) -> f32 {
    let c = textureLoad(stand, clamp(p, vec2i(0), vec2i(N - 1)));
    if c.x <= 0.0 { return 0.0; }
    let xz = (vec2f(p) + 0.5) * DX + ecke_m();
    // Kleiner als eine Zelle darf der Abdruck nicht sein.
    let mass = max(k.groesse_id.xyz, vec3f(0.4 * DX));
    let a = drehen_zurueck(k.lage, vec3f(xz.x - k.ort_radius.x, 0.0, xz.y - k.ort_radius.z)) / mass;
    let d = drehen_zurueck(k.lage, vec3f(0.0, 1.0, 0.0)) / mass;
    let dd = dot(d, d);
    let ad = dot(a, d);
    let w = ad * ad - dd * (dot(a, a) - 1.0);
    if w <= 0.0 { return 0.0; }
    let unten = k.ort_radius.y + (-ad - sqrt(w)) / dd;
    let oben = k.ort_radius.y + (-ad + sqrt(w)) / dd;
    return max(min(oben, c.x + c.w) - max(unten, c.w), 0.0);
}

fn wuerfeln(v: vec3u) -> vec4f {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return vec4f(vec4u(x, x.x ^ (x.y >> 5u)) >> vec4u(8u)) / 16777216.0;
}

// Was beide Arten von Koerpern dem Wasser antun. `halb` ist ihr mittlerer
// Halbmesser, `unten` die Hoehe ihres tiefsten Punkts, `ab_tempo` das Mindesttempo
// nach unten fuer einen Einschlag, `kraft` der Anteil der eingetauchten Hoehe, der
// als Druck wirkt.
fn wirken(g: vec2u, nr: u32, ort: vec3f, unten: f32, tempo: vec3f, halb: f32, ab_tempo: f32, kraft: f32, da: bool, ecke: vec2i) {
    if !da {
        if nr == 0u { getaucht[g.y] = 0u; }
        return;
    }
    let rege = smoothstep(0.10, 0.60, length(tempo));
    for (var i = i32(nr); i < KANTE * KANTE; i += 64) {
        let q = vec2i(i % KANTE, i / KANTE);
        if any(q == vec2i(0)) { continue; }
        let hier = taucht[i];
        let s = hier - vec2f(taucht[i - 1], taucht[i - KANTE]);
        if s.x == 0.0 && s.y == 0.0 { continue; }
        let c = textureLoad(stand, ecke + q);
        var v = vec2f(0.0);
        let west = textureLoad(stand, ecke + q - vec2i(1, 0));
        let sued = textureLoad(stand, ecke + q - vec2i(0, 1));
        // Ueber einem ruhenden Koerper steht der Spiegel eben. Schoebe er weiter,
        // bliebe ein Trichter ueber ihm offen.
        let stoss = rege * clamp(9.81 * DT / DX * kraft * s, vec2f(-0.25), vec2f(0.25));
        // Der Koerper nimmt das Wasser um sich herum mit.
        let zug = 0.06 * tempo.xz * min(hier / max(c.x, 0.02), 1.0);
        if max(c.x, west.x) > 0.005 { v.x = clamp(zug.x - stoss.x, -0.6, 0.6); }
        if max(c.x, sued.x) > 0.005 { v.y = clamp(zug.y - stoss.y, -0.6, 0.6); }
        anstossen(ecke + q, v);
    }

    if nr != 0u { return; }
    // Der Augenblick, in dem der Koerper den Spiegel durchstoesst.
    let v = tempo;
    let c = textureLoad(stand, ecke + KANTE / 2);
    let spiegel = c.x + c.w;
    let drin = c.x > 0.015 && unten < spiegel;
    if drin && getaucht[g.y] == 0u && -v.y > ab_tempo && halb > 0.012 {
        // In flachem Wasser fehlt der Haut der Nachschub.
        let nachschub = smoothstep(0.0, 1.6 * halb, c.x);
        eben.liste[g.y] = Einschlag(vec4f(ort.x, spiegel, ort.z, halb),
            vec3f(v.x, v.z, -v.y * mix(0.45, 1.0, nachschub)), saat.y);
        atomicOr(&eben.treffer[g.y / 32u], 1u << (g.y % 32u));
    }
    getaucht[g.y] = select(0u, 1u, drin);
}

// Erst wenn alle Koerper gestossen haben. Von mehreren Abdruecken auf einer Zelle
// legt der erste die ganze Summe an.
@compute @workgroup_size(8, 8)
fn anlegen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    // Unten die bewegten, oben die gefuehrten.
    if g.y == 1u && g.x >= GEFUEHRT_MAX { return; }
    let ort = select(steine[g.x].ort_radius.xz, gefuehrte[min(g.x, GEFUEHRT_MAX - 1u)].ort.xz, g.y == 1u);
    let ecke = vec2i(floor((ort - ecke_m()) / DX)) - KANTE / 2;
    if any(ecke <= vec2i(1)) || any(ecke + KANTE >= vec2i(N - 1)) { return; }
    for (var i = i32(nr); i < KANTE * KANTE; i += 64) {
        let p = ecke + vec2i(i % KANTE, i / KANTE);
        let s = 3 * (p.y * N + p.x);
        if atomicLoad(&stoesse[s]) == 0 || atomicExchange(&stoesse[s], 0) == 0 { continue; }
        var c = textureLoad(stand, p);
        c.y += f32(atomicExchange(&stoesse[s + 1], 0)) / FEIN;
        c.z += f32(atomicExchange(&stoesse[s + 2], 0)) / FEIN;
        textureStore(stand, p, c);
    }
}

// Leert abgelaufene Plaetze und reiht die Einschlaege dieses Schritts nach der
// Nummer des Koerpers ein.
@compute @workgroup_size(1)
fn einreihen() {
    if einschlaege.juengster != 0u {
        var lebt = false;
        for (var k = 0u; k < EINSCHLAEGE; k++) {
            if einschlaege.liste[k].ort.w <= 0.0 { continue; }
            if seit(saat.y, einschlaege.liste[k].takt) > EINSCHLAG_LEBEN {
                einschlaege.liste[k].ort.w = 0.0;
            } else {
                lebt = true;
            }
        }
        if !lebt { einschlaege.juengster = 0u; }
    }
    for (var w = 0u; w * 32u < saat.w; w++) { treffer_einreihen(w); }
    treffer_einreihen(KOERPER_FELD / 32u);
}
fn treffer_einreihen(w: u32) {
    for (var bits = atomicExchange(&eben.treffer[w], 0u); bits != 0u; bits &= bits - 1u) {
        einschlaege.liste[einschlaege.zahl % EINSCHLAEGE] = eben.liste[w * 32u + firstTrailingBit(bits)];
        einschlaege.zahl += 1u;
        einschlaege.juengster = saat.y + 1u;
    }
}

@compute @workgroup_size(8, 8)
fn eintauchen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    let k = steine[g.x];
    let r = k.ort_radius.w;
    let mitte = vec2i(floor((k.ort_radius.xz - ecke_m()) / DX));
    let ecke = mitte - KANTE / 2;
    let da = r > 0.0 && all(ecke > vec2i(1)) && all(ecke + KANTE < vec2i(N - 1));
    for (var i = i32(nr); i < KANTE * KANTE; i += 64) {
        taucht[i] = 0.0;
        if da { taucht[i] = tauchtiefe(k, ecke + vec2i(i % KANTE, i / KANTE)); }
    }
    workgroupBarrier();
    let mass = k.groesse_id.xyz;
    let halb = pow(max(mass.x * mass.y * mass.z, 1e-9), 1.0 / 3.0);
    wirken(vec2u(g.x), nr, k.ort_radius.xyz, k.ort_radius.y - halb, k.tempo.xyz, halb, 0.7, 1.0, da, ecke);
}

// --- Gefuehrte Koerper: Schuhe, Beine, Rumpf, Brett, Stock ---------------------

// Eingetauchte Hoehe ueber einer Zelle, an acht Stellen der Wassersaeule gezaehlt.
fn gefuehrt_tiefe(k: Gefuehrt, p: vec2i) -> f32 {
    let c = textureLoad(stand, clamp(p, vec2i(0), vec2i(N - 1)));
    if c.x <= 0.002 { return 0.0; }
    let xz = (vec2f(p) + 0.5) * DX + ecke_m();
    var s = 0.0;
    for (var i = 0; i < 8; i++) {
        let y = c.w + c.x * (f32(i) + 0.5) / 8.0;
        let a = gefuehrt_flaeche(k, vec3f(xz.x, y, xz.y) - k.ort.xyz).w;
        // Schmaler als eine Zelle zaehlt ein Koerper nach seinem Anteil an ihr.
        s += clamp(0.5 - a / DX, 0.0, 1.0);
    }
    return s * c.x / 8.0;
}

@compute @workgroup_size(8, 8)
fn gefuehrte_eintauchen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    let k = gefuehrte[g.x];
    let mitte = vec2i(floor((k.ort.xz - ecke_m()) / DX));
    let ecke = mitte - KANTE / 2;
    // Wer lange nichts mehr gemeldet hat, ist nicht mehr da.
    let da = k.ort.w > 0.0 && gefuehrt_alter(k, saat.x) < 0.2 && all(ecke > vec2i(1)) && all(ecke + KANTE < vec2i(N - 1));
    for (var i = i32(nr); i < KANTE * KANTE; i += 64) {
        taucht[i] = 0.0;
        if da { taucht[i] = gefuehrt_tiefe(k, ecke + vec2i(i % KANTE, i / KANTE)); }
    }
    workgroupBarrier();
    var halb = pow(max(k.halb.x * k.halb.y * k.halb.z, 1e-9), 1.0 / 3.0);
    var hoch = halb;
    if k.ort.w == GEFUEHRT_KAPSEL {
        halb = k.halb.x;
        hoch = abs(gefuehrt_drehen(k.lage, vec3f(0.0, k.halb.y, 0.0)).y) + k.halb.x;
    }
    var unten = k.ort.y - hoch;
    // Mehr als den Staudruck setzt ein Koerper dem Wasser nicht entgegen, und
    // ganz untergetaucht hebt er den Spiegel kaum noch. Zaehlte seine volle Hoehe,
    // staende ueber jedem Taucher ein Trichter bis zum Auge.
    let mitten = textureLoad(stand, clamp(mitte, vec2i(0), vec2i(N - 1)));
    let staudruck = dot(k.tempo.xyz, k.tempo.xyz) / 19.62;
    let nass = max(taucht[(KANTE / 2) * KANTE + KANTE / 2], 0.02);
    let deckung = max(mitten.x + mitten.w - k.ort.y - hoch, 0.0);
    let kraft = min(staudruck / nass, 1.0) * exp(-deckung / max(halb, 0.05));
    if g.x == RUMPF {
        // Der Rumpf steht fuer den ganzen Menschen von rund 70 l. Er schlaegt auf,
        // sobald die Fuesse das Wasser beruehren, nicht erst die Huefte.
        halb = 0.24;
        unten = k.ort.y - 1.1;
    }
    wirken(vec2u(g.x, KOERPER_FELD + g.x), nr, k.ort.xyz, unten, k.tempo.xyz, halb, select(0.9, 1.6, g.x == RUMPF), kraft, da, ecke);
    if !da || nr >= 24u { return; }

    // Wer schnell durchs Wasser watet, wirft es in Fahrtrichtung hoch.
    let v = k.tempo.xz;
    let schnell = length(v);
    let c = textureLoad(stand, mitte);
    let tief = taucht[(KANTE / 2) * KANTE + KANTE / 2];
    let w = wuerfeln(vec3u(g.x + 900u, nr, saat.x));
    let rate = clamp(0.10 * (schnell - 1.1), 0.0, 0.5) * smoothstep(0.004, 0.03, tief) * (1.0 - smoothstep(0.5, 1.0, tief));
    if w.w >= rate { return; }
    let b = wuerfeln(vec3u(g.x + 1300u, nr, saat.x));
    let vor = v / max(schnell, 1e-3);
    let seit_ = vec2f(-vor.y, vor.x) * (b.x - 0.5) * 2.0;
    let o = k.ort.xz + vor * halb * 0.8 + seit_ * halb;
    let raus = vor * (0.35 + 0.5 * b.y) + seit_ * 0.45;
    tropfen_werfen(vec3f(o.x, c.x + c.w + 0.01, o.y), vec3f(raus.x, 0.25 + 0.55 * b.z, raus.y) * schnell, vec4f(1.0, 0.7 * b.w * b.w, 0.0, 0.0));
}

// Spuren im Schaum: Der Koerper schiebt den Teppich auseinander, hinter ihm
// kocht das Wasser.
@group(2) @binding(0) var schaum_stand: texture_storage_2d<rgba16float, read_write>;
@group(2) @binding(1) var schaum_feld: texture_storage_2d<rgba16float, read_write>;

fn zieht_spur(k: Gefuehrt) -> bool { return k.ort.w > 0.0 && gefuehrt_alter(k, saat.x) <= 0.2; }
// Untere Ecke des Fensters, in dem ein Koerper den Schaum aendert.
fn spur_ecke(k: Gefuehrt) -> vec2i { return vec2i(floor((k.ort.xz - ecke_m()) / DX)) - KANTE / 2; }

// Fenster ueberdecken einander. Jede Zelle gehoert dem ersten Koerper, dessen
// Fenster sie enthaelt. Er rechnet alle zusammen, sonst zaehlte, wer zuerst schreibt.
@compute @workgroup_size(8, 8)
fn spuren(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_id) l: vec3u) {
    if !zieht_spur(gefuehrte[g.x]) { return; }
    let p = spur_ecke(gefuehrte[g.x]) + vec2i(l.xy + 8u * vec2u(g.y % 3u, g.y / 3u));
    if any(p < vec2i(0)) || any(p >= vec2i(N)) { return; }
    let c = textureLoad(stand, p);
    if c.x < 0.003 { return; }
    let xz = (vec2f(p) + 0.5) * DX + ecke_m();
    var nah = false;
    var bleibt = 1.0;
    var kocht = 0.0;
    var wirbel = 0.0;
    for (var i = 0u; i < GEFUEHRT_MAX; i++) {
        let k = gefuehrte[i];
        let q = p - spur_ecke(k);
        if !zieht_spur(k) || any(q < vec2i(0)) || any(q >= vec2i(KANTE)) { continue; }
        if i < g.x { return; }
        // Abstand auf halber Tiefe, dort steht der Koerper im Wasser.
        let a = gefuehrt_flaeche(k, vec3f(xz.x, c.w + 0.5 * c.x, xz.y) - k.ort.xyz).w;
        if a > 0.35 { continue; }
        nah = true;
        let schnell = length(k.tempo.xz);
        let innen = 1.0 - smoothstep(0.0, 0.07, a);
        bleibt *= 1.0 - 0.25 * innen * smoothstep(0.1, 0.5, schnell + abs(k.tempo.y));
        let rand = exp(-pow((a - 0.10) / 0.06, 2.0));
        let heiss = smoothstep(0.7, 2.2, schnell) * rand;
        kocht = max(kocht, heiss);
        wirbel += heiss;
    }
    if !nah { return; }
    var s = textureLoad(schaum_stand, p);
    s.x *= bleibt;
    s.w = max(s.w, 0.75 * kocht);
    s.x += max(0.7 * kocht - s.x, 0.0) * 0.2;
    s.z = min(s.z + wirbel * exp(-2.0 * c.x) / 60.0 * 3.0, 4.0);
    textureStore(schaum_stand, p, s);
    textureStore(schaum_feld, p, s);
}

fn tropfen_werfen(ort: vec3f, tempo: vec3f, w: vec4f) {
    let nebel = w.x < 0.06;
    var t: Tropfen;
    t.ort = ort;
    t.tempo = tempo;
    t.radius = select(0.0028 + 0.0120 * w.y * w.y, 0.02 + 0.04 * w.y, nebel);
    t.leben = select(2.5, 0.45, nebel);
    tropfen_ablegen(t);
}

// Tropfen loesen sich vom Rand der Haut, wo sie aufreisst, und vom Strahl.
@compute @workgroup_size(64)
fn zerreissen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    if einschlaege.juengster == 0u { return; }
    let e = einschlaege.liste[g.x];
    let t = seit(saat.y, e.takt);
    if e.ort.w <= 0.0 || t > 1.2 { return; }
    let w = wuerfeln(vec3u(g.x, nr, saat.x));
    let b = wuerfeln(vec3u(g.x + 512u, nr, saat.x));
    let dichte = clamp(e.ort.w * e.tempo.z * 2.2, 0.05, 1.0);
    // Tropfen loesen sich, solange der Rand steigt und noch etwas danach. Was
    // spaeter abreisst, faellt schon und traegt nichts mehr zum Bild bei.
    let dauer = 0.75 * krone_flug(e);
    if t < dauer && w.w < dichte * mix(0.5, 0.95, t / dauer) {
        // Bevorzugt von den Spitzen der Finger.
        var phi = 6.2831853 * w.x;
        let anders = 6.2831853 * b.x;
        if finger(anders, f32(e.takt % 977u)) > finger(phi, f32(e.takt % 977u)) { phi = anders; }
        let s = w.y * mix(0.0, 0.7, smoothstep(0.05, 0.9, t / dauer));
        let f = krone(e, phi, s, t);
        if f.ort.y > e.ort.y + 0.01 {
            tropfen_werfen(f.ort, f.tempo * (0.85 + 0.4 * b.y) + (vec3f(b.z, b.w, w.z) - 0.5) * 0.14 * e.tempo.z, vec4f(b.w, w.z, 0.0, 0.0));
        }
    }
    let ts = t - strahl_beginn(e);
    if ts > 0.0 && ts < 0.25 && w.w < 0.12 * dichte {
        let v = strahl_tempo(e);
        tropfen_werfen(e.ort.xyz + vec3f(0.0, max(v * ts - 4.905 * ts * ts, 0.0), 0.0),
            vec3f((b.x - 0.5) * 0.5, v * (0.7 + 0.5 * b.y) - 9.81 * ts, (b.z - 0.5) * 0.5), vec4f(1.0, 0.6 + 0.4 * w.z, 0.0, 0.0));
    }
}

// Das Wasser staut sich vor dem Koerper, schiesst an ihm hoch und zu beiden Seiten
// weg. `saat.w` zaehlt die Schritte seit dem Treffer.
@compute @workgroup_size(64)
fn anprallen(@builtin(local_invocation_index) nr: u32) {
    let a = eben.anprall;
    if a.sturz > 0.5 && saat.w == 0u && nr == 0u {
        // Umgefallen wirft der Koerper einen Kranz wie ein Stein seiner Groesse.
        atomicOr(&eben.treffer[KOERPER_FELD / 32u], 1u << RUMPF);
        eben.liste[KOERPER_FELD + RUMPF] = Einschlag(vec4f(a.ort.xyz, 0.27), vec3f(0.5 * a.tempo.x, 0.5 * a.tempo.z, 3.0), saat.y);
    }
    let v = length(a.tempo.xz);
    if v < 0.3 { return; }
    let w = wuerfeln(vec3u(nr + 1700u, saat.w, saat.x));
    let rate = 0.32 * smoothstep(20.0, 320.0, a.kraft) * (1.0 - f32(saat.w) / f32(ANPRALL_SCHRITTE));
    if w.w >= rate { return; }
    let b = wuerfeln(vec3u(nr + 2300u, saat.w, saat.x));
    let hin = a.tempo.xz / v;
    let quer = vec2f(-hin.y, hin.x);
    // Bis zur Huefte stehen zwei Beine mit einer Luecke im Wasser.
    var s = w.x * 2.0 - 1.0;
    if a.tempo.w < 0.86 { s = sign(s) * mix(0.35, 1.0, abs(s)); }
    let o = a.ort.xz - hin * (0.16 + 0.05 * b.x) + quer * s * 0.5 * a.ort.w;
    // Hoeher als der Staudruck reicht, steigt nichts, und nichts bis vor das Auge.
    let hoechstens = sqrt(max(min(v * v, 19.62 * (1.30 - a.tempo.w)), 0.0));
    let auf = hoechstens * sqrt(b.y) * (1.0 - 0.35 * abs(s));
    let raus = quer * (s * 0.55 + 0.3 * (b.z - 0.5)) * v + hin * (0.25 * b.w - 0.15) * v;
    tropfen_werfen(vec3f(o.x, a.ort.y + 0.01, o.y), vec3f(raus.x, auf, raus.y), vec4f(w.y, w.z * w.z, 0.0, 0.0));
}
