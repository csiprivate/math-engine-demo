// Flachwasser auf versetztem Raster. Ein Durchlauf rechnet einen Teilschritt.
//
// Zelle c: x Tiefe, y Tempo an der Westkante, z Tempo an der Suedkante, w Boden.
// Jede Arbeitsgruppe laedt ihre 16 x 16 Zellen samt Saum einmal in den
// gemeinsamen Speicher. Alle Nachbarzugriffe laufen dort.

struct Werte {
    n: u32,
    dx: f32,
    dt: f32,
    // Rauheit des Bodens nach Manning in s/m^(1/3).
    manning: f32,
    // Versickerung in trockenen Sand in m/s.
    sickern: f32,
    // 1: Seegang am Rand z = klein, 0: Wand.
    seegang: u32,
    // Ruhetiefe am Seegangsrand in m.
    randtiefe: f32,
    // 1: `zufluss` gilt.
    zufluss: u32,
    // Mitte des Felds in m.
    mitte: vec2f,
    // 1: Das Feld wandert am Ufer entlang. Dann liegt der Seegangsrand nicht ueberall gleich
    // tief, und an den Seiten laeuft das Wasser hinaus.
    wandert: u32,
    // Kennzeichnende Hoehe der Duenung in m.
    hoehe: f32,
}
struct Meldung { tempo: atomic<u32>, begrenzt: atomic<u32> }
// anlauf 1: Das Becken ist eben erst gefuellt, Steine tauchen erst auf.
// letzter: Bit 0 im letzten Teilschritt, Bit 1 bei halbem Zeitschritt.
// lange: siehe `langstand`.
struct Direkt { takt: u32, letzter: u32, anlauf: u32, lange: u32 }
struct Lange { wellen: array<LangeWelle, LANGE>, hoehen: array<array<f32, LANGE>, 4>, stau: array<Stau, 4> }

@group(0) @binding(0) var<uniform> werte: Werte;
@group(0) @binding(1) var alt: texture_2d<f32>;
@group(0) @binding(2) var neu: texture_storage_2d<rgba32float, write>;
@group(0) @binding(3) var feld: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var quelle: texture_storage_2d<r32float, read_write>;
@group(0) @binding(5) var<storage, read_write> meldung: Meldung;
// Verdraengtes Wasser je Zelle in m und dessen fruehere Lage mal Menge.
@group(0) @binding(6) var<storage, read_write> verdraengt: array<vec2f>;
// Arbeitsgruppen fuer `verdraengen`, 0 solange nichts unterwegs ist.
@group(0) @binding(7) var<storage, read_write> auftrag: array<atomic<u32>, 3>;
// Takt, in dem der Boden einer Zelle zuletzt stieg.
@group(0) @binding(8) var<storage, read_write> gestiegen: array<u32>;
// Im Bach: Zaehler je Kachel und Liste der gerechneten, siehe kacheln.wgsl.
@group(0) @binding(9) var<storage, read_write> kacheln: array<u32>;
@group(1) @binding(0) var grund: texture_2d<f32>;
@group(1) @binding(1) var sand: texture_2d<f32>;
@group(1) @binding(2) var hindernis: texture_2d<f32>;
@group(1) @binding(3) var feuchte: texture_2d<f32>;
@group(1) @binding(4) var naechster: sampler;
@group(1) @binding(5) var<storage, read> seegang_wellen: array<Welle, 40>;
@group(1) @binding(6) var<storage, read> lange: Lange;
// x Zufluss in m/s, unter 0 Abfluss, y Spiegel am Rand, z zu Beginn, ohne Angabe -1000, w wie
// eben der Spiegel am Rand ist.
@group(1) @binding(7) var zufluss: texture_2d<f32>;
// Nur im Bach: Steine ueber dem Bett, siehe ueberhang.wgsl.
@group(1) @binding(8) var ueberhang: texture_2d<f32>;
var<immediate> direkt: Direkt;

