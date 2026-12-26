// Uebergang zwischen Nahfeld, grobem Feld und gespeicherten Spuren.
//
// Das grobe Feld rechnet ueberall, auch unter dem Nahfeld. Seine Aenderungen
// gehen als glatte Form auf die feinen Zellen ueber (`nah_folgen`), oertliche
// Eingriffe laufen als Menge zurueck (`wandern_abgleich`). Unberuehrter Sand hat
// deshalb innen und aussen dieselbe Hoehe und Feuchte, auf die letzte Stelle.

@group(0) @binding(0) var<storage, read_write> korn: array<u32>;
@group(0) @binding(1) var<storage, read_write> stand: array<u32>;
@group(0) @binding(2) var<storage, read_write> kacheln: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> konten: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> grob_korn: array<u32>;
@group(0) @binding(5) var<storage, read_write> grob_nass: array<u32>;
// Auftraege fuer Spurseiten, je zwei Worte: Platz der Form und Platz der Dicke auf
// Steinen, dazu Bit 16, wenn er neu ist.
@group(0) @binding(6) var<storage, read_write> eintritt: array<u32>;
// Tafel mit 256 x 256 Seiten zu 0,256 m, dahinter die Zahl freier Plaetze und deren
// Liste. Die CPU legt sie zu jedem Umzug neu vor.
@group(0) @binding(7) var<storage, read_write> spur_tafel: array<u32>;
@group(0) @binding(8) var f_grund: texture_2d<f32>;
// Siehe `Grob::eigen`.
@group(0) @binding(9) var<storage, read_write> eigen: array<atomic<u32>>;
// So viel Sand in nm muss in einer groben Zelle zwischen zwei Abgleichen wechseln, damit
// ihre Kachel als eigen gilt. Wellen verlegen je Mal weniger, ein Tritt mehr.
const EIGEN_NM = 200000;

// Zum Laden, nur lesend.
@group(1) @binding(0) var grob_flaeche: texture_2d<f32>;
@group(1) @binding(1) var grob_zone: texture_2d<f32>;
@group(1) @binding(2) var relief_tex: texture_2d_array<f32>;
@group(1) @binding(3) var relief_filter: sampler;
@group(1) @binding(4) var spur_bild: texture_2d<f32>;
@group(1) @binding(5) var feld_filter: sampler;
@group(1) @binding(6) var f_erde: texture_2d<f32>;

// Zum Ablegen.
@group(2) @binding(0) var aus_sand: texture_storage_2d<r32float, write>;
@group(2) @binding(1) var aus_feuchte: texture_storage_2d<rgba16float, read_write>;
@group(2) @binding(2) var aus_flaeche: texture_storage_2d<r32float, write>;
@group(2) @binding(3) var aus_zone: texture_storage_2d<rgba8unorm, read_write>;
@group(3) @binding(0) var aus_spur: texture_storage_2d<r16float, write>;
// Fuer den Spielstand: je Fach 128 x 128 Punkte mit Form und Dicke auf Steinen als
// halbe Kommazahlen. Die Liste nennt je Fach die Seite + 1, dazu FENSTER.
@group(3) @binding(0) var<storage, read_write> fach_punkte: array<u32>;
@group(3) @binding(1) var<storage, read_write> fach_liste: array<u32>;

// Grobe Zellen je Kante unter dem Nahfeld.
const G = 80;
const SPURSEITEN = 11u;
const FREI = 65536u;
const NEU = 0x10000u;
// Die Seite liegt im Fenster des Nahfelds.
const FENSTER = 0x20000u;
// Die Seite liegt in einer Kachel aus `eigen`. Vier Seiten je Kante teilen sich eine.
const EIGEN = 0x40000u;
fn seite_eigen(s: vec2i) -> bool { let q = (s & vec2i(255)) >> vec2u(2u); return atomicLoad(&eigen[q.y * 64 + q.x]) != 0u; }
// Unter dem Nahfeld ist jede Seite auf der Karte, hier fehlt also nie eine.
fn spur_ersatz(t: vec2i) -> f32 { return 0.0; }
// Der Filter der Karte rundet je nach Platz anders. Eine Seite kaeme nach dem
// Auslagern sonst mit etwas anderem Sand zurueck, darum rechnet `spur_genau`.
fn spur_zelle(p: vec2i) -> Spur {
    // In Vierteln eines Punkts, die Mitte der Zelle liegt nie auf der eines Punkts.
    let q = (weltecke() + p) * 2 - 1;
    return spur_genau(q >> vec2u(2u), vec2f(q & vec2i(3)) * 0.25);
}

