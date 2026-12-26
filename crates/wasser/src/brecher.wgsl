// Wellenfronten verfolgen.
//
// Jede Spalte (0,256 m entlang des Ufers) fuehrt bis zu acht Fronten, jede auf
// einem festen Platz. Benachbarte Spalten derselben Welle benutzen denselben
// Platz, dadurch laesst sich jeder Kennwert entlang des Kamms glaetten. Wo die
// Kette abreisst, an Steinen oder am Ende eines Kamms, laeuft die Staerke ueber
// dreieinhalb Meter auf null aus.

@group(0) @binding(0) var wasser: texture_2d<f32>;
// Zeile k: Lage z, Staerke, Phase, Hoehe. Zeile k + 8: Fuss, Tempo, Wurf, Alter
// in s, 0 ohne Front.
@group(0) @binding(1) var alt: texture_2d<f32>;
@group(0) @binding(2) var neu: texture_storage_2d<rgba32float, write>;
@group(0) @binding(3) var hindernis: texture_2d<f32>;
// x Saat, yz Mitte des Felds in m. Die Lage z der Fronten zaehlt in der Welt.
var<immediate> saat: vec4u;
fn feld_mitte() -> vec2f { return bitcast<vec2f>(saat.yz); }

const N = 1024;
const SPALTEN = 256;
const PLAETZE = 8;
const DX = WASSER_ZELLE;
const BREIT = 4.0 * WASSER_ZELLE;
const DT = 1.0 / 60.0;
// Zunahme der Staerke je Spalte vom Ende eines Kamms her.
const AUSLAUF = 0.07;
// Um so viel Phase hinkt eine Spalte ihrer Nachbarin hoechstens nach. Bei 0,5 m
// Hoehe laeuft der Bruch damit rund 5 m/s den Kamm entlang.
const SCHWANKUNG = 0.16;
const NACHLAUF = 0.13;
// Hoechster Versatz zweier Nachbarspalten derselben Welle in m. Zwei Wellen
// halten mindestens 1 m Abstand. Knickt ein Kamm, springt er bis 0,7 m, und eine
// kuerzere Bindung schnitte ihn dort durch.
const BINDUNG = 0.80;

var<workgroup> spiegel: array<f32, 1024>;
// Tempo in z und Boden, je 16 Bit.
var<workgroup> rest: array<u32, 1024>;
var<workgroup> steil: array<f32, 1024>;
var<workgroup> wahl: atomic<u32>;
var<workgroup> plaetze: array<vec2f, 8>;

fn wuerfeln(p: vec2i) -> f32 {
    var x = vec3u(bitcast<vec2u>(p), 77u) * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z;
    return f32(x.x >> 8u) / 16777216.0;
}
fn rauschen(p: vec2f) -> f32 {
    let i = vec2i(floor(p));
    let f = p - floor(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(wuerfeln(i), wuerfeln(i + vec2i(1, 0)), u.x),
        mix(wuerfeln(i + vec2i(0, 1)), wuerfeln(i + vec2i(1, 1)), u.x), u.y) * 2.0 - 1.0;
}

struct Stand { a: vec4f, b: vec4f }
// Die Seitenwaende des Loesers spiegeln.
fn spiegeln(c: i32) -> i32 { return select(select(c, -1 - c, c < 0), 2 * SPALTEN - 1 - c, c >= SPALTEN); }
fn lesen(c: i32, k: i32) -> Stand {
    let s = spiegeln(c);
    return Stand(textureLoad(alt, vec2i(s, k), 0), textureLoad(alt, vec2i(s, k + PLAETZE), 0));
}
// Platz der naechsten Front in Spalte c, -1 ohne Fund innerhalb von BINDUNG.
fn naechste(c: i32, z: f32) -> i32 {
    var best = -1;
    var nah = BINDUNG;
    for (var j = 0; j < PLAETZE; j++) {
        let s = spiegeln(c);
        if textureLoad(alt, vec2i(s, j + PLAETZE), 0).w <= 0.0 { continue; }
        let d = abs(textureLoad(alt, vec2i(s, j), 0).x - z);
        if d <= nah { best = j; nah = d; }
    }
    return best;
}
// Platz derselben Welle in der Nachbarspalte `nach`, gleich auf welchem Platz.
// Beide muessen einander am naechsten liegen. Nur so sehen beide Seiten
// dieselbe Kette, und die Flaeche schliesst an.
fn verbunden(von: i32, k: i32, nach: i32) -> i32 {
    let z = lesen(von, k).a.x;
    let j = naechste(nach, z);
    if j < 0 || naechste(von, lesen(nach, j).a.x) != k { return -1; }
    return j;
}
// Das Feld fuer ausserhalb hat halb so viele Zellen. Dazwischen wird entlang z
// gemittelt, sonst staende jede Front als Treppe da.
fn wasser_bei(p: vec2i) -> vec4f {
    if !FERN { return textureLoad(wasser, p, 0); }
    let z = clamp((f32(p.y) + 0.5) * 0.5 - 0.5, 0.0, f32(N / 2 - 1));
    let q = vec2i(p.x / 2, i32(z));
    return mix(textureLoad(wasser, q, 0), textureLoad(wasser, min(q + vec2i(0, 1), vec2i(N / 2 - 1)), 0), fract(z));
}
fn zelle(z: f32) -> i32 { return clamp(i32(floor((z - feld_mitte().y + 0.5 * GEBIET) / DX)), 0, N - 1); }

