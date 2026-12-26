// Rutschen und Haftung je Kachel. Die Regel rechnet in ganzen Zahlen
// und steht gleich in regeln.rs.

const B = 24;
const RAND = 4;
const WAND = 0xffffffffu;

var<workgroup> w_hoch: array<array<i32, 576>, 2>;
// Untergrund weniger Setzung: Hoehe minus dies ist die Kornmenge.
var<workgroup> w_fest: array<i32, 576>;
var<workgroup> w_stand: array<u32, 576>;
// Haftung und Reibung je Zelle, mit den Unterschieden zwischen den Schollen.
var<workgroup> w_haft: array<i32, 576>;
var<workgroup> w_reib: array<i32, 576>;
var<workgroup> w_nass: array<i32, 256>;
var<workgroup> w_bewegt: array<u32, 256>;
var<workgroup> w_ecken: array<i32, 9>;
var<workgroup> w_seiten: array<u32, 9>;
// Boden der 3 x 3 Kacheln. Jede Zelle rechnet mit dem ihrer eigenen Kachel, sonst
// kaemen beide Seiten einer Kante auf verschiedene Fluesse.
var<workgroup> w_boden: array<Boden, 9>;
var<workgroup> w_regt: atomic<u32>;
// Umsatz der Kachel fuer den Klang, in 64 nm mm2 mm.
var<workgroup> w_umsatz: atomic<u32>;
var<workgroup> w_fertig: u32;

// Boden je Kachel: Anteil Erde und wie viel davon lose geschuettet ist, je 0..256,
// dazu der Humus darin.
// Unter Laub trocknet er langsamer als nackt. `nass`: Regen in der obersten Lage, 0..256.
struct Boden { erde: i32, lose: i32, humus: i32, nass: i32 }
const SAND = Boden(0, 0, 0, 0);
fn boden_bei(xz: vec2f) -> Boden {
    let e = textureSampleLevel(f_erde, f_filter, feld_uv(xz), 0.0);
    if e.x < 0.002 { return SAND; }
    let c = feld_platz(xz, 2048u);
    let m = misch_lesen(misch[c.y * 2048 + c.x]);
    let lose = smoothstep(0.004, 0.03, m.dick);
    let humus = mix(e.y * exp(-m.tief / humus_dick(e.y)), m.humus, lose);
    let regen = unpack2x16unorm(direkt.erdnass);
    // Umgegrabenes liegt ohne Laub da.
    let ab = mix(regen.x, regen.y, e.w * (1.0 - max(lose, smoothstep(0.01, 0.03, m.tief) * f32(m.gestochen))));
    let nass = select(0.0, mix(e.z, 1.0, ab), ab > 0.0);
    return Boden(i32(e.x * 256.0), i32(lose * 256.0), i32(humus * 256.0), i32(nass * 256.0));
}
fn misch_i(a: i32, b: i32, t: i32) -> i32 { return a + ((b - a) >> 8u) * t; }
// Wandhoehe in nm, die Erde frei haelt. Aus c = 8 kPa fuer Humus und 15 kPa fuer
// Erde (gelaende::boden) folgten feucht ueber 3 m. Weiter als 1,5 m reichen die
// Hoehenunterschiede mit Vorzeichen nicht sicher. Einmal umgegraben ist das
// Gefuege zerstoert, Haftung bleibt nur durch Feuchte und Festtreten.
fn haftung_erde(u: u32, b: Boden) -> i32 {
    let s = clamp(saettigung(u), b.nass, 256);
    var fest = 1500000000;
    if s < 40 { fest = 700000000 + 20000000 * s; }
    if s > 190 { fest -= 15000000 * (s - 190); }
    var lose = 0;
    if s >= 16 { lose = 180000000; }
    if s >= 16 && s < 48 { lose = 5625000 * (s - 16); }
    if s > 200 { lose -= 2500000 * (s - 200); }
    lose += lose / 64 * i32((u >> 22u) & 0x7fu);
    // Trockener Humus rieselt, trockene Erde broeckelt noch.
    lose = max(lose, 12000 * (256 - b.humus));
    // Kruemel an der Wand schwaechen nur Geschuettetes, das Gefuege dahinter haelt.
    lose = lose / 4 * (4 - i32(u >> 29u));
    return misch_i(fest, lose, b.lose);
}
fn reibung_erde(u: u32, b: Boden) -> i32 {
    let s = clamp(saettigung(u), b.nass, 256);
    // Tangens von 42 Grad trocken und 34 Grad nass, geschuettet 36 Grad.
    return misch_i(900000 - 880 * s, 727000, b.lose) - i32(u >> 29u) * 16400;
}
fn halt_von(u: u32, b: Boden) -> i32 {
    if b.erde == 0 { return haftung(u); }
    if (u >> 29u) >= 4u { return 0; }
    return misch_i(haftung(u), haftung_erde(u, b), b.erde);
}
fn winkel_von(u: u32, b: Boden) -> i32 {
    if b.erde == 0 { return reibung(u); }
    return misch_i(reibung(u), reibung_erde(u, b), b.erde);
}

fn saettigung(u: u32) -> i32 { return i32(((u & 0x1fffu) * 256u) / SATT); }

