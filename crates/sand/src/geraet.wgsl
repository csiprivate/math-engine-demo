// Stock und Brett im Sand: Fuehrung, Boden darunter und verdraengter Sand.
// Beide folgen dem Zielpunkt, den der Spieler haelt. Abgeraeumter Sand geht ueber
// die Faecher des Werkzeugs an die Raender zurueck, nichts davon verschwindet.

const STOCK = 5u;
const BRETT_BREIT = 0.06;
// Streifen vor dem Brett, an dem es den Boden abliest.
const VORAUS = vec2f(0.12, 0.21);
// So viel Sand schiebt es je Meter Breite vor sich her, in m2 Querschnitt. Aus ihm fuellt
// es die Taeler auf.
const WANDVOLL = 0.002;
// So tief drueckt es die Hand unter das Mittel des Bodens, bis dieser Vorrat da ist, in m.
// Mit 1,4 mm kappte es nur die hoechsten Kaemme, und ganze Felder von Rippeln blieben stehen.
const DRUCKTIEFE = 0.004;
// So weit voraus schaut ein Brett, das nur gehalten wird, in m.
const RAND_VORAUS = 0.03;
// So viel steigt und sinkt es hoechstens je Schritt, rund 1 m/s.
const HUB = 0.008;
// So hoch darf ein Kiesel ueber die Unterkante ragen, ohne das Brett zu heben, in m. Die Hand
// drueckt es ueber ihn hinweg, er verschwindet im 20 mm dicken Holz. Hoebe es jeder an,
// schwebte es zwischen Kieseln ueber dem Sand und glaettete nichts.
const KIESEL = 0.012;
// Ab hier traegt ein Stein das Brett ganz.
const STEIN_TRAEGT = 0.030;

fn art_von(e: Eingriff) -> u32 { return u32(e.weg_art.w + 0.5); }
// Beim Arbeiten zaehlt der Eingriff, sonst was nur in der Hand liegt.
fn gehalten() -> Eingriff {
    let a = art_von(griff);
    if a == GLAETTEN || a == STOCK { return griff; }
    return halter;
}
// Welches der beiden den Sand gerade bewegt oder noch Sand abzulegen hat.
fn geraet() -> u32 {
    if zustand.art == GLAETTEN || zustand.art == STOCK { return zustand.art; }
    if zustand.art == KEINER { return u32(zustand.neben.x); }
    return 0u;
}
// Graben, Schuetten und Tritte brauchen die Messung selbst.
fn geraet_misst() -> bool { return zustand.art == KEINER || zustand.art == GLAETTEN || zustand.art == STOCK; }

// --- Fuehren ----------------------------------------------------------------

fn stein_im_weg(xz: vec2f, y: f32) -> bool {
    let p = vec2i(floor((xz - vec2f(direkt.ecke) * 0.001) * 1000.0));
    if any(p < vec2i(0)) || any(p >= vec2i(NK)) { return false; }
    let s = korn[zelle(p) + STEIN];
    return s != 0u && stein_oben(s) > y + 0.015;
}

// Die Spitze folgt fast ohne Verzug. Ein Stein haelt sie auf, bis die Hand sie
// darueber hebt.
fn stock_fuehren() {
    let e = gehalten();
    if art_von(e) != STOCK { zustand.stock_ort.w = 0.0; return; }
    let r = 0.11 * e.ort_radius.w;
    let ziel = e.ort_radius.xz;
    if zustand.stock_ort.w <= 0.0 || distance(ziel, zustand.stock_ort.xz) > 1.2 {
        zustand.stock_ort = vec4f(ziel.x, e.ort_radius.y + 0.04, ziel.y, r);
        zustand.stock_alt = vec4f(zustand.stock_ort.xyz, 0.0);
        zustand.stock_weg = vec4f(0.0, 0.0, e.ort_radius.y, e.ort_radius.y);
        zustand.stock_vor = zustand.stock_ort.xzxz;
        return;
    }
    let alt = zustand.stock_ort.xyz;
    // Nach einem schnellen Zug bleibt die letzte lange Strecke stehen. Auf den
    // Haltepunkt passte nicht alles, was unterwegs anfiel.
    if distance(zustand.stock_alt.xz, alt.xz) > 0.3 * r || length(zustand.stock_weg.xy) < 0.3 {
        zustand.stock_vor = vec4f(zustand.stock_alt.xz, alt.xz);
    }
    let drueckt = zustand.art == STOCK;
    var druck = clamp(zustand.stock_alt.w + select(-0.12, 0.09, drueckt), 0.0, 1.0);
    var p = mix(alt.xz, ziel, 0.5);
    var start = alt.xz;
    if druck > 0.3 {
        for (var k = 1; k <= 12; k++) {
            let q = mix(alt.xz, p, f32(k) / 12.0);
            if !stein_im_weg(q, zustand.stock_weg.z) { continue; }
            if distance(alt.xz, ziel) > 0.16 {
                p = ziel;
                start = ziel;
                druck = 0.0;
            } else {
                p = mix(alt.xz, p, f32(k - 1) / 12.0);
            }
            break;
        }
    }
    zustand.stock_ort = vec4f(p.x, alt.y, p.y, r);
    zustand.stock_alt = vec4f(start.x, alt.y, start.y, druck);
    let v = mix(zustand.stock_weg.xy, (p - start) * 120.0, 0.2);
    // z ist der Boden an der alten Spitze, w der an der neuen.
    zustand.stock_weg = vec4f(v, zustand.stock_weg.w, zustand.stock_weg.w);
}
fn stock_tiefe() -> f32 { return clamp(1.0 * zustand.stock_ort.w, 0.007, 0.030); }

