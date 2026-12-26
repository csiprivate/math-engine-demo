// Ablauf eines Schritts im Nahfeld: Koerper und Werkzeug auswerten, Kacheln
// wecken, Kontakt anwenden, Bruch pruefen, Feuchte, Ausgabe.

const KEINER = 0u;
const GRABEN = 1u;
const SCHUETTEN = 2u;
const GLAETTEN = 3u;
const FUSS = 4u;
// Schritte, in denen ein Fuss einsinkt, und bis sein Aushub verteilt ist.
const FUSS_SINKEN = 22u;
const FUSS_ENDE = 60u;

fn drehen(q: vec4f, v: vec3f) -> vec3f { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
fn mitte_nah() -> vec2f { return vec2f(direkt.ecke) * 0.001 + NAH * 0.5; }

// Halbe Achse eines laenglichen Koerpers, x und z der Welt, dann y, dahinter seine Dicke
// als Halbmesser. Bei Rundlichem ist sie 0 und die Dicke der ganze Radius: Ein Ast von 3 m
// weckte sonst das ganze Nahfeld.
fn laengsachse(radius: f32, lage: vec4f, halb: vec3f) -> vec4f {
    let lang = max(halb.x, max(halb.y, halb.z));
    let dick = halb.x + halb.y + halb.z - lang - min(halb.x, min(halb.y, halb.z));
    if lang < 3.0 * dick { return vec4f(0.0, 0.0, 0.0, radius); }
    let a = drehen(lage, select(vec3f(0.0), halb, halb == vec3f(lang))) * (1.0 - dick / lang);
    return vec4f(a.xz, a.y, dick);
}
// Wo auf der Achse, -1 bis 1, der Ort liegt.
fn an_achse(mitte: vec2f, achse: vec4f, xz: vec2f) -> f32 {
    return clamp(dot(xz - mitte, achse.xy) / max(dot(achse.xy, achse.xy), 1e-9), -1.0, 1.0);
}
fn achsort(mitte: vec2f, achse: vec4f, xz: vec2f) -> vec2f {
    return mitte + achse.xy * an_achse(mitte, achse, xz);
}

fn restguthaben(k: u32) -> bool { return hat_guthaben(k, 4000000u); }
fn hat_guthaben(k: u32, ab: u32) -> bool {
    for (var s = 0u; s < 16u; s++) {
        let o = reihe(k) + SEKTOREN + s * 2u;
        if atomicLoad(&faecher[o]) > ab || atomicLoad(&faecher[o + 1u]) != 0u { return true; }
    }
    return false;
}

// `k` wirkt als `n`-ter.
fn merken(n: u32, k: u32) {
    for (var s = 0u; s < 16u; s++) {
        let o = reihe(k) + SEKTOREN + s * 2u;
        // Als Zahl mit Vorzeichen: Ein ueberzogenes Fach gibt nichts mehr her.
        let hoch = bitcast<i32>(atomicLoad(&faecher[o + 1u]));
        let summe = max(f32(hoch) * 4294967296.0 + f32(atomicLoad(&faecher[o])), 0.0);
        atomicStore(&faecher[reihe(n) + ANFANG + s], bitcast<u32>(summe));
    }
}
fn fach_fuellen(k: u32, sektor: f32, menge: u32) {
    let o = reihe(k) + SEKTOREN + fach_von(sektor) * 2u;
    let alt = atomicAdd(&faecher[o], menge);
    if alt + menge < alt { atomicAdd(&faecher[o + 1u], 1u); }
}
fn fach_leeren(k: u32, fach: u32, menge: u32) {
    let o = reihe(k) + SEKTOREN + fach * 2u;
    let alt = atomicSub(&faecher[o], menge);
    if alt < menge { atomicSub(&faecher[o + 1u], 1u); }
}

// Nummern werden neu vergeben. Was der Vorgaenger noch schuldet, geht in den Vorrat.
fn wem_pruefen(i: u32, zahl: u32) {
    let k = leiber[i];
    if i < zahl && (k.ort_radius.w <= 0.0 || je_koerper[i].wem.x == k.groesse_id.w) { return; }
    guthaben_abgeben(i);
    je_koerper[i].wem.x = k.groesse_id.w;
    je_koerper[i].stelle = vec4f(k.vorher_masse.xyz, 1.0);
    je_koerper[i].wem.y = 0.0;
}
fn guthaben_abgeben(i: u32) {
    for (var s = 0u; s < 16u; s++) {
        let o = reihe(i) + SEKTOREN + s * 2u;
        let tief = atomicExchange(&faecher[o], 0u);
        let hoch = atomicExchange(&faecher[o + 1u], 0u);
        if (tief | hoch) != 0u { buchen64(VORRAT, tief, bitcast<i32>(hoch)); }
    }
}

// So viele wirkende Koerper merkt sich eine Kachel hoechstens vor, je einen in einem Bit.
// Auf 2,56 m haben sie nicht Platz. Sind es doch mehr, meldet es klang.rs.
const MERKBAR = 4096u;
var<workgroup> w_gewaehlt: array<atomic<u32>, MERKBAR / 32u>;

// Ob ein Koerper dem Boden so nahe kommt, dass er ihn beruehren kann. Die Ladung eines
// Schiffs schaukelt staendig, aber Meter ueber dem Grund.
fn am_boden(ort: vec3f, r: f32, weg: f32) -> bool {
    let p = vec2i(floor((ort.xz - vec2f(direkt.ecke) * 0.001) * 1000.0));
    let weit = i32(r * 700.0);
    var boden = -1e9;
    for (var i = 0; i < 5; i++) {
        let v = array<vec2i, 5>(vec2i(0), vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[i];
        let q = clamp(p + v * weit, vec2i(0), vec2i(NK - 1));
        boden = max(boden, oberflaeche_m(q, zelle(q) + seite_von(kachel(q)), 0u));
    }
    // Am Hang liegt der Boden zwischen den fuenf Stellen hoeher, um hoechstens den Halbmesser.
    return ort.y - r < boden + r + 0.1 + weg;
}

// Nur Bewegung verdraengt. Ein ruhender Stein gilt als eingebettet, auch wenn
// das Nahfeld erst spaeter bei ihm eintrifft.
fn wirkt(i: u32) -> bool {
    let k = leiber[i];
    let r = k.ort_radius.w;
    if r <= 0.0 || r > LANGER_KOERPER { return false; }
    let d = abs(k.ort_radius.xz - mitte_nah());
    if max(d.x, d.y) > NAH * 0.5 + r { return false; }
    let weg = distance(k.ort_radius.xyz, k.vorher_masse.xyz);
    if !am_boden(k.ort_radius.xyz, r, weg) && !restguthaben(i) { return false; }
    if gesammelt(k) { return holz_wirkt(i); }
    return weg >= 2e-5 || restguthaben(i);
}
// Holz und jeder Block, der nur kriecht. Er weckte sonst in jedem Schritt den Boden im
// doppelten Umkreis. Schneller als 24 cm/s gilt als Bewegung, Kiesel wecken nur wenig.
fn gesammelt(k: Koerper) -> bool {
    return laenglich(k) || (k.ort_radius.w > 0.08 && distance(k.ort_radius.xyz, k.vorher_masse.xyz) < 2e-3);
}
fn laenglich(k: Koerper) -> bool { return any(laengsachse(k.ort_radius.w, k.lage, k.groesse_id.xyz).xy != vec2f(0.0)); }

// Holz reicht ueber viele Kacheln. Es drueckt nur jeden vierten Schritt, dann mit seinem
// ganzen Weg seither, und erst nach zwei Millimetern.
const HOLZTAKT = 4u;
// So wenig Sand je Fach, in 1e-12 m3, traegt es weiter mit, bis es sich wieder bewegt.
const HOLZREST = 1000000000u;
// Findet Sand so viele Durchgaenge lang keinen Platz, geht er in den Vorrat.
const HOLZ_WARTET = 240.0;
fn holz_wirkt(i: u32) -> bool {
    let k = leiber[i];
    let weg = distance(k.ort_radius.xyz, je_koerper[i].stelle.xyz);
    // Weiter als in einem Takt moeglich: Es wurde versetzt oder lag bisher ausserhalb.
    if weg > max(0.1, 4.0 * f32(HOLZTAKT) * distance(k.ort_radius.xyz, k.vorher_masse.xyz)) {
        je_koerper[i].stelle = vec4f(k.vorher_masse.xyz, 1.0);
    }
    if (direkt.nr + i) % HOLZTAKT != 0u { return false; }
    // Kommt Holz zur Ruhe, drueckt es auch den Rest noch ein. Ein Block zittert in seinem
    // Bett so langsam weiter, dass er nie als bewegt gaelte und doch immer drueckte.
    let steht = laenglich(k) && distance(k.ort_radius.xyz, k.vorher_masse.xyz) < 2e-5;
    if weg >= select(2e-3, 1e-4, steht) { je_koerper[i].stelle.w = 1.0; return true; }
    if !hat_guthaben(i, HOLZREST) { return false; }
    je_koerper[i].stelle.w += 1.0;
    // Den Rest versucht ein Block immer seltener loszuwerden, jeder Versuch weckt sein Umfeld.
    if je_koerper[i].stelle.w < HOLZ_WARTET {
        return laenglich(k) || countOneBits(u32(je_koerper[i].stelle.w)) == 1u;
    }
    guthaben_abgeben(i);
    return false;
}

// So viele Kreise decken einen Koerper, 0 ausserhalb des Felds. Einen laenglichen decken
// mehrere entlang seiner Achse.
fn kreise(ort: vec3f, r: f32, achse: vec4f) -> u32 {
    let d = abs(ort.xz - mitte_nah());
    if max(d.x, d.y) > NAH * 0.5 + r { return 0u; }
    return clamp(u32(ceil(length(achse.xy) / max(2.0 * achse.w, 0.1))), 1u, 12u);
}
fn kreise_schreiben(ab: u32, n: u32, ort: vec3f, achse: vec4f, zugabe: f32) {
    let weite = select(length(vec2f(length(achse.xy) / f32(n), achse.w)), achse.w, all(achse.xy == vec2f(0.0)));
    for (var k = 0u; k < n; k++) {
        let t = (2.0 * f32(k) + 1.0) / f32(n) - 1.0;
        zustand.wechsel[ab + k] = vec4f(ort + vec3f(achse.x, achse.z, achse.y) * t, weite + zugabe + 0.004);
    }
}

// Fuehrt Buch, welche Steine liegen. Kleine langsame Bewegungen nimmt die
// Auflage mit, bei schnellen oder gehaltenen Steinen faellt sie ab.
const BLEIBT = 0.0;
const HEBT_AB = 1.0;
const LIEGT_NEU = 2.0;
fn ruhe_pruefen(i: u32, zahl: u32) {
    let k = leiber[i];
    let alt = je_koerper[i].ruhe;
    let weg = distance(k.ort_radius.xyz, k.vorher_masse.xyz) + length(k.drehung.xyz) * k.ort_radius.w / 120.0;
    var ruhig = i < zahl && k.ort_radius.w > 0.0 && k.ort_radius.w <= LANGER_KOERPER && weg < 5e-4 && k.tempo.w < 0.5;
    ruhig = ruhig && (alt.ort.w > 0.0 || am_boden(k.ort_radius.xyz, k.ort_radius.w, 0.0));
    je_koerper[i].wechsel = vec4f(0.0);
    var versatz = 0.0;
    if alt.ort.w > 0.0 {
        if !ruhig || alt.halb.w != k.groesse_id.w {
            let achse = laengsachse(alt.ort.w, alt.lage, alt.halb.xyz);
            je_koerper[i].wechsel = vec4f(HEBT_AB, f32(kreise(alt.ort.xyz, alt.ort.w, achse)), 0.0, 0.0);
            return;
        }
        versatz = distance(alt.ort.xyz, k.ort_radius.xyz);
        let gedreht = 1.0 - abs(dot(alt.lage, k.lage));
        var dreht = gedreht >= 2e-6;
        let achse = laengsachse(k.ort_radius.w, k.lage, k.groesse_id.xyz);
        // Ein Block wackelt in seinem Bett. Erst zwei Millimeter aendern, worauf Sand liegt.
        if any(achse.xy != vec2f(0.0)) || k.ort_radius.w > 0.08 {
            // Die Enden ruecken weiter als die Mitte.
            let enden = k.ort_radius.w * sqrt(8.0 * max(gedreht, 0.0));
            dreht = enden >= 2e-3;
            versatz = max(versatz, enden);
            let genug = select(2e-3, 4e-4, any(achse.xy != vec2f(0.0)));
            if distance(alt.ort.xyz, k.ort_radius.xyz) < genug && !dreht { return; }
        } else if versatz < 4e-4 && !dreht { return; }
    } else if !ruhig || weg > 1e-4 { return; }
    let achse = laengsachse(k.ort_radius.w, k.lage, k.groesse_id.xyz);
    je_koerper[i].wechsel = vec4f(LIEGT_NEU, f32(kreise(k.ort_radius.xyz, k.ort_radius.w, achse)), 0.0, versatz);
}
// Der Reihe nach, sonst griffen alle zugleich zu, und keiner bekaeme genug.
fn wechsel_vergeben(bis: u32) {
    var frei = 0u;
    for (var i = 0u; i < bis; i++) {
        let w = je_koerper[i].wechsel;
        if w.x == BLEIBT { continue; }
        let n = u32(w.y);
        je_koerper[i].wechsel.z = select(-1.0, f32(frei), frei + n <= WECHSEL);
        frei += select(0u, n, frei + n <= WECHSEL);
    }
    atomicStore(&konten[STEINWECHSEL], frei);
}
fn wechsel_eintragen(i: u32) {
    let w = je_koerper[i].wechsel;
    if w.x == BLEIBT || w.z < 0.0 { return; }
    if w.x == HEBT_AB {
        let alt = je_koerper[i].ruhe;
        if w.y > 0.0 { kreise_schreiben(u32(w.z), u32(w.y), alt.ort.xyz, laengsachse(alt.ort.w, alt.lage, alt.halb.xyz), 0.0); }
        je_koerper[i].ruhe.ort.w = 0.0;
        return;
    }
    let k = leiber[i];
    if w.y > 0.0 { kreise_schreiben(u32(w.z), u32(w.y), k.ort_radius.xyz, laengsachse(k.ort_radius.w, k.lage, k.groesse_id.xyz), w.w); }
    je_koerper[i].ruhe = Ruhe(k.ort_radius, k.lage, k.groesse_id);
}

// Nach dem Laden ist das Verzeichnis leer. Ohne liegende Steine faende die gesicherte
// Auflage keinen Halt und fiele herunter.
@compute @workgroup_size(64) fn nah_ruhe_laden(@builtin(local_invocation_index) li: u32) {
    let zahl = koerper_zahl();
    for (var i = li; i < zahl; i += 64u) {
        let k = leiber[i];
        let r = k.ort_radius.w;
        if r <= 0.0 || r > LANGER_KOERPER || length(k.tempo.xyz) > 0.01 || k.tempo.w >= 0.5 { continue; }
        if !am_boden(k.ort_radius.xyz, r, 0.0) { continue; }
        je_koerper[i].wem.x = k.groesse_id.w;
        je_koerper[i].stelle = vec4f(k.ort_radius.xyz, 1.0);
        je_koerper[i].ruhe = Ruhe(k.ort_radius, k.lage, k.groesse_id);
    }
    storageBarrier();
    workgroupBarrier();
    if li == 0u { je_koerper[0].wem.w = max(je_koerper[0].wem.w, f32(zahl)); }
}

// Die Reihenfolge der Koerper bleibt die ihrer Nummern, damit derselbe Schritt
// immer dasselbe Ergebnis hat.
@compute @workgroup_size(64) fn nah_wahl(@builtin(local_invocation_index) li: u32) {
    let zahl = koerper_zahl();
    let bis = max(zahl, u32(je_koerper[0].wem.w));
    for (var i = li; i < bis; i += 64u) {
        wem_pruefen(i, zahl);
        je_koerper[i].wem.y = f32(i < zahl && wirkt(i));
        ruhe_pruefen(i, zahl);
    }
    storageBarrier();
    workgroupBarrier();
    if li == 0u {
        var n = 0u;
        for (var i = 0u; i < zahl; i++) {
            if je_koerper[i].wem.y == 0.0 { continue; }
            je_koerper[i].wem.z = f32(n);
            n++;
        }
        zustand.anzahl = n;
        je_koerper[0].wem.w = f32(bis);
        atomicStore(&konten[KLANG + 327u], n);
        wechsel_vergeben(bis);
    }
    storageBarrier();
    workgroupBarrier();
    for (var i = li; i < bis; i += 64u) { wechsel_eintragen(i); }
    for (var i = li; i < zahl; i += 64u) {
        if je_koerper[i].wem.y == 0.0 { continue; }
        let n = u32(je_koerper[i].wem.z);
        let k = leiber[i];
        let x = drehen(k.lage, vec3f(1.0, 0.0, 0.0)) / max(k.groesse_id.x, 1e-3);
        let y = drehen(k.lage, vec3f(0.0, 1.0, 0.0)) / max(k.groesse_id.y, 1e-3);
        let z = drehen(k.lage, vec3f(0.0, 0.0, 1.0)) / max(k.groesse_id.z, 1e-3);
        var vorher = k.vorher_masse.xyz;
        let achse = laengsachse(k.ort_radius.w, k.lage, k.groesse_id.xyz);
        if gesammelt(k) { vorher = je_koerper[i].stelle.xyz; }
        je_koerper[i].stelle = vec4f(k.ort_radius.xyz, je_koerper[i].stelle.w);
        let weg = distance(k.ort_radius.xyz, vorher);
        je_koerper[n].leib = Leib(k.ort_radius, vec4f(vorher, weg),
            vec4f(x * x + y * y + z * z, x.x * x.y + y.x * y.y + z.x * z.y),
            vec4f(x.x * x.z + y.x * y.z + z.x * z.z, x.y * x.z + y.y * y.z + z.y * z.z, f32(i),
                length(k.drehung.xyz) * k.ort_radius.w / 120.0 * f32(HOLZTAKT)),
            achse, vec4f((k.ort_radius.xyz - k.vorher_masse.xyz) * 120.0, 0.0));
        merken(n, i);
    }
    if li != 0u { return; }
    merken(WERKZEUG, WERKZEUG);

    zustand.prall_tempo.w = max(zustand.prall_tempo.w - 1.0, 0.0);
    for (var k = 0u; k < zustand.anzahl; k++) {
        let l = je_koerper[k].leib;
        let p = vec2i(floor((l.ort.xz - vec2f(direkt.ecke) * 0.001) * 1000.0));
        if wucht(l) <= 0.04 || any(p < vec2i(0)) || any(p >= vec2i(NK)) { continue; }
        let z = zelle(p) + seite_von(kachel(p));
        let tief = boden_m(p, z, 0u) - leib_spanne(l, l.ort.xyz, l.ort.xz).x;
        let v = l.tempo.xyz;
        if tief < 0.0 || tief > 1.2 * l.ort.w || (zustand.prall_tempo.w > 0.0 && length(v) < length(zustand.prall_tempo.xyz)) { continue; }
        zustand.prall_ort = l.ort;
        zustand.prall_tempo = vec4f(v, 3.0);
    }

    var art = u32(griff.weg_art.w + 0.5);
    // Ist das Feld noch nicht nachgekommen, wartet der Fuss. Er faende im ersten
    // Schritt keinen Boden und traete auf die Hoehe des letzten Tritts.
    let fuss = (griff.ort_radius.xz - vec2f(direkt.ecke) * 0.001) * 1000.0;
    if art == FUSS && (any(fuss < vec2f(200.0)) || any(fuss > vec2f(f32(NK) - 200.0))) { art = KEINER; }
    let sprung = distance(griff.ort_radius.xz, zustand.ort.xz) > 0.06;
    zustand.gang.w += 1.0;
    if art != zustand.art || (art == FUSS && sprung) {
        let w = griff.weg_art.xz;
        let v = select(vec2f(0.0, -1.0), normalize(w + vec2f(0.0, 1e-9)), length(w) > 1e-6);
        zustand.richtung = vec4f(v, zustand.richtung.zw);
        zustand.neben.w = f32(zustand.art == SCHUETTEN);
        if art == FUSS { tritt_beginnen(); }
        zustand.alter = 0u;
        zustand.art = art;
        if art != KEINER {
            zustand.ort = griff.ort_radius;
            zustand.neben.x = f32(art);
        }
    } else {
        zustand.alter = min(zustand.alter + 1u, 100000u);
        if art != FUSS && art != KEINER { zustand.ort = griff.ort_radius; }
    }
    if art == SCHUETTEN {
        // Der Strahl aus der Hand wandert.
        let t = f32(zustand.alter) / 16.0;
        let q = vec3i(i32(floor(t)), 77, i32(zustand.ort.x * 40.0));
        let weg = mix(zufall3(q).xy, zufall3(q + vec3i(1, 0, 0)).xy, smoothstep(0.0, 1.0, fract(t))) - 0.5;
        zustand.richtung = vec4f(zustand.richtung.xy, zustand.ort.xz + weg * 1.1 * zustand.ort.w);
    }
    stock_fuehren();
    brett_fuehren();
}

// Kein Tritt gleicht dem anderen: Tempo aus Weg und Zeit seit dem letzten, der
// Rest ist gewuerfelt, aber am Ort festgemacht.
fn tritt_beginnen() {
    zustand.seite ^= 1u;
    let ort = griff.ort_radius;
    let weit = distance(ort.xz, zustand.neben.yz);
    var tempo = 1.4;
    if zustand.gang.w > 8.0 && zustand.gang.w < 200.0 && weit < 2.5 { tempo = weit / zustand.gang.w * 120.0; }
    let q = vec3i(vec3f(ort.x, ort.z, 0.0) * 1000.0);
    let a = zufall3(q);
    let b = zufall3(q + vec3i(0, 0, 1));
    let schnell = smoothstep(1.8, 4.0, tempo);
    zustand.tritt = vec4f(mix(0.74, 1.24, a.x) * (1.0 + 0.30 * schnell) * (1.0 + 0.22 * clamp(griff.weg_art.y, 0.0, 4.5)),
        (a.y - 0.5) * 0.011 + 0.005 * schnell, (a.z - 0.5) * 0.010, (b.x - 0.5) * 0.26 + 0.10);
    zustand.gang = vec4f(tempo, mix(2.0, 11.0, b.y) * (0.6 + 0.4 * tempo), max(b.z - 0.45, 0.0) * 130.0, 0.0);
    let c = feld_platz(ort.xz, 2048u);
    let m = misch_lesen(misch[c.y * 2048 + c.x]);
    // Auf einem Stein liegt keine Streu, die nachgibt.
    let steht_hoch = f32(ort.y > ruhe[c.y * 2048 + c.x] + 0.04);
    zustand.betreten = vec4f(m.tief, max(max(f32(m.gestochen), smoothstep(0.004, 0.030, m.dick)), steht_hoch), 0.0, 0.0);
    zustand.neben.y = ort.x;
    zustand.neben.z = ort.z;
}

fn werkzeug_an() -> bool {
    if zustand.art == KEINER { return restguthaben(WERKZEUG); }
    return zustand.art != FUSS || zustand.alter < FUSS_ENDE;
}
// Reichweite einschliesslich des Rings, in dem Verdraengtes liegen bleibt.
// Der geschuettete Haufen waechst darueber hinaus.
fn werkzeug_weite() -> f32 {
    let haufen = select(0.0, zustand.betreten.w + 0.02, zustand.art == SCHUETTEN && zustand.alter > 0u);
    return clamp(haufen, zustand.ort.w * 2.1, zustand.ort.w * 3.0);
}

// Rutscht viel auf einmal, etwa ein ganzer Krater, kommt je Schritt nur ein Teil der
// Felder zu 16 x 16 Kacheln dran, reihum. Der Sand laeuft dann langsamer nach, dafuer
// bleibt der Aufwand je Schritt begrenzt. Was das Werkzeug beruehrt, rechnet immer.
const WACH_VOLL = 2500u;
// In wie viele Teile sich die Felder teilen und die Wuerfelzahl der Runde.
fn feldrunde() -> vec2u {
    let wach = atomicLoad(&konten[WACHE + 1u]);
    if wach <= WACH_VOLL || (direkt.schalter & 8u) != 0u { return vec2u(1u, 0u); }
    let teile = select(select(8u, 4u, wach <= 4u * WACH_VOLL), 2u, wach <= 2u * WACH_VOLL);
    // Gewuerfelt, sonst traefe ein Feld nie auf Schritte, in denen etwas nur jedes
    // vierte Mal geschieht.
    return vec2u(teile, mischen(direkt.nr / teile));
}
fn feld_laeuft(feld: vec2i, r: vec2u) -> bool {
    return (u32(feld.x + 3 * feld.y) + r.y % r.x + direkt.nr) % r.x == 0u;
}
// Auch die Lage der Felder wechselt mit jeder Runde, sonst traefen ihre Raender immer
// dieselben Stellen.
fn feldversatz(r: vec2u) -> vec2i { return vec2i(vec2u(r.y >> 8u, r.y >> 12u) & vec2u(15u)) + 16; }
fn setzt_aus(kachel: vec2i, r: vec2u) -> bool { return !feld_laeuft((kachel + feldversatz(r)) >> vec2u(4u), r); }

// Kacheln, die in jedem Schritt ganz rechnen, weil sie jemand beruehrt.
const IMMER = 16u;
fn immer(nr: u32) -> bool { return (atomicLoad(&kacheln[WACH + nr]) & IMMER) != 0u; }
// Anteil in 1/1024, mit dem der Sand an dieser Stelle in diesem Schritt rutscht. `halb`: Ort in
// halben Zellen. Benachbarte Felder ueberlappen sich um eine Kachel nach beiden Seiten, und
// ueber eine Runde ergeben die Anteile ueberall genau eins. Mit harten Raendern staute sich
// an jedem Feld in jedem Schritt ein Grat, und die Felder zeichneten sich im Hang ab.
const GANZ = 1024;
struct Rampe { feld: vec2i, neben: vec2i, eigen: vec2i }
fn feldrampe(halb: vec2i, r: vec2u) -> Rampe {
    let x = halb + 32 * feldversatz(r);
    let u = x & vec2i(511);
    let o = vec2i(u >= vec2i(480)) - vec2i(u < vec2i(32));
    // Weit vom Rand 64, auf ihm 32. Weich auslaufend, sonst stuende am Anfang der Rampe
    // eine Stufe.
    let t = select(vec2i(64), 32 + min(u, 512 - u), o != vec2i(0));
    return Rampe(x >> vec2u(9u), o, (t * t * (192 - 2 * t)) >> vec2u(8u));
}
fn feldanteil(halb: vec2i, r: vec2u) -> i32 {
    if r.x == 1u { return GANZ; }
    let f = feldrampe(halb, r);
    if all(f.neben == vec2i(0)) { return select(0, GANZ, feld_laeuft(f.feld, r)); }
    var g = 0;
    for (var k = 0; k < 4; k++) {
        let q = vec2i(k & 1, k >> 1u);
        let w = select(f.eigen, GANZ - f.eigen, q == vec2i(1));
        if w.x * w.y != 0 && feld_laeuft(f.feld + q * f.neben, r) { g += w.x * w.y; }
    }
    return g / GANZ;
}
// Der Teil von `q`, der ueber die Kante zweier Stellen mit zusammen `anteile` rutscht.
fn anteilig(q: i32, anteile: i32) -> i32 {
    return q / (2 * GANZ) * anteile + q % (2 * GANZ) * anteile / (2 * GANZ);
}
fn blockanteil(q: vec2i, nr: u32, r: vec2u) -> i32 {
    if r.x == 1u || immer(nr) { return GANZ; }
    return feldanteil(q * 16 + 8, r);
}

@compute @workgroup_size(8, 8) fn nah_wecken(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.y * 160u + i.x;
    let mitte = welt(vec2i(i.xy) * 16 + 8);
    let halb = 0.0085;
    let uhr = atomicLoad(&kacheln[UHR + nr]);
    var an = 0u;
    var feld = 0u;
    if uhr > 0u {
        atomicAdd(&konten[WACHE], 1u);
        if !setzt_aus(vec2i(i.xy), feldrunde()) { feld = 1u; atomicStore(&kacheln[UHR + nr], uhr - 1u); }
    }
    if (direkt.schalter & 1u) != 0u { an = 1u; }
    let d = max(abs(mitte - zustand.ort.xz) - halb, vec2f(0.0));
    if geraet_nah(mitte, halb) {
        // Was nur in der Hand liegt, liest den Boden und weckt ihn nicht.
        an |= select(8u, 9u, geraet() != 0u && werkzeug_an());
    } else if geraet() == 0u || zustand.art == FUSS {
        if werkzeug_an() && length(d) < werkzeug_weite() { an = 9u; }
    }
    for (var k = 0u; k < zustand.anzahl && an != 9u; k++) {
        let l = je_koerper[k].leib;
        let e = max(abs(mitte - achsort(0.5 * (l.ort.xz + l.vorher.xz), l.achse, mitte)) - halb, vec2f(0.0));
        if length(e) < leib_weite(l) + 0.5 * l.vorher.w && !haengt_ueber(l, vec2i(i.xy) * 16 + 8, mitte) { an = 9u; }
    }
    for (var k = 0u; k < min(atomicLoad(&konten[STEINWECHSEL]), WECHSEL); k++) {
        let w = zustand.wechsel[k];
        if length(max(abs(mitte - w.xz) - halb, vec2f(0.0))) < w.w {
            atomicStore(&kacheln[SCHMUTZ + nr], 1u);
            an |= 9u;
        }
    }
    let gestoert = atomicLoad(&kacheln[BERUEHRT + nr]) != 0u;
    var w = wasser_bei(mitte);
    for (var k = 0; k < 4; k++) {
        let o = vec2f(f32(k & 1), f32(k >> 1)) - 0.5;
        w.tiefe = max(w.tiefe, wasser_bei(mitte + o * 0.06).tiefe);
    }
    let zieht = w.tiefe > 1e-3 && 4.0 * dot(w.tempo, w.tempo) > 0.22;
    // Unberuehrten Sand traegt das grobe Feld ab. Hier zaehlt nur, was davon
    // abweicht.
    if zieht && gestoert && (direkt.nr & 3u) == 2u { an |= 4u; }
    // Nasse, trocknende und bewegte Kacheln rechnen auch die Feuchte, jede in
    // einem von vier Schritten.
    let offen = (atomicLoad(&kacheln[GRUND + nr]) & 1u) != 0u;
    if gestoert && (w.tiefe > 1e-4 || offen || (an | feld) != 0u) && ((i.x + 2u * i.y + direkt.nr) & 3u) == 0u {
        // Hat sich zuletzt nichts geaendert, genuegt ein Blick je Viertelsekunde.
        if offen || (an | feld) != 0u || ((i.x + 2u * i.y + direkt.nr) & 31u) == 0u { an |= 2u; }
    }
    if (an & 1u) != 0u { an |= IMMER; }
    an |= feld;
    atomicStore(&kacheln[GRUND + nr], (atomicLoad(&kacheln[GRUND + nr]) & 1u) | (an << 1u));
}

@compute @workgroup_size(8, 8) fn nah_auswahl(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.y * 160u + i.x;
    var an = atomicLoad(&kacheln[GRUND + nr]) >> 1u;
    // Ein Rand aus einer Kachel, damit Sand nie gegen eine schlafende laeuft.
    for (var k = 0; k < 9; k++) {
        let p = vec2i(i.xy) + vec2i(k % 3, k / 3) - 1;
        if any(p < vec2i(0)) || any(p >= vec2i(T)) { continue; }
        an |= (atomicLoad(&kacheln[GRUND + u32(p.y * T + p.x)]) >> 1u) & 5u;
    }
    atomicStore(&kacheln[WACH + nr], an);
    if (an & 1u) != 0u { atomicStore(&liste[LISTE_A + atomicAdd(&liste[0], 1u)], nr); }
    if (an & 4u) != 0u { atomicStore(&liste[LISTE_D + atomicAdd(&liste[12], 1u)], nr); }
    if (an & 8u) != 0u { atomicStore(&liste[LISTE_C + atomicAdd(&liste[8], 1u)], nr); }
    if (an & 2u) != 0u { atomicStore(&liste[LISTE_B + atomicAdd(&liste[4], 1u)], nr); }
}

// --- Formen -----------------------------------------------------------------

struct Druck {
    // Unterseite in m, gueltig bei `drin`.
    unten: f32,
    drin: bool,
    // Gewicht fuer Verdraengtes 0..4095 und Sektor. Groeber gestuft blieben
    // Hoehenlinien stehen.
    gewicht: u32,
    // Als Kommazahl 0..16. Der Bruchteil verteilt auf die zwei naechsten Faecher,
    // damit an ihren Grenzen keine Strahlen stehen bleiben.
    sektor: f32,
    // Hoechstens so viel passt hier noch hin, in m.
    platz: f32,
}

fn sektor_von(v: vec2f) -> f32 { return fract(atan2(v.y, v.x) / (2.0 * PI) + 1.0) * 16.0; }
fn fach_von(sektor: f32) -> u32 { return u32(sektor) & 15u; }

fn wiegen(k: u32, d: Druck, brocken: f32) {
    if d.gewicht == 0u { return; }
    let w = f32(d.gewicht) * brocken;
    for (var j = 0u; j < 2u; j++) {
        atomicAdd(&faecher[reihe(k) + GEWICHTE + ((fach_von(d.sektor) + j) & 15u)], u32(w * teilung(d.sektor, j)));
    }
}
fn teilung(sektor: f32, j: u32) -> f32 { return select(1.0 - fract(sektor), fract(sektor), j == 1u); }

// Wucht des Aufpralls, 0 beim Schieben und 1 bei einem kraeftigen Wurf.
// Wer aus dem Sand gehoben wird, wirft nichts auf.
fn wucht(l: Leib) -> f32 {
    let hoch = (l.ort.y - l.vorher.y) / max(l.vorher.w, 1e-6);
    return clamp((length(l.tempo.xyz) - 0.7) / 4.0, 0.0, 1.0) * smoothstep(0.35, 0.05, hoch);
}
fn leib_weite(l: Leib) -> f32 {
    if any(l.achse.xy != vec2f(0.0)) { return l.achse.w * (1.0 + 2.0 * wucht(l)) + 0.02; }
    return l.achse.w * (2.0 + 3.0 * wucht(l)) + 0.03;
}
fn leib_fern(l: Leib, xz: vec2f) -> f32 { return distance(xz, achsort(l.ort.xz, l.achse, xz)); }
// Ist das Holz hier noch in der Luft? Ein Ast liegt nur an wenigen Stellen auf.
fn haengt_ueber(l: Leib, p: vec2i, xz: vec2f) -> bool {
    if all(l.achse.xy == vec2f(0.0)) { return false; }
    let unten = l.ort.y + l.achse.z * an_achse(l.ort.xz, l.achse, xz) - l.achse.w;
    return unten - max(l.ort.y - l.vorher.y, 0.0) > boden_m(p, zelle(p) + seite_von(kachel(p)), 0u) + 0.05 + l.b.w;
}

// Unter- und Oberseite des Koerpers um `c` ueber dem Ort, leer wenn y < x.
fn leib_spanne(l: Leib, c: vec3f, xz: vec2f) -> vec2f {
    let r = xz - c.xz;
    let b = l.a.w * r.x + l.b.y * r.y;
    let q = l.a.x * r.x * r.x + 2.0 * l.b.x * r.x * r.y + l.a.z * r.y * r.y - 1.0;
    let w = b * b - l.a.y * q;
    if w <= 0.0 { return vec2f(1e9, -1e9); }
    return c.y + (-b + vec2f(-1.0, 1.0) * sqrt(w)) / l.a.y;
}

// Verdraengt wird nur, was der Koerper in diesem Schritt neu ueberstreicht. Sand,
// der schon in seinem Umriss lag, bleibt liegen. Bei mehr als 48 mm je Schritt
// (5,8 m/s) werden die Proben groeber als 4 mm.
fn leib_druck(l: Leib, xz: vec2f, h: f32) -> Druck {
    var d = Druck(1e9, false, 0u, 0.0, 1.0);
    let n = clamp(i32(ceil(l.vorher.w / 0.004)), 1, 12);
    var spanne = vec2f(1e9, -1e9);
    for (var k = 0; k < n; k++) {
        let s = leib_spanne(l, mix(l.ort.xyz, l.vorher.xyz, f32(k) / f32(n)), xz);
        spanne = vec2f(min(spanne.x, s.x), max(spanne.y, s.y));
    }
    if spanne.x < h {
        let alt = leib_spanne(l, l.vorher.xyz, xz);
        var neu = min(spanne.y, h) - spanne.x;
        if alt.x < alt.y { neu -= max(min(alt.y, h) - max(alt.x, spanne.x), 0.0); }
        d.drin = neu > 2e-6;
        d.unten = h - neu;
    }
    let r = xz - l.ort.xz;
    let weg = l.ort.xz - l.vorher.xz;
    let v = weg / max(length(weg), 1e-6) * min(l.vorher.w / 0.002, 1.0);
    let rund = all(l.achse.xy == vec2f(0.0));
    // Laengs statt ringsum, sonst laege der Sand vom einen Ende eines Asts am anderen.
    let laengs = clamp(an_achse(l.ort.xz, l.achse, xz) * 7.5 + 7.5, 0.0, 14.99);
    d.sektor = select(laengs, sektor_von(r / max(l.ort.w, 1e-3) + v * 0.8), rund);
    if !d.drin {
        // Abstand vom Rand des Kontakts in Hoehe der Oberflaeche.
        let y = h - l.ort.y;
        let q = l.a.x * r.x * r.x + l.a.y * y * y + l.a.z * r.y * r.y
            + 2.0 * (l.a.w * r.x * y + l.b.x * r.x * r.y + l.b.y * y * r.y);
        let wurf = wucht(l);
        if y < 0.0 || q < 1.6 || wurf > 0.0 || !rund {
            let fern_ab = leib_fern(l, xz);
            let weit = select(max(fern_ab - l.achse.w, 0.0), (1.0 - 1.0 / sqrt(max(q, 1.0))) * length(r), rund);
            let dick = l.achse.w;
            let achshoehe = l.ort.y + l.achse.z * an_achse(l.ort.xz, l.achse, xz);
            let platz = smoothstep(0.001, 0.008, spanne.x - h);
            // Geschobenes haeuft sich am Koerper, Aufgeworfenes fliegt nach vorn
            // und landet in Strahlen.
            let vorn = max(dot(r / max(length(r), 1e-4), v), 0.0);
            let strahl = f32(koernung(vec2i(floor(vec2f(r.x * 640.0 + r.y * 210.0, r.y * 640.0 - r.x * 210.0))) + vec2i(i32(l.b.z) * 97, 0), 19)) / 512.0;
            let laune = f32(koernung(vec2i(floor(xz * 1000.0)), 31)) / 512.0;
            let nah = exp(-weit * (0.55 + 0.9 * laune) / (0.008 + 0.20 * dick)) * (0.35 + 0.65 * laune);
            let fern = exp(-weit / (0.02 + 1.1 * dick)) * (0.15 + 1.1 * vorn * vorn) * strahl * strahl;
            // Hoeher als bis zur Mitte des Steins tuermt sich nichts auf.
            // Steckt ein Ast ganz im Boden, wirft der sich ueber ihm auf.
            let voll = max(smoothstep(0.55, 0.0, (h - achshoehe) / dick + 0.25), select(0.35, 0.0, rund));
            // Hebt der Stein wieder ab, rieselt der Rest breit gestreut herab. Dicht
            // unter ihm abgelegt, zoege er sich als Grat unter der Flugbahn hin.
            let luft = smoothstep(0.0, 0.006, leib_spanne(l, l.ort.xyz, l.ort.xz).x - h);
            let breit = 0.3 * max(1.0 - fern_ab / leib_weite(l), 0.0) * laune * laune;
            let dicht = mix(nah, 0.35 * nah + 0.6 * fern, wurf);
            d.gewicht = u32(4095.0 * mix(dicht, breit, luft) * platz * voll);
        }
        d.sektor = select(laengs, sektor_von(r), rund);
    }
    return d;
}

fn strecke(p: vec2f, a: vec2f, b: vec2f, ra: f32, rb: f32) -> f32 {
    let t = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return distance(p, mix(a, b, t)) - mix(ra, rb, t);
}

// Sohle in Millimetern: x quer, y zur Spitze. Liefert Abstand vom Umriss und Hoehe des
// Profils.
fn sohle_form(p: vec2f) -> vec2f {
    let n = vec2f(textureDimensions(f_sohle));
    let q = p + 0.5 * n;
    let c = clamp(q, vec2f(0.5), n - 0.5);
    let f = textureSampleLevel(f_sohle, f_filter, c / n, 0.0).xy;
    // Neben der Karte waechst nur noch der Abstand.
    return vec2f(f.x + distance(q, c), f.y);
}

fn boden_ebene(xz: vec2f) -> f32 {
    let r = xz - zustand.ort.xz;
    return zustand.ebene.x + zustand.ebene.y * r.x + zustand.ebene.z * r.y;
}

// Ort in Sohlenkoordinaten, in mm der Standardsohle.
fn sohlen_ort(xz: vec2f) -> vec2f {
    let v = zustand.richtung.xy;
    let r = (xz - zustand.ort.xz) / zustand.ort.w * 140.0;
    var p = vec2f(r.x * -v.y + r.y * v.x, dot(r, v));
    if zustand.seite == 1u { p.x = -p.x; }
    let w = zustand.tritt.w;
    p = vec2f(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
    return p;
}

// Wie weit Laub den Tritt daempft, 0..1. In einer Grube und auf Aushub liegt keines.
fn laub_unter_fuss(erde: vec4f) -> f32 { return smoothstep(0.35, 0.80, erde.w) * (1.0 - zustand.betreten.y); }
fn fuss_druck(xz: vec2f) -> Druck {
    var d = Druck(1e9, false, 0u, 0.0, 1.0);
    let r = xz - zustand.ort.xz;
    let satt = smoothstep(0.80, 0.98, zustand.ebene.w);
    let trocken = 1.0 - smoothstep(0.08, 0.30, zustand.ebene.w);
    let erde = textureSampleLevel(f_erde, f_filter, feld_uv(zustand.ort.xz), 0.0);
    let laub = laub_unter_fuss(erde);
    // Abstossen: Am Ende rutscht die Sohle nach hinten, im Trockenen am weitesten.
    let zeit = f32(zustand.alter) / f32(FUSS_SINKEN);
    let ab = smoothstep(0.62, 1.0, zeit);
    var p = sohlen_ort(xz);
    p.y += zustand.gang.y * ab * (0.35 + 0.65 * trocken);
    var f = sohle_form(p);
    // Streu und Wurzeln geben ungleich nach, der Umriss folgt der Sohle nur ungefaehr.
    if laub > 0.0 { f.x += laub * (14.0 * rausch2(xz / 0.038, 61u).z + 6.0 * rausch2(xz / 0.013, 62u).z); }
    d.sektor = sektor_von(r);
    // Rutschspur der Ferse vor dem Aufsetzen.
    let lang = zustand.gang.z * (0.4 + 0.6 * trocken);
    let spur = strecke(p, vec2f(0.0, -112.0), vec2f(3.0, -113.0 - lang), 24.0, 9.0);
    // Streu gibt auch neben der Sohle noch nach.
    // Wer wieder hintritt, drueckt breiter und flacher, so wird der Grund eben.
    let wieder = smoothstep(0.008, 0.020, zustand.betreten.x);
    let rand = mix(16.0, 24.0, wieder) * laub;
    if f.x < rand {
        // Trockener Sand gibt nach, feuchter traegt, gesaettigter wird weich.
        var tief = mix(mix(0.0095, 0.020, trocken), 0.020, satt);
        // Trockene Erde traegt wie ein Brett, durchnaesste gibt am weitesten nach.
        // Laub verteilt den Druck auf einige Zentimeter.
        let feucht = zustand.ebene.w;
        tief = mix(tief, mix(mix(0.0015, 0.008, smoothstep(0.12, 0.40, feucht)), 0.025, smoothstep(0.60, 0.95, feucht)), erde.x);
        // Wo schon einer ging, ist die Erde fest. Nass gibt sie weiter nach.
        tief *= 1.0 - 0.85 * erde.x * (1.0 - zustand.betreten.y) * smoothstep(0.004, 0.025, zustand.betreten.x) * (1.0 - 0.5 * smoothstep(0.60, 0.95, feucht));
        // Lockere Streu gibt beim ersten Tritt 10 mm nach, dann immer weniger, bis sie nach
        // 20 mm am Boden liegt.
        tief += laub * 0.5 * max(0.020 - zustand.betreten.x, 0.0);
        let voll = mix(1.0, smoothstep(rand, mix(-30.0, -12.0, wieder), f.x), laub);
        tief *= zustand.tritt.x * voll;
        // Die Ferse setzt zuerst auf, der Ballen folgt und drueckt beim Abstossen nach.
        let ort = clamp(p.y / 140.0, -1.0, 1.0);
        let teil = smoothstep(0.0, 0.62, zeit - 0.13 * (ort + 1.0));
        let ballen = max(ort, 0.0) * ab * (0.10 + 0.10 * smoothstep(1.4, 3.6, zustand.gang.x));
        let kipp = (zustand.tritt.y * ort + zustand.tritt.z * p.x / 45.0) * (0.45 + 0.55 * max(trocken, satt)) * (1.0 - 0.7 * laub) * voll;
        // Am Hang bleibt der Fuss flacher als der Boden.
        var boden = zustand.ebene.x + 0.72 * (boden_ebene(xz) - zustand.ebene.x);
        // Die Ebene liegt schon im alten Abdruck. Zum Rand hin steigt der neue mit ihm an,
        // sonst staeche jeder weitere Tritt eine Kante hinein.
        boden += 1.2 * zustand.betreten.x * (1.0 - voll);
        d.unten = boden - max(tief * (teil + ballen) + kipp * teil, 0.0) + f.y * (1.0 - laub) * 0.001 * zustand.ort.w / 0.14;
        d.drin = true;
        // Unter Streu verteilt sich das Verdraengte ringsum. Bliebe es in seiner Richtung,
        // staute es sich vor den Zehen und hinter der Ferse.
        if laub > 0.5 { d.sektor = f32(wuerfel(vec2i(floor(xz * 1000.0))) & 1023u) / 64.0; }
    } else if spur < 0.0 && zustand.alter < 9u && lang > 8.0 {
        d.unten = boden_ebene(xz) - 0.0055 * smoothstep(0.0, -7.0, spur) * smoothstep(-115.0 - lang, -112.0, p.y);
        d.drin = true;
    } else {
        // Vor allem hinter dem Ballen und seitlich quillt der Sand auf.
        let hinten = 1.0 + 0.8 * (1.0 - laub) * ab * smoothstep(20.0, -60.0, p.y);
        let laune = f32(koernung(vec2i(floor(xz * 1000.0)), 37)) / 512.0;
        let weit = f.x * (0.6 + 0.8 * laune) / mix(mix(11.0, 30.0, trocken), 300.0, laub);
        // Unter Streu reicht es weit und muss vor dem Ende der Reichweite auslaufen.
        let aus = 1.0 - laub * smoothstep(0.60, 1.0, length(r) / werkzeug_weite());
        d.gewicht = u32(min(2400.0 * aus * (1.0 - 0.6 * laub) * hinten * exp(-weit) * (0.45 + 0.55 * laune) * smoothstep(rand, rand + 5.0 + 25.0 * laub, f.x), 4095.0));
    }
    return d;
}

// In Erde sticht die Sohle nicht tiefer als ein Tritt. Auf der Kante eines Steins laege
// die Ebene unter ihr sonst schraeg im Boden daneben. Verdraengtes bleibt auch nicht auf
// Steinen liegen.
fn fuss_im_boden(o: Hier) -> Druck {
    var d = fuss_druck(o.xz);
    if erde_bei(o.xz) < 0.5 { return d; }
    if o.stein != 0u { d.gewicht = 0u; }
    let c = feld_platz(o.xz, 2048u);
    if d.drin { d.unten = max(d.unten, ruhe[c.y * 2048 + c.x] - zustand.betreten.x - 0.06); }
    return d;
}

// Koerniger Zuschlag, damit Waelle broeckeln statt glatt zu wachsen.
fn broeckeln(p: vec2i) -> f32 {
    let w = direkt.ecke + p;
    var s = 0.0;
    for (var k = 0u; k < 2u; k++) {
        let m = 6 + 13 * i32(k);
        let c = vec2i(floor(vec2f(w) / f32(m)));
        let f = fract(vec2f(w) / f32(m));
        let u = f * f * (3.0 - 2.0 * f);
        let a = f32(wuerfel(c) & 255u); let b = f32(wuerfel(c + vec2i(1, 0)) & 255u);
        let d = f32(wuerfel(c + vec2i(0, 1)) & 255u); let e = f32(wuerfel(c + vec2i(1, 1)) & 255u);
        s += mix(mix(a, b, u.x), mix(d, e, u.x), u.y) / 510.0;
    }
    return clamp(1.7 * s - 0.05, 0.25, 1.45);
}

// --- Messen -----------------------------------------------------------------

fn messwert(k: u32, w: f32) { atomicAdd(&konten[MESS + k], bitcast<u32>(i32(w))); }
fn gemessen(k: u32) -> f32 { return f32(bitcast<i32>(atomicLoad(&konten[MESS + k]))); }

// `z` zeigt auf die Menge, die oben liegt: den Sand oder die Auflage auf einem Stein.
struct Hier { nr: u32, p: vec2i, z: u32, xz: vec2f, s: Stand, h: f32, stein: u32, unten: f32 }
fn hier(nr: u32, lokal: vec3u) -> Hier {
    let p = vec2i(vec2u(nr % 160u, nr / 160u) * 16u + lokal.xy);
    let z = zelle(p) + seite_von(nr);
    let s = stand_lesen(stand[z]);
    let unten = hoehe_m(p, korn[z], s.dicht);
    let st = korn[zelle(p) + STEIN];
    if st == 0u { return Hier(nr, p, z, welt(p), s, unten, st, unten); }
    return Hier(nr, p, z + AUFLAGE, welt(p), s, oberflaeche_m(p, z, s.dicht), st, unten);
}

// Trockener Sand rieselt gleichmaessig, feuchter bricht in Kruemel.
fn kruemel(o: Hier) -> f32 {
    var f = smoothstep(8.0, 30.0, f32(o.s.wasser * 256u / SATT));
    // Unter Streu quillt der Boden nur auf, Kruemel kommen nicht hindurch.
    if u32(zustand.neben.x) == FUSS { f *= 1.0 - laub_unter_fuss(textureSampleLevel(f_erde, f_filter, feld_uv(zustand.ort.xz), 0.0)); }
    return mix(1.0, broeckeln(o.p), f);
}

fn geraet_druck(o: Hier) -> Druck {
    if geraet() == STOCK { return stock_druck(o.xz); }
    return brett_druck(o.xz, o.h);
}

// Merkt je Kachel einmal vor, welche Koerper sie erreichen, statt es jede ihrer 256
// Zellen fuer alle pruefen zu lassen.
fn leiber_waehlen(nr: u32, li: u32) {
    let mitte = welt(vec2i(vec2u(nr % 160u, nr / 160u)) * 16 + 8);
    for (var i = li; i < min(zustand.anzahl, MERKBAR); i += 256u) {
        let l = je_koerper[i].leib;
        let e = max(abs(mitte - achsort(l.ort.xz, l.achse, mitte)) - 0.0085, vec2f(0.0));
        if length(e) <= leib_weite(l) + l.vorher.w { atomicOr(&w_gewaehlt[i / 32u], 1u << (i % 32u)); }
    }
    workgroupBarrier();
}
// Naechster vorgemerkter Koerper ab `k` in der Folge der Nummern, danach WERKZEUG.
fn naechster_leib(k: u32) -> u32 {
    for (var j = k / 32u; j * 32u < min(zustand.anzahl, MERKBAR); j++) {
        let bits = atomicLoad(&w_gewaehlt[j]) & select(0xffffffffu, 0xffffffffu << (k % 32u), j == k / 32u);
        if bits != 0u { return j * 32u + firstTrailingBit(bits); }
    }
    return max(k, WERKZEUG);
}

@compute @workgroup_size(16, 16) fn nah_messen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = atomicLoad(&liste[LISTE_C + gruppe.x]);
    leiber_waehlen(nr, li);
    let o = hier(nr, lokal);
    let brocken = kruemel(o);
    for (var k = naechster_leib(0u); k < WERKZEUG; k = naechster_leib(k + 1u)) {
        let l = je_koerper[k].leib;
        if leib_fern(l, o.xz) > leib_weite(l) { continue; }
        let d = leib_druck(l, o.xz, o.h);
        wiegen(k, d, brocken);
    }
    if geraet_misst() { geraet_messen(o, brocken); }
    if geraet() != 0u {
        if werkzeug_an() { wiegen(WERKZEUG, geraet_druck(o), brocken); }
        return;
    }
    let r = o.xz - zustand.ort.xz;
    if !werkzeug_an() || length(r) > werkzeug_weite() { return; }
    if zustand.art == SCHUETTEN && all((o.p & vec2i(1)) == vec2i(0)) {
        let anteil = im_kegel(o.xz, o.h);
        messwert(7u, 64.0 * anteil);
        if anteil > 0.0 { hoechstwert(10u, u32(length(r) * 10000.0)); }
        if length(r) < KEGELMITTE * zustand.ort.w {
            messwert(14u, 1.0);
            messwert(15u, round(clamp(o.h - zustand.ort.y, -2.0, 2.0) * 16000.0));
        }
    }
    if zustand.art == FUSS || zustand.art == KEINER {
        let d = fuss_im_boden(o);
        wiegen(WERKZEUG, d, brocken);
        if zustand.alter > 0u || !d.drin || sohle_form(sohlen_ort(o.xz)).x > 0.0 { return; }
    } else if length(r) > zustand.ort.w || (o.stein != 0u && korn[o.z] == 0u) { return; }
    // Bei der breitesten Schaufel liefen die Summen ueber, jede vierte Zelle genuegt.
    if zustand.art != FUSS && any((o.p & vec2i(1)) != vec2i(0)) { return; }
    let dh = clamp(o.h - zustand.ort.y, -1.5, 1.5);
    messwert(0u, 1.0);
    messwert(1u, round(dh * 16000.0));
    messwert(2u, round(dh * r.x * 100000.0));
    messwert(3u, round(dh * r.y * 100000.0));
    messwert(4u, round(r.x * r.x * 100000.0));
    messwert(5u, round(r.y * r.y * 100000.0));
    messwert(8u, round(r.x * 100000.0));
    messwert(9u, round(r.y * 100000.0));
    messwert(6u, f32(o.s.wasser * 256u / SATT));
}

// --- Anwenden ---------------------------------------------------------------

// Mischt `menge` Sand mit der Feuchte `ziel` in die obere Schicht. Auf einem Stein
// ist sie nur so dick wie die Auflage.
fn anfeuchten(o: Hier, s: ptr<function, Stand>, menge: u32, ziel: f32) {
    let alt = (*s).wasser;
    // Auf blankem Stein zaehlt nur, was ankommt. Die Zelle fuehrte bis dahin die
    // Naesse des Grunds unter dem Stein.
    let schicht = select(5e7, clamp(f32(korn[o.z]), 1.0, 5e7), o.stein != 0u);
    let teil = min(f32(menge) / schicht, 1.0);
    (*s).wasser = u32(mix(f32(alt), ziel * f32(SATT), teil) + 0.5);
    if (*s).wasser > alt { buchen(WASSER_ZU, (*s).wasser - alt); } else { buchen(WASSER_AB, alt - (*s).wasser); }
}
fn nehmen(z: u32, m: f32) -> u32 {
    let menge = min(u32(clamp(m, 0.0, 0.3) * 1e9), korn[z]);
    korn[z] -= menge;
    return menge;
}
fn geben(o: Hier, s: ptr<function, Stand>, menge: u32) -> u32 {
    // Hoeher als 2 m ueber der Grundform wird der Sand nicht, darueber kippte das
    // Vorzeichen. Der Rest bleibt im Konto.
    var frei = 4000000000u - min(korn[o.z], 4000000000u);
    if o.stein == 0u && korn[o.z] > 2000000000u {
        let hoch = sohle(o.p) + bitcast<i32>(korn[o.z]) - bitcast<i32>(korn[zelle(o.p) + BASIS]);
        frei = min(frei, u32(clamp(2000000000 - max(hoch, 0), 0, 2000000000)));
    }
    let m = min(menge, frei);
    // Eine neue Lage auf blankem Stein erbt nicht den Film des Grunds darunter.
    if o.stein != 0u && korn[o.z] == 0u { (*s).film = 0u; }
    korn[o.z] += m;
    if o.stein != 0u { atomicStore(&kacheln[deckseite(o.p)], 1u); return m; }
    let teil = f32(m) / 1.2e7;
    (*s).dicht -= min((*s).dicht, u32(f32((*s).dicht) * min(teil, 1.0) + 0.5));
    return m;
}

// Ein Haufen waechst ueber seine ganze Flaeche gleich schnell, weil von der Spitze
// staendig alles abrutscht. Bei mehreren Litern je Sekunde kaeme das Rutschen von Zelle zu Zelle nicht
// nach, und es wuechse eine Saeule. Darum faellt der Schwall gleich dorthin, wo der Kegel
// ueber seiner Mitte noch Platz hat. Liefert den Anteil 0..1.
const KEGEL = 0.55;
const KEGELMITTE = 0.35;
fn im_kegel(xz: vec2f, h: f32) -> f32 {
    let r = distance(xz, zustand.ort.xz);
    // Die Hoehe der Mitte steht erst nach dem ersten Schritt fest.
    if zustand.alter == 0u || r > werkzeug_weite() { return 0.0; }
    let spitze = zustand.betreten.z + KEGEL * 0.67 * KEGELMITTE * zustand.ort.w + 0.015;
    // Weit unter dem Kegel, etwa neben einem Block, liegt nichts vom Hang. Dorthin rutscht
    // es erst von selbst.
    let frei = spitze - KEGEL * r - h;
    return smoothstep(0.0, 0.015, frei) * smoothstep(0.30, 0.15, frei);
}
// Flaeche dieses Kegels in m2, jede vierte Zelle hat gezaehlt.
fn kegelflaeche() -> f32 { return max(gemessen(7u) / 16.0 * 1e-6, 0.6 * zustand.ort.w * zustand.ort.w); }

// Ein Schwall Sand vom Spaten faellt in Klumpen, und einzelne Koerner springen weit weg.
fn schwall(w: vec2i, xz: vec2f, h: f32) -> u32 {
    let r = distance(xz, zustand.richtung.zw) / zustand.ort.w;
    let zeit = vec2i(i32(zustand.alter / 3u) * 53, i32(zustand.alter / 3u) * 29);
    let klumpen = f32(scholle(w + zeit)) / 512.0;
    let dicke = 5.0e-3 / 120.0 * zustand.ort.w * zustand.ort.w / (0.14 * 0.14) / kegelflaeche() * 1e9;
    var m = dicke * im_kegel(xz, h) * (0.10 + klumpen * klumpen) / 1.2;
    let z = wuerfel(w + vec2i(i32(direkt.nr) * 7919, 13));
    // Auf eine Wand, die hoeher ist als der Fall, springt kein Korn.
    if h < zustand.betreten.z + 0.3 && f32(z & 0xffffu) < 60.0 * exp(-0.8 * r) { m += 1.6e5 + f32((z >> 16u) & 0xffu) * 2.4e3; }
    return u32(m);
}

// Wie bindig der Sand am Werkzeug ist: 0 rieselt, 1 bricht in Brocken.
fn bindig(feuchte: f32) -> f32 { return smoothstep(0.10, 0.32, feuchte); }

// Aus einem ausgehobenen Brocken laeuft das freie Wasser ab, erst dadurch haelt er
// zusammen. Er bringt seine Feuchte bis in den Sand unter sich mit.
fn abgetropft(o: Hier, s: ptr<function, Stand>, menge: u32, feuchte: f32) {
    let f = bindig(feuchte);
    anfeuchten(o, s, u32(min(f32(menge) * mix(1.0, 8.0, f), 5e7)), min(feuchte, 0.60));
    if f > 0.5 { (*s).film = 0u; }
}

// Feuchter Sand faellt als Brocken. Alle `takt` Schritte landen acht davon, mit
// Radien von 3 bis 18 mm. Ohne `ring` treffen sie unter dem Strahl auf, sonst auf
// dem Rand der Grube, die meisten auf der Seite des Grabenden.
fn brockenfall(xz: vec2f, takt: u32, ring: bool) -> f32 {
    if zustand.alter % takt != 0u { return 0.0; }
    var m = 0.0;
    let weite = zustand.ort.w;
    for (var k = 0; k < 8; k++) {
        let q = vec3i(i32(zustand.alter / takt), k + 91, i32(zustand.ort.x * 40.0));
        let a = zufall3(q);
        let b = zufall3(q + vec3i(0, 50, 0));
        // Was vom vollen Spaten faellt, ist doppelt so gross wie die Brocken am Grubenrand.
        let r = mix(0.003, 0.018, a.x * a.x) * select(2.0, 1.0, ring);
        let um = a.z * 2.0 * PI;
        var c = zustand.ort.xz + vec2f(cos(um), sin(um)) * sqrt(a.y * kegelflaeche() / PI);
        if ring {
            let w = atan2(-zustand.richtung.y, -zustand.richtung.x) + (a.y + b.x - 1.0) * PI * mix(0.75, 1.0, b.z);
            // Kleine Kruemel springen weiter.
            c = zustand.ort.xz + vec2f(cos(w), sin(w)) * weite * (1.12 + (0.30 + 0.5 * step(r, 0.006)) * a.z);
        }
        let d = (xz - c) / r;
        let lang = length(vec2f(d.x * cos(b.y * 3.0) + d.y * sin(b.y * 3.0), (d.y * cos(b.y * 3.0) - d.x * sin(b.y * 3.0)) * (1.0 + 0.5 * b.x)));
        let rauh = 0.28 * rausch2(xz / (0.45 * r) + b.xy * 9.0, 83u).z;
        m = max(m, r * 1.25 * sqrt(max(1.0 - pow(lang + rauh, 2.0), 0.0)));
    }
    return m;
}

// Was beim Graben neben der Grube liegen bleibt, so feucht wie der Sand vor Ort.
// Der Vorrat kann noch aus einer anderen Grube stammen. Trockenes rieselt als weicher Wall.
fn aushub(o: Hier) -> u32 {
    // Weniger als 0,4 l im Vorrat reichen nicht sicher fuer einen Wurf.
    let r = length(o.xz - zustand.ort.xz) / zustand.ort.w;
    if r < 1.06 || zustand.aushub.x < 4e11 { return 0u; }
    let f = bindig(zustand.ebene.w);
    let seite = 0.5 - 0.5 * dot((o.xz - zustand.ort.xz) / (r * zustand.ort.w), zustand.richtung.xy);
    let ring = (r - 1.38) / 0.20;
    let weich = 5.5e-5 * exp(-ring * ring) * (0.15 + 0.85 * seite) * (0.8 + 0.4 * f32(koernung(direkt.ecke + o.p, 60)) / 1024.0);
    return u32((brockenfall(o.xz, 9u, true) * f + weich * (1.0 - f)) * 1e9);
}

// Der liegende Stein sinkt nach und verdraengt den Sand unter sich.
fn menge_unten(o: Hier, l: Leib, s: ptr<function, Stand>, neu: ptr<function, bool>) {
    let d = leib_druck(l, o.xz, o.unten);
    if !d.drin { return; }
    let menge = nehmen(o.z - AUFLAGE, o.unten - d.unten);
    fach_fuellen(u32(l.b.z), d.sektor, menge);
    *neu = true;
}

// Der Tritt spreizt nassen Sand, das Porenwasser sackt kurz weg: Um den Fuss
// steht ein heller Hof. `nah_feuchte` fuellt ihn in Sekunden wieder auf.
fn entwaessern(s: ptr<function, Stand>, xz: vec2f, neu: ptr<function, bool>) {
    if zustand.ebene.w < 0.72 { return; }
    let weit = sohle_form(sohlen_ort(xz)).x;
    let kraft = smoothstep(0.72, 0.9, zustand.ebene.w) * exp(-max(weit, 0.0) / 30.0);
    let ziel = u32(f32(SATT) * mix(1.0, 0.60, kraft));
    if kraft < 0.05 || ((*s).wasser <= ziel && (*s).film == 0u) { return; }
    if (*s).wasser > ziel {
        let w = max(ziel, (*s).wasser - min((*s).wasser, 160u));
        buchen(WASSER_AB, (*s).wasser - w);
        (*s).wasser = w;
    }
    (*s).film -= min((*s).film, 1u + u32(f32((*s).film) * 0.25 * kraft));
    *neu = true;
}

const KAPSEL = 2.0;
// Steht oder liegt hier Holz, das niemand wegschiebt? Der Spaten kommt von oben, darum
// bleibt auch die Erde unter einem liegenden Stamm. Was hoch darueber haengt, zaehlt nicht.
fn unter_holz(xz: vec2f) -> bool {
    let c = feld_platz(xz, 2048u);
    let boden = ruhe[c.y * 2048 + c.x];
    for (var i = 0; i < 32; i++) {
        let k = gefuehrt[i];
        if k.ort.w != KAPSEL || k.tempo.w < 1e5 { continue; }
        let achse = drehen(k.lage, vec3f(0.0, k.halb.y, 0.0));
        let t = clamp(dot(xz - k.ort.xz, achse.xz) / max(dot(achse.xz, achse.xz), 1e-6), -1.0, 1.0);
        // Ein fast senkrechter Stamm zaehlt mit seinem Fuss.
        let y = min(k.ort.y + t * achse.y, k.ort.y - abs(achse.y) + length(achse.xz));
        if distance(xz, k.ort.xz + t * achse.xz) < k.halb.x + 0.01 && y - k.halb.x < boden + 0.4 { return true; }
    }
    return false;
}

@compute @workgroup_size(16, 16) fn nah_anwenden(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = atomicLoad(&liste[LISTE_C + gruppe.x]);
    leiber_waehlen(nr, li);
    let o = hier(nr, lokal);
    var s = o.s;
    var h = o.h;
    let brocken = kruemel(o);
    var neu = false;
    // Lockeres bleibt auf feuchtem Grund liegen, auf trockenem rollt es aus.
    let im_laub = u32(zustand.neben.x) == FUSS && laub_unter_fuss(textureSampleLevel(f_erde, f_filter, feld_uv(zustand.ort.xz), 0.0)) > 0.5;
    let lose = select(7u, 3u, s.wasser * 256u / SATT > 20u || im_laub);

    for (var k = naechster_leib(0u); k <= WERKZEUG; k = naechster_leib(k + 1u)) {
        var d: Druck;
        var konto: u32;
        if k < WERKZEUG {
            let l = je_koerper[k].leib;
            if leib_fern(l, o.xz) > leib_weite(l) + l.vorher.w { continue; }
            // Unter einem ruhenden Stein drueckt nur er selbst auf den Sand.
            if o.stein != 0u && leib_spanne(l, l.ort.xyz, o.xz).y < stein_oben(o.stein) + 0.02 { menge_unten(o, l, &s, &neu); continue; }
            d = leib_druck(l, o.xz, h);
            konto = u32(l.b.z);
        } else {
            let r = length(o.xz - zustand.ort.xz);
            if geraet() != 0u {
                if !werkzeug_an() { continue; }
                d = geraet_druck(o);
                if d.drin && geraet() == STOCK { d.unten += (stock_boden() - zustand.stock_weg.w) * stock_anteil(o.xz); }
            } else if !werkzeug_an() || r > werkzeug_weite() || !(zustand.art == FUSS || zustand.art == KEINER) {
                continue;
            } else {
                d = fuss_im_boden(o);
            }
            if geraet() != 0u {
            } else if zustand.art == KEINER || zustand.alter == 0u || zustand.alter > FUSS_SINKEN { d.drin = false; }
            if zustand.art == FUSS && zustand.alter < 26u { entwaessern(&s, o.xz, &neu); }
            konto = WERKZEUG;
        }
        let ziehend = k == WERKZEUG && geraet() != 0u;
        if d.drin && d.unten < h {
            let tief = h - d.unten;
            // Zuerst gibt das Gefuege nach, volle Poren lassen sich nicht verdichten.
            let frei = f32(127u - s.dicht) * f32(SETZUNG_NM) * 1e-9 * select(0.9, 0.15, s.wasser > SATT * 9u / 10u);
            let dicht = select(0u, u32(min(tief * select(0.45, 0.12, ziehend), frei) * 1e9 / f32(SETZUNG_NM)), o.stein == 0u);
            let menge = nehmen(o.z, tief - f32(dicht) * f32(SETZUNG_NM) * 1e-9);
            if o.stein == 0u { s.dicht += dicht; }
            // Nach einem Aufprall rieselt der Rand nach und schliesst an den Stein an.
            s.mobil = select(0u, 7u, (k < WERKZEUG && wucht(je_koerper[k].leib) > 0.0) || (ziehend && geraet() == STOCK && lose == 7u));
            // Danach setzt sich die Erde noch und nimmt der Kante die Schaerfe.
            if k == WERKZEUG && zustand.art == FUSS && im_laub { s.mobil = 3u; }
            fach_fuellen(konto, d.sektor, menge);
            h = d.unten;
            neu = true;
        } else if d.gewicht > 0u {
            for (var j = 0u; j < 2u; j++) {
                let f = (fach_von(d.sektor) + j) & 15u;
                let summe = f32(atomicLoad(&faecher[reihe(k) + GEWICHTE + f]));
                if summe < 1.0 { continue; }
                // Ein Hundertstel bleibt zurueck: Die Gewichte stammen aus einem
                // anderen Durchlauf, so kann das Fach nie ins Minus geraten.
                let teil = f32(u32(f32(d.gewicht) * brocken * teilung(d.sektor, j))) / summe * 0.99;
                let anfang = bitcast<f32>(atomicLoad(&faecher[reihe(k) + ANFANG + f]));
                // Ein einzelnes Fach darf nicht auf wenige Zellen fallen.
                let menge = u32(min(anfang * teil, min(select(3e6, 12e6, ziehend) * min(f32(d.gewicht) / 1200.0, 1.0), max(d.platz - (h - o.h), 0.0) * 1e9)));
                if menge > 200u {
                    if ziehend && geraet() == GLAETTEN && d.platz < 1.0 { s.mobil = 0u; }
                    fach_leeren(konto, f, geben(o, &s, menge));
                    h += f32(menge) * 1e-9;
                    s.mobil = max(s.mobil, lose);
                    neu = true;
                }
            }
        }
    }

    let r = length(o.xz - zustand.ort.xz) / max(zustand.ort.w, 1e-3);
    if werkzeug_an() && r < 2.1 {
        let w = direkt.ecke + o.p;
        if zustand.art == GRABEN && !unter_holz(o.xz) {
            // Trockener Sand kommt gleichmaessig, feuchter in Schollen.
            let rau = mix(0.35, 1.0, smoothstep(0.05, 0.25, f32(s.wasser) / f32(SATT)));
            let scholle = f32(scholle(w)) / 512.0;
            // Jeder Stich sitzt ein wenig anders.
            let stich = zufall3(vec3i(i32(zustand.alter / 26u), 31, i32(zustand.ort.x * 40.0))).xy - 0.5;
            let r = distance(o.xz, zustand.ort.xz + stich * 0.8 * zustand.ort.w) / zustand.ort.w;
            // Erde sticht das Blatt glatter ab als Sand.
            let erde = erde_bei(o.xz);
            let zacken = 0.30 - 0.20 * erde;
            let rand = r * (1.0 + zacken * rau * (f32(koernung(w, 47)) / 512.0 - 1.0));
            let q = max(1.0 - rand * rand, 0.0);
            let menge = nehmen(o.z, 0.0036 * q * q * mix(1.0, scholle * (0.6 + 0.4 * brocken), rau * (0.42 - 0.30 * erde)));
            if menge > 0u {
                // Graben macht nichts nass. Feuchter ist es unten nur, wo der
                // Kapillarsaum ueber dem Grundwasser so hoch reicht.
                let unten = ruhefeuchte(h - f32(menge) * 1e-9, o.xz, grund_bei(o.xz));
                if o.stein == 0u && unten * f32(SATT) > f32(s.wasser) { anfeuchten(o, &s, 50000000u, unten); }
                buchen(VORRAT, menge);
                neu = true;
            }
            let wall = geben(o, &s, aushub(o));
            if wall > 0u {
                abbuchen(VORRAT, wall);
                abgetropft(o, &s, wall, zustand.ebene.w);
                s.mobil = select(7u, s.mobil, bindig(zustand.ebene.w) > 0.5);
                neu = true;
            }
        } else if zustand.art == SCHUETTEN {
            // Erde faellt auch trocken zum groesseren Teil in Krumen.
            let f = max(bindig(zustand.aushub.y), 0.75 * erde_bei(o.xz));
            let menge = geben(o, &s, u32(f32(schwall(w, o.xz, o.h)) * (1.0 - f) + brockenfall(o.xz, 4u, false) * im_kegel(o.xz, o.h) * f * 1e9));
            if menge > 0u {
                buchen(GESCHUETTET, menge);
                abgetropft(o, &s, menge, zustand.aushub.y);
                // Was darunter schon rutscht, rutscht weiter. Sonst kaeme der Haufen unter
                // dem Strahl nie in Bewegung und wuechse als Saeule.
                s.mobil = select(7u, s.mobil, f > 0.5);
                neu = true;
            }
        }
    }
    // Das Brett drueckt feuchten Sand fest.
    if zustand.art == GLAETTEN && neu && o.stein == 0u && s.wasser * 256u / SATT > 24u && (direkt.nr & 1u) == 0u {
        let q = brett_koord(o.xz);
        if abs(q.x) < zustand.brett_ort.w && abs(q.y) < BRETT_BREIT { s.dicht = min(s.dicht + 1u, 110u); }
    }
    if neu {
        // `o.z` zeigt auf Stein auf die Auflage, der Stand hat nur einen Platz je Zelle.
        stand[zelle(o.p) + seite_von(o.nr)] = stand_packen(s);
        atomicStore(&kacheln[UHR + o.nr], 30u);
        atomicStore(&kacheln[BERUEHRT + o.nr], 1u);
    }
}

// Anteil Humus im Boden auf der Hoehe `h`.
fn humus_bei(xz: vec2f, h: f32) -> f32 {
    let c = feld_platz(xz, 2048u);
    let k = c.y * 2048 + c.x;
    let e = textureSampleLevel(f_erde, f_filter, feld_uv(xz), 0.0).y;
    let m = misch_lesen(misch[k]);
    let tief = max(ruhe[k] - h, 0.0);
    if m.dick > 0.004 && tief < m.tief { return m.humus; }
    return e * exp(-tief / humus_dick(e));
}

// Wertet die Messung aus und leert sie fuer den naechsten Schritt.
@compute @workgroup_size(1) fn nah_abschluss() {
    let n = gemessen(0u);
    if geraet_misst() {
        geraet_auswerten();
    } else {
        gezogen_melden(0.0, 0.0);
    }
    if !geraet_misst() && n > 50.0 {
        // Ausgleichsebene, je Achse um den Schwerpunkt der getroffenen Zellen.
        let hoch = gemessen(1u) / 16000.0 / n;
        let m = vec2f(gemessen(8u), gemessen(9u)) / 100000.0 / n;
        let quer = vec2f(gemessen(2u), gemessen(3u)) / 100000.0 / n - hoch * m;
        let breit = vec2f(gemessen(4u), gemessen(5u)) / 100000.0 / n - m * m;
        let g = clamp(quer / max(breit, vec2f(1e-6)), vec2f(-0.7), vec2f(0.7));
        zustand.ebene = vec4f(zustand.ort.y + hoch - dot(g, m), g, gemessen(6u) / 256.0 / n);
        let b = boden_bei(zustand.ort.xz);
        zustand.ebene.w = max(zustand.ebene.w, f32(b.nass * b.erde) / 65536.0);
    }
    if zustand.art == SCHUETTEN && gemessen(14u) > 0.0 {
        zustand.betreten.z = zustand.ort.y + gemessen(15u) / 16000.0 / gemessen(14u);
        zustand.betreten.w = f32(atomicLoad(&konten[MESS + 10u])) * 1e-4;
    }
    for (var k = 0u; k < 16u; k++) { atomicStore(&konten[MESS + k], 0u); }
    for (var k = 0u; k < 32u; k++) { atomicStore(&konten[BRETTBODEN + k], 0u); }
    atomicStore(&konten[STEINWECHSEL], 0u);
    atomicStore(&konten[WACHE + 1u], atomicExchange(&konten[WACHE], 0u));
    for (var k = 0u; k <= zustand.anzahl; k++) {
        for (var s = 0u; s < 16u; s++) { atomicStore(&faecher[k * 64u + GEWICHTE + s], 0u); }
    }

    // Geschuettetes stammt zuerst aus dem Vorrat, der Rest kommt von aussen.
    var lo = atomicLoad(&konten[GESCHUETTET]);
    var hi = atomicLoad(&konten[GESCHUETTET + 1u]);
    atomicStore(&konten[GESCHUETTET], 0u);
    atomicAdd(&konten[KLANG + 320u], (hi << 22u) | (lo >> 10u));
    atomicStore(&konten[KLANG + 321u], bitcast<u32>(direkt.ecke.x));
    atomicStore(&konten[KLANG + 322u], bitcast<u32>(direkt.ecke.y));
    atomicStore(&konten[KLANG + 323u], direkt.nr);
    atomicStore(&konten[GESCHUETTET + 1u], 0u);
    let v = atomicLoad(&konten[VORRAT]);
    let w = atomicLoad(&konten[VORRAT + 1u]);
    if hi < w || (hi == w && lo <= v) {
        abbuchen(VORRAT, lo);
        atomicSub(&konten[VORRAT + 1u], hi);
    } else {
        hi = hi - w - u32(lo < v);
        lo -= v;
        atomicStore(&konten[VORRAT], 0u);
        atomicStore(&konten[VORRAT + 1u], 0u);
        buchen(ZUGANG, lo);
        atomicAdd(&konten[ZUGANG + 1u], hi);
    }
    let vorrat = guthaben(VORRAT);
    let dazu = vorrat - zustand.aushub.x;
    // Sand von ausserhalb ist trocken. Zuletzt Gegrabenes liegt obenauf und faellt
    // zuerst, darum zaehlt nur der letzte halbe Liter.
    if vorrat <= 0.0 { zustand.aushub.y = 0.03; }
    else if dazu > 0.0 { zustand.aushub.y = mix(zustand.aushub.y, zustand.ebene.w, min(dazu / min(vorrat, 5e11), 1.0)); }
    // Mehr als 3 l feuchten Sand traegt niemand, und unterwegs trocknet er.
    zustand.aushub.z = clamp(zustand.aushub.z + dazu * select(1.0, bindig(zustand.ebene.w), dazu > 0.0), 0.0, 3e12);
    if zustand.aushub.z < 1e11 { zustand.aushub.y = 0.03; }
    zustand.aushub.y = mix(zustand.aushub.y, 0.03, 1.0 / 4800.0);
    // Gegrabenes bringt den Humus seiner Tiefe mit.
    if vorrat <= 0.0 { zustand.aushub.w = 0.3; }
    else if dazu > 0.0 { zustand.aushub.w = mix(zustand.aushub.w, humus_bei(zustand.ort.xz, zustand.ebene.x), min(dazu / vorrat, 1.0)); }
    zustand.aushub.x = vorrat;
}

// --- Bruch hoher Waende -----------------------------------------------------

// Vier Bloecke zu 8 mm je Kachel. Die Hoehe ist relativ zur Feldmitte in 1/65536 m.
var<workgroup> w_summe: array<atomic<i32>, 20>;

fn bloecke(nr: u32, lokal: vec3u, li: u32) {
    let o = hier(nr, lokal);
    let b = (lokal.y >> 3u) * 2u + (lokal.x >> 3u);
    let u = stand_packen(o.s);
    let boden = boden_bei(welt(vec2i(vec2u(nr % 160u, nr / 160u) * 16u + 8u)));
    // Auf Stein acht Zellen mal, was eine haelt.
    let halt = halt_von(u, boden);
    let c = select(halt, 8 * haftung_stein(halt, korn[o.z]), korn[zelle(o.p) + STEIN] != 0u);
    atomicAdd(&w_summe[b], i32(o.h * 65536.0));
    atomicAdd(&w_summe[b + 4u], c >> 6u);
    // Oben die mittlere Reibung, unten die Zahl beweglicher Zellen.
    atomicAdd(&w_summe[b + 8u], ((((winkel_von(u, boden) >> 10u) * aufprall(o.p)) >> 10u) << 16u) + i32(o.s.mobil > 3u));
    atomicMax(&w_summe[b + 12u], 2000000000 - bitcast<i32>(min(korn[o.z], 2000000000u)));
    // Feuchte der Zellen, die Sand haben, darueber ihre Zahl.
    if korn[o.z] > 0u { atomicAdd(&w_summe[b + 16u], i32(o.s.wasser + 0x1000000u)); }
    workgroupBarrier();
    if li < 4u {
        let q = (o.p >> vec2u(4u)) * 2 + vec2i(vec2u(li & 1u, li >> 1u));
        let k = u32(q.y * 320 + q.x);
        block[k] = bitcast<u32>(atomicLoad(&w_summe[li]) / 64);
        block[k + 102400u] = u32(atomicLoad(&w_summe[li + 4u]));
        // Schollen und Flecken wie in `feine_reibung`, halb so stark. Mit ueberall gleicher
        // Reibung erstarrte ein Trichter zuerst entlang der Achsen und Diagonalen des Rasters.
        // Sie geben nur nach, sonst staende ein trockener Haufen steiler als sein Schuettwinkel.
        let ort = direkt.ecke + q * 8 + 4;
        let teil = u32(min(904 + (scholle(ort) * 80 + koernung(ort, 83) * 170 + koernung(ort, 230) * 230) / 2048, 1024));
        let reib = u32(atomicLoad(&w_summe[li + 8u]));
        block[k + 307200u] = (min((reib >> 16u) * teil / 1024u, 65535u) << 16u) | (reib & 0xffffu);
        // Die duennste Stelle begrenzt, was der Block abgeben kann.
        block[k + 409600u] = u32(2000000000 - atomicLoad(&w_summe[li + 12u]));
        let nass = u32(atomicLoad(&w_summe[li + 16u]));
        block[k + 512000u] = (nass & 0xffffffu) / max(nass >> 24u, 1u);
    }
}
@compute @workgroup_size(16, 16) fn nah_block(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    bloecke(atomicLoad(&liste[LISTE_A + gruppe.x]), lokal, li);
}
// Der Bruch liest auch schlafende Bloecke. Nach einem Umzug gehoerten sie sonst
// noch zum alten Ort, und es braechen Waende, die es nicht gibt.
@compute @workgroup_size(16, 16) fn nah_block_alle(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    bloecke(gruppe.y * 160u + gruppe.x, lokal, li);
    // Kein Block bricht, bevor er wieder geprueft ist.
    workgroupBarrier();
    if li < 4u {
        let q = vec2u(gruppe.xy) * 2u + vec2u(li & 1u, li >> 1u);
        block[q.y * 320u + q.x + 204800u] = 0u;
    }
}

// Steilste Neigung, die lockerer Sand haelt: 0,597 mal hoechstens (780 + 40 + 480) / 1024,
// siehe `reibung` und `feine_reibung`.
const LOCKER_HAELT = 0.76;

@compute @workgroup_size(4) fn nah_bruch(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    let q = vec2i(vec2u(nr % 160u, nr / 160u) * 2u + vec2u(li & 1u, li >> 1u));
    let k = u32(q.y * 320 + q.x);
    let h = f32(bitcast<i32>(block[k])) / 65536.0;
    let haft = f32(block[k + 102400u]) * 1e-9;
    var bruch = false;
    if haft > 0.001 {
        for (var r = 0; r < 8 && !bruch; r++) {
            let v = array<vec2i, 8>(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1),
                vec2i(1, 1), vec2i(-1, -1), vec2i(1, -1), vec2i(-1, 1))[r];
            let l = select(0.008, 0.01131, r > 3);
            // Die Gleitflaeche laeuft durch alle Bloecke bis zum Fuss. Der
            // festeste haelt die Wand.
            var halt = haft;
            for (var m = 1; m <= 8; m *= 2) {
                let p = q + v * m;
                if any(p < vec2i(0)) || any(p >= vec2i(320)) { break; }
                let n = u32(p.y * 320 + p.x);
                halt = max(halt, f32(block[n + 102400u]) * 1e-9);
                let dh = h - f32(bitcast<i32>(block[n])) / 65536.0;
                // Eine Wand liegt irgendwo in ihrem Block, das kostet bis zu 6 mm.
                // Flacher, als lockerer Sand in den festesten Schollen liegen bleibt, bricht
                // nichts. Sonst lockerte der Bruch einen ruhenden Hang in jedem Schritt neu.
                if dh > max(l * (f32(m) - 0.75) * 0.6745 + halt, l * f32(m) * LOCKER_HAELT) { bruch = true; }
            }
        }
    }
    block[k + 204800u] = u32(bruch);
}

fn blockhoehe(p: vec2i) -> i32 { return bitcast<i32>(block[u32(p.y * 320 + p.x)]); }

// Fluss zwischen zwei Bloecken in nm je Zelle, positiv von q weg.
fn blockfluss(q: vec2i, v: vec2i, schraeg: bool) -> i32 {
    let p = q + v;
    if any(p < vec2i(0)) || any(p >= vec2i(320)) { return 0; }
    let hin = u32((p.y >> 1u) * T + (p.x >> 1u));
    if (atomicLoad(&kacheln[WACH + hin]) & 1u) == 0u { return 0; }
    let a = u32(q.y * 320 + q.x);
    let b = u32(p.y * 320 + p.x);
    let dh = bitcast<i32>(block[a]) - bitcast<i32>(block[b]);
    let quelle = select(b, a, dh > 0);
    // Nur Bloecke, die ueberwiegend schon rutschen, fahren als Schicht.
    let art = block[quelle + 307200u];
    if (art & 0xffffu) < 32u { return 0; }
    // Ein Grad steiler als auf 1 mm, dessen Regel den Rest glattzieht. Dazu
    // dieselbe Korrektur fuer die wahre Fallrichtung.
    let gerade = i32(((art >> 16u) * 573u) >> 16u);
    let w = select(vec2i(v.y, v.x), vec2i(v.x, 0), schraeg);
    var f = 1024;
    if all(min(q, p) > vec2i(0)) && all(max(q, p) < vec2i(319)) {
        var quer = blockhoehe(q + w) - blockhoehe(p - w);
        if !schraeg { quer = (blockhoehe(q + w) + blockhoehe(p + w) - blockhoehe(q - w) - blockhoehe(p - w)) / 4; }
        let laengs = max(abs(dh), 1);
        let t = min((min(abs(quer), laengs) << 10u) / laengs, 436);
        let t2 = (t * t) >> 10u;
        f = 1024 - t2 / 2 + ((t2 * t2) >> 10u) / 3;
    }
    let mehr = abs(dh) - ((select(gerade, gerade * 1449 / 1024, schraeg) * f) >> 10u) - i32(block[quelle + 102400u] / 15259u);
    if mehr <= 0 { return 0; }
    let r = feldrunde();
    let tausch = blockanteil(p, hin, r) + blockanteil(q, u32((q.y >> 1u) * T + (q.x >> 1u)), r);
    // Hoechstens 3 mm je Schritt. Mit 0,6 mm stand eine grosse Grube nach zehn Sekunden noch
    // 50 Grad steil. Ab 2000 gilt ohnehin diese Grenze. Ohne die 2000 liefe das Produkt ueber,
    // sobald eine Wand 2,1 m hoch ist, und der Sand stiege als Saeule bergauf.
    // In ganzen 256 nm, siehe `nah_schub`.
    let m = anteilig(min(min(min(mehr, 2000) * 15259 / 8, 3000000), i32(block[quelle + 409600u] >> 3u)), tausch) & ~255;
    return select(-m, m, dh > 0);
}

// Ab so viel Umsatz in nm je Zelle und Schritt gilt eine Schicht als bewegt.
const SCHICHT_BEWEGT = 100000;
// Feuchter Sand bleibt laenger locker. Er haelt sonst fest, was gerade dasteht: Genau entlang
// des Rasters setzt ein Block am wenigsten um, dort blieben Kerben stehen.
const FEUCHT_BEWEGT = SCHICHT_BEWEGT / 4;

// Was ein Block im Schritt gewinnt, in nm je Zelle, dazu Umsatz und Zufluss mit Feuchte.
struct Schub { summe: i32, umsatz: i32, rein: vec2f, glatt: bool }
// Die vier Bloecke der Kachel und die zwoelf darum.
var<workgroup> w_schub: array<Schub, 16>;

fn block_wach(q: vec2i) -> bool {
    if any(q < vec2i(0)) || any(q >= vec2i(320)) { return false; }
    return (atomicLoad(&kacheln[WACH + u32((q.y >> 1u) * T + (q.x >> 1u))]) & 1u) != 0u;
}
// So tief muss der Sand ringsum sein, damit ein Block weich in seine Nachbarn uebergeht. Ein
// Block gibt je Schritt hoechstens 24 mm ab. Liegt er flach und seine Nachbarn als Zelt, kommt an
// seiner Ecke deren Abgang dazu, zusammen 32,53 mm. Darunter liefe die Schicht unter null um.
const GLATT_AB = 33000000u;
fn schub_von(q: vec2i) -> Schub {
    var s = Schub(0, 0, vec2f(0.0), true);
    if !block_wach(q) { return s; }
    for (var r = 0; r < 8; r++) {
        let v = array<vec2i, 8>(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1),
            vec2i(1, 1), vec2i(-1, -1), vec2i(1, -1), vec2i(-1, 1))[r];
        let w = q + v;
        let m = blockfluss(q, v, r > 3);
        s.summe -= m;
        s.umsatz += abs(m);
        if m < 0 { s.rein += vec2f(1.0, f32(block[u32(w.y * 320 + w.x) + 512000u])) * f32(-m); }
        s.glatt = s.glatt && block_wach(w) && block[u32(w.y * 320 + w.x) + 409600u] > GLATT_AB;
    }
    s.glatt = s.glatt && block[u32(q.y * 320 + q.x) + 409600u] > GLATT_AB;
    return s;
}