// Haftung als Hoehe einer Wand in nm, die feuchter Sand frei haelt.
fn haftung(u: u32) -> i32 {
    let mobil = u >> 29u;
    if mobil >= 4u { return 0; }
    let s = saettigung(u);
    var f = 0;
    if s >= 230 || s < 12 { return 0; }
    if s < 28 { f = (s - 12) * 16; } else if s <= 180 { f = 256; } else { f = (230 - s) * 256 / 50; }
    return f * (234375 + i32((u >> 22u) & 0x7fu) * 4306) * (4 - i32(mobil)) / 4;
}
// Tangens des Reibungswinkels in nm je mm: 36 Grad ruhend, 31 Grad bewegt. Der
// Abstand laesst Haenge zoegern und dann in Zungen abgehen. Bewegter gesaettigter
// Sand verfluessigt sich und fliesst schon bei 13 Grad. Das gilt nur, wo das Wasser aus ihm
// laeuft. Unter stehendem Wasser traegt er wie trockener, sonst liefe jeder Damm im Bach
// auseinander und kaeme nie zur Ruhe.
const UNTER_WASSER = 490u;
fn reibung(u: u32) -> i32 {
    let mobil = i32(u >> 29u);
    let t = 712000 - mobil * 16400;
    let s = min(saettigung(u), 256);
    if s <= 200 || ((u >> 13u) & 0x1ffu) >= UNTER_WASSER { return t; }
    return t - t / 630 * (s - 200) * mobil;
}

// Je Millimeter haelt feuchter Sand hoechstens rund 4 mm Stufe. Mehr traegt erst die
// Pruefung ueber 8 mm, sonst stuenden Waende als senkrechte Treppen im Raster.
const STUFE_NM = 4000000;
// Gewachsene Erde steht so steil, wie der Spaten sie sticht, bei 60 cm Tiefe sind das
// 7 mm je Millimeter. Mit weniger broeckelte die Wand nach und fuellte die Grube. Geschuettete Krume haelt fast nur durch Reibung, bis
// jemand sie festtritt.
fn stufe_von(u: u32, b: Boden) -> i32 {
    let krume = 400000 + 12000 * i32((u >> 22u) & 0x7fu);
    return misch_i(STUFE_NM, misch_i(20000000, krume, b.lose), b.erde);
}
fn feine_haftung(u: u32, b: Boden, scholle: i32) -> i32 {
    return (min(halt_von(u, b), stufe_von(u, b)) >> 10u) * (640 + scholle * 3 / 4);
}
// Auf Stein traegt die Naesse nur die Beruehrflaeche, das Gewicht waechst aber mit der
// Dicke. Aus dicke * (tan(Hang) - tan(Reibung)) <= FILM folgt, um wie viel der Hang je
// Millimeter steiler sein darf. FILM ist geschaetzt, 3 mm fuer rauen Basalt.
// `halt` erreicht 60 mm, wenn die Poren am besten kleben.
fn haftung_stein(halt: i32, menge: u32) -> i32 {
    return min(halt, 60000000) / max(i32(min(menge, 2000000000u) / 50000u), 15);
}
// Kein Haufen ist ueberall gleich gepackt: Der Winkel schwankt in Schollen, in
// Flecken von Handbreite und ueber ganze Flanken um je zwei bis drei Grad.
fn feine_reibung(u: u32, b: Boden, scholle: i32, fleck: i32, flanke: i32, wurf: i32) -> i32 {
    return (winkel_von(u, b) * (780 + wurf + (scholle * 80 + fleck * 170 + flanke * 230) / 1024)) >> 10u;
}
// Wo der Strahl aus der Hand aufprallt, springen die Koerner auseinander. Dort haelt
// kein Hang, deshalb hat ein geschuetteter Haufen eine runde Kuppe statt einer
// Spitze. In 1/1024.
fn aufprall(p: vec2i) -> i32 {
    // Nach dem letzten Guss sackt die Kuppe noch eine Drittelsekunde nach.
    let nach = zustand.art == KEINER && zustand.neben.w > 0.5 && zustand.alter < 40u;
    if zustand.art != SCHUETTEN && !nach { return 1024; }
    let r = distance(welt(p), zustand.richtung.zw) / zustand.ort.w;
    return i32(1024.0 * mix(0.08, 1.0, smoothstep(0.0, 0.8, r)));
}

// Hoehen laufen als ganze Nanometer bei 2,1 m um. Zwischen Fels und Meeresgrund
// kippte so das Vorzeichen, und Sand lief bergauf. Eine grobe Hoehe in halben
// Metern in den freien Bits der Reibung sagt, wann nur noch die Richtung zaehlt.
const REIB = 0x1fffff;
// Blanker Stein zaehlt fuer die Mischung als trocken, 3 % der Poren.
const BLANK_WASSER = 157u;
fn grobe_hoehe(h: f32) -> i32 { return i32(clamp(floor(h * 2.0) + 128.0, 0.0, 255.0)) << 21u; }
fn differenz(a: u32, von: i32, nach: i32) -> i32 {
    let grob = (w_reib[von] >> 21u) - (w_reib[nach] >> 21u);
    if abs(grob) >= 3 { return sign(grob) * 1900000000; }
    return w_hoch[a][von] - w_hoch[a][nach];
}

// Fluss in nm ueber eine Kante der Laenge 1 mm oder 1,41 mm, deren Hoehe `dh`
// das ruhige Mass uebersteigt. `quer` ist das Gefaelle quer zur Kante und zeigt
// die wahre Fallrichtung: Ohne sie wuerden Haufen achteckig.
fn fluss(dh: i32, quer: i32, schraeg: bool, ruht: bool, menge: i32, haft: i32, reib: i32) -> i32 {
    let hoehe = abs(dh);
    let laengs = max(hoehe >> 10u, 1);
    let v = min((min(abs(quer) >> 10u, laengs) << 10u) / laengs, 436);
    let v2 = (v * v) >> 10u;
    let f = 1024 - v2 / 2 + ((v2 * v2) >> 10u) / 3;
    var schwelle = (reib * f) >> 10u;
    if schraeg { schwelle = (schwelle * 1449) >> 10u; }
    let mehr = hoehe - schwelle - haft;
    // Ruhender Sand reisst erst mit etwas Ueberschuss an, sonst kriecht er endlos.
    if mehr <= select(512, 20000, ruht) { return 0; }
    let q = min(min(mehr >> 3u, menge >> 3u), 500000);
    return select(-q, q, dh > 0);
}