fn brett_fuehren() {
    let e = gehalten();
    if art_von(e) != GLAETTEN { zustand.brett_ort.w = 0.0; return; }
    let lang = clamp(2.14 * e.ort_radius.w, 0.13, 0.5);
    let ziel = e.ort_radius.xz;
    let blick = e.weg_art.xz;
    let vorn = select(vec2f(0.0, -1.0), normalize(blick + vec2f(0.0, 1e-9)), length(blick) > 1e-6);
    // Hat es noch keinen Boden unter sich gemessen, etwa weil das Feld erst nachkommt,
    // faehrt es nicht los. Es schnitte sonst auf geschaetzter Hoehe in den Sand.
    if zustand.brett_ort.w <= 0.0 || zustand.brett_stein.y < -0.5 || distance(ziel, zustand.brett_ort.xz) > 1.5 {
        zustand.brett_ort = vec4f(e.ort_radius.xyz, lang).xyzw;
        zustand.brett_lage = vec4f(vorn, 0.0, 0.0);
        zustand.brett_weg = vec4f(0.0, 0.0, zustand.brett_weg.z, e.ort_radius.y);
        zustand.brett_stein = vec4f(-1e3, -1.0, 0.0, 0.0);
        return;
    }
    let alt = zustand.brett_ort.xz;
    var weg = (ziel - alt) * 0.11;
    weg *= min(1.0, 0.025 / max(length(weg), 1e-6));
    // Ein hoher Stein haelt das Brett, bis man es darueber hebt.
    if zustand.brett_stein.x > zustand.brett_weg.w + 0.045 && zustand.brett_stein.y < 1.5 {
        if distance(ziel, alt) > 0.30 { zustand.brett_stein.y = 1.0; }
        weg = vec2f(0.0);
    }
    // Ohne Druck wartet es, bis die Hand es ueber den Kamm gehoben hat.
    if zustand.brett_stein.y > 2.5 {
        if zustand.art == GLAETTEN { zustand.brett_stein.y = 0.0; } else { weg = vec2f(0.0); }
    }
    // Je Schritt waechst der Weg nur um 1 mm und ein Fuenftel. Kiesel rechnen mit dem
    // Tempo des letzten Schritts und steckten nach einem Ruck im Holz.
    let laenge = length(weg);
    weg *= min(1.0, (length(zustand.brett_weg.xy) / 100.0 + 0.001) / max(laenge, 1e-6));
    zustand.brett_ort = vec4f(alt.x + weg.x, zustand.brett_ort.y, alt.y + weg.y, lang);
    zustand.brett_lage = vec4f(normalize(mix(zustand.brett_lage.xy, vorn, 0.08)), zustand.brett_lage.zw);
    zustand.brett_weg = vec4f(weg * 120.0, zustand.brett_weg.zw);
}