fn erde_bei(xz: vec2f) -> f32 { return textureSampleLevel(f_erde, feld_filter, feld_uv(xz), 0.0).x; }
// Anteil Erde und deren Feuchte ohne Regen.
fn grund_bei(xz: vec2f) -> vec2f { return textureSampleLevel(f_erde, feld_filter, feld_uv(xz), 0.0).xz; }
fn grundform(xz: vec2f) -> f32 {
    let m = spline_grob(xz);
    let zone = textureSampleLevel(grob_zone, feld_filter, feld_uv(xz), 0.0);
    return m.h + relief_hoehe(xz, relief_kraft(zone, m.h, erde_bei(xz)), 0.0);
}
fn grob_nass_bei(p: vec2i) -> Grobnass {
    let c = grund_stelle(p) >> vec2u(6u);
    var u: array<u32, 4>;
    for (var k = 0; k < 4; k++) {
        let d = im_feld(c + vec2i(k & 1, k >> 1));
        u[k] = grob_nass[d.y * 2048 + d.x];
    }
    return grobnass_mischen(p, u);
}

// --- Dem groben Feld folgen ---------------------------------------------------

@compute @workgroup_size(8, 8) fn nah_abzug(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= vec2u(u32(ABZUG_N))) { return; }
    let c = grob_ecke() - 4 + vec2i(i.xy);
    let d = im_feld(c);
    let k = ABZUG + i.y * u32(ABZUG_N) + i.x;
    atomicStore(&konten[k], bitcast<u32>(textureLoad(grob_flaeche, d, 0).x));
    atomicStore(&konten[k + ABZUG_Z], grob_nass[d.y * 2048 + d.x]);
    atomicStore(&konten[k + 2u * ABZUG_Z], pack4x8unorm(textureLoad(grob_zone, d, 0)));
}

var<workgroup> w_wechsel: atomic<u32>;
// Grobe Hoehen unter der Kachel jetzt und beim letzten Folgen.
var<workgroup> w_grob: array<vec2f, 25>;
var<workgroup> w_was: u32;
// Fuenf Summen fuer die grobe Zelle, in der die Kachel liegt, dann das Wasser.
var<workgroup> w_teil: array<atomic<i32>, 6>;

fn eintritt_stelle(l: vec2i) -> u32 { return EINTRITT + u32(l.y * G + l.x) * 5u; }