// Steilste Stelle um `z`. x genaue Lage, y Steilheit, -1 ohne Fund.
fn suchen(z: f32, weite: f32) -> vec2f {
    let m = zelle(z);
    let w = i32(weite / DX);
    var best = -1.0;
    var ort = m;
    for (var j = max(m - w, 8); j <= min(m + w, N - 12); j++) {
        let wert = steil[j] - 0.35 * abs(f32(j - m)) * DX;
        if steil[j] > 0.0 && wert > best { best = wert; ort = j; }
    }
    if best < 0.0 { return vec2f(z, -1.0); }
    let a = steil[ort - 1];
    let b = steil[ort];
    let c = steil[ort + 1];
    let genau = clamp(0.5 * (a - c) / min(a - 2.0 * b + c, -1e-4), -0.5, 0.5);
    return vec2f((f32(ort) + 0.5 + genau) * DX - 0.5 * GEBIET + feld_mitte().y, b);
}

// Welche Nachbarspalte die Front auf Platz k fortsetzt, 0 ohne.
fn nachbar(c: i32, k: i32) -> i32 {
    let l = lesen(c - 1, k);
    let r = lesen(c + 1, k);
    if l.b.w > 0.0 && (r.b.w <= 0.0 || l.a.y >= r.a.y) { return -1; }
    return select(0, 1, r.b.w > 0.0);
}
// Der niedrigste Platz, der die Front auf Platz j bei z uebernimmt. Dadurch
// einigen sich zusammengewachsene Stuecke einer Welle auf denselben Platz.
fn nehmer(c: i32, j: i32, z: f32) -> i32 {
    for (var k = 0; k < j; k++) {
        let s = lesen(c, k);
        if s.b.w > 0.0 {
            if abs(s.a.x - z) < 0.8 { return k; }
            continue;
        }
        let n = nachbar(c, k);
        if n != 0 && abs(lesen(c + n, k).a.x - z) < BINDUNG { return k; }
    }
    return j;
}