// Laengs und quer zum Brett, in m. Quer zeigt vom Spieler weg.
fn brett_koord(xz: vec2f) -> vec2f {
    let r = xz - zustand.brett_ort.xz;
    let v = zustand.brett_lage.xy;
    return vec2f(-v.y * r.x + v.x * r.y, dot(r, v));
}
fn brett_neigung() -> f32 { return zustand.brett_lage.z + zustand.brett_stein.w; }
fn brett_unten(q: vec2f) -> f32 {
    return zustand.brett_ort.y + brett_neigung() * q.x + zustand.brett_lage.w * q.y;
}
fn brett_bewegt() -> bool { return length(zustand.brett_weg.xy) > 0.02; }
// In welche Querrichtung es gezogen wird.
fn brett_sinn() -> f32 {
    let w = gehalten().ort_radius.xz - zustand.brett_ort.xz;
    return select(1.0, -1.0, dot(w, zustand.brett_lage.xy) < 0.0);
}

fn geraet_nah(mitte: vec2f, halb: f32) -> bool {
    if !geraet_misst() { return false; }
    let s = zustand.stock_ort;
    if s.w > 0.0 || (geraet() == STOCK && werkzeug_an()) {
        let r = max(s.w, 0.004);
        let weit = 5.0 * r + 0.034 + 1.42 * halb;
        if streckenpunkt(mitte, zustand.stock_alt.xz, s.xz).z < weit { return true; }
        if streckenpunkt(mitte, zustand.stock_vor.xy, zustand.stock_vor.zw).z < weit { return true; }
    }
    if zustand.brett_ort.w > 0.0 || (geraet() == GLAETTEN && werkzeug_an()) {
        let q = abs(brett_koord(mitte)) - 1.42 * halb;
        if q.x < max(zustand.brett_ort.w, 0.13) + 0.03 && q.y < VORAUS.y { return true; }
    }
    return false;
}

// --- Druck ------------------------------------------------------------------

// Naechster Punkt der Strecke, dazu der Abstand.
fn streckenpunkt(p: vec2f, a: vec2f, b: vec2f) -> vec3f {
    let t = clamp(dot(p - a, b - a) / max(dot(b - a, b - a), 1e-12), 0.0, 1.0);
    let q = mix(a, b, t);
    return vec3f(q, distance(p, q));
}

// Die Rille reicht von der alten zur neuen Spitze, darum reisst sie auch bei
// schnellen Zuegen nicht in einzelne Loecher auf.
fn stock_druck(xz: vec2f) -> Druck {
    var d = Druck(1e9, false, 0u, 0.0, 1.0);
    let a = zustand.stock_alt.xz;
    let b = zustand.stock_ort.xz;
    let n = streckenpunkt(xz, a, b);
    let feucht = smoothstep(0.08, 0.30, zustand.ebene.w);
    let w = vec2i(floor(xz * 1000.0));
    let laune = f32(koernung(w, 11)) / 512.0;
    let r = max(zustand.stock_ort.w, 0.004) * (1.0 + 0.16 * feucht * (laune - 1.0));
    if n.z < r {
        let t = distance(n.xy, a) / max(distance(a, b), 1e-6);
        let boden = mix(zustand.stock_weg.z, zustand.stock_weg.w, select(t, 1.0, distance(a, b) < 1e-5));
        d.unten = boden - stock_tiefe() * zustand.stock_alt.w * (1.0 - pow(n.z / r, 2.4));
        d.drin = zustand.art == STOCK && zustand.stock_alt.w > 0.0;
        // Unterwegs weicht alles zur Seite. Nach vorn Gebuchtes faende dort erst
        // beim Anhalten Platz und bliebe als Haufen liegen.
        var weg = xz - n.xy;
        let zug = b - a;
        if length(zug) > 0.3 * r {
            let quer = vec2f(-zug.y, zug.x);
            weg = quer * select(-1.0, 1.0, dot(xz - a, quer) > 0.0);
        }
        d.sektor = sektor_von(weg);
        return d;
    }
    // Im Konto liegt, was der vorige Schritt verdraengt hat. Es gehoert neben dessen
    // Strecke, sonst sammelte sich bei schnellen Zuegen alles am Ende.
    let m = streckenpunkt(xz, zustand.stock_vor.xy, zustand.stock_vor.zw);
    if m.z > r && m.z < 5.0 * r {
        // Neben der Rille quillt der Sand auf, vor der Spitze schiebt er sich auf.
        let v = zustand.stock_weg.xy;
        let vorn = max(dot(normalize(xz - zustand.stock_vor.zw + vec2f(1e-7, 0.0)), v / max(length(v), 0.05)), 0.0);
        let weit = (m.z - r) / (1.15 * r);
        d.gewicht = u32(min(2400.0 * exp(-1.3 * weit) * (0.45 + 0.55 * laune) * (1.0 + 0.8 * vorn), 4095.0));
    }
    d.sektor = sektor_von(xz - m.xy);
    return d;
}