// Bit 2 im Schalter: Nur die Bezugsform hat sich geaendert, kein Sand bewegt sich.
@compute @workgroup_size(16, 16) fn nah_folgen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let ecke = vec2i(gruppe.xy) * 16;
    if li < 25u {
        let c = grobe_zelle(ecke) - 1 + vec2i(vec2u(li % 5u, li / 5u));
        let d = im_feld(c);
        let k = abzug_stelle(c);
        var was = 0u;
        let h = vec2f(textureLoad(grob_flaeche, d, 0).x, bitcast<f32>(atomicLoad(&konten[k])));
        w_grob[li] = h;
        if h.x != h.y { was |= 1u; }
        // Nur Kaemme, die sich mit der Zone oder der Hoehe aendern, brauchen das Relief.
        if h.x > 0.48 { was |= 8u; }
        if atomicLoad(&konten[k + ABZUG_Z]) != grob_nass[d.y * 2048 + d.x] { was |= 2u; }
        // Spurkraft und Grus aendern die Form nicht.
        if (atomicLoad(&konten[k + 2u * ABZUG_Z]) & 0xffffu) != (pack4x8unorm(textureLoad(grob_zone, d, 0)) & 0xffffu) { was |= 9u; }
        atomicOr(&w_wechsel, was);
    }
    workgroupBarrier();
    if li == 0u { w_was = atomicLoad(&w_wechsel); }
    let was = workgroupUniformLoad(&w_was);
    let nur_bezug = (direkt.schalter & 4u) != 0u;
    if (was & 3u) == 0u || (nur_bezug && (was & 1u) == 0u) { return; }

    let nr = gruppe.y * 160u + gruppe.x;
    let p = ecke + vec2i(lokal.xy);
    let z = zelle(p) + seite_von(nr);
    let xz = welt(p);
    var s = stand_lesen(stand[z]);
    let schicht = korn[z];
    var df = 0;
    if (was & 1u) != 0u {
        let alt = bitcast<i32>(korn[zelle(p) + BASIS]);
        if (was & 8u) != 0u {
            df = nm(grundform(xz)) - alt;
        } else {
            let q = grob_zelle(xz);
            let e = grobe_zelle(p) - grobe_zelle(ecke);
            let u = b_spline(fract(q).x); let v = b_spline(fract(q).y);
            var d = 0.0;
            for (var k = 0; k < 16; k++) {
                let c = w_grob[(e.y + (k >> 2u)) * 5 + e.x + (k & 3)];
                d += (c.x - c.y) * u[k & 3] * v[k >> 2u];
            }
            df = i32(round(d * 1e9));
        }
        korn[zelle(p) + BASIS] = bitcast<u32>(alt + df);
    }
    let ab = boden_nm(p, z, s.dicht) - bitcast<i32>(korn[zelle(p) + BASIS]);
    if nur_bezug {
        if abs(ab) > 30000 { atomicOr(&w_wechsel, 4u); }
    } else {
        var neu = s;
        // Was das grobe Feld an Naesse schon selbst gebucht hat. Gestoerte Stellen
        // melden sonst dieselbe Welle ein zweites Mal.
        var gebucht = vec2i(0);
        if (was & 2u) != 0u {
            let a = abzug_nass(p);
            let b = grob_nass_bei(p);
            neu.dicht = u32(clamp(i32(s.dicht) + b.dicht - a.dicht, 0, 127));
            // Gestoerte Stellen rechnen ihre Naesse selbst, siehe `nah_feuchte`.
            // Sand auf einem Stein hat seine eigene Feuchte, nicht die des Bodens
            // unter dem Stein.
            let eigen = korn[z + AUFLAGE] != 0u || atomicLoad(&kacheln[BERUEHRT + nr]) != 0u
                && (abs(ab - df) > 300000 || i32(s.wasser) != a.wasser || i32(s.film) != a.film);
            gebucht = vec2i(b.wasser - a.wasser, b.film - a.film);
            if !eigen {
                // Reste einer frueheren Stoerung klingen dabei ab.
                neu.wasser = u32(clamp(b.wasser + (i32(s.wasser) - a.wasser) * 15 / 16, 0, i32(SATT)));
                neu.film = u32(clamp(b.film, 0, 511));
                gebucht = vec2i(i32(neu.wasser) - i32(s.wasser), i32(neu.film) - i32(s.film));
            }
        }
        let setzung = (i32(neu.dicht) - i32(s.dicht)) * SETZUNG_NM;
        var mehr = setzung;
        if liegt_auf_fels(p, z) {
            let auf = korn[z + AUFLAGE];
            let d = max(df, -bitcast<i32>(min(auf, 2000000000u)));
            korn[z + AUFLAGE] = u32(bitcast<i32>(auf) + d);
            mehr += d;
            korn[z] = schicht_plus(schicht, setzung);
            mehr += bitcast<i32>(korn[z]) - bitcast<i32>(schicht) - setzung;
        } else {
            mehr = max(df + setzung, -bitcast<i32>(min(schicht, 2000000000u)));
            korn[z] = u32(bitcast<i32>(schicht) + mehr);
        }
        stand[z] = stand_packen(neu);
        let dw = i32(neu.wasser) - i32(s.wasser);
        let teile = array<i32, 5>(mehr >> 16u, mehr & 0xffff, gebucht.x, gebucht.y,
            i32(neu.dicht) - i32(s.dicht));
        for (var t = 0; t < 5; t++) { atomicAdd(&w_teil[t], teile[t]); }
        atomicAdd(&w_teil[5], dw);
    }
    workgroupBarrier();
    if li != 0u { return; }
    if (atomicLoad(&w_wechsel) & 4u) != 0u { atomicStore(&kacheln[BERUEHRT + nr], 1u); }
    atomicOr(&kacheln[BILD + nr], 3u);
    if nur_bezug { return; }
    let stelle = eintritt_stelle(ecke / 32);
    for (var t = 0; t < 5; t++) { atomicAdd(&konten[stelle + u32(t)], bitcast<u32>(atomicLoad(&w_teil[t]))); }
    let hoch = atomicLoad(&w_teil[0]);
    let tief = u32(atomicLoad(&w_teil[1]));
    if hoch != 0 || tief != 0u {
        buchen64(UEBERTRAG, u32(hoch) << 16u, hoch >> 16u);
        buchen64(UEBERTRAG, tief, 0);
    }
    let dw = atomicLoad(&w_teil[5]);
    if dw > 0 { buchen(WASSER_ZU, u32(dw)); } else if dw < 0 { buchen(WASSER_AB, u32(-dw)); }
}

// --- Abgleich mit dem groben Feld -------------------------------------------