// Im Bach zaehlt `letzter` die Teilschritte, und wie viele es sind, steht hinter den Kacheln.
fn teilschritte() -> u32 { return kacheln[3u * (werte.n / 16u) * (werte.n / 16u)]; }
fn letzter() -> bool {
    if werte.zufluss == 1u { return direkt.letzter + 1u == teilschritte(); }
    return (direkt.letzter & 1u) == 1u;
}
// Laenge des Teilschritts in s.
fn dt() -> f32 {
    if werte.zufluss == 1u { return werte.dt * 2.0 / f32(teilschritte()); }
    return select(werte.dt, 0.5 * werte.dt, (direkt.letzter & 2u) != 0u); }

const G = 9.81;
// Breite des Streifens in m, in dem Wasser vor dem landseitigen Ende versinkt.
const AUSLAUF = 8.0;
const KANTE = 16;
const SAUM = 4;
const BREITE = 24;
// Darunter bewegt sich nur noch ein Film.
const TROCKEN = 1e-5;
const WAND = 1000.0;

var<workgroup> z: array<vec4f, 576>;
// Fluss an West- und Suedkante
var<workgroup> q: array<vec2f, 576>;
// Erst der Anteil, den eine Zelle abgeben kann, danach ihre neue Tiefe. Beides
// zugleich passt nicht in die 16 KB.
var<workgroup> merk: array<f32, 400>;
var<workgroup> nass: atomic<u32>;
var<workgroup> hoechst: atomic<u32>;
var<workgroup> zaehler: atomic<u32>;

fn stelle(p: vec2i) -> i32 { return (p.y + SAUM) * BREITE + p.x + SAUM; }
fn zelle(p: vec2i) -> vec4f { return z[stelle(p)]; }
fn spiegel(c: vec4f) -> f32 { return c.x + c.w; }

// Van-Leer-Mittel zweier Differenzen, 0 an Extremstellen.
fn mittel(a: f32, b: f32) -> f32 {
    let p = a * b;
    return select(0.0, 2.0 * p / (a + b), p > 0.0);
}

fn grund_bei(q: vec2i) -> f32 { return textureLoad(grund, q, 0).x + textureLoad(sand, q, 0).x; }

// Schmaler als rund 75 cm? Dann liegt laengs oder quer zum Ufer auf beiden Seiten
// freier Sand. Schraege Achsen schnitten breiten Bloecken die Ecken ab. Vor einem solchen Stein staut sich keine Welle, die Zunge teilt
// sich und laeuft an ihm vorbei. Als Wand gerechnet stand vor jedem ein glatter
// Wulst von der Hoehe u^2 / 2g.
fn schmal(p: vec2i) -> bool {
    const ACHSEN = array(vec2i(12, 0), vec2i(0, 12));
    let n = vec2i(2 * i32(werte.n) - 1);
    for (var k = 0; k < 2; k++) {
        let a = clamp(2 * p + ACHSEN[k], vec2i(0), n);
        let b = clamp(2 * p - ACHSEN[k], vec2i(0), n);
        if textureLoad(hindernis, a, 0).x < grund_bei(a) + 0.03 && textureLoad(hindernis, b, 0).x < grund_bei(b) + 0.03 { return true; }
    }
    return false;
}

fn boden(p: vec2i) -> f32 {
    let uv = (vec2f(p) + 0.5) / f32(werte.n);
    let sandig = textureGather(0, grund, naechster, uv) + textureGather(0, sand, naechster, uv);
    let stein = max(textureGather(0, hindernis, naechster, uv) - sandig, vec4f(0.0));
    var hoch = dot(stein, vec4f(0.25));
    // Ein Rest bleibt als Schwelle stehen, sonst fehlte jede Spur im Wasser.
    // Im Bach staut auch ein kleiner Stein.
    if werte.zufluss == 0u && hoch > 0.01 && schmal(p) { hoch = min(0.2 * hoch, 0.03); }
    return dot(sandig, vec4f(0.25)) + hoch;
}

// Erste Zelle der Kachel
var<private> kachel_ab: vec2i;