// Wie nahe an der neuen Spitze, 0..1. Deren Boden steht erst nach dem Messen fest.
fn stock_anteil(xz: vec2f) -> f32 {
    let a = zustand.stock_alt.xz;
    let l = distance(a, zustand.stock_ort.xz);
    if l < 1e-5 { return 1.0; }
    return distance(streckenpunkt(xz, a, zustand.stock_ort.xz).xy, a) / l;
}

fn brett_druck(xz: vec2f, h: f32) -> Druck {
    var d = Druck(1e9, false, 0u, 0.0, 1.0);
    let q = brett_koord(xz);
    let lang = max(zustand.brett_ort.w, 0.13);
    // Die Faecher liegen der Laenge nach, damit der Sand dort bleibt, wo er anfaellt.
    d.sektor = clamp(q.x / lang * 0.5 + 0.5, 0.0, 1.0) * 14.99;
    let zieht = zustand.art == GLAETTEN && brett_bewegt();
    let quer = abs(q.y);
    if abs(q.x) < lang && quer < BRETT_BREIT {
        // Kerben und Koerner an der Kante ziehen feine Spuren.
        let k = vec2i(i32(floor(q.x * 1000.0)), 7);
        let spur = f32(koernung(k, 5) + koernung(k, 13)) / 1024.0;
        d.unten = brett_unten(q) + 0.00055 * spur * spur;
        if !zieht { d.unten = 1e9; return d; }
        if h > d.unten { d.drin = true; return d; }
        d.platz = d.unten - h;
        d.gewicht = u32(4095.0 * clamp(d.platz / 0.003, 0.0, 1.0));
        return d;
    }
    let laune = f32(koernung(vec2i(floor(xz * 1000.0)), 17)) / 512.0;
    let vor = q.y * brett_sinn() - BRETT_BREIT;
    if abs(q.x) < lang && vor > 0.0 && vor < 0.05 {
        d.gewicht = u32(700.0 * (1.0 - vor / 0.05) * (0.5 + 0.5 * laune));
    } else if abs(q.x) >= lang && abs(q.x) < lang + 0.022 && quer < BRETT_BREIT {
        // Was an den Enden entwischt, bleibt als Randwulst liegen.
        d.gewicht = u32(900.0 * (1.0 - (abs(q.x) - lang) / 0.022) * (0.4 + 0.6 * laune));
    }
    return d;
}

// --- Messen -----------------------------------------------------------------

fn hoechstwert(k: u32, w: u32) { atomicMax(&konten[MESS + k], w); }

// Boden ohne einzelne Koerner und Spitzen: nie hoeher als das Mittel 3 mm daneben.
fn boden_glatt(o: Hier) -> f32 {
    var summe = 0.0;
    for (var k = 0; k < 4; k++) {
        let p = clamp(o.p + array<vec2i, 4>(vec2i(3, 0), vec2i(-3, 0), vec2i(0, 3), vec2i(0, -3))[k], vec2i(0), vec2i(NK - 1));
        let z = zelle(p) + seite_von(kachel(p));
        summe += oberflaeche_m(p, z, (stand[z] >> 22u) & 0x7fu);
    }
    return min(o.h, 0.25 * summe + 0.0005);
}
// Merkt sich je Abschnitt das Hoechste, worauf das Brett liegen koennte: Sand und
// Steine unter ihm und, solange es nur gehalten wird, knapp davor.
fn brettboden_messen(o: Hier, q: vec2f, y: f32) {
    let halb = vec2f(zustand.brett_ort.w, BRETT_BREIT);
    let drin = clamp(q, -halb, halb);
    let aus = q - drin;
    if any(aus != vec2f(0.0)) {
        let hin = brett_koord(gehalten().ort_radius.xz);
        if zustand.art == GLAETTEN || length(aus) > RAND_VORAUS || length(hin) < 0.01 || dot(aus, hin) <= 0.0 { return; }
    }
    // Im Zug raeumt es die Vorderkante gerade erst ab. Mehr als 1 cm nimmt sie nicht auf
    // einmal, sonst ragte ein hoher Kamm oben aus dem Holz.
    let vorn = zustand.art == GLAETTEN && brett_bewegt() && q.y * brett_sinn() > BRETT_BREIT - 0.03;
    // Kiesel traegt es nicht ab und liegt auch nicht auf ihnen, siehe `KIESEL`.
    if zustand.art == GLAETTEN && brett_bewegt() && o.stein != 0u
        && stein_oben(o.stein) < zustand.brett_weg.w + zustand.brett_lage.z * q.x + STEIN_TRAEGT { return; }
    let k = u32(clamp((q.x / (halb.x + RAND_VORAUS) * 0.5 + 0.5) * 32.0, 0.0, 31.0));
    // Ohne die Neigung, die traegt das Brett ohnehin. Laengs ist ein Abschnitt 3 cm breit, bei
    // 3 % Gefaelle zaehlte er an seinem tieferen Rand sonst 1 mm zu hoch. Das Brett ritte
    // dann auf den Kaemmen, statt sie abzutragen.
    let h = boden_glatt(o) - zustand.brett_lage.w * drin.y - brett_neigung() * q.x - select(0.0, 0.010, vorn);
    atomicMax(&konten[BRETTBODEN + k], u32(clamp((h - y + 1.0) * 1e4, 1.0, 40000.0)));
}

