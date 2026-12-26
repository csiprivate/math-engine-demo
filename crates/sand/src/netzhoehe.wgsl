// Rechnet je Netzstueck einmal vor, wie weit ein Haufen unter einen Stein reicht oder neben
// ihm auslaeuft. Der Eckenshader liest das nur noch, siehe `netz_hoehe` in aussehen.wgsl.
//
// Neu gerechnet wird ein Stueck, wenn sich in seinem Umkreis etwas geaendert hat, und wenn seine
// Ecken gleiten, sobald sich das Auge bewegt. Was sich aendert, steht je Zelle von 128 mm in
// `nh_stand`: ein Fingerabdruck dessen, was `boeschung` liest, das Bild, in dem er zuletzt
// wechselte, und ob dort Stein oder Sand auf Stein liegt. Marken derer, die Sand und Steine
// bewegen, genuegen nicht: Sie melden am Bach jede Aenderung der Naesse und manche der Lage zu
// spaet. Im Nahfeld kriecht Sand noch lange nach dem Schuetten um Tausendstel. Dort zaehlt
// darum erst, was um `NH_SPIEL` von der Form abweicht, mit der zuletzt gerechnet wurde.

@group(3) @binding(0) var<storage, read_write> nh_stand: array<u32>;
// Drei Zahlen fuer den Start, dann die Nummern der Netzstuecke.
@group(3) @binding(1) var<storage, read_write> nh_wahl: array<atomic<u32>>;
// Je Kachel des Nahfelds an ihrem Weltort 16 Proben: Hoehe des freien Sands, Oberkante auf dem
// Stein, dazu Dicke der Lage in 10 um und des Steins in mm. Dahinter je Zelle um das Auge vier
// Hoehen und Zonen des groben Felds und 16 Hoehen der Steine.
@group(3) @binding(2) var<storage, read_write> nh_proben: array<u32>;
@group(3) @binding(0) var<storage, read> nh_liste: array<u32>;
@group(3) @binding(1) var nh_ziel: texture_storage_2d<rg32float, write>;

// `auge` ist das Bild, in dem sich das Auge zuletzt bewegt hat.
struct NhDirekt { bild: u32, anzahl: u32, fern: u32, auge: u32 }
var<immediate> nh_direkt: NhDirekt;

const NH_ZELLE = GEBIET / 512.0;
const NH_JE_ZELLE = 3u;
const NH_STUECKE = 786432u;
// Weiter schaut `boeschung` nicht.
const NH_UMKREIS = 0.25;
// An einer Steinkante entscheidet ein kleiner Unterschied zwischen zwei ganz anderen Hoehen. Mit
// 0,3 mm oder Rechnen nur in jedem vierten Bild sprangen dort Ecken um Zentimeter.
const NH_SPIEL = 0.00005;

var<workgroup> w_seiten: array<u32, 64>;
var<workgroup> w_anders: atomic<u32>;
var<workgroup> w_stein: atomic<u32>;

fn nh_mischen(a: u32, b: u32) -> u32 { let x = (a ^ b) * 16777619u; return x ^ (x >> 15u); }
// Auf Zehntelmillimeter: Was darunter bleibt, sieht niemand.
fn nh_zehntel(h: f32) -> u32 { return bitcast<u32>(i32(round(h * 10000.0))); }

fn nh_ort(wert: u32, c: vec2i) -> u32 { return nh_mischen(nh_mischen(wert, bitcast<u32>(c.x)), bitcast<u32>(c.y)); }
fn nh_nr(c: vec2i) -> u32 { return u32((c.y & 511) * 512 + (c.x & 511)) * NH_JE_ZELLE; }