// So viel der Hoehe zwischen `sohle` und `oben` versperren Steine, die an der Kante zwischen a
// und b ueber dem Bett haengen. Darunter und darueber laeuft das Wasser weiter.
fn versperrt(a: vec2i, b: vec2i, sohle: f32, oben: f32) -> f32 {
    if werte.zufluss == 0u || oben <= sohle { return 0.0; }
    var weg = 0.0;
    for (var k = 0; k < 2; k++) {
        let p = clamp(kachel_ab + select(a, b, k == 1), vec2i(0), vec2i(i32(werte.n) - 1));
        let s = textureLoad(ueberhang, p, 0);
        if s.z > 0.0 { weg = max(weg, s.z * (min(oben, s.y) - max(sohle, s.x))); }
    }
    return weg;
}

// Fluss an der Kante zwischen p - e und p mit dem Tempo aus dem alten Stand.
// Die Tiefe kommt von stromauf, im Nassen mit zweiter Ordnung. Faellt im Bach das Bett
// gleichmaessig, faellt es bis zur Kante mit: Sonst fehlte dort eine halbe Stufe Tiefe, und das
// Wasser stuende bei 30 % Gefaelle bis ein Drittel hoeher als nach Manning.
fn fluss(p: vec2i, e: vec2i, k: u32) -> f32 {
    let l = zelle(p - e);
    let r = zelle(p);
    let u = r[k];
    var sohle = max(l.w, r.w);
    let el = spiegel(l);
    let er = spiegel(r);
    let bachab = werte.zufluss == 1u && select(r.w > l.w, l.w > r.w, u > 0.0);
    var h = select(er, el, u > 0.0) - sohle;
    // Halber Zeitschritt voraus, sonst steilt das Verfahren Wellen auf.
    let halb = 0.5 - 0.5 * dt() / werte.dx * abs(u);
    if u > 0.0 {
        let ll = zelle(p - 2 * e);
        if min(min(ll.x, l.x), r.x) > 5e-3 {
            h += halb * mittel(er - el, el - spiegel(ll));
            if bachab { h += halb * mittel(l.w - r.w, ll.w - l.w); }
        }
    } else {
        let rr = zelle(p + e);
        if min(min(l.x, r.x), rr.x) > 5e-3 {
            h -= halb * mittel(spiegel(rr) - er, er - el);
            if bachab { h += halb * mittel(r.w - l.w, rr.w - r.w); }
        }
    }
    return u * max(h - versperrt(p - e, p, sohle, sohle + h), 0.0);
}

fn neue_tiefe(p: vec2i) -> f32 { return merk[(p.y + 2) * 20 + p.x + 2]; }

// An den offenen Seiten setzt sich das Wasser draussen fort wie in der letzten Zelle. Nichts
// haelt dort eine Stroemung auf, die sich selbst naehrt, darum bremst ein Saum alles, was quer
// zum Rand laeuft, in 1/s. Wellen zum Ufer laufen laengs und merken nichts davon.
const SEITENSAUM = 4.0;
fn seitenbremse(p: vec2i, k: u32) -> f32 {
    if werte.wandert == 0u || k != 1u { return 0.0; }
    let x = kachel_ab.x + p.x;
    let weit = f32(min(x, i32(werte.n) - 1 - x)) * werte.dx;
    let s = max(1.0 - weit / SEITENSAUM, 0.0);
    return 4.0 * s * s;
}