var<workgroup> w_hoch: atomic<u32>;
var<workgroup> w_tief: atomic<u32>;
var<workgroup> w_wasser: atomic<u32>;
var<workgroup> w_film: atomic<u32>;
var<workgroup> w_dicht: atomic<u32>;
var<workgroup> w_an: u32;

// Summiert die 32 x 32 feinen Zellen einer groben.
fn summieren(l: vec2i, li: u32) {
    for (var k = i32(li); k < 1024; k += 64) {
        let p = l * 32 + vec2i(k & 31, k >> 5u);
        let z = zelle(p) + seite_von(kachel(p));
        let s = korn[z] + korn[z + AUFLAGE];
        let u = stand[z];
        atomicAdd(&w_hoch, s >> 16u);
        atomicAdd(&w_tief, s & 0xffffu);
        atomicAdd(&w_wasser, u & 0x1fffu);
        atomicAdd(&w_film, (u >> 13u) & 0x1ffu);
        atomicAdd(&w_dicht, (u >> 22u) & 0x7fu);
    }
}

fn geaendert(l: vec2i) -> bool {
    let k = u32(l.y * 2 * T + l.x * 2);
    let t = u32(T);
    return ((atomicLoad(&kacheln[BILD + k]) | atomicLoad(&kacheln[BILD + k + 1u])
        | atomicLoad(&kacheln[BILD + k + t]) | atomicLoad(&kacheln[BILD + k + t + 1u])) & 2u) != 0u;
}

struct Zuwachs { ganz: i32, rest: u32 }
// Aenderung seit dem letzten Abgleich in nm und der Rest in 1/1024 nm.
fn zuwachs(k: u32, hoch: u32, tief: u32) -> Zuwachs {
    let unten = i32(tief - atomicLoad(&konten[k + 1u]));
    let dh = i32(hoch - atomicLoad(&konten[k])) + (unten >> 16u);
    let dt = unten & 0xffff;
    let a = dh / 1024;
    let t = (dh - a * 1024) * 65536 + dt;
    return Zuwachs(a * 65536 + (t >> 10u), u32(t & 1023));
}
// Ganze Einheiten der Aenderung einer Summe. Der Rest bleibt stehen.
fn einheiten(k: u32, summe: u32, teiler: i32) -> i32 {
    let e = i32(summe - atomicLoad(&konten[k])) / teiler;
    if e != 0 { atomicAdd(&konten[k], bitcast<u32>(e * teiler)); }
    return e;
}

@compute @workgroup_size(64) fn wandern_abgleich(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32) {
    let l = vec2i(gruppe.xy);
    if li == 0u { w_an = u32(geaendert(l)); }
    if workgroupUniformLoad(&w_an) == 0u { return; }
    summieren(l, li);
    workgroupBarrier();
    if li != 0u { return; }
    let k = eintritt_stelle(l);
    let c = im_feld(grob_ecke() + l);
    let i = feldstelle(c);
    let tief = atomicLoad(&w_tief);
    let d = zuwachs(k, atomicLoad(&w_hoch), tief);
    // Auf steilem Fels liegt Loses nur Millimeter dick. Die feine Form kann dort mehr haben als
    // die grobe Zelle und mehr abgeben. Unter null liefe die Schicht um und stuende als 4,29 m
    // hohe Nadel da. Was fehlt, bleibt im Konto, bis wieder etwas dazukommt.
    let ganz = max(d.ganz, -bitcast<i32>(min(grob_korn[i], 2000000000u)));
    let fehlt = d.ganz - ganz;
    atomicStore(&konten[k], atomicLoad(&w_hoch) - bitcast<u32>(fehlt >> 6u));
    atomicStore(&konten[k + 1u], tief - d.rest - bitcast<u32>((fehlt & 63) * 1024));
    let dw = einheiten(k + 2u, atomicLoad(&w_wasser), 1024);
    let dl = einheiten(k + 3u, atomicLoad(&w_film), 1024);
    let dd = einheiten(k + 4u, atomicLoad(&w_dicht), 510);
    if ganz == 0 && dw == 0 && dl == 0 && dd == 0 { return; }
    if abs(ganz) > EIGEN_NM || abs(dd) > 8 { atomicStore(&eigen[(c.y >> 5u) * 64 + (c.x >> 5u)], 1u); }
    let u = grob_nass[i];
    let poren = u32(clamp(i32(u & 0x7fffu) + dw * 4, 0, i32(PORENRAUM)));
    let film = u32(clamp(i32((u >> 15u) & 0x1ffu) + dl, 0, 511));
    let dicht = u32(clamp(i32(u >> 24u) + dd, 0, 255));
    grob_korn[i] = bitcast<u32>(bitcast<i32>(grob_korn[i]) + ganz);
    grob_nass[i] = poren | (film << 15u) | (dicht << 24u);
    let sand = f32(grob_korn[i]) * 1e-9 - f32(dicht) / 255.0 * SETZUNG;
    textureStore(aus_sand, c, vec4f(sand, 0.0, 0.0, 0.0));
    textureStore(aus_flaeche, c, vec4f(textureLoad(f_grund, c, 0).x + sand, 0.0, 0.0, 0.0));
    textureStore(aus_feuchte, c, vec4f(f32(poren) / PORENRAUM, f32(film) * 1e-5, f32(dicht) / 255.0, textureLoad(aus_feuchte, c).w));
}

