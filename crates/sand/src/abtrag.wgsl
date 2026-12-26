// Stroemendes Wasser hebt geschuetteten und umgegrabenen Boden auf, traegt ihn als
// Schwebstoff weiter und legt ihn ab, wo es langsamer fliesst. Jede Menge ist eine ganze
// Zahl. Setzt gemeinsam.wgsl und zone.wgsl voraus.
//
// Unberuehrter Boden ist im Gleichgewicht mit seinem Wasser: Im Bach liegt eine Deckschicht
// aus grobem Korn, am Strand arbeitet die Brandung mit dem Geschiebe in grob.wgsl.

// `ab` ist der erste Platz eines Streifens, in Bodenzellen.
// `schwere` ist ihr Betrag in m/s^2.
struct Direkt { nr: u32, wandert: u32, bereich: vec2i, ab: vec2i, schwere: f32 }
var<immediate> direkt: Direkt;

@group(0) @binding(0) var f_wasser: texture_2d<f32>;
@group(0) @binding(1) var f_filter: sampler;
@group(0) @binding(2) var f_erde: texture_2d<f32>;
@group(0) @binding(3) var f_grund: texture_2d<f32>;
@group(0) @binding(4) var f_sand: texture_storage_2d<r32float, read_write>;
@group(0) @binding(5) var f_flaeche: texture_storage_2d<r32float, read_write>;
@group(0) @binding(6) var f_schwebstoff: texture_storage_2d<r32float, write>;
@group(0) @binding(7) var<storage, read_write> korn: array<u32>;
@group(0) @binding(8) var<storage, read> nass: array<u32>;
@group(0) @binding(9) var<storage, read> ruhe: array<f32>;
@group(0) @binding(10) var<storage, read> misch: array<u32>;
@group(0) @binding(11) var<storage, read_write> wach: array<atomic<u32>>;
@group(0) @binding(12) var<storage, read> liste: array<u32>;
@group(0) @binding(13) var<storage, read_write> eigen: array<atomic<u32>>;
// Boden im Wasser, je Wasserzelle in nm Schichtdicke einer Bodenzelle.
@group(0) @binding(14) var<storage, read_write> schweb: array<u32>;
// Was in diesem Durchgang dazukommt oder weggeht.
@group(0) @binding(15) var<storage, read_write> zu: array<atomic<i32>>;
// Zum Meer hinaus, 64 Bit.
@group(0) @binding(16) var<storage, read_write> hinaus: array<atomic<u32>, 2>;

const N = 2048;
const W = 1024;
const K = 256;
const DT = 1.0 / 30.0;

// Rauheit nach Manning, die ein Korn von 0,3 mm dem Wasser bietet. Rippeln und Steine
// bremsen es zusaetzlich, reissen aber kein Korn los.
const KORNRAUHEIT = 0.012;
// Aufnahme nach van Rijn 1984: 0,00033 sqrt((s-1) g d) D*^0,3 T^1,5, in m Bett je s, mit
// 0,3 mm Korn und 42 % Poren.
const AUFNAHME = 7.3e-5;
// Schwellen in Pa: loser Sand, geschuettete und gewachsene Erde. Die der Erde sind geschaetzt.
const SCHWELLE_SAND = 0.22;
const SCHWELLE_ERDE = 1.2;
const SCHWELLE_GEWACHSEN = 5.0;
// Erde haelt zusammen und loest sich langsamer, geschaetzt.
const ERDE_ZAEH = 0.25;
// Sinken in m/s. Erde zerfaellt im Wasser zu feinen Kruemeln.
const SINKEN_SAND = 0.040;
const SINKEN_ERDE = 0.008;
// Mehr als dieser Raumanteil Boden passt nicht ins Wasser.
const VOLL = 0.25;
// So viel darf ueber der Ausgangsform liegen und zaehlt noch zu ihr.
const RAND = 0.002;
// Wie stark der Boden truebt, gemessen am Feinstoff: Sand hat je kg wenig Flaeche.
const TRUEBT_SAND = 0.033;
const TRUEBT_ERDE = 0.25;

fn wecken(kachel: vec2i) { atomicOr(&wach[kachel.y * K + kachel.x], 2u); }