// Das Nahfeld, je Arbeitsgruppe eine Zelle und je Lauf eine Kachel von 16 mm.
@compute @workgroup_size(8, 8) fn nh_nah(@builtin(workgroup_id) g: vec3u,
    @builtin(global_invocation_id) i: vec3u, @builtin(local_invocation_index) li: u32) {
    if nah_lage.gueltig < 0.5 { return; }
    let c = vec2i(floor(nah_lage.ecke / NH_ZELLE + vec2f(g.xy) + 0.5));
    let t = i.y * 160u + i.x;
    let steinig = kacheln[STEINIG + t] != 0u;
    let seite = kacheln[t] * ZELLEN;
    let platz = vec2u((c * 8 + vec2i(vec2u(li % 8u, li / 8u))) & vec2i(255));
    let ab = (platz.y * 256u + platz.x) * 48u;
    var neu: array<vec3u, 16>;
    var anders = false;
    for (var k = 0u; k < 16u; k++) {
        let q = i.xy * 16u + vec2u(k & 3u, k >> 2u) * 4u + 2u;
        let frei = textureLoad(feld_nah_hoehe, q, 0).x;
        var oben = -1000.0;
        var dick = 0u;
        if steinig {
            let z = q.y * 2560u + q.x;
            let st = korn[z + STEIN];
            if st != 0u {
                let auf = korn[z + AUFLAGE + seite];
                oben = f32(st >> 10u) * 1e-5 - 12.0 + f32(auf) * 1e-9;
                dick = (auf / 10000u) << 10u | (st & 0x3ffu);
            }
        }
        neu[k] = vec3u(bitcast<u32>(frei), bitcast<u32>(oben), dick);
        let p = ab + k * 3u;
        let war = nh_proben[p + 2u];
        anders = anders || abs(frei - bitcast<f32>(nh_proben[p])) > NH_SPIEL
            || abs(oben - bitcast<f32>(nh_proben[p + 1u])) > NH_SPIEL
            || abs(i32(dick >> 10u) - i32(war >> 10u)) > 5 || ((dick >> 10u) < 50u) != ((war >> 10u) < 50u)
            || abs(i32(dick & 0x3ffu) - i32(war & 0x3ffu)) > 5;
    }
    if anders { atomicStore(&w_anders, 1u); }
    if steinig { atomicStore(&w_stein, 1u); }
    workgroupBarrier();
    let nr = nh_nr(c);
    let wert = nh_ort(1u, c);
    let stein = atomicLoad(&w_stein);
    if atomicLoad(&w_anders) != 0u {
        for (var k = 0u; k < 16u; k++) {
            let p = ab + k * 3u;
            nh_proben[p] = neu[k].x;
            nh_proben[p + 1u] = neu[k].y;
            nh_proben[p + 2u] = neu[k].z;
        }
    }
    if li == 0u && (atomicLoad(&w_anders) != 0u || nh_stand[nr] != wert || nh_stand[nr + 2u] != stein) {
        nh_stand[nr] = wert;
        nh_stand[nr + 1u] = nh_direkt.bild;
        nh_stand[nr + 2u] = stein;
    }
}

const NH_UMFELD = 3145728u;

// Spuren neben dem Nahfeld. Sie aendern sich nur, wenn Seiten abgelegt oder geladen werden.
fn nh_spuren(c: vec2i) -> u32 {
    var w = 2166136261u;
    for (var k = 0; k < 64; k++) {
        let v = spur_lesen(c * 64 + 16384 + vec2i(k & 7, k >> 3u) * 8 + 4);
        w = nh_mischen(nh_mischen(w, nh_zehntel(v.x)), nh_zehntel(v.y));
    }
    return w;
}
fn nh_stein(c: vec2i, k: i32) -> f32 { return textureLoad(steinhoch, (c * 4 + vec2i(k & 3, k >> 2u) + 1024) & vec2i(2047), 0).x; }
fn nh_viertel(c: vec2i, k: u32) -> vec2f { return (vec2f(c) + 0.25 + 0.5 * vec2f(f32(k & 1u), f32(k >> 1u))) * NH_ZELLE; }
// Ob grobes Feld oder Steine seit der letzten Rechnung merklich anders stehen.
fn nh_umfeld_anders(c: vec2i) -> bool {
    let ab = NH_UMFELD + u32((c.y & 127) * 128 + (c.x & 127)) * 24u;
    var neu: array<u32, 24>;
    var anders = false;
    for (var k = 0u; k < 4u; k++) {
        let xz = nh_viertel(c, k);
        let m = makro(xz);
        let zone = zone_bei(xz, m.h);
        neu[k] = bitcast<u32>(m.h);
        // Von der ganzen Zone haengt ab, wie hoch die Rippeln stehen.
        neu[k + 4u] = pack4x8unorm(zone);
        anders = anders || abs(m.h - bitcast<f32>(nh_proben[ab + k])) > NH_SPIEL
            || any(abs(zone - unpack4x8unorm(nh_proben[ab + k + 4u])) > vec4f(0.006));
    }
    for (var k = 0u; k < 16u; k++) {
        let h = nh_stein(c, i32(k));
        neu[k + 8u] = bitcast<u32>(h);
        anders = anders || abs(h - bitcast<f32>(nh_proben[ab + k + 8u])) > NH_SPIEL;
    }
    if anders { for (var k = 0u; k < 24u; k++) { nh_proben[ab + k] = neu[k]; } }
    return anders;
}
// Dasselbe fuer ferne Zellen ohne Gedaechtnis und groeber.
fn nh_umfeld(c: vec2i, war: u32) -> u32 {
    var w = war;
    for (var k = 0u; k < 4u; k++) { w = nh_mischen(w, u32(i32(round(makro(nh_viertel(c, k)).h * 200.0)))); }
    for (var k = 0; k < 16; k++) { w = nh_mischen(w, u32(i32(round(nh_stein(c, k) * 200.0)))); }
    return w;
}