@compute @workgroup_size(8, 8) fn wandern_erledigt(@builtin(global_invocation_id) i: vec3u) {
    atomicAnd(&kacheln[BILD + i.y * 160u + i.x], ~2u);
}

// Was unter einem Nanometer je grober Zelle bleibt, geht vor dem Umzug ins Konto, dazu, was ihr
// fuer den letzten Abgleich fehlte.
@compute @workgroup_size(64) fn wandern_rest(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32) {
    let l = vec2i(gruppe.xy);
    summieren(l, li);
    workgroupBarrier();
    if li == 0u {
        let d = zuwachs(eintritt_stelle(l), atomicLoad(&w_hoch), atomicLoad(&w_tief));
        buchen(REST, d.rest);
        buchen64(REST, bitcast<u32>(d.ganz) << 10u, d.ganz >> 22u);
    }
}
@compute @workgroup_size(64) fn wandern_eintritt(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32) {
    let l = vec2i(gruppe.xy);
    summieren(l, li);
    workgroupBarrier();
    if li == 0u {
        let k = eintritt_stelle(l);
        atomicStore(&konten[k], atomicLoad(&w_hoch));
        atomicStore(&konten[k + 1u], atomicLoad(&w_tief));
        atomicStore(&konten[k + 2u], atomicLoad(&w_wasser));
        atomicStore(&konten[k + 3u], atomicLoad(&w_film));
        atomicStore(&konten[k + 4u], atomicLoad(&w_dicht));
    }
}

// --- Spuren sichern ---------------------------------------------------------

// Ecke des Nahfelds in mm ab -32,768 m, ohne Umlauf. Daran haengen die Nummern der Seiten.
fn weltecke() -> vec2i { return direkt.ecke + HALB_MM; }
fn erste_seite() -> vec2i { return weltecke() >> vec2u(8u); }

var<workgroup> w_beruehrt: array<u32, 121>;

// Der naechste freie Platz, 0 wenn keiner mehr da ist. Die Liste reicht fuer alle
// Seiten des Fensters.
fn freier_platz() -> u32 {
    let n = spur_tafel[FREI];
    if n == 0u { return 0u; }
    spur_tafel[FREI] = n - 1u;
    return (spur_tafel[FREI + n] + 1u) | NEU;
}

// Vergibt Plaetze an beruehrte Seiten.
// Jeder Aufruf prueft eine Seite, vergeben wird der Reihe nach.
@compute @workgroup_size(121) fn spur_platz(@builtin(local_invocation_index) li: u32) {
    let von = (erste_seite() + vec2i(vec2u(li % SPURSEITEN, li / SPURSEITEN))) * 256 - weltecke();
    let a = max(von, vec2i(0)) >> vec2u(4u);
    let b = min(von + 255, vec2i(NK - 1)) >> vec2u(4u);
    var beruehrt = 0u;
    for (var y = a.y; y <= b.y; y++) {
        for (var x = a.x; x <= b.x; x++) { beruehrt |= atomicLoad(&kacheln[BERUEHRT + u32(y * T + x)]); }
    }
    w_beruehrt[li] = beruehrt;
    workgroupBarrier();
    if li != 0u { return; }
    for (var i = 0u; i < SPURSEITEN * SPURSEITEN; i++) {
        let s = erste_seite() + vec2i(vec2u(i % SPURSEITEN, i / SPURSEITEN));
        eintritt[i * 2u] = 0u;
        eintritt[i * 2u + 1u] = 0u;
        let an = w_beruehrt[i] != 0u;
        if !spur_im_bereich(s) { continue; }
        let seite = spur_stelle(s);
        var form = spur_tafel[seite] & 0xffffu;
        var dicke = spur_tafel[seite] >> 16u;
        // Eine schon gespeicherte Seite geht immer mit, ihre Kraft wird neu gesetzt.
        if !an && form == 0u { continue; }
        if form == 0u { form = freier_platz(); }
        if form == 0u { continue; }
        if dicke == 0u && atomicLoad(&kacheln[DECKSEITE + seite]) != 0u { dicke = freier_platz(); }
        spur_tafel[seite] = (form & 0xffffu) | (dicke << 16u);
        eintritt[i * 2u] = form | select(0u, EIGEN, seite_eigen(s));
        eintritt[i * 2u + 1u] = dicke;
    }
}