// Neues Tempo an der Kante zwischen p - e und p. `k` waehlt das Tempo in
// Richtung e, `t` ist die Richtung quer dazu. Impuls und Masse rechnen mit
// denselben Fluessen, nur so laeuft ein Wassersprung mit der richtigen
// Schnelle (Stelling und Duinmeijer).
fn tempo(p: vec2i, e: vec2i, t: vec2i, k: u32) -> f32 {
    let l = zelle(p - e);
    let r = zelle(p);
    let m = 3u - k;
    let hl = neue_tiefe(p - e);
    let hr = neue_tiefe(p);
    let sohle = max(l.w, r.w);
    let el = max(hl + l.w, sohle);
    let er = max(hr + r.w, sohle);
    if max(el, er) - sohle < TROCKEN { return 0.0; }

    var u = r[k];
    let ul = l[k];
    let ur = zelle(p + e)[k];
    // Die Zunge auf trockenem Grund laeuft so schnell wie das Wasser dahinter.
    if r.x < TROCKEN { u = max(u, ul); }
    if l.x < TROCKEN { u = min(u, ur); }
    let halb = 0.5 - 0.5 * dt() / werte.dx * abs(u);
    let q0 = q[stelle(p)][k - 1u];
    let ql = 0.5 * (q[stelle(p - e)][k - 1u] + q0);
    let qr = 0.5 * (q0 + q[stelle(p + e)][k - 1u]);
    let mitte = mittel(ur - u, u - ul);
    var schub = 0.0;
    if ql > 0.0 { schub += ql * (ul + halb * mittel(u - ul, ul - zelle(p - 2 * e)[k]) - u); }
    else { schub -= ql * halb * mitte; }
    if qr > 0.0 { schub -= qr * halb * mitte; }
    else { schub -= qr * (ur - halb * mittel(zelle(p + 2 * e)[k] - ur, ur - u) - u); }

    let qu = 0.5 * (q[stelle(p - e)][m - 1u] + q[stelle(p)][m - 1u]);
    let qo = 0.5 * (q[stelle(p - e + t)][m - 1u] + q[stelle(p + t)][m - 1u]);
    let uu = zelle(p - t)[k];
    let uo = zelle(p + t)[k];
    let halb_q = 0.5 - 0.5 * dt() / werte.dx * abs(l[m]);
    let quer = mittel(uo - u, u - uu);
    if qu > 0.0 { schub += qu * (uu + halb_q * mittel(u - uu, uu - zelle(p - 2 * t)[k]) - u); }
    else { schub -= qu * halb_q * quer; }
    if qo > 0.0 { schub -= qo * halb_q * quer; }
    else { schub -= qo * (uo - halb_q * mittel(zelle(p + 2 * t)[k] - uo, uo - u) - u); }

    let h_mitte = max(0.5 * (hl + hr), 1e-3);
    // Stroemt mehr herein, als ueber der Kante steht, zaehlt nur der Austausch
    // des ganzen Inhalts. Ohne diese Grenze schaukelt sich der Film auf.
    let herein = max(ql, 0.0) + max(-qr, 0.0) + max(qu, 0.0) + max(-qo, 0.0);
    let takt = dt() / werte.dx;
    let wechsel = max(1.0, takt * herein / h_mitte);
    var v = u + takt * (schub / (h_mitte * wechsel) - G * (er - el));

    var kante_h = select(er, el, v > 0.0) - sohle;
    kante_h -= versperrt(p - e, p, sohle, sohle + kante_h);
    if kante_h < TROCKEN { return 0.0; }

    // Reibung implizit. Der zweite Teil ist die zaehe Stroemung im Film.
    let w = 0.25 * (l[m] + r[m] + zelle(p - e + t)[m] + zelle(p + t)[m]);
    let bremse = G * werte.manning * werte.manning * length(vec2f(v, w)) / pow(kante_h, 4.0 / 3.0)
        + 3.0e-6 / (kante_h * kante_h);
    v /= 1.0 + dt() * (bremse + seitenbremse(p, k));

    let grenze = 0.45 * werte.dx / dt();
    if abs(v) > grenze {
        v = clamp(v, -grenze, grenze);
        atomicAdd(&zaehler, 1u);
    }
    return v;
}