// Bewegte Schicht: Zwischen Bloecken zu 8 mm rutscht der Sand als Ganzes. Allein
// auf 1 mm braeuchte ein Haufen viele Sekunden, bis die Flanke unten ankommt.
// Jeder Block verteilt seinen Gewinn als Zelt ueber 16 mm. Gleichmaessig auf seine 64 Zellen
// gelegt, blieben die Kanten der Bloecke als Treppe im Hang stehen.
@compute @workgroup_size(16, 16) fn nah_schub(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    let p = vec2i(vec2u(nr % 160u, nr / 160u) * 16u + lokal.xy);
    let q = p >> vec2u(3u);
    let q0 = (p >> vec2u(4u)) * 2 - 1;
    if li < 16u { w_schub[li] = schub_von(q0 + vec2i(vec2u(li & 3u, li >> 2u))); }
    workgroupBarrier();
    let eigen = q - q0;
    let hier = w_schub[eigen.y * 4 + eigen.x];
    let umsatz = hier.umsatz;
    let rein = hier.rein;
    var summe = 0;
    var rege = 0;
    // Die vier Bloecke, deren Zelt diese Zelle deckt. Gewichte in 1/16 je Richtung, alle
    // Fluesse sind Vielfache von 256 nm: So geht jedes Zelt ohne Rest auf.
    let s = p - 4;
    let c = (s >> vec2u(3u)) - q0;
    let g = 2 * (s & vec2i(7)) + 1;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let n = c + o;
        let b = w_schub[n.y * 4 + n.x];
        let w = select(16 - g, g, o == vec2i(1));
        rege += b.umsatz / 256 * w.x * w.y;
        if b.glatt { summe += b.summe / 256 * w.x * w.y; }
    }
    if !hier.glatt { summe += hier.summe; }
    let z = zelle(p) + seite_von(nr);
    // Der Weg misst 8 mm, die Haelfte zaehlt beim Nachbarn.
    atomicAdd(&w_umsatz, u32(umsatz) >> 4u);
    workgroupBarrier();
    if li == 0u { rutschen_melden(nr, atomicLoad(&w_umsatz) >> 8u, u32(saettigung(stand[z])), hoehe_m(p, korn[z], 0u)); }
    if umsatz == 0 && rege == 0 { return; }
    // Was langsamer nachlaeuft, faellt wie beim feinen Rutschen in den steileren Ruhewinkel
    // zurueck. Sonst hielte das kleinste Kriechen den ganzen Haufen wach. Auch das Lockern
    // geht weich ueber die Kante, sonst laege jeder Block unter seinem eigenen Winkel.
    if rege > select(SCHICHT_BEWEGT, FEUCHT_BEWEGT, saettigung(stand[z]) >= 12) { stand[z] |= 0xe0000000u; }
    if korn[zelle(p) + STEIN] != 0u {
        // Die Lage nimmt die Feuchte des Sands an, der kommt. Blanker Stein fuehrt
        // nur die Naesse des Grunds unter sich und traegt nichts bei.
        if rein.x > 0.0 {
            var s = stand_lesen(stand[z]);
            let auf = f32(korn[z + AUFLAGE]);
            let wasser = u32((f32(s.wasser) * auf + rein.y) / (auf + rein.x) + 0.5);
            if wasser > s.wasser { buchen(WASSER_ZU, wasser - s.wasser); } else { buchen(WASSER_AB, s.wasser - wasser); }
            s.wasser = wasser;
            if auf == 0.0 { s.film = 0u; }
            stand[z] = stand_packen(s);
        }
        korn[z + AUFLAGE] = u32(bitcast<i32>(korn[z + AUFLAGE]) + summe);
        atomicStore(&kacheln[deckseite(p)], 1u);
    } else {
        korn[z] = u32(bitcast<i32>(korn[z]) + summe);
    }
}