// `ab` zaehlt 0 bis 1 ab der Ecke des Bereichs.
fn bett(ab: vec2f) -> f32 { return textureSampleLevel(f_wasser, f_filter, platz_uv(ab, f32(W), direkt.bereich), 0.0).w; }
// Bergab hilft die Schwere mit, bergauf haelt sie das Korn (Schoklitsch 1914). An einer
// Boeschung nahe am Schuettwinkel loest es sich fast von selbst.
fn am_hang(ab: vec2f, fluss: vec2f, erde: f32) -> f32 {
    let stark = length(fluss);
    if stark < 1e-5 { return 1.0; }
    // Das Bett aus dem Wasserfeld: Hier aendert es niemand, waehrend andere es lesen.
    let o = vec2f(1.0, 0.0) / f32(W);
    let faellt = vec2f(bett(ab - o.xy) - bett(ab + o.xy), bett(ab - o.yx) - bett(ab + o.yx)) / (2.0 * WASSER_ZELLE);
    let hang = dot(faellt, fluss) / stark;
    return clamp((1.0 - hang / mix(0.65, 1.2, erde)) / sqrt(1.0 + hang * hang), 0.1, 1.5);
}

@compute @workgroup_size(8, 8) fn abtragen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let kachel = liste[listenplatz(gruppe)];
    if kachel == 0u { return; }
    let p = vec2i(kachel_lesen(kachel) * 8u + lokal.xy);
    let k = u32(p.y * N + p.x);
    let q = p / 2;
    let s = schweb[q.y * W + q.x];
    let boden = textureLoad(f_flaeche, p).x;
    let m = misch_lesen(misch[k]);
    let ueber = boden - ruhe[k];
    if s == 0u && ueber < RAND && !m.gestochen { return; }

    let ab_rand = (vec2f(ab_ecke(p, N, direkt.bereich)) + 0.5) / f32(N);
    let w = textureSampleLevel(f_wasser, f_filter, platz_uv(ab_rand, f32(W), direkt.bereich), 0.0);
    let erde = textureSampleLevel(f_erde, f_filter, platz_uv(ab_rand, 256.0, direkt.bereich), 0.0).x;
    let tief = max(w.x, 1e-3);

    var weg = 0u;
    let schub = sohlschub(w.x, length(w.yz) / tief, KORNRAUHEIT, direkt.schwere);
    let lose = ueber >= RAND;
    // Wurzeln und Laub im Humus halten die Erde zusammen.
    var schwelle = mix(SCHWELLE_SAND, SCHWELLE_ERDE, erde) * (1.0 + 2.0 * m.humus);
    if !lose { schwelle = SCHWELLE_GEWACHSEN; }
    schwelle *= am_hang(ab_rand, w.yz, erde);
    if (lose || m.gestochen) && schub > schwelle {
        let mehr = min(schub / schwelle - 1.0, 40.0);
        let raum = f32(s) * 0.25e-9 / tief;
        let tempo = AUFNAHME * mix(1.0, ERDE_ZAEH, erde) * mehr * sqrt(mehr) * max(1.0 - raum / VOLL, 0.0);
        let da = min(select(1.0, ueber, lose), f32(korn[k]) * 0.5e-9);
        weg = u32(min(tempo * DT, da) * 1e9);
    }

    // Unten schwebt rund doppelt so viel wie im Mittel. Ein Viertel gehoert jeder Bodenzelle.
    var ab = 0u;
    if s != 0u {
        let teil = 2.0 * mix(SINKEN_SAND, SINKEN_ERDE, erde) * DT / tief;
        let viertel = s >> 2u;
        if teil >= 1.0 || w.x < 1e-3 {
            ab = viertel + select(0u, s & 3u, all((p & vec2i(1)) == vec2i(0)));
        } else {
            ab = min(max(u32(f32(viertel) * teil), 1u), viertel);
        }
    }
    if ab == weg { return; }
    let d = bitcast<i32>(ab) - bitcast<i32>(weg);
    korn[k] = u32(bitcast<i32>(korn[k]) + d);
    atomicAdd(&zu[q.y * W + q.x], -d);
    let sand = f32(korn[k]) * 1e-9 - f32(nass[k] >> 24u) / 255.0 * SETZUNG;
    let neu = textureLoad(f_grund, p, 0).x + sand;
    textureStore(f_sand, p, vec4f(sand, 0.0, 0.0, 0.0));
    textureStore(f_flaeche, p, vec4f(neu, 0.0, 0.0, 0.0));
    if abs(neu - ruhe[k]) > RAND { atomicStore(&eigen[(p.y >> 5u) * 64 + (p.x >> 5u)], 1u); }
    wecken(p / 8);
}