// Zufluss mischt sich in die oberen 50 mm. Abfluss legt Sand mit gleicher
// Feuchte frei und aendert nichts.
fn wasser_mit(von: i32, nach: i32, q: i32) -> i32 {
    let d = i32(w_stand[von] & 0x1fffu) - i32(w_stand[nach] & 0x1fffu);
    // Auf einem Stein mischt erst `nah_rutschen` mit der Dicke der Auflage.
    if (w_reib[nach] & 1) == 1 { return d * min(q >> 6u, 4096); }
    return d * (q >> 10u) / 48828;
}

// Je Kachel ringsum: 1, wenn sie in jedem Schritt ganz rechnet, siehe `immer`.
var<workgroup> w_immer: array<u32, 9>;
var<workgroup> w_runde: vec2u;
// `feldanteil` fuer die 24 x 24 Zellen, einmal vorbereitet: je Spalte und darueber je Zeile der
// Anteil des eigenen Felds, dessen Nummer und die des Nachbarfelds, dazu, welche Felder laufen.
var<workgroup> w_rampe: array<u32, 24>;
var<workgroup> w_felder: u32;
fn feld_an(x: u32, y: u32) -> i32 { return i32((w_felder >> (4u * y + x)) & 1u); }
fn zellanteil(i: i32) -> i32 {
    if w_runde.x == 1u { return GANZ; }
    let v = vec2i(i % B, i / B);
    let t = (v + 12) / 16;
    if w_immer[t.y * 3 + t.x] != 0u { return GANZ; }
    let r = vec2u(w_rampe[v.x] & 0xffffu, w_rampe[v.y] >> 16u);
    let g = vec2i(r & vec2u(2047u));
    let a = (r >> vec2u(11u)) & vec2u(3u);
    let b = r >> vec2u(13u);
    let u = GANZ - g;
    return (g.y * (g.x * feld_an(a.x, a.y) + u.x * feld_an(b.x, a.y)) + u.y * (g.x * feld_an(a.x, b.y) + u.x * feld_an(b.x, b.y))) / GANZ;
}