// --- Feuchte und Ausgabe ----------------------------------------------------

var<workgroup> w_offen: atomic<u32>;
// Wasserspiegel der 3 x 3 Wasserzellen um die Kachel, y 1 bei nasser Zelle.
var<workgroup> w_spiegel: array<vec2f, 9>;

fn spiegel_zelle(c: vec2i) -> vec2f {
    let t = textureLoad(f_wasser, c & vec2i(1023), 0).x;
    if t < 2e-4 { return vec2f(0.0); }
    return vec2f(t + textureSampleLevel(f_flaeche, f_filter, (vec2f(c) + 0.5) / 1024.0, 0.0).x, 1.0);
}

fn nasse_kachel(gruppe: vec3u) -> u32 { return atomicLoad(&liste[LISTE_B + gruppe.x]); }

// Eigene Naesse gestoerter Stellen: Graben fuellen sich, Aufgeworfenes trocknet.
// Wo der Sand liegt wie im groben Feld, gilt dessen Naesse, siehe `nah_folgen`.
@compute @workgroup_size(16, 16) fn nah_feuchte(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = nasse_kachel(gruppe);
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u) * 16u);
    let c0 = vec2i(floor(feld_uv(welt(ecke)) * 1024.0 - 0.5));
    if li < 9u { w_spiegel[li] = spiegel_zelle(c0 + vec2i(vec2u(li % 3u, li / 3u))); }
    workgroupBarrier();
    let p = ecke + vec2i(lokal.xy);
    let z = zelle(p) + seite_von(nr);
    let xz = welt(p);
    var s = stand_lesen(stand[z]);
    let basis = bitcast<i32>(korn[zelle(p) + BASIS]);
    let ab = boden_nm(p, z, s.dicht) - basis;
    let aussen = abzug_nass(p);
    if abs(ab) <= 300000 && i32(s.wasser) == aussen.wasser && i32(s.film) == aussen.film {
        if ab != 0 || i32(s.dicht) != aussen.dicht || korn[z + AUFLAGE] != 0u { atomicOr(&w_offen, 2u); }
    } else {
        atomicOr(&w_offen, 2u);
        let h = oberflaeche_m(p, z, s.dicht);
        // Nur nasse Zellen geben den Spiegel vor. So folgt die Wasserlinie den
        // Hoehen auf 1 mm und nicht dem Raster des Wassers.
        var g = feld_uv(xz) * 1024.0 - 0.5 - vec2f(c0);
        // Das Ende des Felds kann mitten durch die Kachel laufen.
        g -= 1024.0 * round(g / 1024.0);
        let k = i32(g.y) * 3 + i32(g.x);
        let f = fract(g);
        let w = w_spiegel[k] * (1.0 - f.x) * (1.0 - f.y) + w_spiegel[k + 1] * f.x * (1.0 - f.y)
            + w_spiegel[k + 3] * (1.0 - f.x) * f.y + w_spiegel[k + 4] * f.x * f.y;
        let dt = 1.0 / 30.0;
        let wurf = f32(wuerfel(direkt.ecke + p + vec2i(i32(direkt.nr) * 7919, 0)) & 1023u) / 1024.0;
        let auf_stein = korn[zelle(p) + STEIN] != 0u;
        var tiefe = select(0.0, max(w.x / max(w.y, 1e-6) - h, 0.0), w.y > 0.02);
        if auf_stein {
            let hier = wasser_hier(xz);
            tiefe = select(0.0, min(tiefe, hier), hier > 0.002);
        }
        let satt = f32(SATT);
        let ziel = ruhefeuchte(h, xz, grund_bei(xz)) * satt;
        var poren = f32(s.wasser);
        var film = f32(s.film) * 1e-5;
        let vorrat = max(tiefe, film);
        let rate = 1.2e-3 * (1.0 + (0.06 + vorrat) / (0.006 + 0.05 * poren / satt));
        let rein = min(min(rate * dt, vorrat), (satt - poren) * 4e-6);
        poren += rein * 2.5e5;
        if tiefe > 3e-4 {
            film = min(tiefe, 0.005);
        } else {
            film = max(film - rein - film_abfluss(film) * dt, 0.0);
        }
        // Unter dem Grundwasser steht eine Mulde von selbst voll. In sattem Sand
        // sickert es langsam von den Seiten zu.
        let tief = f32(-ab) * 1e-9;
        // Wie weit der Grund unter einem Stein ausgespuelt ist, macht die Lage auf
        // ihm nicht nass.
        if h < RUHE_GRUNDWASSER { film = max(film, min(film + 0.0009 * dt, min(RUHE_GRUNDWASSER - h, 0.005))); poren = satt; }
        else if !auf_stein && aussen.wasser * 100 > 5250 * 90 && tief > 0.007 { film = max(film, min(film + 0.0006 * dt, min(tief - 0.007, 0.005))); }
        let haltbar = max(ziel, 0.62 * satt);
        if poren > haltbar && tiefe < 3e-4 { poren -= (poren - haltbar) * dt / 14.0; }
        // Der Sand ringsum gleicht duenne Lagen und flache Mulden an und fuellt den
        // hellen Hof um einen Tritt.
        if !auf_stein { poren += (f32(aussen.wasser) - poren) * 0.035 * exp(-abs(tief) / 0.008); }
        let fern = abs(ziel - poren) > 1.5;
        if fern { poren += clamp(ziel - poren, -8.0 * dt, 5.0 * dt); }
        // Je weniger eine Stelle abweicht, desto genauer gilt der Film von aussen.
        if korn[z + AUFLAGE] == 0u { film = mix(f32(aussen.film) * 1e-5, film, smoothstep(0.0003, 0.003, abs(f32(ab)) * 1e-9)); }
        if abs(ab) < 1000000 && korn[z + AUFLAGE] == 0u {
            poren += (f32(aussen.wasser) - poren) * 0.06;
            if abs(f32(aussen.wasser) - poren) < 3.0 { poren = f32(aussen.wasser); }
        }
        var neu = u32(clamp(floor(poren + select(0.0, wurf, fern)), 0.0, satt));
        var filmneu = u32(clamp(floor(film * 1e5 + wurf), 0.0, 511.0));
        if filmneu != s.film || abs(i32(neu) - i32(s.wasser)) > 0 { atomicOr(&w_offen, 1u); }
        if neu > s.wasser { buchen(WASSER_ZU, neu - s.wasser); } else if neu < s.wasser { buchen(WASSER_AB, s.wasser - neu); }
        s.wasser = neu;
        s.film = filmneu;
        stand[z] = stand_packen(s);
    }
    workgroupBarrier();
    if li == 0u {
        let offen = atomicLoad(&w_offen);
        if (offen & 1u) != 0u {
            atomicOr(&kacheln[GRUND + nr], 1u);
            atomicOr(&kacheln[BILD + nr], 3u);
        } else {
            atomicAnd(&kacheln[GRUND + nr], ~1u);
        }
        // Alles wieder wie im groben Feld: Die Kachel gilt als unberuehrt.
        if (offen & 2u) == 0u && atomicLoad(&kacheln[UHR + nr]) == 0u { atomicStore(&kacheln[BERUEHRT + nr], 0u); }
    }
}