fn geraet_messen(o: Hier, brocken: f32) {
    let y = gehalten().ort_radius.y;
    let dh = clamp(o.h - y, -0.15, 0.15);
    if zustand.stock_ort.w > 0.0 {
        let s = zustand.stock_ort;
        let r = distance(o.xz, s.xz);
        if r < s.w + 0.006 { hoechstwert(13u, u32(clamp((o.h - y + 1.0) * 1e4, 1.0, 40000.0))); }
        if o.stein == 0u && r > 2.2 * s.w + 0.004 && r < 2.2 * s.w + 0.024 {
            messwert(0u, 1.0);
            messwert(1u, round(dh * 16000.0));
            messwert(6u, f32(o.s.wasser * 256u / SATT));
        }
    }
    if zustand.brett_ort.w > 0.0 {
        let q = brett_koord(o.xz);
        let lang = zustand.brett_ort.w;
        let bewegt = brett_bewegt();
        let vor = q.y * brett_sinn();
        let quer = abs(q.y);
        brettboden_messen(o, q, y);
        if abs(q.x) > lang { return; }
        if o.stein != 0u {
            // Oben die Hoehe in mm, unten der Ort laengs in 1024 Stufen.
            // Beim Heben schaut es weiter voraus, der vordere Rand liegt tiefer als die Kuppe.
            if vor < BRETT_BREIT + select(0.02, 0.12, zustand.brett_stein.y > 0.5) && vor > -BRETT_BREIT {
                let hoch = u32(clamp((stein_oben(o.stein) - y + 1.0) * 1000.0, 0.0, 4000.0));
                let fund = (hoch << 10u) | u32((q.x / lang * 0.5 + 0.5) * 1023.0);
                hoechstwert(10u, fund);
                // Dasselbe je Haelfte, falls es auf zweien liegt. Sonst nutzt das nur der Eimer.
                hoechstwert(select(14u, 15u, q.x > 0.0), fund);
            }
            return;
        }
        if quer < BRETT_BREIT { messwert(11u, 1.0); messwert(12u, round(dh * 16000.0)); }
        if vor > BRETT_BREIT && vor < VORAUS.x { messwert(7u, round(clamp(o.h - brett_unten(q) - 0.002, 0.0, 0.08) * 10000.0)); }
        if (bewegt && vor > VORAUS.x && vor < VORAUS.y) || (!bewegt && quer < BRETT_BREIT) {
            messwert(0u, 1.0);
            messwert(1u, round(dh * 16000.0));
            messwert(2u, round(dh * q.x * 100000.0));
            messwert(3u, round(dh * q.y * 100000.0));
            messwert(4u, round(q.x * q.x * 100000.0));
            messwert(5u, round(q.y * q.y * 100000.0));
            messwert(8u, round(q.x * 100000.0));
            messwert(9u, round(q.y * 100000.0));
            messwert(6u, f32(o.s.wasser * 256u / SATT));
        }
    }
}

// Boden unter der neuen Spitze. Gilt schon beim Anwenden desselben Schritts.
fn stock_boden() -> f32 {
    let n = gemessen(0u);
    if n < 50.0 { return zustand.stock_weg.w; }
    return gehalten().ort_radius.y + gemessen(1u) / 16000.0 / n;
}