fn ablegen(auftrag: u32, t: vec2i, wert: f32) {
    let platz = (auftrag & 0xffffu) - 1u;
    textureStore(aus_spur, vec2i(vec2u(platz % 64u, platz / 64u) * 128u) + t, vec4f(wert, 0.0, 0.0, 0.0));
}

// Abweichung der sichtbaren Oberflaeche von der Grundform und Auflage auf einem Stein,
// beide in m, fuer den Punkt ab Zelle `p`.
// Eine Lage unter einem Mikrometer rundet die Spur auf null. Ihre Hoehe hiesse danach
// freier Sand und kaeme als Saeule bis zur Oberkante des Steins zurueck.
const STAUB_NM = 1000u;
fn spur_punkt(p: vec2i, mit_decke: bool) -> vec2f {
    var offen = vec2f(0.0);
    var decke = vec3f(0.0);
    for (var k = 0; k < 4; k++) {
        let q = p + vec2i(k & 1, k >> 1);
        let z = zelle(q) + seite_von(kachel(q));
        let auf = f32(korn[z + AUFLAGE]) * 1e-9;
        if mit_decke && korn[zelle(q) + STEIN] != 0u && korn[z + AUFLAGE] > STAUB_NM {
            decke += vec3f(stein_oben(korn[zelle(q) + STEIN]) + auf, auf, 1.0);
        } else {
            offen += vec2f(hoehe_m(q, korn[z], (stand[z] >> 22u) & 0x7fu), 1.0);
        }
    }
    let grund = grundform(welt(p) + 0.0005);
    if decke.z > 1.5 { return vec2f(decke.x / decke.z - grund, decke.y / decke.z); }
    return vec2f(offen.x / max(offen.y, 1.0) - grund, 0.0);
}

@compute @workgroup_size(8, 8) fn spur_ablegen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let form = eintritt[gruppe.y * 2u];
    let dicke = eintritt[gruppe.y * 2u + 1u];
    if form == 0u { return; }
    let t = vec2i(vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy);
    let s = erste_seite() + vec2i(vec2u(gruppe.y % SPURSEITEN, gruppe.y / SPURSEITEN));
    let p = s * 256 - weltecke() + t * 2;
    if all(p >= vec2i(0)) && all(p < vec2i(NK - 1)) {
        let d = spur_punkt(p, dicke != 0u);
        ablegen(form, t, d.x);
        if dicke != 0u { ablegen(dicke, t, d.y); }
        return;
    }
    // Ausserhalb des Felds bleibt, was da ist. Ein neuer Platz ist dort leer.
    if (form & NEU) != 0u { ablegen(form, t, 0.0); }
    if (dicke & NEU) != 0u { ablegen(dicke, t, 0.0); }
}

// Streicht Seiten, an denen nichts anders ist als in der erzeugten Welt.
@compute @workgroup_size(1) fn fach_waehlen(@builtin(workgroup_id) gruppe: vec3u) {
    let wort = fach_liste[gruppe.x];
    if wort == 0u { return; }
    let nr = (wort & 0x1ffffu) - 1u;
    let s = spur_seite(nr);
    if !seite_eigen(s) {
        fach_liste[gruppe.x] = 0u;
        return;
    }
    if (wort & FENSTER) == 0u || spur_tafel[nr] != 0u { return; }
    let von = s * 256 - weltecke();
    let a = max(von, vec2i(0)) >> vec2u(4u);
    let b = min(von + 255, vec2i(NK - 1)) >> vec2u(4u);
    for (var y = a.y; y <= b.y; y++) {
        for (var x = a.x; x <= b.x; x++) {
            if atomicLoad(&kacheln[BERUEHRT + u32(y * T + x)]) != 0u { return; }
        }
    }
    fach_liste[gruppe.x] = 0u;
}

// Flacheres als 0,1 mm sieht niemand, es blaehte den Spielstand nur auf.
const FLACH = 1e-4;
var<workgroup> w_form: atomic<u32>;