@compute @workgroup_size(16, 16) fn nah_rutschen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32,
    @builtin(local_invocation_id) lokal: vec3u) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u)) * 16;
    let halo = ecke - RAND;
    let c0 = grund_stelle(halo) >> vec2u(6u);
    if li < 9u {
        let o = vec2i(vec2u(li % 3u, li / 3u));
        w_ecken[li] = grund_nm(c0 + o);
        let t = ecke / 16 + o - 1;
        var s = 2u;
        if all(t >= vec2i(0)) && all(t < vec2i(T)) {
            let i = u32(t.y * T + t.x);
            if (atomicLoad(&kacheln[WACH + i]) & 1u) != 0u { s = atomicLoad(&kacheln[SEITE + i]); }
        }
        w_seiten[li] = s;
        w_immer[li] = 0u;
        if s != 2u { w_immer[li] = u32(immer(u32(t.y * T + t.x))); }
        if li == 0u {
            var r = feldrunde();
            // Mitten in einem Feld, das laeuft, rechnet alles ganz.
            let innen = (ecke / 16 + feldversatz(r)) & vec2i(15);
            if all(innen > vec2i(1)) && all(innen < vec2i(14)) && !setzt_aus(ecke / 16, r) { r = vec2u(1u, 0u); }
            w_runde = r;
            // Vom Feld links unten der ersten Zelle an gezaehlt.
            let erstes = ((2 * halo + 1 + 32 * feldversatz(r)) >> vec2u(9u)) - 1;
            var an = 0u;
            for (var k = 0; k < 16; k++) { an |= u32(feld_laeuft(erstes + vec2i(k & 3, k >> 2u), r)) << u32(k); }
            w_felder = an;
        }
        w_boden[li] = boden_bei(welt(ecke + 16 * (o - 1) + 8));
    }
    if li < 24u {
        let r = feldrunde();
        let f = feldrampe(2 * (halo + i32(li)) + 1, r);
        let n = f.feld - ((2 * halo + 1 + 32 * feldversatz(r)) >> vec2u(9u)) + 1;
        let e = vec2u(f.eigen) | (vec2u(n) << vec2u(11u)) | (vec2u(n + f.neben) << vec2u(13u));
        w_rampe[li] = e.x | (e.y << 16u);
    }
    workgroupBarrier();

    for (var i = li; i < 576u; i += 256u) {
        let v = vec2i(vec2u(i % 24u, i / 24u));
        let p = halo + v;
        let t = (v + 12) / 16;
        let s = w_seiten[t.y * 3 + t.x];
        if s == 2u {
            w_stand[i] = WAND;
            w_hoch[0][i] = 0; w_fest[i] = 0; w_haft[i] = 0; w_reib[i] = 0;
            continue;
        }
        let z = zelle(p) + s * ZELLEN;
        var u = stand[z];
        let ort = direkt.ecke + p;
        // Der Rand eines Bruchs folgt den Schollen, nicht den Bloecken.
        let b = clamp(p + (vec2i(koernung(ort, 13), koernung(ort + 4001, 13)) - 512) * 9 / 512, vec2i(0), vec2i(NK - 1)) >> vec2u(3u);
        if block[u32(b.y * 320 + b.x) + 204800u] != 0u { u |= 0xe0000000u; }
        w_stand[i] = u;
        let q = grund_stelle(p);
        let c = (q >> vec2u(6u)) - c0;
        let f = q & vec2i(63);
        let e = c.y * 3 + c.x;
        let g = anteil(anteil(w_ecken[e], w_ecken[e + 1], f.x), anteil(w_ecken[e + 3], w_ecken[e + 4], f.x), f.y);
        var fest = g - i32((u >> 22u) & 0x7fu) * SETZUNG_NM;
        var menge = korn[z];
        var oben = textureLoad(f_grund, im_feld(c + c0), 0).x + f32(menge) * 1e-9;
        // Ueber einem ruhenden Stein bewegt sich nur, was auf ihm liegt.
        let stein = korn[zelle(p) + STEIN];
        if stein != 0u { 
            fest = stein_oben_nm(stein);
            menge = korn[z + AUFLAGE];
            oben = stein_oben(stein) + f32(menge) * 1e-9;
            if menge == 0u { w_stand[i] = (u & 0xffc00000u) | BLANK_WASSER; }
        }
        w_fest[i] = fest;
        w_hoch[0][i] = fest + bitcast<i32>(menge);
        let art = scholle(ort);
        // Was auf einem Stein liegt, ist nie gewachsen.
        var boden = w_boden[t.y * 3 + t.x];
        if stein != 0u { boden.lose = 256; }
        w_haft[i] = select(feine_haftung(u, boden, art), haftung_stein(halt_von(u, boden), menge), stein != 0u);
        // Das unterste Bit merkt sich, ob hier ein Stein liegt.
        w_reib[i] = (((feine_reibung(u, boden, art, koernung(ort, 83), koernung(ort, 230), i32(wuerfel(ort) % 41u)) >> 5u) * aufprall(p) >> 5u) & ~1) | i32(stein != 0u) | grobe_hoehe(oben);
    }
    workgroupBarrier();

    w_nass[li] = 0;
    w_bewegt[li] = 0u;
    var letzte = 0u;
    for (var k = 0u; k < 4u; k++) {
        let a = k & 1u;
        let von = i32(k) + 1;
        var floss = false;
        for (var i = i32(li); i < 576; i += 256) {
            let x = i % B;
            let y = i / B;
            if x < von || y < von || x >= B - von || y >= B - von { continue; }
            let h = w_hoch[a][i];
            var bilanz = 0;
            if w_stand[i] != WAND {
                let hier = zellanteil(i);
                var bewegt = 0u;
                var nasser = 0;
                var zufluss = 0;
                for (var r = 0; r < 8; r++) {
                    // Gegenueberliegende Richtungen teilen sich eine Kante. Ihr
                    // Besitzer m ist die Zelle mit der kleineren Nummer.
                    let art = r >> 1u;
                    let schritt = array<i32, 4>(1, B, B + 1, B - 1)[art];
                    let eigen = (r & 1) == 0;
                    let gegen = select(i - schritt, i + schritt, eigen);
                    if w_stand[gegen] == WAND { continue; }
                    let tausch = hier + zellanteil(gegen);
                    if tausch == 0 { continue; }
                    let d = differenz(a, i, gegen);
                    let quelle = select(gegen, i, d > 0);
                    // Auch Schichten ueber 2,1 m geben hoechstens ihren Bestand her.
                    let menge = i32(min(bitcast<u32>(w_hoch[a][quelle] - w_fest[quelle]), 2000000000u));
                    let m = min(i, gegen);
                    let n = max(i, gegen);
                    let dh = select(-d, d, eigen);
                    var q = 0;
                    if abs(d) > w_haft[quelle] + (w_reib[quelle] & REIB) / 100 * 88 {
                        var h1 = m - 1; var h2 = m - 1; var h3 = m + B; var h4 = m + B;
                        if art == 0 { h1 = m - B; h2 = n - B; h4 = n + B; }
                        else if art == 1 { h2 = n - 1; h3 = m + 1; h4 = n + 1; }
                        else if art == 2 { h1 = m + 1; h2 = m + 1; }
                        var quer = 0;
                        if w_stand[h1] != WAND && w_stand[h2] != WAND && w_stand[h3] != WAND && w_stand[h4] != WAND {
                            quer = (differenz(a, h1, h3) >> 1u) + (differenz(a, h2, h4) >> 1u);
                            if art < 2 { quer = quer >> 1u; }
                        }
                        q = fluss(dh, quer, art >= 2, (w_stand[quelle] >> 29u) == 0u, menge, w_haft[quelle], w_reib[quelle] & REIB);
                    }
                    bewegt += u32(abs(q));
                    // Solange Koerner nachrieseln, runden sich Grate ab. Das zaehlt
                    // nicht als Rutschen, sonst kaeme der Hang nie zur Ruhe.
                    if min(w_stand[i], w_stand[gegen]) >= 0x20000000u {
                        let weich = select(7u, 5u, w_haft[i] + w_haft[gegen] == 0);
                        q = clamp(q + (dh >> weich), -(menge >> 3u), menge >> 3u);
                    }
                    if tausch < 2 * GANZ { q = anteilig(q, tausch); }
                    if q == 0 { continue; }
                    floss = true;
                    if !eigen { q = -q; }
                    bilanz -= q;
                    if q < 0 {
                        nasser += wasser_mit(gegen, i, -q);
                        zufluss += min(-q >> 6u, 4096);
                    }
                }
                if x >= RAND && y >= RAND && x < B - RAND && y < B - RAND {
                    let e = (y - RAND) * 16 + x - RAND;
                    w_bewegt[e] += bewegt;
                    // Durch eine duenne Lage fliesst je Schritt mehr, als dort liegt. Der
                    // Mittelwert ueber Bestand und Zufluss kann nicht ueberschiessen.
                    if (w_reib[i] & 1) == 1 {
                        let bestand = clamp((h - w_fest[i]) >> 6u, 0, 781250);
                        nasser = (nasser - zufluss * w_nass[e]) / max(bestand + zufluss, 1);
                    }
                    w_nass[e] += nasser;
                }
            }
            w_hoch[a ^ 1u][i] = h + bilanz;
        }
        if floss { atomicMax(&w_regt, k + 2u); }
        letzte = a ^ 1u;
        workgroupBarrier();
        // Ohne Fluss in der ganzen Kachel samt Rand aendert auch der naechste
        // Durchgang nichts.
        if li == 0u { w_fertig = u32(atomicLoad(&w_regt) != k + 2u); }
        if workgroupUniformLoad(&w_fertig) != 0u { break; }
    }

    let i = u32((i32(lokal.y) + RAND) * B + i32(lokal.x) + RAND);
    let p = ecke + vec2i(lokal.xy);
    let ziel = zelle(p) + ZELLEN - w_seiten[4] * ZELLEN;
    var s = stand_lesen(w_stand[i]);
    let bewegt = w_bewegt[li];
    // Eine neue Lage auf blankem Stein nimmt die Feuchte des Sands an, der kommt.
    // Bis dahin fuehrte die Zelle die des Grunds unter dem Stein.
    let lage = w_hoch[letzte][i] - w_fest[i];
    if (w_reib[i] & 1) == 1 && w_hoch[0][i] == w_fest[i] {
        let grund = stand_lesen(stand[zelle(p) + w_seiten[4] * ZELLEN]);
        if lage > 0 {
            if s.wasser > grund.wasser { buchen(WASSER_ZU, s.wasser - grund.wasser); }
            if s.wasser < grund.wasser { buchen(WASSER_AB, grund.wasser - s.wasser); }
        } else {
            s = grund;
        }
    }
    let wasser = u32(clamp(i32(s.wasser) + w_nass[li], 0, i32(SATT)));
    // Den Unterschied tauscht die obere Schicht mit dem Sand darunter.
    if wasser > s.wasser { buchen(WASSER_ZU, wasser - s.wasser); }
    if wasser < s.wasser { buchen(WASSER_AB, s.wasser - wasser); }
    s.wasser = wasser;
    // Erst ab 0,1 mm Umsatz je Schritt gilt der Sand als bewegt. Langsameres
    // Nachlaufen faellt in den steileren Ruhewinkel zurueck und haelt an.
    // Feuchter Sand broeckelt nur und behaelt einen Rest Halt, damit eine Wand
    // nicht von der Kante her zerlaeuft. Ganz loesen ihn Bruch und Aufprall.
    if bewegt > 100000u {
        atomicAdd(&w_umsatz, bewegt >> 6u);
        s.mobil = select(7u, max(s.mobil, 3u), halt_von(w_stand[i] & 0x1fffffffu, w_boden[4]) > STUFE_NM);
        if korn[zelle(p) + STEIN] == 0u { s.dicht -= min(s.dicht, s.dicht * min(bewegt / 1000u, 10000u) / 10000u + 1u); }
    } else if s.mobil > 0u && (w_immer[4] != 0u || !setzt_aus(ecke / 16, w_runde)) && (direkt.nr & 3u) == 0u && aufprall(p) > 1000 {
        s.mobil -= 1u;
    }
    // Einzelne Mikrometer halten keine Kachel wach.
    if s.mobil > 0u || bewegt > 5000u { atomicStore(&w_regt, 100u); }
    let menge = bitcast<u32>(w_hoch[letzte][i] - w_fest[i]);
    let quelle = zelle(p) + w_seiten[4] * ZELLEN;
    if korn[zelle(p) + STEIN] != 0u {
        korn[ziel] = korn[quelle];
        korn[ziel + AUFLAGE] = menge;
        if menge > 0u && bewegt > 0u { atomicStore(&kacheln[deckseite(p)], 1u); }
    } else {
        korn[ziel] = menge;
        korn[ziel + AUFLAGE] = 0u;
    }
    stand[ziel] = stand_packen(s);
    workgroupBarrier();
    if li == 0u {
        rutschen_melden(nr, atomicLoad(&w_umsatz) >> 8u, u32(saettigung(w_stand[i])), oberflaeche_m(p, ziel, s.dicht));
        if atomicLoad(&w_regt) == 100u {
            atomicStore(&kacheln[UHR + nr], 30u);
            atomicStore(&kacheln[BERUEHRT + nr], 1u);
        }
    }
}