// Hoehe an den Grenzen der Abschnitte des Bretts, jeweils die der hoeheren Seite.
var<private> boden_unter: array<f32, 33>;

// Wie das Brett auf den hoechsten Punkten links und rechts seiner Mitte laege: Hoehe
// der Mitte, kleinste und groesste Neigung laengs. Das ist die tiefste Gerade ueber
// allen Abschnitten.
// `neigt` ist die Neigung laengs, ohne die `brettboden_messen` gemessen hat.
fn brett_auflage(y: f32, halb: f32, neigt: f32) -> vec3f {
    for (var k = 0; k < 33; k++) { boden_unter[k] = -1e3; }
    for (var k = 0; k < 32; k++) {
        let u = atomicLoad(&konten[BRETTBODEN + u32(k)]);
        if u == 0u { continue; }
        let h = y - 1.0 + f32(u) * 1e-4;
        let stufe = neigt * halb / 16.0;
        boden_unter[k] = max(boden_unter[k], h + stufe * f32(k - 16));
        boden_unter[k + 1] = max(boden_unter[k + 1], h + stufe * f32(k - 15));
    }
    var mitte = boden_unter[16];
    for (var i = 0; i < 16; i++) {
        for (var j = 17; j < 33; j++) {
            let l = boden_unter[i];
            let r = boden_unter[j];
            if min(l, r) > -900.0 { mitte = max(mitte, (l * f32(j - 16) + r * f32(16 - i)) / f32(j - i)); }
        }
    }
    var steilste = 0.6;
    var flachste = -0.6;
    for (var k = 0; k < 33; k++) {
        if k == 16 || boden_unter[k] < -900.0 { continue; }
        let a = (boden_unter[k] - mitte) / (f32(k - 16) / 16.0 * halb);
        if k > 16 { flachste = max(flachste, a); } else { steilste = min(steilste, a); }
    }
    return vec3f(mitte, flachste, max(flachste, steilste));
}

// So hoch laege die Mitte des Bretts mit dieser Neigung auf. Erst nach `brett_auflage`.
fn brett_hoechstes(laengs: f32, halb: f32) -> f32 {
    var boden = -1e3;
    for (var k = 0; k < 33; k++) { boden = max(boden, boden_unter[k] - laengs * f32(k - 16) / 16.0 * halb); }
    return boden;
}

// Ein Brett, das niemand zieht, legt sich auf.
fn brett_auflegen(auflage: vec3f, lang: f32, halb: f32) {
    if auflage.x < -900.0 { return; }
    let haelt = zustand.art != GLAETTEN;
    let da = zustand.brett_stein.y > -0.5;
    // Auf einem Kamm in der Mitte ist mehr als eine Neigung moeglich, dann bleibt die
    // alte, soweit sie passt.
    let alt = zustand.brett_lage.z + zustand.brett_stein.w;
    let soll = clamp(alt, auflage.y, auflage.z);
    let laengs = select(soll, alt + clamp((soll - alt) * 0.3, -HUB / lang, HUB / lang), da);
    // Solange es sich noch neigt, liegt es hoeher als am Ende.
    let boden = brett_hoechstes(laengs, halb);
    let ziel = boden + select(0.002, 0.003, haelt);
    var hoch = ziel;
    if da { hoch = brett_steigen(zustand.brett_ort.y + (ziel - zustand.brett_ort.y) * select(1.0, 0.2, ziel < zustand.brett_ort.y)); }
    zustand.brett_lage.z = laengs;
    zustand.brett_ort.y = hoch;
    zustand.brett_weg.w = hoch;
    zustand.brett_stein.w = 0.0;
    zustand.brett_stein.y = 0.0;
    if haelt {
        zustand.brett_stein.x = -1e3;
        zustand.brett_stein.y = select(0.0, 3.0, boden > hoch);
    }
}
// Neue Hoehe auf dem Weg nach `ziel`. Es steigt an wie der Vorschub, sonst schluege
// es durch die Kiesel auf ihm.
fn brett_steigen(ziel: f32) -> f32 {
    let weg = clamp(ziel - zustand.brett_ort.y, -HUB, min(1.2 * zustand.brett_stein.z + 0.001, HUB));
    zustand.brett_stein.z = max(weg, 0.0);
    return zustand.brett_ort.y + weg;
}