// 60-mal je Sekunde. Jede Zelle gibt an die Nachbarn ab, zu denen ihr Wasser laeuft.
@compute @workgroup_size(4, 4) fn tragen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let kachel = liste[listenplatz(gruppe)];
    if kachel == 0u { return; }
    let platz = vec2i(kachel_lesen(kachel) * 4u + lokal.xy);
    let k = platz.y * W + platz.x;
    let p = ab_ecke(platz, W, direkt.bereich);
    let s = schweb[k];
    if s == 0u { return; }
    let w = textureLoad(f_wasser, platz, 0);
    if w.x < 1e-3 { return; }
    var teil: array<f32, 4>;
    var summe = 0.0;
    for (var r = 0; r < 4; r++) {
        let q = p + nachbar(r);
        let vor = f32(1 - (r & 2));
        let hier = vor * w[1 + (r & 1)];
        var ueber = 0.0;
        if all(q >= vec2i(0)) && all(q < vec2i(W)) {
            let n = textureLoad(f_wasser, platz_von(q, W, direkt.bereich), 0);
            if n.x > 1e-3 { ueber = 0.5 * (hier + vor * n[1 + (r & 1)]); }
        } else if q.y < 0 && direkt.wandert == 0u {
            ueber = hier;
        }
        teil[r] = max(ueber, 0.0) / (w.x * WASSER_ZELLE * 60.0);
        summe += teil[r];
    }
    // Mehr als sie hat, gibt keine her.
    let mass = min(1.0, 0.95 / max(summe, 1e-6));
    for (var r = 0; r < 4; r++) {
        let m = u32(f32(s) * teil[r] * mass);
        if m == 0u { continue; }
        atomicSub(&zu[k], i32(m));
        let q = p + nachbar(r);
        if q.y < 0 {
            let alt = atomicAdd(&hinaus[0], m);
            if alt + m < alt { atomicAdd(&hinaus[1], 1u); }
            continue;
        }
        let dort = platz_von(q, W, direkt.bereich);
        atomicAdd(&zu[dort.y * W + dort.x], i32(m));
        wecken(dort / 4);
    }
}
fn nachbar(r: i32) -> vec2i { return select(vec2i(1, 0), vec2i(0, 1), (r & 1) == 1) * (1 - (r & 2)); }

@compute @workgroup_size(4, 4) fn setzen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let kachel = liste[listenplatz(gruppe)];
    if kachel == 0u { return; }
    let p = vec2i(kachel_lesen(kachel) * 4u + lokal.xy);
    let k = p.y * W + p.x;
    let d = atomicExchange(&zu[k], 0);
    let alt = schweb[k];
    if alt == 0u && d == 0 { return; }
    let s = u32(bitcast<i32>(alt) + d);
    schweb[k] = s;
    if s != 0u { wecken(p / 4); }
    let uv = platz_uv((vec2f(ab_ecke(p, W, direkt.bereich)) + 0.5) / f32(W), 256.0, direkt.bereich);
    let truebt = mix(TRUEBT_SAND, TRUEBT_ERDE, textureSampleLevel(f_erde, f_filter, uv, 0.0).x);
    let tief = max(textureLoad(f_wasser, p, 0).x, 0.005);
    textureStore(f_schwebstoff, p, vec4f(f32(s) * 0.25e-9 * SANDDICHTE * truebt / tief, 0.0, 0.0, 0.0));
}

// --- Umzug ------------------------------------------------------------------

// Was im wegfallenden Streifen schwebt oder noch unterwegs ist, legt sich als ganze Zahl auf
// die vier Bodenzellen darunter.
@compute @workgroup_size(8, 8) fn absinken(@builtin(global_invocation_id) i: vec3u) {
    let p = direkt.ab + vec2i(i.xy);
    let q = p / 2;
    let k = q.y * W + q.x;
    let s = u32(bitcast<i32>(schweb[k]) + atomicLoad(&zu[k]));
    if s == 0u { return; }
    korn[p.y * N + p.x] += (s >> 2u) + select(0u, s & 3u, all((p & vec2i(1)) == vec2i(0)));
}
@compute @workgroup_size(8, 8) fn klaeren(@builtin(global_invocation_id) i: vec3u) {
    let q = direkt.ab / 2 + vec2i(i.xy);
    let k = q.y * W + q.x;
    schweb[k] = 0u;
    atomicStore(&zu[k], 0);
    textureStore(f_schwebstoff, q, vec4f(0.0));
}