// Hoehe der langen Wellen am Rand und der Wasserstand im Sturm darunter. Was die Tiefe
// nicht traegt, ist draussen gebrochen.
fn lange_am_rand(xz: vec2f, ruhe: f32) -> vec2f {
    let l = langstand(direkt.lange);
    if !l.da { return vec2f(0.0); }
    var h = 0.0;
    var energie = 0.0;
    for (var i = 0u; i < LANGE; i++) {
        let a = mix(lange.hoehen[l.alt][i], lange.hoehen[l.neu][i], l.t);
        if a <= 0.0 { continue; }
        let w = lange.wellen[i];
        energie += a * a;
        // Nur was zum Ufer laeuft, kommt herein.
        let auf = smoothstep(0.0, 0.3, w.k.y / length(w.k));
        let lauf = f32((w.umlaeufe * direkt.takt) % UMLAUF) / f32(UMLAUF);
        h += a * auf * cos(dot(w.k, xz) + 6.2831853 * (w.phase - lauf));
    }
    // Auch eine einzelne Welle hat hier hoechstens gut die halbe Tiefe, hoehere sind
    // schon gebrochen. Ohne das wurden bei 40 m/s Wind einzelne Zellen schneller, als
    // der Zeitschritt vertraegt.
    let kennzeichnend = 4.0 * sqrt(0.5 * energie);
    let s = stau_mischen(lange.stau[l.alt], lange.stau[l.neu], l.t);
    let stau = stau_hoehe(s, tiefengrenze(kennzeichnend, ruhe), ruhe);
    // Bei ablandigem Sturm faellt das Wasser an einem seichten Rand fast trocken.
    let tiefe = max(ruhe + stau, 0.05);
    let hoechst_da = 0.55 * tiefe;
    return vec2f(hoechst_da * tanh(h * tiefengrenze(kennzeichnend, tiefe) / hoechst_da), stau);
}

// So viel der Duenung traegt diese Ruhetiefe, gemessen am Rand, fuer den sie gilt.
fn duenung_da(ruhe: f32) -> f32 {
    if werte.wandert == 0u { return 1.0; }
    // Wo der Rand zu seicht wird, steht eine Wand. Davor klingt die Duenung ab.
    return smoothstep(SEICHT, 0.8, ruhe) * min(tiefengrenze(werte.hoehe, ruhe) / tiefengrenze(werte.hoehe, werte.randtiefe), 1.0);
}
// Seichter traegt der Rand keine Duenung herein, in m.
const SEICHT = 0.3;

// Rand zur offenen See: Hinein laeuft die Duenung, hinaus laeuft, was der
// Loeser zurueckwirft. Beides ueber die Riemannschen Groessen w +- 2 c.
fn seerand(p: vec2i, ecke: vec2i) -> vec2f {
    let c = zelle(p);
    // Neben dem Feld gilt der Rand seiner letzten Zelle, sonst zoege ein Unterschied quer hinaus.
    let spalte = select(ecke.x + p.x, clamp(ecke.x + p.x, 0, i32(werte.n) - 1), werte.wandert == 1u);
    let x = (f32(spalte) + 0.5 - 0.5 * f32(werte.n)) * werte.dx;
    let am_rand = werte.mitte + vec2f(x, -0.5 * f32(werte.n) * werte.dx);
    let ruhe = select(werte.randtiefe, -c.w, werte.wandert == 1u);
    if werte.wandert == 1u && ruhe < SEICHT { return vec2f(0.0); }
    var d = duenung(am_rand, direkt.takt, 0.0);
    d.hoehe *= duenung_da(ruhe);
    d.tempo *= duenung_da(ruhe);
    // Im Flachen laufen lange Wellen fast senkrecht aufs Ufer, alle gleich schnell.
    let lang = lange_am_rand(am_rand, ruhe);
    d.hoehe += lang.x + lang.y;
    d.tempo.y += lang.x * sqrt(G / max(ruhe + lang.y, 0.05));
    let herein = d.tempo.y + 2.0 * sqrt(G * max(ruhe + d.hoehe, 0.0));
    let hinaus = zelle(p + vec2i(0, 1)).z - 2.0 * sqrt(G * max(c.x, 0.0));
    let u = 0.5 * (herein + hinaus);
    let h = pow(max(0.25 * (herein - hinaus), 0.0), 2.0) / G;
    return vec2f(u, u * h);
}