// --- Abtrag durch Stroemung --------------------------------------------------

// Stuetzpunkte im 8-mm-Abstand, einer mehr als die Kachel auf jeder Seite.
var<workgroup> w_wasser: array<vec4f, 25>;
var<workgroup> w_grund: array<i32, 16>;

fn spuel_hoehe(p: vec2i, c0: vec2i, s: u32, dicht: u32) -> i32 {
    let q = grund_stelle(p);
    let c = (q >> vec2u(6u)) - c0;
    let f = q & vec2i(63);
    let e = c.y * 4 + c.x;
    return anteil(anteil(w_grund[e], w_grund[e + 1], f.x), anteil(w_grund[e + 4], w_grund[e + 5], f.x), f.y)
        + bitcast<i32>(s) - i32(dicht) * SETZUNG_NM;
}

// Hoehe ueber der Grundform. Das Gefaelle des Strands und seine Rippeln sind Sache
// des groben Felds, sonst staute sich ihr Sand am Rand des Nahfelds.
fn abweichung(p: vec2i, c0: vec2i, s: u32, dicht: u32) -> i32 {
    return spuel_hoehe(p, c0, s, dicht) - bitcast<i32>(korn[zelle(p) + BASIS]);
}

// Rundet Kanten, fuellt Mulden und schiebt Sand in Fliessrichtung. Jede Zelle
// tauscht mit Partnern in 1, 3 und 8 mm Abstand. Die weiten Paare bewegen in
// einem Durchgang so viel wie sonst Dutzende Durchgaenge zwischen Nachbarn.
// Beide Partner rechnen dieselbe Zahl, deshalb geht kein Korn verloren.
@compute @workgroup_size(16, 16) fn nah_spuelen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32,
    @builtin(local_invocation_id) lokal: vec3u) {
    let nr = atomicLoad(&liste[LISTE_D + gruppe.x]);
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u)) * 16;
    let c0 = grund_stelle(ecke - 8) >> vec2u(6u);
    if li < 25u {
        let w = wasser_bei(welt(ecke - 8 + vec2i(vec2u(li % 5u, li / 5u)) * 8) - 0.0005);
        w_wasser[li] = vec4f(w.tempo, w.spiegel, w.tiefe);
    }
    if li < 16u { w_grund[li] = grund_nm(c0 + vec2i(vec2u(li % 4u, li / 4u))); }
    if li < 9u {
        let t = ecke / 16 + vec2i(vec2u(li % 3u, li / 3u)) - 1;
        var s = 2u;
        if all(t >= vec2i(0)) && all(t < vec2i(T)) {
            let i = u32(t.y * T + t.x);
            if (atomicLoad(&kacheln[WACH + i]) & 4u) != 0u { s = atomicLoad(&kacheln[SEITE + i]); }
        }
        w_seiten[li] = s;
    }
    workgroupBarrier();

    let p = ecke + vec2i(lokal.xy);
    let z = zelle(p);
    let s = korn[z + w_seiten[4] * ZELLEN];
    let u = stand[z + w_seiten[4] * ZELLEN];
    let h = abweichung(p, c0, s, (u >> 22u) & 0x7fu);
    var bilanz = 0;
    if korn[z + STEIN] != 0u {
        // Ueber Stein macht die Welle den Sand nass und beweglich und spuelt ihn
        // herunter. Er bleibt in der Bilanz der Zelle und verteilt sich mit dem
        // groben Feld. Nur Wasser, das die Lage erreicht, nimmt sie mit.
        let w = w_wasser[12];
        let kraft = clamp((4.0 * dot(w.xy, w.xy) / 0.22 - 1.0) / 20.0, 0.0, 1.0);
        let auf = korn[z + w_seiten[4] * ZELLEN + AUFLAGE];
        let spuelt = wasser_hier(welt(p)) > 0.002 && auf > 0u && kraft > 0.0
            && w.z > stein_oben(korn[z + STEIN]) + 0.3 * f32(auf) * 1e-9;
        let ziel = z + (1u - w_seiten[4]) * ZELLEN;
        let rau = f32(scholle(direkt.ecke + p)) / 512.0;
        // Andere Durchlaeufe lesen die Saeule mit Vorzeichen, ueber 2,1 m laeuft sie um.
        // Unter einem Stein, der frei steht, waechst sie bis zu dessen Unterseite. Steckt er
        // schon im Sand, endet sie knapp unter seiner Oberkante.
        let st = korn[z + STEIN];
        let hoch = hoehe_m(p, s, 0u);
        let unterseite = stein_oben(st) - f32(st & STEIN_TIEF) * 0.001;
        let luft = clamp(select(stein_oben(st) - 0.02, unterseite, hoch <= unterseite) - hoch, 0.0, 2.0);
        let platz = min(2000000000u - min(s, 2000000000u), u32(luft * 1e9));
        let weg = select(0u, min(min(auf, platz), u32((2.5e6 * rau + f32(auf) * 0.10) * sqrt(kraft))), spuelt);
        korn[ziel] = s + weg;
        korn[ziel + AUFLAGE] = auf - weg;
        var neu = stand_lesen(u);
        if spuelt {
            let wasser = u32(mix(f32(neu.wasser), f32(SATT), 0.25 + 0.5 * kraft));
            buchen(WASSER_ZU, max(wasser, neu.wasser) - neu.wasser);
            neu.wasser = max(wasser, neu.wasser);
            neu.mobil = 7u;
            atomicOr(&w_regt, 2u);
        }
        stand[ziel] = stand_packen(neu);
    } else {
    for (var r = 0; r < 12; r++) {
        let weit = array<i32, 3>(1, 3, 8)[r >> 2u];
        let achse = r & 1;
        let v = select(vec2i(0, weit), vec2i(weit, 0), achse == 0);
        let eigen = (r & 2) == 0;
        let q = select(p - v, p + v, eigen);
        let t = q / 16 - ecke / 16 + select(vec2i(0), vec2i(-1), q < vec2i(0)) + 1;
        let seite = w_seiten[t.y * 3 + t.x];
        if seite == 2u { continue; }
        if korn[zelle(q) + STEIN] != 0u { continue; }
        let zq = zelle(q) + seite * ZELLEN;
        let sq = korn[zq];
        let hq = abweichung(q, c0, sq, (stand[zq] >> 22u) & 0x7fu);
        // Wasser in der Mitte der Strecke, aus Sicht beider Partner gleich.
        let m = vec2f(min(p, q) - ecke + 8) + 0.5 * vec2f(v);
        let g = m / 8.0;
        let e = vec2i(floor(g));
        let f = g - floor(g);
        let k = e.y * 5 + e.x;
        let w = mix(mix(w_wasser[k], w_wasser[k + 1], f.x), mix(w_wasser[k + 5], w_wasser[k + 6], f.x), f.y);
        let tief = w.w - f32((h >> 1u) + (hq >> 1u)) * 1e-9;
        if w.w < 1e-3 || tief < 5e-4 { continue; }
        // Ueber Kaemmen wird es eng und schnell, in Mulden ruhig.
        let tempo = w.xy * sqrt(clamp(w.w / tief, 0.05, 3.0));
        let quadrat = dot(tempo, tempo);
        let kraft = clamp((4.0 * quadrat / 0.22 - 1.0) / 20.0, 0.0, 1.0);
        if kraft <= 0.0 { continue; }
        let teil = array<f32, 3>(0.07, 0.08, 0.095)[r >> 2u];
        let ruhig = clamp((4.0 * dot(w.xy, w.xy) / 0.22 - 1.0) / 20.0, 0.0, 1.0);
        let schub = select(0.0, 26000.0, weit == 3) * (kraft - ruhig) * tempo[achse] / sqrt(quadrat);
        let dh = f32(select(hq - h, h - hq, eigen));
        let grenze = min(f32(min(s, sq) >> 5u), 400000.0);
        let menge = i32(clamp(teil * kraft * dh + schub, -grenze, grenze));
        bilanz += select(menge, -menge, eigen);
    }
    let ziel = z + (1u - w_seiten[4]) * ZELLEN;
    korn[ziel] = u32(bitcast<i32>(s) + bilanz);
    korn[ziel + AUFLAGE] = 0u;
    stand[ziel] = u;
    if bilanz != 0 { atomicOr(&w_regt, 1u); }
    }
    workgroupBarrier();
    if li == 0u && atomicLoad(&w_regt) != 0u {
        atomicStore(&kacheln[BERUEHRT + nr], 1u);
        if (atomicLoad(&w_regt) & 2u) != 0u { atomicStore(&kacheln[UHR + nr], 30u); }
        // Ab und zu pruefen, ob die neue Form noch von selbst haelt.
        if (mischen(nr + (direkt.nr >> 2u)) & 15u) == 0u { atomicMax(&kacheln[UHR + nr], 1u); }
    }
}
@compute @workgroup_size(1) fn nah_umschalten_nass(@builtin(workgroup_id) gruppe: vec3u) {
    umschalten(atomicLoad(&liste[LISTE_D + gruppe.x]));
}