// --- Steine eintragen ---------------------------------------------------------

var<workgroup> w_nahe: array<u32, 32>;
var<workgroup> w_nahe_n: atomic<u32>;
// Oberkante fester Steine an 6 x 6 Stuetzpunkten, y 0 wo keiner steht.
var<workgroup> w_fels: array<vec2f, 36>;

fn ruhe_leib(r: Ruhe) -> Leib {
    let x = drehen(r.lage, vec3f(1.0, 0.0, 0.0)) / max(r.halb.x, 1e-3);
    let y = drehen(r.lage, vec3f(0.0, 1.0, 0.0)) / max(r.halb.y, 1e-3);
    let z = drehen(r.lage, vec3f(0.0, 0.0, 1.0)) / max(r.halb.z, 1e-3);
    return Leib(r.ort, r.ort, vec4f(x * x + y * y + z * z, x.x * x.y + y.x * y.y + z.x * z.y),
        vec4f(x.x * x.z + y.x * y.z + z.x * z.z, x.y * x.z + y.y * y.z + z.y * z.z, 0.0, 0.0),
        laengsachse(r.ort.w, r.lage, r.halb.xyz), vec4f(0.0));
}
// Die Zelle `c` darf umgelaufen sein, das Nahfeld ist viel kleiner als das Feld.
fn texelort(c: vec2i) -> vec2f { return vec2f(direkt.ecke + (im_feld(c - grob_ecke() + 1024) - 1024) * 32 + 16) * 0.001; }
fn hindernis_bei(c: vec2i) -> f32 { return textureLoad(f_hindernis, im_feld(c), 0).x; }