// Schreibt die Seiten heraus, von denen die CPU keine Kopie hat. Die Spuren im Nahfeld
// selbst bleiben, wie sie sind.
@compute @workgroup_size(8, 8) fn fach_fuellen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let wort = fach_liste[gruppe.y];
    let innen = vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy;
    var d = vec2f(0.0);
    if wort != 0u {
        let nr = (wort & 0x1ffffu) - 1u;
        let t = spur_seite(nr) * 128 + vec2i(innen);
        let p = t * 2 - weltecke();
        if (wort & FENSTER) != 0u && all(p >= vec2i(0)) && all(p < vec2i(NK - 1)) {
            d = spur_punkt(p, true);
        } else {
            d = spur_lesen(t);
        }
    }
    if abs(d.x) > FLACH || d.y > 0.0 { atomicStore(&w_form, 1u); }
    workgroupBarrier();
    if atomicLoad(&w_form) == 0u { d = vec2f(0.0); }
    fach_punkte[gruppe.y * 16384u + innen.y * 128u + innen.x] = pack2x16float(d);
}

// Unter dem Nahfeld gelten die herausgeschriebenen Spuren voll, wie nach einem Umzug.
@compute @workgroup_size(8, 8) fn fach_zone(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let wort = fach_liste[gruppe.x];
    if (wort & FENSTER) == 0u { return; }
    let nr = (wort & 0x1ffffu) - 1u;
    let c = spur_seite(nr) * 8 + vec2i(lokal.xy);
    let l = c - (weltecke() >> vec2u(5u));
    if any(l < vec2i(0)) || any(l >= vec2i(G)) { return; }
    var o = textureLoad(aus_zone, im_feld(c));
    o.z = 1.0;
    textureStore(aus_zone, im_feld(c), o);
}

// Wo Sand bewegt wurde, gelten die gesicherten Spuren voll.
@compute @workgroup_size(8, 8) fn spur_zone(@builtin(global_invocation_id) i: vec3u) {
    let l = vec2i(i.xy);
    if any(l >= vec2i(G)) { return; }
    let c = (weltecke() >> vec2u(5u)) + l;
    let s = (c >> vec2u(3u)) - erste_seite();
    if eintritt[(u32(s.y) * SPURSEITEN + u32(s.x)) * 2u] == 0u { return; }
    var o = textureLoad(aus_zone, im_feld(c));
    o.z = 1.0;
    // Bewegter Sand hat den Grus untergemischt.
    let m = l * 32 + 16;
    let z = zelle(m) + seite_von(kachel(m));
    let ab = ohne_umlauf(boden_m(m, z, (stand[z] >> 22u) & 0x7fu) - f32(bitcast<i32>(korn[zelle(m) + BASIS])) * 1e-9);
    o.w *= 1.0 - 0.8 * smoothstep(1e-3, 6e-3, abs(ab));
    textureStore(aus_zone, im_feld(c), o);
}

// --- Verschieben ------------------------------------------------------------

// Bringt alle Kacheln auf Seite 0, damit Seite 1 als Ziel frei ist.
@compute @workgroup_size(16, 16) fn wandern_ordnen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    if seite_von(gruppe.y * 160u + gruppe.x) == 0u { return; }
    let z = zelle(vec2i(gruppe.xy * 16u + lokal.xy));
    korn[z] = korn[z + ZELLEN];
    korn[z + AUFLAGE] = korn[z + ZELLEN + AUFLAGE];
    stand[z] = stand[z + ZELLEN];
}

@compute @workgroup_size(8, 8) fn wandern_geordnet(@builtin(global_invocation_id) i: vec3u) {
    atomicStore(&kacheln[SEITE + i.y * 160u + i.x], 0u);
}

fn select_stand(auf: bool, a: Stand, b: Stand) -> Stand {
    if auf { return a; }
    return b;
}
fn laden(p: vec2i, z: u32) {
    let xz = welt(p);
    let zone = textureSampleLevel(grob_zone, feld_filter, feld_uv(xz), 0.0);
    let g = grundform(xz);
    let spur = spur_zelle(p);
    let n = grob_nass_bei(p);
    let basis = nm(g);
    let schicht = basis + nm(spur.offen * zone.z) - sohle(p) + n.dicht * SETZUNG_NM;
    // Den alten Platz liest noch, wer von dort verschoben wird.
    korn[zelle(p) + STEIN] = bitcast<u32>(basis);
    // Ab 2,1 m sieht eine dicke Schicht in Nanometern negativ aus, ab 4,29 m ist
    // sie nicht mehr darstellbar.
    let dick = g + spur.offen * zone.z - hoehe_m(p, 0u, 0u);
    korn[z] = select(0u, bitcast<u32>(schicht), schicht > 0 || (dick > 1.0 && dick < 4.2));
    korn[z + AUFLAGE] = u32(max(spur.auf * zone.z, 0.0) * 1e9);
    // Auf einem Stein zaehlt die Hoehe der Lage, nicht der nasse Grund darunter.
    let lage = Stand(u32(ruhefeuchte(g + spur.decke, xz, grund_bei(xz)) * f32(SATT)), 0u, u32(n.dicht), 0u);
    stand[z] = stand_packen(select_stand(spur.auf > 0.0, lage, Stand(u32(n.wasser), u32(n.film), u32(n.dicht), 0u)));
    if spur.offen != 0.0 || spur.auf > 0.0 { atomicOr(&w_wechsel, 1u); }
}