fn umschalten(nr: u32) {
    atomicXor(&kacheln[SEITE + nr], 1u);
    atomicOr(&kacheln[BILD + nr], 3u);
}

// --- Sand unter dem Rand liegender Steine -------------------------------------

fn unter_steinen(nr: u32) -> bool {
    if (atomicLoad(&kacheln[WACH + nr]) & 1u) == 0u { return false; }
    for (var k = 0; k < 9; k++) {
        let t = vec2i(i32(nr % 160u) + k % 3, i32(nr / 160u) + k / 3) - 1;
        if all(t >= vec2i(0)) && all(t < vec2i(T)) && atomicLoad(&kacheln[STEINIG + u32(t.y * T + t.x)]) != 0u { return true; }
    }
    return false;
}

// Solange trockener Sand rutscht, rollen Koerner von Graten in die Kehlen. Das
// Rutschen von Zelle zu Zelle rundet nur wenige Millimeter weit, ein Grat bliebe
// messerscharf. Hier tauschen Zellen in 6 mm Abstand, aber nur, was vom Gefaelle ringsum
// abweicht. Auf einem ebenen Hang fliesst nichts. Sonst gaebe jede Zelle am Rand einer
// ruhenden Stelle einseitig ab und stiesse das Rutschen endlos neu an.
const RUNDEN_WEIT = 6;
// Hoehe in nm an einer Stelle der 3 x 3 Kacheln um `ecke`. y 0, wo keine steht.
fn runden_hoehe(q: vec2i, ecke: vec2i) -> vec2i {
    let t = select(q / 16 - ecke / 16, vec2i(-1), q < ecke) + 1;
    let seite = w_seiten[t.y * 3 + t.x];
    if seite == 2u { return vec2i(0); }
    return vec2i(flaeche_nm(q, zelle(q) + seite * ZELLEN), 1);
}
fn rundanteil(p: vec2i, felder: vec2u) -> i32 {
    if felder.x == 1u || immer(kachel(p)) { return GANZ; }
    return feldanteil(2 * p + 1, felder);
}
fn rollt(u: u32) -> bool { return (u >> 29u) >= 4u && saettigung(u) < 28; }
@compute @workgroup_size(16, 16) fn nah_runden(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32,
    @builtin(local_invocation_id) lokal: vec3u) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u)) * 16;
    if li < 9u {
        let t = ecke / 16 + vec2i(vec2u(li % 3u, li / 3u)) - 1;
        var s = 2u;
        if all(t >= vec2i(0)) && all(t < vec2i(T)) {
            let i = u32(t.y * T + t.x);
            if (atomicLoad(&kacheln[WACH + i]) & 1u) != 0u { s = atomicLoad(&kacheln[SEITE + i]); }
        }
        w_seiten[li] = s;
    }
    workgroupBarrier();
    let p = ecke + vec2i(lokal.xy);
    let z = zelle(p) + w_seiten[4] * ZELLEN;
    let u = stand[z];
    let oben = select(0u, AUFLAGE, korn[zelle(p) + STEIN] != 0u);
    let menge = korn[z + oben];
    var bilanz = 0;
    if rollt(u) && menge > 0u {
        let h = flaeche_nm(p, z);
        let felder = feldrunde();
        let hier = rundanteil(p, felder);
        for (var r = 0; r < 4; r++) {
            let v = array<vec2i, 4>(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[r] * RUNDEN_WEIT;
            let q = p + v;
            let t = select(q / 16 - ecke / 16, vec2i(-1), q < ecke) + 1;
            let seite = w_seiten[t.y * 3 + t.x];
            if seite == 2u { continue; }
            let tausch = hier + rundanteil(q, felder);
            if tausch == 0 { continue; }
            let zq = zelle(q) + seite * ZELLEN;
            let mq = korn[zq + select(0u, AUFLAGE, korn[zelle(q) + STEIN] != 0u)];
            if mq == 0u || !rollt(stand[zq]) { continue; }
            let davor = runden_hoehe(p - v, ecke);
            let danach = runden_hoehe(q + v, ecke);
            if davor.y * danach.y == 0 { continue; }
            let d = h - flaeche_nm(q, zq);
            let weit = davor.x - danach.x;
            // Steiler ist kein Hang aus rollendem Sand, sondern eine Stufe im Fels.
            if abs(d) > RUNDEN_WEIT * 900000 || abs(weit) > 3 * RUNDEN_WEIT * 900000 { continue; }
            let ab = d - weit / 3;
            // Koerner rollen nur bergab. Hinauf geschoben, rutschten sie im naechsten Schritt
            // zurueck, und feuchte Stellen kaemen nie zur Ruhe.
            if (ab > 0) != (d > 0) { continue; }
            let m = anteilig(min(min(abs(ab) >> 4u, abs(d) >> 3u), i32(min(menge, mq) >> 4u)), tausch);
            bilanz += select(m, -m, ab > 0);
        }
    }
    let ziel = zelle(p) + (1u - w_seiten[4]) * ZELLEN;
    korn[ziel] = korn[z];
    korn[ziel + AUFLAGE] = korn[z + AUFLAGE];
    korn[ziel + oben] = u32(bitcast<i32>(menge) + bilanz);
    stand[ziel] = u;
}
fn flaeche_nm(p: vec2i, z: u32) -> i32 {
    let st = korn[zelle(p) + STEIN];
    if st != 0u { return stein_oben_nm(st) + bitcast<i32>(korn[z + AUFLAGE]); }
    return sohle(p) + bitcast<i32>(korn[z]) - i32((stand[z] >> 22u) & 0x7fu) * SETZUNG_NM;
}