// Oberkante und Dicke des ruhenden Steins `i` ueber dem Ort. Die echte Form steht
// nur mit 32 mm im Hindernisfeld. Von dort kommt die Abweichung vom Ellipsoid,
// das Ellipsoid liefert die Feinheit.
// Am Umriss, wo eine Ecke daneben liegt, gilt die Zelle als frei. Die Draufsicht kennt ihn nur
// auf eine Zelle genau, der Sand hinge sonst Zentimeter vor dem Block in der Luft. Steile
// Flanken bleiben Stein: Dort rutscht er von selbst ab. Als freier Grund liefen sie voll, und
// der Sand saehe aus dem Block heraus.
fn traegt(h: vec4f) -> bool { return min(min(h.x, h.y), min(h.z, h.w)) > -900.0; }

// Etwas breiter als das Ellipsoid, damit es bis an den Umriss eines kantigen Blocks reicht.
fn block_spanne(l: Leib, xz: vec2f) -> vec2f { return leib_spanne(l, l.ort.xyz, mix(l.ort.xz, xz, 0.8)); }

fn naechste_ecke(ecken: vec4f, f: vec2f) -> f32 { return ecken[u32(f.x > 0.5) + 2u * u32(f.y > 0.5)]; }
fn stein_ecken(g: vec2f) -> vec4f {
    var ecken = vec4f(-1000.0);
    for (var k = 0; k < 4; k++) {
        let c = vec2i(floor(g)) + vec2i(k & 1, k >> 1);
        ecken[k] = textureLoad(f_steinhoch, im_feld(c), 0).x;
    }
    return ecken;
}