// So weit hebt ein Stein, der `frei` ueber die Unterkante ragt. Der Rest bleibt im Holz.
fn stein_hebt(frei: f32) -> f32 {
    return max(frei - KIESEL * (1.0 - smoothstep(KIESEL, STEIN_TRAEGT, frei)), 0.0);
}
// Hoehe eines Funds und sein Ort laengs, beides in m.
fn stein_fund(fund: u32, y: f32, lang: f32) -> vec2f {
    return vec2f(y - 1.0 + f32(fund >> 10u) * 0.001, (f32(fund & 1023u) / 1023.0 * 2.0 - 1.0) * lang);
}

fn geraet_auswerten() {
    let n = gemessen(0u);
    if n > 50.0 { zustand.ebene.w = gemessen(6u) / 256.0 / n; }
    var tempo = 0.0;
    var kraft = 0.0;
    let bindung = smoothstep(0.08, 0.30, zustand.ebene.w);
    if zustand.stock_ort.w > 0.0 {
        zustand.stock_weg.w = stock_boden();
        let druck = zustand.stock_alt.w;
        zustand.stock_ort.y = zustand.stock_weg.w - stock_tiefe() * druck + 0.04 * (1.0 - druck);
        // Ohne Druck geht die Spitze ueber einen schmalen Kamm, nicht hindurch.
        let kamm = atomicLoad(&konten[MESS + 13u]);
        if kamm != 0u {
            let oben = gehalten().ort_radius.y - 1.0 + f32(kamm) * 1e-4 + 0.01;
            zustand.stock_ort.y += max(oben - zustand.stock_ort.y, 0.0) * (1.0 - druck);
        }
        if zustand.art == STOCK {
            tempo = length(zustand.stock_weg.xy);
            // Widerstand der Rille: Querschnitt mal Festigkeit des Sands.
            kraft = stock_tiefe() * zustand.stock_ort.w * 2.0 * druck * mix(8e3, 4e4, bindung);
        }
    }
    if zustand.brett_ort.w > 0.0 {
        let y = gehalten().ort_radius.y;
        let lang = zustand.brett_ort.w;
        let weg = length(zustand.brett_weg.xy) / 120.0;
        let gemessen_bei = brett_neigung();
        let bewegt = brett_bewegt();
        let drueckt = zustand.art == GLAETTEN;
        let unter = gemessen(11u);
        let auf = select(zustand.brett_weg.w, y + gemessen(12u) / 16000.0 / max(unter, 1.0), unter > 50.0);
        let wand = gemessen(7u) * 1e-10 / (2.0 * lang);
        // Nur wer drueckt und zieht, schiebt Sand vor sich her.
        let liegt = !(bewegt && drueckt);
        // Unterwegs lernt es den Boden ueber den Weg, im Stand ueber die Zeit.
        let folgt = select(0.15, 1.0 - exp(-weg / 0.20), bewegt && drueckt);
        if n > 50.0 {
            let hoch = gemessen(1u) / 16000.0 / n;
            let m = vec2f(gemessen(8u), gemessen(9u)) / 100000.0 / n;
            let quer = vec2f(gemessen(2u), gemessen(3u)) / 100000.0 / n - hoch * m;
            let breit = vec2f(gemessen(4u), gemessen(5u)) / 100000.0 / n - m * m;
            let g = clamp(quer / max(breit, vec2f(1e-5)), vec2f(-0.5), vec2f(0.5));
            // Quer ist der Streifen zu schmal, Rippeln taeuschten dort Gefaelle vor.
            let v = zustand.brett_lage.xy * 0.35;
            let mitte = feld_uv(zustand.brett_ort.xz);
            let vor = textureSampleLevel(f_flaeche, f_filter, mitte + v / GEBIET, 0.0).x;
            let hinter = textureSampleLevel(f_flaeche, f_filter, mitte - v / GEBIET, 0.0).x;
            let lage = mix(zustand.brett_lage.zw, vec2f(g.x, clamp((vor - hinter) / 0.7, -0.5, 0.5)), vec2f(select(folgt, 0.0, liegt), 0.15));
            zustand.brett_lage = vec4f(zustand.brett_lage.xy, lage);
            let ziel = y + hoch - dot(lage, m) - DRUCKTIEFE * clamp(1.0 - wand / WANDVOLL, -0.5, 1.0);
            // Es schwebt nicht: Ueber einer Senke sinkt es auf den Sand.
            // Bergauf und bergab geht es mit, der Rest kommt ueber den Weg nach.
            zustand.brett_weg.w += dot(zustand.brett_weg.xy, zustand.brett_lage.xy) / 120.0 * lage.y;
            // Oben auf Buckeln angesetzt, drueckt die Hand es auf wenigen cm Weg hinein.
            let ueber = max(zustand.brett_weg.w - ziel - 0.002, 0.0);
            let sinkt = select(0.0, min(ueber, 0.3 * weg), bewegt && drueckt);
            zustand.brett_weg.w = min(mix(zustand.brett_weg.w - sinkt, ziel, folgt), auf + 0.010);
        }
        // Ueber einen flachen Stein steigt das eine Ende, das andere bleibt unten.
        let fund = atomicLoad(&konten[MESS + 10u]);
        var hub = 0.0;
        var kipp = 0.0;
        zustand.brett_stein.x = -1e3;
        if fund != 0u {
            let stein = stein_fund(fund, y, lang);
            let oben = stein.x;
            let s = stein.y;
            zustand.brett_stein.x = oben;
            let frei = oben - (zustand.brett_weg.w + zustand.brett_lage.z * s);
            let hebt = stein_hebt(frei);
            if drueckt && zustand.brett_stein.y > 0.5 {
                let kante = zustand.brett_ort.y + (zustand.brett_lage.z + zustand.brett_stein.w) * s;
                zustand.brett_stein.y = select(1.0, 2.0, kante > oben - 0.004 - max(frei - hebt, 0.0));
            }
            if frei > 0.0 && (frei < 0.05 || zustand.brett_stein.y > 0.5) {
                hub = hebt * lang / (abs(s) + lang);
                kipp = hebt / (abs(s) + lang) * sign(s);
                // Liegt unter dem anderen Ende auch einer, tragen beide.
                let anderer = atomicLoad(&konten[MESS + select(14u, 15u, s < 0.0)]);
                if anderer != 0u {
                    let b = stein_fund(anderer, y, lang);
                    let fehlt = stein_hebt(b.x - zustand.brett_weg.w - zustand.brett_lage.z * b.y) - hub - kipp * b.y;
                    let mehr = max(fehlt, 0.0) / max(abs(b.y - s), 0.05) * sign(b.y - s);
                    kipp += mehr;
                    hub -= mehr * s;
                }
            }
        } else if zustand.brett_stein.y > 0.0 {
            zustand.brett_stein.y = 0.0;
        }
        let auflage = brett_auflage(y, lang + RAND_VORAUS, gemessen_bei);
        if liegt && !(drueckt && zustand.brett_stein.y > 0.5) {
            brett_auflegen(auflage, lang, lang + RAND_VORAUS);
        } else {
            let vorher = clamp(zustand.brett_ort.y - zustand.brett_weg.w, 0.0, 0.3);
            // Einen Kamm unter sich traegt es in Schichten ab, statt hineinzusinken.
            let schicht = min(zustand.brett_ort.y, brett_hoechstes(brett_neigung(), lang + RAND_VORAUS) - 0.002);
            zustand.brett_ort.y = brett_steigen(max(zustand.brett_weg.w + mix(vorher, hub, 0.2), schicht));
            zustand.brett_stein.w += clamp((kipp - zustand.brett_stein.w) * 0.2, -HUB / lang, HUB / lang);
        }
        // Holz saugt schnell und trocknet langsam.
        let nass = smoothstep(0.15, 0.7, zustand.ebene.w);
        zustand.brett_weg.z += (nass - zustand.brett_weg.z) * select(0.0002, 0.006, nass > zustand.brett_weg.z);
        if drueckt {
            tempo = length(zustand.brett_weg.xy);
            kraft = 8.0 + wand * 2.0 * lang * SANDDICHTE * 9.81 * 0.6;
        }
    }
    gezogen_melden(tempo, kraft);
}

fn gezogen_melden(tempo: f32, kraft: f32) {
    atomicStore(&konten[KLANG + 324u], u32(tempo * 1000.0));
    atomicStore(&konten[KLANG + 325u], u32(kraft * 100.0));
    atomicStore(&konten[KLANG + 326u], select(0u, u32(clamp(zustand.ebene.w, 0.0, 1.0) * 1000.0), kraft > 0.0));
}