@compute @workgroup_size(64)
fn verfolgen(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) nr: u32) {
    let c = i32(g.x);
    for (var j = i32(nr); j < N; j += 64) {
        var s = 0.0;
        var u = 0.0;
        var stein = false;
        var tief = 9.0;
        var hoch = -9.0;
        for (var x = 0; x < 4; x++) {
            let w = wasser_bei(vec2i(c * 4 + x, j));
            s += 0.25 * (w.x + w.w);
            u += 0.25 * w.z / max(w.x, 0.02);
            tief = min(tief, w.w);
            hoch = max(hoch, w.w);
            // Ueber tief ueberspuelten Steinen laeuft die Welle weiter.
            stein = stein || !FERN && w.x < 0.3 && textureLoad(hindernis, vec2i(c * 8 + 2 * x, j * 2), 0).x > w.w - 0.05;
        }
        spiegel[j] = s;
        rest[j] = pack2x16float(vec2f(clamp(u, -9.0, 9.0), select(tief, 50.0, stein || hoch - tief > 0.10)));
    }
    if nr == 0u { atomicStore(&wahl, 0u); }
    workgroupBarrier();
    for (var j = i32(nr); j < N; j += 64) {
        var wert = -1.0;
        if j >= 8 && j < N - 12 {
            let hinten = spiegel[j - 1] + spiegel[j - 2] + spiegel[j - 3];
            let vorn = spiegel[j + 1] + spiegel[j + 2] + spiegel[j + 3];
            wert = (hinten - vorn) / (3.0 * 4.0 * DX);
            let a = unpack2x16float(rest[j - 5]).y;
            let b = unpack2x16float(rest[j]).y;
            let d = unpack2x16float(rest[j + 5]).y;
            if max(max(a, b), d) > 40.0 || abs(a - d) > 0.22 { wert = -1.0; }
            if unpack2x16float(rest[j - 1]).x < -0.4 { wert = -1.0; }
        }
        steil[j] = wert;
    }
    workgroupBarrier();

    if nr < 8u {
        let k = i32(nr);
        let hier = lesen(c, k);
        var a = hier.a;
        var b = hier.b;
        var lebt = b.w > 0.0;
        var verloren = false;
        var nachbarseite = 0;
        let nachbarplatz = k;
        if lebt {
            if nehmer(c, k, a.x) != k { lebt = false; }
            // Holt eine Welle die andere ein, bleibt die staerkere.
            for (var j = k + 1; lebt && j < PLAETZE; j++) {
                let s = lesen(c, j);
                if s.b.w > 0.0 && s.a.y > a.y && abs(s.a.x - hier.a.x) < 0.8 && nehmer(c, j, s.a.x) == k {
                    a = s.a;
                    b = s.b;
                }
            }
        } else {
            let n = nachbar(c, k);
            if n != 0 {
                nachbarseite = n;
                let vorbild = lesen(c + n, k);
                // Dieselbe Welle steht in dieser Spalte schon auf hoeherem Platz.
                for (var j = k + 1; j < PLAETZE; j++) {
                    let s = lesen(c, j);
                    if s.b.w > 0.0 && abs(s.a.x - vorbild.a.x) < BINDUNG && nehmer(c, j, s.a.x) == k {
                        a = s.a;
                        b = s.b;
                        lebt = true;
                        break;
                    }
                }
                if !lebt {
                    var frei = true;
                    for (var j = 0; j < PLAETZE; j++) {
                        let s = lesen(c, j);
                        if s.b.w > 0.0 && abs(s.a.x - vorbild.a.x) < 1.0 { frei = false; }
                    }
                    let fund = suchen(vorbild.a.x, 0.3);
                    a = vec4f(vorbild.a.x, 0.0, vorbild.a.zw);
                    if frei && fund.y > 0.10 {
                        a.x = fund.x;
                        b = vorbild.b;
                        lebt = true;
                    }
                }
            }
        }
        if lebt {
            let erwartet = a.x + b.y * DT;
            var fund = suchen(erwartet, 0.45);
            // Haengt sie an einer schwachen Stelle neben der wirklichen Stufe,
            // wandert sie hinueber. Sonst staende die Stufe nackt als Glaswand da
            // und die Walze einen Meter dahinter.
            let weiter = suchen(erwartet, 1.15);
            if weiter.y > 0.30 && weiter.y > 1.6 * fund.y + 0.05 {
                var fremd = false;
                for (var j = 0; j < PLAETZE; j++) {
                    let q = lesen(c, j);
                    fremd = fremd || j != k && q.b.w > 0.0 && abs(q.a.x - weiter.x) < abs(a.x - weiter.x);
                }
                if !fremd { fund = vec2f(erwartet + clamp(weiter.x - erwartet, -0.2, 0.2), weiter.y); }
            }
            var ziel = 0.0;
            if fund.y > 0.05 {
                let fehler = fund.x - erwartet;
                a.x = erwartet + 0.4 * fehler;
                b.y = clamp(b.y + 2.5 * fehler, 0.1, 5.0);
                // Kamm dahinter und Tal davor.
                let m = zelle(a.x);
                // Gemittelt, denn am Sprung schwingt der Spiegel einer Zelle ueber.
                var oben = spiegel[m];
                for (var j = 2; j <= 26 && m - j >= 1; j++) {
                    if unpack2x16float(rest[m - j]).y > 40.0 { break; }
                    oben = max(oben, (spiegel[m - j - 1] + spiegel[m - j] + spiegel[m - j + 1]) / 3.0);
                }
                var fuss = 0.0;
                for (var j = 5; j <= 8; j++) {
                    let q = min(m + j, N - 1);
                    // Ein Stein vor der Welle ist kein Wasserstand.
                    fuss += 0.25 * select(spiegel[q], spiegel[m] - 0.5 * a.w, unpack2x16float(rest[q]).y > 40.0);
                }
                let hoehe = max(oben - fuss, 0.0);
                let neu_hier = b.w < 0.05;
                a.w = select(mix(a.w, hoehe, 0.25), hoehe, neu_hier);
                b.x = select(mix(b.x, fuss, 0.30), fuss, neu_hier);
                // Kein Kamm bricht auf ganzer Laenge zugleich. Vor dem Bruch
                // schwankt deshalb die noetige Steilheit ueber viele Meter.
                let reif = SCHWANKUNG * rauschen(vec2f((f32(c) * BREIT + feld_mitte().x) * 0.085, a.x * 0.06 + f32(saat.x) / 120.0 * 0.11))
                    * (1.0 - smoothstep(0.1, 0.4, a.z));
                ziel = smoothstep(0.26 + reif, 0.42 + reif, fund.y) * smoothstep(0.07, 0.17, a.w);
            } else {
                a.x = erwartet;
                verloren = true;
                // Am Fels steigt das Wasser vor ihr, der alte Fuss laege darunter.
                b.x = max(b.x, mix(b.x, spiegel[zelle(a.x)] - 0.5 * a.w, 0.3));
            }
            // Was am Stein steht, statt zu laufen, ist keine Brandung.
            ziel *= smoothstep(0.25, 0.7, b.y);
            // An den Raendern des Gebiets endet jede Front.
            let innen = a.x - feld_mitte().y;
            if innen > 0.5 * GEBIET - 1.5 || innen < 2.0 - 0.5 * GEBIET { ziel = 0.0; }

            // Ausgleich mit den Nachbarn derselben Welle.
            var hoechst = 1.0;
            var summe = vec4f(0.0);
            var summe_b = vec3f(0.0);
            var zahl = 0.0;
            var vorlauf = 0.0;
            var getragen = 1.0;
            for (var s = -1; s <= 1; s += 2) {
                // Neu hinzugekommen: Das Vorbild steht nebenan.
                var j = nachbarplatz;
                if hier.b.w > 0.0 { j = verbunden(c, k, c + s); } else if s != nachbarseite { j = -1; }
                let q = lesen(c + s, max(j, 0));
                if j < 0 {
                    hoechst = 0.0;
                    continue;
                }
                hoechst = min(hoechst, q.a.y + AUSLAUF);
                getragen = min(getragen, q.a.y);
                summe += vec4f(q.a.x + q.b.y * DT, q.a.yzw);
                summe_b += q.b.xyz;
                zahl += 1.0;
                if q.a.y > 0.03 { vorlauf = max(vorlauf, q.a.z); }
            }
            if zahl == 2.0 { a.x = mix(a.x, 0.5 * summe.x, 0.22); }
            if zahl > 0.0 {
                a.w = mix(a.w, summe.w / zahl, 0.15);
                b = vec4f(mix(b.xyz, summe_b / zahl, vec3f(0.12, 0.10, 0.10)), b.w);
            }
            // Ohne Wassersprung darunter, etwa hinter einem Fels, faellt sie sofort
            // zusammen.
            // Laeuft sie beidseits kraeftig weiter, traegt sie auch hier. Sonst klaffte
            // in der Walze ein Schnitt, sobald einer Spalte kurz der Sprung fehlt.
            if zahl == 2.0 { ziel = max(ziel, 0.92 * getragen * smoothstep(0.15, 0.4, getragen)); }
            // Reisst die Kette, laeuft das Ende erst nach und nach aus. Meist ist
            // sie nach wenigen Schritten wieder ganz.
            hoechst = max(hoechst, a.y - 2.5 * DT);
            a.y += DT * select(select(3.0, 6.0, verloren), 5.0, ziel > a.y) * (ziel - a.y);
            a.y = clamp(min(a.y, hoechst), 0.0, 1.0);
            let x = f32(c) * BREIT + feld_mitte().x;
            if a.y < 0.05 {
                a.z = max(vorlauf - NACHLAUF, 0.0);
                // Wie weit die Lippe fliegt: mal Sturzbrecher, mal nur Schwall.
                let art = rauschen(vec2f(x * 0.21, f32(saat.x) / 120.0 * 0.23 + a.x * 0.10));
                b.z = mix(b.z, smoothstep(-0.55, 0.25, art), 0.1);
            } else {
                // Fallzeit aus der Hoehe. An einem 2 m hohen Sturzbrecher gemessen:
                // 0,6 bis 0,8 s, also kaum mehr als der freie Fall.
                // Nicht vom Platz abhaengig, der wechselt entlang desselben Kamms.
                let eile = 1.0 + 0.35 * rauschen(vec2f(x * 0.33, a.x * 0.10 + 3.0));
                a.z += smoothstep(0.1, 0.4, a.y) * DT * eile / (1.25 * sqrt(2.0 * max(a.w, 0.08) / 9.81));
                // Der Bruch greift auf die Nachbarn ueber und laeuft so den Kamm
                // entlang.
                a.z = max(a.z, vorlauf - NACHLAUF);
                a.z = min(a.z, 20.0);
            }
            b.w = min(b.w + DT, 1000.0);
            if verloren && a.y < 0.02 || a.x - feld_mitte().y > 0.5 * GEBIET - 0.5 || a.x - feld_mitte().y < 1.0 - 0.5 * GEBIET { lebt = false; }
        }
        if !lebt { a.y = 0.0; b.w = 0.0; }
        plaetze[k] = vec2f(a.x, b.w);
        textureStore(neu, vec2i(c, k), a);
        textureStore(neu, vec2i(c, k + PLAETZE), b);
    }
    workgroupBarrier();

    // Neue Fronten: steile Stellen, die noch keinem Platz gehoeren.
    var wert = 0.0;
    var ort = 0;
    for (var j = max(i32(nr) * 16, 24); j < min(i32(nr) * 16 + 16, N - 24); j++) {
        let s = steil[j];
        if s < 0.12 || s <= wert { continue; }
        let z = (f32(j) + 0.5) * DX - 0.5 * GEBIET + feld_mitte().y;
        var frei = true;
        for (var i = 1; i <= 6; i++) { frei = frei && s >= steil[j - i] && s >= steil[j + i]; }
        for (var k = 0; k < PLAETZE; k++) {
            if plaetze[k].y > 0.0 && abs(plaetze[k].x - z) < 1.2 { frei = false; }
        }
        if frei { wert = s; ort = j; }
    }
    if wert > 0.0 { atomicMax(&wahl, (u32(min(wert, 4.0) * 1000.0) << 10u) | u32(ort)); }
    workgroupBarrier();
    let w = atomicLoad(&wahl);
    if nr != 0u || w == 0u { return; }
    let j = i32(w & 1023u);
    let z = (f32(j) + 0.5) * DX - 0.5 * GEBIET + feld_mitte().y;
    for (var k = 0; k < PLAETZE; k++) {
        if plaetze[k].y > 0.0 { continue; }
        // Der Platz darf nebenan keiner anderen Welle gehoeren.
        var passt = true;
        for (var s = -3; s <= 3; s++) {
            let q = lesen(c + s, k);
            if q.b.w > 0.0 && abs(q.a.x - z) > 0.12 * abs(f32(s)) + 0.1 { passt = false; }
        }
        if !passt { continue; }
        let tief = max(spiegel[j] - unpack2x16float(rest[j]).y, 0.05);
        textureStore(neu, vec2i(c, k), vec4f(z, 0.0, 0.0, 0.1));
        textureStore(neu, vec2i(c, k + PLAETZE), vec4f(spiegel[j + 6], sqrt(9.81 * tief), 0.5, 0.5 * DT));
        return;
    }
}