// Oberkante und Dicke. Ohne Oberkante sagt eine Dicke ueber 0, dass hier wohl doch Stein steht.
fn stein_ueber(i: u32, xz: vec2f) -> vec2f {
    let l = ruhe_leib(je_koerper[i].ruhe);
    let g = grob_zelle(xz);
    let f = fract(g);
    let ecken = stein_ecken(g);
    // Einen Block kennt die Draufsicht genauer als sein Ellipsoid, das an Kanten zu kurz und
    // dazwischen zu hoch ist. Es sagt nur noch, welche Ecken zu diesem Block gehoeren.
    if l.ort.w > 0.08 {
        let s = block_spanne(l, xz);
        if !traegt(ecken) || s.y < s.x { return vec2f(-1e9, 0.0); }
        let gewicht = vec4f((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
        var ab = vec4f(0.0);
        var eigen = vec4f(0.0);
        var naechste = 0;
        for (var k = 0; k < 4; k++) {
            let t = block_spanne(l, texelort(vec2i(floor(g)) + vec2i(k & 1, k >> 1)));
            ab[k] = ecken[k] - t.y;
            if t.x <= t.y && abs(ab[k]) < 0.6 * l.ort.w { eigen[k] = gewicht[k]; }
            if eigen[k] > eigen[naechste] { naechste = k; }
        }
        if dot(eigen, vec4f(1.0)) >= 0.5 {
            // Zu einem hoeheren oder tieferen Stein daneben fuehrt eine Kante. Gemittelt
            // entstuende eine Rampe, auf der Sand vor der Wand des Blocks stuende.
            eigen *= vec4f(abs(ab - ab[naechste]) < vec4f(0.07));
            let oben = s.y + dot(eigen, ab) / dot(eigen, vec4f(1.0));
            return vec2f(oben, max(oben - s.x, 0.01));
        }
        // Ein kantiger weicht mancherorts weit von seinem Ellipsoid ab, oder ein tieferer Stein
        // liegt dort oben. Meldet sich keiner, gilt die Draufsicht samt dieser Dicke.
        let hoch = naechste_ecke(ecken, f);
        if hoch < s.y { return vec2f(-1e9, max(hoch - s.x, 0.01)); }
        // Ein anderer verdeckt ihn, etwa einer in der Hand. Dann bleibt das Ellipsoid.
    }
    let s = leib_spanne(l, l.ort.xyz, xz);
    if s.y < s.x { return vec2f(-1e9, 0.0); }
    // Am duennen Rand darf der Sand stehen wie auf freiem Grund. So schliesst er an
    // den Stein an, statt vor dessen Umriss als Wand zu enden.
    let mitte = leib_spanne(l, l.ort.xyz, l.ort.xz);
    if s.y - s.x < 0.45 * (mitte.y - mitte.x) { return vec2f(-1e9, 0.0); }
    // Kleinere sind im Feld nur wenige Zellen breit, dort zaehlt nur ihre Abweichung.
    var summe = vec2f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let h = ecken[k];
        let t = leib_spanne(l, l.ort.xyz, texelort(vec2i(floor(g)) + o));
        if h < -900.0 || t.y < t.x || abs(h - t.y) > 0.5 * l.ort.w { continue; }
        summe += vec2f(h - t.y, 1.0) * select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
    }
    let oben = s.y + summe.x / max(summe.y, 0.25);
    return vec2f(oben, oben - s.x);
}

fn steine_eintragen(nr: u32, li: u32, lokal: vec2u) {
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u) * 16u);
    let mitte = welt(ecke + 8);
    for (var i = li; i < u32(je_koerper[0].wem.w); i += 256u) {
        let r = je_koerper[i].ruhe;
        if r.ort.w <= 0.0 { continue; }
        let achse = laengsachse(r.ort.w, r.lage, r.halb.xyz);
        if distance(achsort(r.ort.xz, achse, mitte), mitte) < achse.w + 0.012 {
            let n = atomicAdd(&w_nahe_n, 1u);
            if n < 32u { w_nahe[n] = i; }
        }
    }
    let c0 = grobe_zelle(ecke) - 1;
    if li < 36u {
        let c = c0 + vec2i(vec2u(li % 6u, li / 6u));
        let h = hindernis_bei(c);
        var fest = h > -900.0;
        // Lose Steine stehen auch im Hindernisfeld, gelten hier aber einzeln.
        for (var i = 0u; i < koerper_zahl() && fest; i++) {
            let k = leiber[i].ort_radius;
            if k.w <= 0.0 || k.w > LANGER_KOERPER { continue; }
            let achse = laengsachse(k.w, leiber[i].lage, leiber[i].groesse_id.xyz);
            let t = an_achse(k.xz, achse, texelort(c));
            let ort = vec3f(k.x + achse.x * t, k.y + achse.z * t, k.z + achse.y * t);
            if distance(ort.xz, texelort(c)) < achse.w * 1.1 + 0.02 && abs(h - ort.y) < achse.w * 1.2 { fest = false; }
        }
        w_fels[li] = select(vec2f(0.0), vec2f(h, 1.0), fest);
    }
    workgroupBarrier();

    let p = ecke + vec2i(lokal);
    let xz = welt(p);
    var best = vec2f(-1e9, 0.0);
    var dick = 0.0;
    for (var k = 0u; k < min(atomicLoad(&w_nahe_n), 32u); k++) {
        let s = stein_ueber(w_nahe[k], xz);
        if s.x > best.x { best = s; }
        if s.x < -1e8 { dick = max(dick, s.y); }
    }
    // Fels als weiche Flaeche durch die Stuetzpunkte, soweit er dort steht.
    let g = grob_zelle(xz);
    let e = grobe_zelle(p) - 1 - c0;
    let u = b_spline(fract(g).x); let v = b_spline(fract(g).y);
    var fels = vec2f(0.0);
    for (var k = 0; k < 16; k++) {
        let q = e + vec2i(k & 3, k >> 2);
        fels += vec2f(w_fels[q.y * 6 + q.x].x, 1.0) * w_fels[q.y * 6 + q.x].y * u[k & 3] * v[k >> 2];
    }
    var neu = 0u;
    if best.x > -1e8 { neu = stein_packen(best.x, min(best.y, 1.02)); }
    let i = (e.y + 1) * 6 + e.x + 1;
    let da = min(min(w_fels[i].y, w_fels[i + 1].y), min(w_fels[i + 6].y, w_fels[i + 7].y)) > 0.0;
    let flach = da && traegt(vec4f(w_fels[i].x, w_fels[i + 1].x, w_fels[i + 6].x, w_fels[i + 7].x));
    if flach && fels.x / fels.y > best.x { neu = stein_packen(fels.x / fels.y, 1.1); }
    if neu == 0u && dick > 0.0 { neu = stein_packen(naechste_ecke(stein_ecken(g), fract(g)), min(dick, 1.02)); }

    let z = zelle(p) + seite_von(nr);
    korn[zelle(p) + STEIN] = neu;
    var bewegt = false;
    var s = stand_lesen(stand[z]);
    if neu == 0u {
        // Der Stein ist weg: Was auf ihm lag, faellt in den Abdruck.
        let auf = korn[z + AUFLAGE];
        if auf > 0u {
            korn[z] += auf;
            korn[z + AUFLAGE] = 0u;
            s.mobil = 7u;
            stand[z] = stand_packen(s);
            bewegt = true;
        }
    } else {
        // Sand ueber der Oberkante liegt auf dem Stein, nicht in ihm.
        let hoch = sohle(p) + bitcast<i32>(korn[z]) - i32(s.dicht) * SETZUNG_NM - stein_oben_nm(neu);
        if hoch > 0 && hoehe_m(p, korn[z], s.dicht) > stein_oben(neu) - 1.0 {
            let m = min(u32(hoch), korn[z]);
            korn[z] -= m;
            korn[z + AUFLAGE] += m;
        }
        if korn[z + AUFLAGE] > 0u {
            atomicStore(&kacheln[deckseite(p)], 1u);
            if (neu & STEIN_TIEF) != STEIN_TIEF { bewegt = true; }
        }
    }
    atomicOr(&w_offen, u32(neu != 0u) | (u32(bewegt) << 1u));
    workgroupBarrier();
    if li == 0u {
        let offen = atomicLoad(&w_offen);
        atomicStore(&kacheln[STEINIG + nr], offen & 1u);
        atomicStore(&kacheln[SCHMUTZ + nr], 0u);
        if (offen & 2u) != 0u {
            atomicStore(&kacheln[UHR + nr], 30u);
            atomicStore(&kacheln[BERUEHRT + nr], 1u);
        }
        atomicOr(&kacheln[BILD + nr], 1u);
    }
}
@compute @workgroup_size(16, 16) fn nah_steine(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let nr = atomicLoad(&liste[LISTE_C + gruppe.x]);
    if li == 0u { w_dran = atomicLoad(&kacheln[SCHMUTZ + nr]); }
    if workgroupUniformLoad(&w_dran) == 0u { return; }
    steine_eintragen(nr, li, lokal.xy);
}
@compute @workgroup_size(16, 16) fn nah_steine_alle(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    steine_eintragen(gruppe.y * 160u + gruppe.x, li, lokal.xy);
}
var<workgroup> w_dran: u32;