// `versatz` ist der Weg der Ecke in mm. Ohne gueltigen Vorgaenger (Bit 1) wird
// das ganze Feld neu geladen.
@compute @workgroup_size(16, 16) fn wandern_schieben(
    @builtin(global_invocation_id) i: vec3u, @builtin(workgroup_id) gruppe: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let p = vec2i(i.xy);
    let q = p + direkt.versatz;
    let z = zelle(p) + ZELLEN;
    if (direkt.schalter & 2u) == 0u && all(q >= vec2i(0)) && all(q < vec2i(NK)) {
        korn[z] = korn[zelle(q)];
        korn[z + AUFLAGE] = korn[zelle(q) + AUFLAGE];
        stand[z] = stand[zelle(q)];
        // Der Stein der Zelle wird danach neu eingetragen, sein Platz ist frei.
        korn[zelle(p) + STEIN] = korn[zelle(q) + BASIS];
    } else {
        laden(p, z);
    }
    workgroupBarrier();
    if li == 0u && atomicLoad(&w_wechsel) != 0u {
        let nr = gruppe.y * 160u + gruppe.x;
        atomicStore(&kacheln[BERUEHRT + nr], 1u);
        atomicMax(&kacheln[UHR + nr], 1u);
    }
}
@compute @workgroup_size(16, 16) fn wandern_bezug(@builtin(global_invocation_id) i: vec3u) {
    let k = zelle(vec2i(i.xy));
    korn[k + BASIS] = korn[k + STEIN];
    korn[k + STEIN] = 0u;
}

// Aus einem Spielstand liegt das Feld des Schnitts noch auf Seite 0, in ALT steht, welche
// Kacheln davon gesichert sind. Sie gelten unveraendert statt der Naeherung aus den Spuren.
@compute @workgroup_size(16, 16) fn wandern_genau(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = gruppe.y * 160u + gruppe.x;
    let alt = atomicLoad(&kacheln[ALT + nr]);
    if alt >> 8u == 0u { return; }
    let z = zelle(vec2i(gruppe.xy * 16u + lokal.xy));
    korn[z + ZELLEN] = korn[z];
    korn[z + ZELLEN + AUFLAGE] = korn[z + AUFLAGE];
    stand[z + ZELLEN] = stand[z];
    if li == 0u {
        atomicStore(&kacheln[UHR + nr], alt & 0xffu);
        atomicStore(&kacheln[BERUEHRT + nr], alt >> 8u);
    }
}
@compute @workgroup_size(8, 8) fn wandern_merken(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.y * 160u + i.x;
    atomicStore(&kacheln[ALT + nr], atomicLoad(&kacheln[UHR + nr]) | (atomicLoad(&kacheln[BERUEHRT + nr]) << 8u));
}
@compute @workgroup_size(8, 8) fn wandern_kacheln(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.y * 160u + i.x;
    var uhr = 0u;
    var beruehrt = 0u;
    if (direkt.schalter & 2u) == 0u {
        // Das Feld wandert um ganze Kacheln.
        let q = vec2i(i.xy) * 16 + direkt.versatz;
        if all(q >= vec2i(0)) && all(q < vec2i(NK)) {
            let a = atomicLoad(&kacheln[ALT + kachel(q)]);
            uhr = a & 0xffu;
            beruehrt = a >> 8u;
        }
    }
    atomicStore(&kacheln[SEITE + nr], 1u);
    // Beruehrte Kacheln pruefen einmal, ob sie noch gestoert sind. Alles andere
    // liegt stabil und schlaeft weiter.
    atomicStore(&kacheln[UHR + nr], max(uhr, beruehrt));
    atomicStore(&kacheln[GRUND + nr], 1u);
    atomicStore(&kacheln[BERUEHRT + nr], beruehrt);
    // Die Summen fuer den Abgleich entstehen beim Umzug neu.
    atomicStore(&kacheln[BILD + nr], 1u);
}