// Neben dem Nahfeld: bis 7 m um das Auge in jedem Bild, sonst reihum in 32 Bildern der
// ganze Bereich. Die Form zaehlt nur, wo in der Naehe Sand auf einem Stein liegt.
@compute @workgroup_size(8, 8) fn nh_zellen(@builtin(workgroup_id) g: vec3u,
    @builtin(local_invocation_id) l: vec3u, @builtin(local_invocation_index) li: u32) {
    let ab = spur_bereich() * 2 - 256;
    let nahe = (vec2i(floor(ansicht.auge.xz / (8.0 * NH_ZELLE))) - 7) * 8;
    var ecke = nahe + vec2i(g.xy) * 8;
    if nh_direkt.fern != 0u { ecke = ab + vec2i(vec2u(g.x, g.y * 32u + nh_direkt.bild % 32u)) * 8; }
    let s = (ecke >> vec2u(1u)) + 126 + vec2i(vec2u(li % 8u, li / 8u));
    w_seiten[li] = u32(spur_im_bereich(s) && spur_tafel[spur_stelle(s)] >= 0x10000u);
    workgroupBarrier();
    let c = ecke + vec2i(l.xy);
    if any(c < ab) || any(c >= ab + 512) || im_nahfeld((vec2f(c) + 0.5) * NH_ZELLE) { return; }
    if nh_direkt.fern != 0u && all(c >= nahe) && all(c < nahe + 120) { return; }
    let p = l.xy / 2u;
    var lage = 0u;
    for (var k = 0u; k < 25u; k++) { lage |= w_seiten[(p.y + k / 5u) * 8u + p.x + k % 5u]; }
    var w = 1u;
    var anders = false;
    if lage != 0u {
        w = nh_spuren(c);
        if nh_direkt.fern != 0u { w = nh_umfeld(c, w); } else { anders = nh_umfeld_anders(c); }
        w |= 2u;
    }
    w = nh_ort(w, c);
    let nr = nh_nr(c);
    if nh_stand[nr] == w && !anders { return; }
    nh_stand[nr] = w;
    nh_stand[nr + 1u] = nh_direkt.bild;
    nh_stand[nr + 2u] = lage;
}

// Zustand eines Stuecks: 0 gerechnet, 1 abseits aller Steine und leer, 2 mit gleitenden Ecken
// gerechnet. Die stehen nach jeder Bewegung des Auges anders, auch wenn sie nun fest sind.
@compute @workgroup_size(64) fn nh_waehlen(@builtin(global_invocation_id) i: vec3u) {
    if i.x >= nh_direkt.anzahl { return; }
    let s = stuecke[i.x];
    if s.z > NETZ_GROB { return; }
    let nr = NH_STUECKE + netz_platz(s) * 4u;
    let ort = bitcast<vec2u>(netz_kachel(s));
    let kante = s.z * 16.0;
    let von = vec2i(floor((s.xy - NH_UMKREIS) / NH_ZELLE));
    let bis = vec2i(floor((s.xy + kante + NH_UMKREIS) / NH_ZELLE));
    var zuletzt = 1u;
    var stein = 0u;
    for (var y = von.y; y <= bis.y; y++) {
        for (var x = von.x; x <= bis.x; x++) {
            let z = nh_nr(vec2i(x, y));
            zuletzt = max(zuletzt, nh_stand[z + 1u]);
            stein |= nh_stand[z + 2u];
        }
    }
    let selbst = nh_stand[nr] == ort.x && nh_stand[nr + 1u] == ort.y && nh_stand[nr + 2u] > 0u;
    let war = nh_stand[nr + 3u];
    var wird = 1u;
    if stein == 0u {
        if selbst && war == 1u { return; }
    } else {
        let weit = max(abs(s.xy - ansicht.auge.xz), abs(s.xy + kante - ansicht.auge.xz));
        wird = select(0u, 2u, s.w > 0.5 && netz_gleiten(length(vec3f(weit, ansicht.auge.w)) / s.z) > 0.0);
        if (wird | war) == 2u { zuletzt = max(zuletzt, nh_direkt.auge); }
        if selbst && war != 1u && nh_stand[nr + 2u] >= zuletzt { return; }
    }
    nh_stand[nr] = ort.x;
    nh_stand[nr + 1u] = ort.y;
    nh_stand[nr + 2u] = nh_direkt.bild;
    nh_stand[nr + 3u] = wird;
    // 17 x 17 Ecken je Stueck, 64 je Arbeitsgruppe.
    let k = atomicAdd(&nh_wahl[0], 5u) / 5u;
    atomicStore(&nh_wahl[3u + k], i.x);
}

@compute @workgroup_size(64) fn nh_rechnen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) li: u32) {
    let k = nh_liste[3u + g.x / 5u];
    let i = (g.x % 5u) * 64u + li;
    if i >= 289u { return; }
    textureStore(nh_ziel, netz_texel(stuecke[k]) + vec2u(i % 17u, i / 17u), vec4f(boeschung(netz_ort(i, k).xy), 0.0, 0.0));
}