// Wie `verbunden`, aber nur, wenn beide auch zusammen eine Form ergeben. Waechst eine
// frische Welle an eine alte Walze heran oder kreuzen sich zwei Zuege, springt der
// Querschnitt innerhalb einer Spalte, und die Flaeche risse. Dort enden beide.
fn schliesst_an(von: i32, k: i32, nach: i32) -> i32 {
    let j = verbunden(von, k, nach);
    if j < 0 { return -1; }
    let hier = lesen(von, k);
    let dort = lesen(nach, j);
    let a = hier.a;
    let b = dort.a;
    // Entlang eines Kamms unterscheiden sich Nachbarn um NACHLAUF. Ab Phase 4 aendert
    // sich die Form kaum noch.
    if abs(min(a.z, 4.0) - min(b.z, 4.0)) > 0.6 || abs(a.x - b.x) > 0.45 { return -1; }
    // Hoehe und Fuss.
    if abs(a.w - b.w) + abs(hier.b.x - dort.b.x) > 0.45 { return -1; }
    return j;
}

// Kubisch zwischen den Spalten geglaettet, je 6 cm ein Wert. `alt` ist hier der
// eben gerechnete Stand, `neu` das feine Feld.
@compute @workgroup_size(64) fn glaetten(@builtin(global_invocation_id) i: vec3u) {
    let k = i32(i.y);
    let x = (f32(i.x) + 0.5) / 4.0 - 0.5;
    let c = i32(floor(x));
    let f = x - floor(x);
    // Von der naeheren mittleren Spalte aus die Kette in beide Richtungen
    // verfolgen. Jenseits ihres Endes zaehlt der letzte Wert ohne Staerke. Steht
    // die Welle nebenan auf einem anderen Platz, rechnet dieser mit denselben
    // vier Stellen, und beide schliessen aneinander an.
    var a: array<vec4f, 4>;
    var b: array<vec4f, 4>;
    let m = select(2, 1, f < 0.5);
    let ziel = vec2i(i.xy);
    if k == PLAETZE {
        // Letzte Zeile: je Platz ein Bit, ob hier oder nebenan eine Front steht.
        // Damit kostet offenes Wasser nur einen Zugriff.
        var bits = 0u;
        for (var q = 0; q < PLAETZE; q++) {
            for (var s = -1; s <= 2; s++) {
                let v = lesen(c + s, q);
                if v.b.w > 0.0 && v.a.y > 0.0 { bits |= 1u << u32(q); }
            }
        }
        textureStore(neu, vec2i(ziel.x, 2 * PLAETZE), vec4f(f32(bits), 0.0, 0.0, 0.0));
        return;
    }
    let mitte = lesen(c + m - 1, k);
    if mitte.b.w <= 0.0 {
        textureStore(neu, ziel, vec4f(mitte.a.x, 0.0, mitte.a.zw));
        textureStore(neu, ziel + vec2i(0, PLAETZE), vec4f(0.0));
        return;
    }
    a[m] = mitte.a;
    b[m] = mitte.b;
    for (var seite = -1; seite <= 1; seite += 2) {
        var platz = k;
        for (var s = m + seite; s >= 0 && s < 4; s += seite) {
            if platz >= 0 { platz = schliesst_an(c + s - 1 - seite, platz, c + s - 1); }
            if platz >= 0 {
                let q = lesen(c + s - 1, platz);
                a[s] = q.a;
                b[s] = q.b;
            } else {
                a[s] = vec4f(a[s - seite].x, 0.0, a[s - seite].zw);
                b[s] = b[s - seite];
            }
        }
    }
    let g = 1.0 - f;
    let w = vec4f(g * g * g, 4.0 - 6.0 * f * f + 3.0 * f * f * f, 4.0 - 6.0 * g * g + 3.0 * g * g * g, f * f * f) / 6.0;
    var A = vec4f(0.0);
    var B = vec4f(0.0);
    for (var s = 0; s < 4; s++) {
        A += w[s] * a[s];
        B += w[s] * b[s];
    }
    var steigung = 0.0;
    if A.y > 0.002 {
        // Von jedem Ende der Kette steigt die Staerke hoechstens mit AUSLAUF je
        // Spalte. Verschwindet eine Front ploetzlich, reisst die Flaeche nicht.
        // Die Laufrichtung kommt aus einer Ausgleichsgeraden. Knickte sie
        // entlang des Kamms, klappte der seitliche Versatz die Flaeche um.
        var gewicht = vec3f(0.0);
        var lage = vec2f(0.0);
        for (var seite = -1; seite <= 1; seite += 2) {
            var platz = k;
            for (var i = 0; i <= 9; i++) {
                let hier = c + m - 1 + seite * i;
                if i > 0 { platz = schliesst_an(hier - seite, platz, hier); }
                // Die mittlere Spalte zaehlt nur einmal.
                if i == 0 && seite > 0 { continue; }
                let d = f32(m - 1 + seite * i) - f;
                if platz < 0 {
                    A.y = min(A.y, max(AUSLAUF * (abs(d) - 1.0), 0.0));
                    break;
                }
                let q = lesen(hier, platz);
                let z = q.a.x;
                A.y = min(A.y, q.a.y + AUSLAUF * abs(d));
                let v = exp(-0.05 * d * d);
                gewicht += v * vec3f(1.0, d, d * d);
                lage += v * (z - mitte.a.x) * vec2f(1.0, d);
            }
        }
        let nenner = gewicht.x * gewicht.z - gewicht.y * gewicht.y;
        if nenner > 1.0 { steigung = (gewicht.x * lage.y - gewicht.y * lage.x) / nenner / BREIT; }
    }
    textureStore(neu, ziel, A);
    textureStore(neu, ziel + vec2i(0, PLAETZE), vec4f(B.x, clamp(steigung, -1.0, 1.0), B.z, B.y));
}