fn zeigen(nr: u32, lokal: vec2u) {
    let p = vec2i(vec2u(nr % 160u, nr / 160u) * 16u + lokal);
    let z = zelle(p) + seite_von(nr);
    let s = stand_lesen(stand[z]);
    let h = boden_m(p, z, s.dicht);
    textureStore(aus_hoehe, p, vec4f(h, 0.0, 0.0, 0.0));
    textureStore(aus_zusatz, p, vec4f(f32(i32(s.film) - abzug_nass(p).film) * 1e-5,
        f32(boden_nm(p, z, s.dicht) - bitcast<i32>(korn[zelle(p) + BASIS])) * 1e-9, 0.0, 0.0));
    textureStore(aus_feuchte, p, vec4f(f32(s.wasser) / f32(SATT), f32(s.film) * 1e-5, f32(s.dicht) / 127.0, 0.0));
}
@compute @workgroup_size(16, 16) fn nah_zeigen_bewegt(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    zeigen(atomicLoad(&liste[LISTE_A + gruppe.x]), lokal.xy);
}
@compute @workgroup_size(16, 16) fn nah_zeigen_nass(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    zeigen(nasse_kachel(gruppe), lokal.xy);
}
@compute @workgroup_size(16, 16) fn nah_zeigen_folgt(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let nr = gruppe.y * 160u + gruppe.x;
    if (atomicLoad(&kacheln[BILD + nr]) & 1u) != 0u { zeigen(nr, lokal.xy); }
}
@compute @workgroup_size(16, 16) fn nah_zeigen_alles(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    zeigen(gruppe.y * 160u + gruppe.x, lokal.xy);
}