// Steine liegen hohl. Zwischen freiem Sand und dem Sand unter ihrem Rand fliesst
// es, bis die Unterseite erreicht ist oder der Stein freigegraben steht.
@compute @workgroup_size(16, 16) fn nah_unterfluss(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_index) li: u32,
    @builtin(local_invocation_id) lokal: vec3u) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    if li == 0u { w_fertig = u32(!unter_steinen(nr)); }
    if workgroupUniformLoad(&w_fertig) != 0u { return; }
    let ecke = vec2i(vec2u(nr % 160u, nr / 160u)) * 16;
    if li < 9u {
        let t = ecke / 16 + vec2i(vec2u(li % 3u, li / 3u)) - 1;
        var s = 2u;
        if all(t >= vec2i(0)) && all(t < vec2i(T)) {
            let i = u32(t.y * T + t.x);
            if (atomicLoad(&kacheln[WACH + i]) & 1u) != 0u { s = atomicLoad(&kacheln[SEITE + i]); }
        }
        w_seiten[li] = s;
        w_boden[li] = boden_bei(welt(ecke + 16 * (vec2i(vec2u(li % 3u, li / 3u)) - 1) + 8));
    }
    workgroupBarrier();
    let p = ecke + vec2i(lokal.xy);
    let z = zelle(p) + w_seiten[4] * ZELLEN;
    let st = korn[zelle(p) + STEIN];
    let u = stand[z];
    let h = sohle(p) + bitcast<i32>(korn[z]) - i32((u >> 22u) & 0x7fu) * SETZUNG_NM;
    let felder = feldrunde();
    var bilanz = 0;
    for (var r = 0; r < 4; r++) {
        let v = array<vec2i, 4>(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[r];
        let q = p + v;
        let sq = korn[zelle(clamp(q, vec2i(0), vec2i(NK - 1))) + STEIN];
        if (st == 0u && sq == 0u) || (st & STEIN_TIEF) == STEIN_TIEF || (sq & STEIN_TIEF) == STEIN_TIEF { continue; }
        let t = select(q / 16 - ecke / 16, vec2i(-1), q < ecke) + 1;
        let seite = w_seiten[t.y * 3 + t.x];
        if seite == 2u { continue; }
        if rundanteil(p, felder) + rundanteil(q, felder) == 0 { continue; }
        let zq = zelle(q) + seite * ZELLEN;
        let uq = stand[zq];
        let hq = sohle(q) + bitcast<i32>(korn[zq]) - i32((uq >> 22u) & 0x7fu) * SETZUNG_NM;
        let d = h - hq;
        let quelle = select(uq, u, d > 0);
        let menge = select(korn[zq], korn[z], d > 0);
        let boden = w_boden[select(t.y * 3 + t.x, 4, d > 0)];
        // Was ein Stein beim Rollen oder Sinken verdraengt, steht in ihm und haelt nicht
        // zusammen. Sonst blieben unter seinem Rand einzelne Saeulen bis zur Oberkante stehen.
        let ueber = select(sq, st, d > 0);
        let steckt = ueber != 0u && select(hq, h, d > 0) - stein_oben_nm(ueber) + i32(ueber & STEIN_TIEF) * 1000000 > 0;
        let haft = select(min(halt_von(quelle, boden), stufe_von(quelle, boden)), 0, steckt);
        let mehr = abs(d) - winkel_von(quelle, boden) - haft;
        if mehr <= 20000 { continue; }
        var m = min(mehr >> 3u, bitcast<i32>(min(menge, 2000000000u) >> 4u));
        // Mehr als der Hohlraum unter dem Stein geht nicht hinein.
        let rein = select(st, sq, d > 0);
        if rein != 0u {
            let decke = stein_oben_nm(rein) - i32(rein & 0x3ffu) * 1000000;
            m = min(m, max(decke - select(h, hq, d > 0), 0) >> 3u);
        }
        bilanz += select(m, -m, d > 0);
    }
    let ziel = zelle(p) + (1u - w_seiten[4]) * ZELLEN;
    korn[ziel] = u32(bitcast<i32>(korn[z]) + bilanz);
    korn[ziel + AUFLAGE] = korn[z + AUFLAGE];
    stand[ziel] = u;
    if abs(bilanz) > 2000 { atomicStore(&w_regt, 1u); }
    workgroupBarrier();
    if li == 0u && atomicLoad(&w_regt) != 0u {
        atomicStore(&kacheln[UHR + nr], 30u);
        atomicStore(&kacheln[BERUEHRT + nr], 1u);
    }
}
@compute @workgroup_size(1) fn nah_umschalten_unten(@builtin(workgroup_id) gruppe: vec3u) {
    let nr = atomicLoad(&liste[LISTE_A + gruppe.x]);
    if unter_steinen(nr) { umschalten(nr); }
}

// Die neue Seite gilt erst, wenn alle Kacheln fertig gelesen haben.
@compute @workgroup_size(1) fn nah_umschalten(@builtin(workgroup_id) gruppe: vec3u) {
    umschalten(atomicLoad(&liste[LISTE_A + gruppe.x]));
}