@compute @workgroup_size(16, 16)
fn schritt(@builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
        @builtin(local_invocation_index) nr: u32) {
    rechnen(vec2i(gruppe.xy), lokal, nr);
}
@compute @workgroup_size(16, 16)
fn schritt_liste(@builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
        @builtin(local_invocation_index) nr: u32) {
    let breit = werte.n / 16u;
    let k = kacheln[breit * breit + gruppe.x];
    rechnen(vec2i(vec2u(k % breit, k / breit)), lokal, nr);
}

// Zwei Aufrufe lang rechnet eine Kachel nach dem letzten Wasser weiter. So steht auch im
// zweiten Feld nichts mehr, das Nachbarn noch laesen.
fn kachel_merken(kachel: vec2i, tempo: u32) {
    if werte.zufluss == 0u || !letzter() { return; }
    let k = u32(kachel.y) * (werte.n / 16u) + u32(kachel.x);
    kacheln[k] = select(max(kacheln[k], 1u) - 1u, 3u, tempo > 0u);
    kacheln[2u * (werte.n / 16u) * (werte.n / 16u) + k] = tempo;
}

fn rechnen(kachel: vec2i, lokal: vec3u, nr: u32) {
    let ecke = kachel * KANTE;
    kachel_ab = ecke;
    let hier = vec2i(lokal.xy);
    let n = i32(werte.n);
    if nr == 0u {
        atomicStore(&nass, 0u);
        atomicStore(&hoechst, 0u);
        atomicStore(&zaehler, 0u);
    }
    workgroupBarrier();
    for (var i = i32(nr); i < BREITE * BREITE; i += 256) {
        var p = ecke + vec2i(i % BREITE, i / BREITE) - SAUM;
        // Ausserhalb steht eine Wand, zur See hin setzt sich der Rand fort.
        if werte.seegang == 1u { p.y = max(p.y, 0); }
        if werte.wandert == 1u { p.x = clamp(p.x, 0, n - 1); }
        var c = vec4f(0.0, 0.0, 0.0, WAND);
        if all(p >= vec2i(0)) && all(p < vec2i(n)) { c = textureLoad(alt, p, 0); }
        z[i] = c;
        if c.x > 0.0 { atomicOr(&nass, 1u); }
    }
    if werte.zufluss == 1u && textureLoad(zufluss, ecke + hier, 0).x > 0.0 { atomicOr(&nass, 1u); }
    workgroupBarrier();

    let ort = ecke + hier;
    let c = zelle(hier);
    let b = select(c.w, boden(ort), letzter());
    if workgroupUniformLoad(&nass) == 0u {
        if nr == 0u { kachel_merken(kachel, 0u); }
        textureStore(neu, ort, vec4f(0.0, 0.0, 0.0, b));
        if letzter() { textureStore(feld, ort, vec4f(0.0, 0.0, 0.0, b)); }
        return;
    }

    let see = werte.seegang == 1u;
    // Fluesse an den Kanten von 21 x 21 Zellen ab (-2, -2).
    for (var i = i32(nr); i < 441; i += 256) {
        let p = vec2i(i % 21, i / 21) - 2;
        var y: f32;
        if see && ecke.y + p.y == 0 { y = seerand(p, ecke).y; }
        else { y = fluss(p, vec2i(0, 1), 2u); }
        q[stelle(p)] = vec2f(fluss(p, vec2i(1, 0), 1u), y);
    }
    workgroupBarrier();

    // Keine Zelle gibt mehr ab, als sie hat. Vor dem Seegangsrand gibt es keine
    // Zelle, die leerlaufen koennte.
    let takt = dt() / werte.dx;
    for (var i = i32(nr); i < 400; i += 256) {
        let p = vec2i(i % 20, i / 20) - 2;
        let a = q[stelle(p)];
        let ab = takt * (max(-a.x, 0.0) + max(-a.y, 0.0)
            + max(q[stelle(p + vec2i(1, 0))].x, 0.0) + max(q[stelle(p + vec2i(0, 1))].y, 0.0));
        merk[i] = select(min(1.0, zelle(p).x / max(ab, 1e-12)), 1.0, see && ecke.y + p.y < 0);
    }
    workgroupBarrier();
    // 19 x 19 Zellen ab (-1, -1).
    for (var i = i32(nr); i < 361; i += 256) {
        let p = vec2i(i % 19, i / 19) - 1;
        let j = (p.y + 2) * 20 + p.x + 2;
        let a = q[stelle(p)];
        let hier_a = merk[j];
        q[stelle(p)] = a * vec2f(
            select(hier_a, merk[j - 1], a.x > 0.0),
            select(hier_a, merk[j - 20], a.y > 0.0));
    }
    workgroupBarrier();
    // 18 x 18 Zellen ab (-1, -1).
    for (var i = i32(nr); i < 324; i += 256) {
        let p = vec2i(i % 18, i / 18) - 1;
        let a = q[stelle(p)];
        let zu = a.x - q[stelle(p + vec2i(1, 0))].x + a.y - q[stelle(p + vec2i(0, 1))].y;
        merk[(p.y + 2) * 20 + p.x + 2] = max(zelle(p).x + takt * zu, 0.0);
    }
    workgroupBarrier();

    var u = vec2f(tempo(hier, vec2i(1, 0), vec2i(0, 1), 1u), 0.0);
    let von_see = see && ort.y == 0;
    if von_see { u.y = seerand(hier, ecke).x; }
    else { u.y = tempo(hier, vec2i(0, 1), vec2i(1, 0), 2u); }
    var tief = neue_tiefe(hier);
    // Stoesst das Wasser von unten an einen Ueberhang, bremst ihn der Stein. Im Bach nimmt er
    // ihm den Platz weg, siehe `versperrt`.
    if letzter() && werte.zufluss == 0u {
        let decke = textureLoad(hindernis, ort * 2, 0).y;
        u /= 1.0 + 0.2 * smoothstep(0.0, 0.15, tief + b - decke);
    }
    let ab = q[stelle(hier)];
    var dazu = select(0.0, takt * ab.y, von_see);
    if werte.zufluss == 1u {
        let r = textureLoad(zufluss, ort, 0);
        var mehr = r.x * dt() * bitcast<f32>(direkt.lange);
        // Der Rand gibt nach, statt Wellen zurueckzuwerfen. Kleine Abweichungen holt er nur
        // langsam zurueck, sonst liefe der Bach dort durch die Lagune ab.
        if r.y > -900.0 {
            let fehlt = max(r.y - b, 0.0) - tief;
            let ruhig = 0.2 * r.w;
            // Wo es hereinkommt, steht es bei Regen hoeher als auf der Landkarte.
            let ueber = select(vec2f(0.02, 0.15), vec2f(0.20, 0.50), r.x > 0.0);
            mehr += fehlt * min(mix(ruhig, 6.0, smoothstep(ueber.x, ueber.y, -fehlt)) * dt(), 1.0);
        }
        mehr = max(mehr, -tief);
        tief += mehr;
        dazu += mehr;
    }
    if werte.sickern > 0.0 && tief > 0.0 {
        let voll = textureSampleLevel(feuchte, naechster, (vec2f(ort) + 0.5) / f32(n), 0.0).x;
        let weg = min(tief, werte.sickern * dt() * clamp(1.0 - voll, 0.0, 1.0)
            * smoothstep(-0.05, 0.25, b));
        tief -= weg;
        dazu -= weg;
    }
    // Landseitig endet das Gebiet an einer Wand. Hoher Auflauf versinkt auf den letzten
    // Metern davor, statt daran zu stehen.
    let zum_ende = (f32(n - ort.y) - 0.5) * werte.dx;
    if see && tief > 0.0 && zum_ende < AUSLAUF {
        let weg = tief * min(3.0 * dt() * pow(1.0 - zum_ende / AUSLAUF, 2.0), 1.0);
        tief -= weg;
        dazu -= weg;
    }
    // Ein Stein oder geschuetteter Sand nimmt dem Wasser den Platz weg. Hoebe
    // er es mit hoch, saesse es oben auf dem Stein.
    let anstieg = b - c.w;
    if letzter() && tief > 0.0 && (anstieg > 0.003 || b > c.w + tief) {
        gestiegen[ort.y * n + ort.x] = direkt.takt + 1u;
        let weg = min(tief, anstieg);
        tief -= weg;
        if direkt.anlauf == 1u { dazu -= weg; }
        else {
            verdraengt[ort.y * n + ort.x] += vec2f(weg, weg * (c.w + tief + weg));
            atomicStore(&auftrag[0], werte.n / 16u);
            atomicStore(&auftrag[1], werte.n / 16u);
            atomicStore(&auftrag[2], 1u);
        }
    }
    if dazu != 0.0 { textureStore(quelle, ort, vec4f(textureLoad(quelle, ort).x + dazu)); }

    textureStore(neu, ort, vec4f(tief, u, b));
    if letzter() {
        textureStore(feld, ort, vec4f(tief, 0.5 * (ab + vec2f(q[stelle(hier + vec2i(1, 0))].x, q[stelle(hier + vec2i(0, 1))].y)), b));
    }
    let schnelle = sqrt(G * tief) + length(u);
    atomicMax(&hoechst, bitcast<u32>(schnelle));
    workgroupBarrier();
    if nr == 0u {
        atomicMax(&meldung.tempo, atomicLoad(&hoechst));
        atomicAdd(&meldung.begrenzt, atomicLoad(&zaehler));
        kachel_merken(kachel, atomicLoad(&hoechst));
    }
}

fn weltort(p: vec2i) -> vec2f { return werte.mitte + (vec2f(p) + 0.5 - 0.5 * f32(werte.n)) * werte.dx; }

// Das Feld ist umgezogen, `letzter` und `lange` nennen den Weg in Zellen. Was bleibt, behaelt
// seinen Stand. Der neue Streifen schliesst innen an die letzte Zelle daneben an und geht nach
// aussen in die Duenung ueber. Sein Boden liegt schon da.
@compute @workgroup_size(16, 16)
fn umziehen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let weg = bitcast<vec2i>(vec2u(direkt.letzter, direkt.lange));
    let q = p + weg;
    let r = clamp(q, vec2i(0), vec2i(i32(werte.n) - 1));
    let c = textureLoad(alt, r, 0);
    if all(q == r) {
        textureStore(neu, p, c);
        textureStore(feld, p, vec4f(c.x, c.x * c.yz, c.w));
        return;
    }
    let b = boden(p);
    let weit = vec2f(abs(q - r)) / vec2f(max(abs(weg), vec2i(1)));
    let s = smoothstep(0.0, 1.0, max(weit.x, weit.y));
    let ruhe = max(-b, 0.0);
    let d = duenung(weltort(p), direkt.takt, 0.0);
    let stark = smoothstep(SEICHT, 1.5, ruhe) * duenung_da(ruhe);
    let nass = c.x > 0.003;
    let h = max(mix(select(0.0, c.x + c.w, nass), d.hoehe * stark, s) - b, 0.0);
    let u = select(vec2f(0.0), mix(select(vec2f(0.0), c.yz, nass), d.tempo * stark, s), h > 0.003);
    textureStore(neu, p, vec4f(h, u, b));
    textureStore(feld, p, vec4f(h, u * h, b));
}

// Fuellt das Becken bis zum Ruhewasser und legt die Duenung darauf, damit die
// Brandung vom ersten Schritt an laeuft.
@compute @workgroup_size(16, 16)
fn beginnen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let b = boden(p);
    var h = max(-b, 0.0);
    if werte.zufluss == 1u { h = max(textureLoad(zufluss, p, 0).z - b, 0.0); }
    var u = vec2f(0.0);
    if werte.seegang == 1u && h > 0.0 {
        let d = duenung(weltort(p), direkt.takt, 0.0);
        let stark = smoothstep(0.3, 1.5, h) * duenung_da(h);
        h = max(h + d.hoehe * stark, 0.0);
        u = d.tempo * stark;
    }
    textureStore(neu, p, vec4f(h, u, b));
    textureStore(feld, p, vec4f(h, u * h, b));
    textureStore(quelle, p, vec4f(0.0));
}
