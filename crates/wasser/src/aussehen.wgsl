// Farbe der Wasserflaeche: Spiegelung, Brechung, Absorption und Streuung.

@group(3) @binding(9) var szene_hell: texture_2d<f32>;
@group(3) @binding(10) var szene_tiefe: texture_depth_2d;

struct Kaustik { mitte: vec2f, kante: f32, zellen: u32, meer: vec2f, frei: vec2f }
@group(3) @binding(16) var<uniform> kaustik: Kaustik;
@group(3) @binding(17) var kaustik_karte: texture_2d<f32>;

// Sonnenlicht am Grund gegenueber ebenem Wasser. Ausserhalb der Karte 1.
fn kaustik_bei(xz: vec2f) -> f32 {
    let uv = (xz - kaustik.mitte) / kaustik.kante + 0.5;
    let rand = 1.0 - smoothstep(0.38, 0.5, max(abs(uv.x - 0.5), abs(uv.y - 0.5)));
    if rand <= 0.0 { return 1.0; }
    return mix(1.0, textureSampleLevel(kaustik_karte, licht_filter, uv, 0.0).x, rand);
}

// Lichtlinien der kleinsten Wellen, feiner als die Karte sie fassen kann: ein
// Netz mit handbreiten und eines mit fingerbreiten Maschen. Im Mittel 1.
fn feinnetz(p: vec2f, see: f32, tiefe: f32, dx: vec2f, dy: vec2f) -> f32 {
    // Zu flach buendelt nichts, zu tief verschwimmt es.
    let stark = smoothstep(0.004, 0.035, tiefe) * (1.0 - smoothstep(0.25, 0.70, tiefe)) * (1.0 - see);
    let fuss = max(dot(dx, dx), dot(dy, dy));
    if stark < 0.02 || fuss > 9e-4 { return 1.0; }
    let zeit = bild.auge_zeit.w;
    // Zwei Netze laufen gegeneinander. Hell ist, wo beide Linien haben, dadurch
    // wandern und verbinden sich die Maschen wie unter echten Wellen.
    let knick = 0.02 * vec2f(sin(p.y * 21.0 + zeit * 3.1), sin(p.x * 19.0 - zeit * 2.7));
    let q = p + knick;
    let weit = min(netz_lesen(q + vec2f(0.11, 0.05) * zeit, dx, dy, 2.6).x,
        netz_lesen(q.yx * vec2f(1.0, -1.0) - vec2f(0.07, 0.10) * zeit, dx.yx, dy.yx, 2.9).x);
    let eng = min(netz_lesen(q - vec2f(0.05, 0.08) * zeit, dx, dy, 6.7).x,
        netz_lesen(q.yx * vec2f(-1.0, 1.0) + vec2f(0.09, 0.03) * zeit, dx.yx, dy.yx, 7.4).x);
    let sanft = 1.0 - smoothstep(1e-4, 9e-4, fuss);
    // Feine Maschen gehoeren zu geringer Tiefe.
    let fein = 1.0 - smoothstep(0.04, 0.20, tiefe);
    let linie = mix(pow(weit, 5.0), pow(eng, 5.0), 0.25 + 0.5 * fein);
    return mix(1.0, 0.72 + 3.2 * linie, 0.85 * stark * sanft);
}

struct WasserAus {
    @location(0) hell: vec4f,
    @location(1) bewegung: vec2f,
}

fn stein_hoehe(xz: vec2f) -> f32 {
    if !im_gebiet(xz) { return -1000.0; }
    return textureLoad(feld_sohle, vec2i(feld_uv(xz) * vec2f(textureDimensions(feld_sohle))), 0).x;
}
// Steilheit des Grunds samt Steinen, ueber 25 cm gemessen.
fn sohle_gefaelle(xz: vec2f) -> f32 {
    let d = 0.125;
    let h = vec4f(max(boden_hoehe(xz + vec2f(d, 0.0)), stein_hoehe(xz + vec2f(d, 0.0))),
        max(boden_hoehe(xz - vec2f(d, 0.0)), stein_hoehe(xz - vec2f(d, 0.0))),
        max(boden_hoehe(xz + vec2f(0.0, d)), stein_hoehe(xz + vec2f(0.0, d))),
        max(boden_hoehe(xz - vec2f(0.0, d)), stein_hoehe(xz - vec2f(0.0, d))));
    return length(vec2f(h.x - h.y, h.z - h.w)) / (2.0 * d);
}
// Rueckstrahlung des Meeresgrunds, wo keiner gezeichnet ist. Gemessen am Rand des
// gezeichneten Sands, damit dort keine Kante steht.
const NASSER_SAND = vec3f(0.10, 0.113, 0.083);
// Licht auf einer schraegen Flaeche unter Wasser, bezogen auf ihr Licht im Bild
// ohne Wasser. Flach einfallende Sonne laeuft nach der Brechung steil: Sie
// verteilt sich auf mehr Flaeche und streift eine Bordwand nur noch.
fn wand_unter_wasser(hell: vec3f, uv: vec2f, p: vec3f, v: vec3f, ls: vec3f) -> vec3f {
    let e = bild.aufloesung.zw;
    // Je Achse der naehere Nachbar, sonst kippt die Normale an Kanten.
    let ax = welt_aus_tiefe(uv + vec2f(e.x, 0.0), max(tiefe_bei(uv + vec2f(e.x, 0.0)), 1e-7)) - p;
    let bx = p - welt_aus_tiefe(uv - vec2f(e.x, 0.0), max(tiefe_bei(uv - vec2f(e.x, 0.0)), 1e-7));
    let ay = welt_aus_tiefe(uv + vec2f(0.0, e.y), max(tiefe_bei(uv + vec2f(0.0, e.y)), 1e-7)) - p;
    let by = p - welt_aus_tiefe(uv - vec2f(0.0, e.y), max(tiefe_bei(uv - vec2f(0.0, e.y)), 1e-7));
    var q = cross(select(bx, ax, dot(ax, ax) < dot(bx, bx)), select(by, ay, dot(ay, ay) < dot(by, by)));
    if dot(q, q) < 1e-16 { return hell; }
    q = normalize(q);
    let m = select(-q, q, dot(q, v) > 0.0);
    let l = bild.sonne_dt.xyz;
    let strahl = sonne_einstrahlung();
    let oben = 0.5 + 0.5 * m.y;
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let in_luft = strahl * max(dot(m, l), 0.0) + himmel * oben;
    // Der ganze Himmel steht unter Wasser in einem Kegel von 97 Grad. Eine Wand
    // sieht davon nur den Rand, von der Seite kommt fast nichts.
    let kegel = oben * oben * (0.55 + 0.45 * max(m.y, 0.0));
    // Was durch einen Quadratmeter Oberflaeche geht, faellt entlang `ls`.
    let im_wasser = strahl * max(l.y, 0.0) / max(ls.y, 0.1) * max(dot(m, ls), 0.0) + himmel * kegel;
    // Im Bild ohne Wasser spiegelt die Flaeche den Himmel. Unter Wasser fehlt dieser
    // Glanz, heller als ein mattes Viertel ist dort kein Rumpf und kein Stein.
    let matt = 0.25 / PI * dot(in_luft, vec3f(0.33));
    let ohne_glanz = hell * min(1.0, matt / max(dot(hell, vec3f(0.33)), 1e-6));
    return ohne_glanz * clamp(im_wasser / max(in_luft, vec3f(1e-6)), vec3f(0.0), vec3f(1.5));
}

// Ob der Schatten eines Schiffs bis hierher reichen kann.
fn schiffsschatten_moeglich(xz: vec2f) -> bool {
    let l = bild.sonne_dt.xyz;
    let lang = 1.0 + min(length(l.xz) / max(l.y, 0.01), 7.0);
    for (var i = 0u; i < 4u; i++) {
        let s = kielwasser_fenster.lee[i];
        if s.z <= 0.0 { return false; }
        if distance(s.xy, xz) < s.z * lang { return true; }
    }
    return false;
}

// Sonne, die das Wasser unter `p` erreicht, 0..1. Sein Licht kommt aus einigen Metern Tiefe,
// und dorthin faellt die Sonne schraeg von nebenan. Der Schatten eines Segels ist darum im
// Wasser weich, auf der Flaeche selbst nicht. `t` und `ls` sind Blick und Sonne im Wasser,
// `dichte` die Schwaechung laengs des Blicks je m.
fn sonne_in_der_tiefe(p: vec3f, t: vec3f, ls: vec3f, dichte: f32, zufall: f32) -> f32 {
    var summe = 0.0;
    for (var i = 0; i < 4; i++) {
        let weg = -log(1.0 - 0.95 * (f32(i) + zufall) / 4.0) / dichte;
        // Wellen lenken die Strahlen ab, und das Wasser streut sie unterwegs. Der Anteil ist
        // geschaetzt. Ohne ihn bliebe die Kante im Gegenlicht scharf, denn dann laufen Blick
        // und Sonne an ihr entlang.
        let w = (f32(i) + zufall * 7.0) * 2.39996323;
        let neben = t.xz * weg + ls.xz * (max(-t.y, 0.0) * weg / max(ls.y, 0.1)) + 0.35 * weg * vec2f(cos(w), sin(w));
        summe += sonne_sicht_nah(p + vec3f(neben.x, 0.03, neben.y), vec3f(0.0, 1.0, 0.0));
    }
    return 0.25 * summe * wolken_sonne(p);
}

// Feuer auf dem Wasser: `schein` beleuchtet Schaum und Tiefe, `glanz` ist sein Spiegelbild
// in den kleinen Wellen. Nichts dazwischen wirft Schatten.
struct Feuerlicht { schein: vec3f, glanz: vec3f }
fn feuer_auf_wasser(ort: vec3f, n: vec3f, s2: vec2f, v: vec3f, nv: f32, zufall: f32) -> Feuerlicht {
    var aus = Feuerlicht(vec3f(0.0), vec3f(0.0));
    var deckt = 0.0;
    var i = 0u;
    while i < lampen.zahl {
        let l = lampen.liste[i];
        // Bewegtes Wasser verschmiert jedes Feuer, hier genuegen grosse Gruppen.
        if !lampe_genuegt(l, ort, mix(0.4, 0.65, zufall)) { i++; continue; }
        i = l.weiter;
        let q = lampe_bei(l, ort);
        deckt += q.winkel * q.winkel;
        // Durch die duenne Wand einer Welle kommt ein Teil von hinten.
        let auf = dot(n, q.hin) * sign(dot(n, v) + 1e-6);
        aus.schein += q.menge * max(lampe_auf(auf, q.winkel), 0.35 * lampe_auf(-auf, q.winkel));
        let w = normalize(q.hin + v);
        let hoch = dot(w, n);
        if hoch <= 0.02 || dot(q.hin, n) <= 0.0 { continue; }
        // Neigung, die das Licht ins Auge wirft. Eine grosse Flamme trifft ueber mehrere.
        let m = 0.5 * (s2.x + s2.y) + 0.06 * q.winkel * q.winkel + 1e-5;
        let d2 = 1.0 / (hoch * hoch) - 1.0;
        let f = 0.02 + 0.98 * pow(1.0 - max(dot(v, w), 0.0), 5.0);
        let sicht = 1.0 / (1.0 + verdeckung(nv, m) + verdeckung(max(dot(n, q.hin), 0.01), m));
        aus.glanz += q.menge * min(exp(-0.5 * d2 / m) / (2.0 * PI * m) * f * sicht / (4.0 * max(nv, 0.03) * pow(hoch, 4.0)), 400.0);
    }
    aus.schein *= lampen_zusammen(deckt);
    return aus;
}

// Kleine Wellen von 1 bis 60 cm in duennem Wasser. Sie treiben mit der
// Stroemung, sonst staende das Glitzern auf auslaufenden Wellen still.
fn flachwellen(ver: Vertreter, dx: vec2f, dy: vec2f, tiefe: f32, tempo: f32, wind_da: f32) -> Windwellen {
    var w = Windwellen(vec2f(0.0), vec2f(0.0));
    let stark = (1.0 - wind_da) * (1.0 - ver.see) * smoothstep(0.0008, 0.015, tiefe)
        * (0.22 + 0.55 * smoothstep(0.05, 0.9, tempo));
    if stark < 0.01 { return w; }
    let d = textureSampleLevel(schaum_muster, licht_filter, meer_uv(ver.xz), 0.0);
    let wa = lage_a();
    let wb = 1.0 - wa;
    let ausgleich = 1.0 / sqrt(wa * wa + wb * wb);
    for (var k = 0; k < 2; k++) {
        // Die Kachel der kurzen Windwellen, einmal wie sie ist und einmal 4,3-mal
        // kleiner und quer dazu.
        let mass = select(1.0, 4.3, k == 1);
        for (var j = 0; j < 2; j++) {
            let g = select(wa, wb, j == 1) * ausgleich;
            if g < 0.12 { continue; }
            var p = (ver.xz + select(d.xy, d.zw, j == 1)) * mass;
            var px = dx * mass;
            var py = dy * mass;
            if k == 1 { p = p.yx; px = px.yx; py = py.yx; }
            let n = textureSampleGrad(wellen_neigung, wellen_filter, kachel_uv(p, 2), 2, kachel_uv(px, 2), kachel_uv(py, 2));
            var v = kachel_zurueck(n.xy, 2);
            if k == 1 { v = v.yx; }
            w.neigung += v * g * stark;
            w.streuung += max(n.zw - n.xy * n.xy, vec2f(0.0)) * g * g * stark * stark;
        }
    }
    return w;
}

// Schaum: rauh, weiss, leicht erhaben.
// Korn des dichten Schaums, hoechstens so fein wie ein Bildpunkt `punkt` in m: x bestimmt
// die Loecher, y die Helligkeit, beide um 0, z wie weit man einzelne Loecher noch sieht.
fn walzenkorn(ort: vec3f, punkt: f32) -> vec3f {
    let p = vec3f(0.83 * ort.x - 0.56 * ort.y, 0.83 * ort.y + 0.56 * ort.x, ort.z);
    let da = 1.0 - smoothstep(vec3f(0.045, 0.013, 0.0045), vec3f(0.130, 0.040, 0.0130), vec3f(punkt));
    var n = vec3f(0.0);
    if da.x > 0.0 { n.x = da.x * wuerfel_rauschen(p * 8.0); }
    if da.y > 0.0 { n.y = da.y * wuerfel_rauschen(p.yzx * 27.0 + 11.0); }
    if da.z > 0.0 { n.z = da.z * wuerfel_rauschen(p.zxy * 83.0 + 27.0); }
    return vec3f(0.62 * n.x + 0.45 * n.y + 0.15 * n.z, 0.25 * n.x + 0.45 * n.y + 0.45 * n.z, da.x);
}

// Wie dicht der Schaum ist, 1 in hohen Brechern.
var<private> schaum_dicht: f32 = 0.0;
fn schaum_licht(lage: Schaumlage, glatt: vec3f, seite: f32, schatten: vec3f, wesen: vec4f) -> vec3f {
    let relief = vec3f(-lage.neigung.x * seite, 0.0, -lage.neigung.y);
    let ns = normalize(glatt + relief);
    let nl = dot(ns, bild.sonne_dt.xyz);
    // Licht dringt in die Blasen ein und kommt auch an abgewandten Stellen hervor.
    // Dicker Schaum streut das Licht so oft, dass auch die Schattenseite hell
    // bleibt, in Aufnahmen rund drei Viertel so hell wie die Sonnenseite.
    let weich = mix(max((nl + 0.22) / 1.22, 0.0) + vec3f(0.05, 0.065, 0.07),
        max((nl + 0.75) / 1.75, 0.0) * vec3f(0.72) + vec3f(0.12, 0.135, 0.14), max(0.85 * wesen.w, 0.55 * lage.deckung));
    // Zwischen den weissen Waenden einer Kerbe kommt das Himmelslicht mehrfach
    // zurueck, sie wird deshalb nur wenig dunkler.
    // Im dichten Schaum kommt das Licht von allen Seiten. Nach der Normale allein wuerde
    // jede nach unten geneigte Stelle braun vom Sand davor.
    let nh = normalize(mix(ns, vec3f(0.0, 1.0, 0.0), 0.35 * schaum_dicht));
    let himmel = himmel_einstrahlung(nh) * wesen.y * lage.offen
        / (vec3f(1.0) - clamp(lage.weiss, vec3f(0.0), vec3f(0.95)) * (1.0 - lage.offen));
    return lage.weiss / PI * (sonne_einstrahlung() * schatten * weich + himmel);
}

// Mittlere Stroemung, mit der der Schaum treibt, siehe schaum.wgsl.
@group(3) @binding(24) var strom: texture_2d<f32>;
@group(3) @binding(25) var strom_fern: texture_2d<f32>;

// Tempo dessen, was man sieht. Der Schaum treibt langsamer als das Wasser
// zwischen ihm. Mit dem falschen Tempo verschmierte die zeitliche Glaettung sein
// Netz zu Straehnen.
fn tempo_im_bild(ver: Vertreter, f: vec4f, g: vec4f, deckung: f32) -> vec3f {
    let uv = meer_uv(ver.xz);
    var s = textureSampleLevel(strom, licht_filter, uv, 0.0).xy;
    if ver.fern > 0.0 { s = mix(s, textureSampleLevel(strom_fern, licht_filter, uv, 0.0).xy, ver.fern); }
    let quer = mix(g.zw, s * smoothstep(0.002, 0.008, f.y), deckung);
    return vec3f(quer.x * ver.seite, (f.x - f.z) / max(bild.sonne_dt.w, 1e-4), quer.y) * (1.0 - ver.see);
}

// --- Erster Zug: welcher Punkt der Flaeche im Bildpunkt vorn liegt -----------
//
// Die Dreiecke des Netzes sind oft schmaler als ein Bildpunkt. Rechnete jedes gleich
// seine Farbe, liefe der teure Shader je Vierergruppe mehrfach. Das Netz schreibt
// deshalb nur Ruhelage und Tiefe, die Farbe entsteht danach einmal je Bildpunkt.

@group(3) @binding(30) var wasser_ruhe: texture_2d<f32>;
@group(3) @binding(31) var wasser_tiefe: texture_depth_2d;
// Ruhelage, wo kein Wasser liegt. Gleich dem Startwert in `Wasser::zeichnen`.
const KEINE_RUHE = 1e9;

fn am_wasser() -> bool { return auge_stand.x > bild.auge_zeit.y - 0.3; }

@fragment fn wasser_lage(e: NetzAus) -> @location(0) vec2f {
    let auge = bild.auge_zeit.xyz;
    let weg = distance(auge, e.ort);
    let v = (auge - e.ort) / weg;
    if im_rumpf(e.ort) || abgehalten(e.ort + vec3f(0.0, e.faellt, 0.0)) { discard; }
    if am_wasser() {
        if weg < LINSE { discard; }
        let von_unten = linse_ueber(-v) < 0.0;
        // Weiter reicht unter Wasser kein Blick. `licht` legte sonst den Dunst der
        // Luft auf die ferne Unterseite, eine helle Linie am Horizont.
        if von_unten && weg > 50.0 { discard; }
        // Aus der Luft zeigt sich nie die Unterseite. Schiebt ein Kamm Netz ueber
        // das Auge, stuende sein Schaum sonst als Striche im Himmel.
        let seite = cross(dpdx(e.ort), dpdy(e.ort));
        if !von_unten && e.brecher <= 0.0 && e.ort.y > auge.y && dot(seite, v) * seite.y < 0.0 { discard; }
    }
    // Das letzte Bit von x sagt, ob hier ein Brecher steht.
    let x = (bitcast<u32>(e.ruhe.x) & 0xfffffffeu) | u32(e.brecher > 0.0);
    return vec2f(bitcast<f32>(x), e.ruhe.y);
}

// --- Zweiter Zug: Farbe je Bildpunkt -------------------------------------------

struct WasserFarbeAus {
    @builtin(frag_depth) tiefe: f32,
    @location(0) hell: vec4f,
    @location(1) bewegung: vec2f,
}

// Unterschied zum Nachbarn auf der Seite, wo dieselbe Flaeche weitergeht.
fn ruhe_schritt(p: vec2i, hier: vec2f, o: vec2i) -> vec2f {
    let a = textureLoad(wasser_ruhe, p - o, 0).xy;
    let b = textureLoad(wasser_ruhe, p + o, 0).xy;
    let links = hier - a;
    let rechts = b - hier;
    // Ohne Wasser nebenan ist der Unterschied riesig und faellt hier heraus.
    let d = select(rechts, links, dot(links, links) < dot(rechts, rechts));
    return select(vec2f(0.0), d, dot(d, d) < 1e12);
}

@fragment fn wasser_farbe(@builtin(position) pos: vec4f) -> WasserFarbeAus {
    var p = vec2i(pos.xy);
    var ruhe = textureLoad(wasser_ruhe, p, 0).xy;
    let da = ruhe.x < 0.5 * KEINE_RUHE;
    if !da {
        // Am Rand rechnet der Punkt fuer die Ableitungen seiner Nachbarn mit.
        p.x ^= 1;
        ruhe = textureLoad(wasser_ruhe, p, 0).xy;
        if ruhe.x >= 0.5 * KEINE_RUHE {
            p = vec2i(pos.xy) ^ vec2i(0, 1);
            ruhe = textureLoad(wasser_ruhe, p, 0).xy;
        }
        discard;
        if ruhe.x >= 0.5 * KEINE_RUHE { return WasserFarbeAus(0.0, vec4f(0.0), vec2f(0.0)); }
    }
    let t = textureLoad(wasser_tiefe, p, 0);
    let mitte = vec2f(p) + 0.5;
    let e = NetzAus(vec4f(mitte, t, 1.0), welt_aus_tiefe(mitte * bild.aufloesung.zw, max(t, 1e-7)),
        ruhe, f32(bitcast<u32>(ruhe.x) & 1u), 0.0);
    let b = wasser_bild(e, ruhe_schritt(p, ruhe, vec2i(1, 0)), ruhe_schritt(p, ruhe, vec2i(0, 1)));
    return WasserFarbeAus(t, b.hell, b.bewegung);
}

// `dx` und `dy` sind die Schritte der Ruhelage zum naechsten Bildpunkt.
fn wasser_bild(e: NetzAus, dx: vec2f, dy: vec2f) -> WasserAus {
    let auge = bild.auge_zeit.xyz;
    let weg = distance(auge, e.ort);
    let v = (auge - e.ort) / weg;
    // Beginnt der Strahl im Wasser, zeigt sich die Flaeche von unten.
    let von_unten = am_wasser() && linse_ueber(-v) < 0.0;
    // Liegt nebenan in der Vierergruppe eine andere Welle, gelten die Ableitungen
    // der Karte nicht.
    let fehl_x = dpdx(e.ruhe) - dx;
    let fehl_y = dpdy(e.ruhe) - dy;
    let treu_x = dot(fehl_x, fehl_x) < 0.5 * dot(dx, dx);
    let treu_y = dot(fehl_y, fehl_y) < 0.5 * dot(dy, dy);
    let hier = bildflaeche(e.ruhe);
    let ver = hier.v;
    let f = hier.f;
    // Am Rand liegt das Netz auf trockenem Sand. Dort endet die Arbeit gleich.
    if ver.see <= 0.0 && e.brecher <= 0.0 && f.y < 2e-4
        && schaum_an(ver).x < 0.01 { discard; }
    let g = gefaelle_bei(ver);

    // --- Neigung aus Loeser, Duenung und Windwellen
    var grob = g.xy * vec2f(ver.seite, 1.0);
    var s2 = vec2f(FEINE_STREUUNG * netz.rauh);
    var tiefe = f.y;
    if ver.see > 0.0 {
        let d = duenung(e.ruhe, netz.takt, 0.35 * max(length(dx), length(dy)));
        grob = mix(grob, d.neigung, ver.see);
        let da = lange_da(e.ruhe) * ver.see;
        if da > 0.0 {
            let l = lange_neigung(e.ruhe, dx, dy);
            grob += l.neigung * da;
            s2 += l.streuung * da * da;
        }
        s2 += d.rauheit * ver.see;
        tiefe = mix(tiefe, 2.0, ver.see);
    }
    let anteil = wellen_anteil(tiefe);
    s2 *= 0.15 + 0.85 * anteil.z;
    // Eine Front im Flachen ist im Loeser eine glatte schiefe Ebene, die als
    // Ganzes in der Sonne aufblitzte. In Wirklichkeit ist sie zerwuehlt.
    let flach = (1.0 - ver.see) * (1.0 - smoothstep(0.08, 0.30, f.y));
    s2 += 0.6 * dot(grob, grob) * flach;
    grob *= mix(1.0, 0.55, flach);
    // Im Lee legen sich die kurzen Wellen. Je kuerzer, desto
    // staerker haengen sie am Wind, darum faellt die Neigung schneller als er.
    var lee = vec2f(1.0);
    if hat_blatt() || kielwasser_fenster.lee[0].z > 0.0 { lee = mix(vec2f(1.0), lee_bei(e.ruhe), ver.see); }
    // Der Windschatten eines Schiffs ist klein. Wellen ab einem Meter laufen von der Seite
    // hinein, nur die kurzen sind schwaecher. Fehlten sie zu sehr, stuende dort die Sonne
    // als Scheibe, und jede abgewandte Flanke der Duenung risse die Glitzerbahn auf.
    let still = (1.0 - lee.y) / 0.75;
    var wind = windwellen(e.ruhe, dx, dy, anteil * (1.0 - still * vec3f(0.0, 0.10, 0.32)));
    let klein = flachwellen(ver, dx, dy, f.y, length(g.zw), anteil.z);
    if any(lee != vec2f(1.0)) {
        let glaetter = pow(lee.x, 1.5);
        wind.neigung *= glaetter;
        wind.streuung *= glaetter * glaetter;
        s2 -= FEINE_STREUUNG * netz.rauh * (0.15 + 0.85 * anteil.z) * (1.0 - glaetter * glaetter * (1.0 - 0.5 * still));
    }
    wind.neigung += klein.neigung * vec2f(ver.seite, 1.0);
    wind.streuung += klein.streuung;
    if ver.see < 1.0 { wind.neigung += ringe(e.ruhe) * (1.0 - ver.see); }
    // Ringe der Regentropfen, ohne Regen genau 0.
    // Die Wellen darunter verziehen sie.
    var regen = regen_ringe(e.ruhe + 0.05 * (grob + wind.neigung), dx, dy);
    if bild.regen.x > 0.02 { regen *= regen_frei(e.ort, vec3f(0.0, 1.0, 0.0), 0.0, 0.0); }
    wind.neigung += regen.xy;
    wind.streuung += vec2f(regen.z);
    // Wirbel im Kielwasser loeschen die kurzen Wellen. Was im Bild zu klein
    // wird, gilt als Rauheit.
    let kiel = kielwasser_bei(e.ruhe);
    if kiel.w > 0.0 || dot(kiel.yz, kiel.yz) > 0.0 {
        let ruhig = 1.0 - 0.5 * kielwasser_glatt(kiel);
        wind.neigung *= ruhig;
        wind.streuung *= ruhig * ruhig;
        s2 *= ruhig * ruhig;
        let klar = 1.0 - smoothstep(0.3, 1.2, max(length(dx), length(dy)));
        let schiff = kiel.yz * ver.see;
        grob += schiff * klar;
        s2 += 0.5 * schiff * schiff * (1.0 - klar * klar);
    }
    let neigung = grob + wind.neigung;
    s2 += wind.streuung;
    // Was die Neigung von Punkt zu Punkt springt, gehoert ebenfalls zur Rauheit.
    // Regenringe sind aufgeloest und zaehlen nicht dazu, sonst loeschten sie ihr
    // eigenes Spiegelbild.
    let ohne_ringe = neigung - regen.xy;
    let sprung_x = select(vec2f(0.0), dpdx(ohne_ringe), treu_x);
    let sprung_y = select(vec2f(0.0), dpdy(ohne_ringe), treu_y);
    s2 += 0.15 * min(sprung_x * sprung_x + sprung_y * sprung_y, vec2f(0.1));
    s2 = max(s2, vec2f(2.5e-4));

    // Im Brecher gilt je Bildpunkt der Querschnitt selbst, das Netz waere fuer
    // die Lippe zu grob.
    var welle = 0.0;
    var bogen = 0.0;
    var wesen = vec4f(1.0, 1.0, 0.0, 0.0);
    var milch = 0.0;
    var furche = 0.0;
    // x bis z Ort im Schaum in m, w Anteil der Ballen.
    var kornort = vec4f(0.0);
    var ballen_hoch = f.y;
    var fest = 0.0;
    var glatt = normalize(vec3f(-grob.x, 1.0, -grob.y));
    if e.brecher > 0.0 {
        let zeit = bild.auge_zeit.w;
        brecher_fetzen = true;
        brecher_nah = weg < 18.0;
        ballen_formen = false;
        ballen_da = 1.0 - smoothstep(vec2f(25.0, 8.0), vec2f(70.0, 22.0), vec2f(weg));
        let b = brecher_an(ver, ver.xz, f.x, zeit);
        brecher_fetzen = false;
        kornort = vec4f(0.0, 0.0, ballen_front.x, ballen_front.z);
        ballen_hoch = ballen_front.y;
        // Weit weg ist das Netz groeber als der Querschnitt. Schneidet der Kamm seine Ringe
        // schraeg, zeigte jede Masche eine andere Stelle, und die Walze bekam Streifen.
        let w = clamp(0.7 * max(length(dx), length(dy)), 0.008, clamp(0.005 * weg, 0.06, 0.6));
        // Erst der Ort mit demselben x, dessen Kamm ist noch gemerkt.
        let bz = brecher_an(ver, ver.xz + vec2f(0.0, w), f.x + g.y * w, zeit);
        let bx = brecher_an(ver, ver.xz + vec2f(w, 0.0), f.x + g.x * w, zeit);
        let quer = vec3f(w + bx.versatz.x - b.versatz.x, bx.hoehe - b.hoehe, bx.versatz.y - b.versatz.y);
        let laengs = vec3f(bz.versatz.x - b.versatz.x, bz.hoehe - b.hoehe, w + bz.versatz.y - b.versatz.y);
        let nb = cross(laengs, quer);
        if dot(nb, nb) > 1e-14 { glatt = normalize(nb) * vec3f(ver.seite, 1.0, 1.0); }
        // Unter der Lippe zeigt die Flaeche vom Betrachter weg. Der Schaum bekaeme dort das
        // Licht von hinten und leuchtete als heller Fleck mit harter Kante.
        let zugewandt = dot(glatt, v);
        if zugewandt < 0.1 && !von_unten { glatt = normalize(glatt + v * (0.1 - zugewandt)); }
        welle = b.gewicht;
        bogen = b.bogen;
        // In den tiefsten Furchen ist der Schaum duenn, und das Wasser schaut durch.
        wesen = vec4f(b.dicke, b.frei, b.glatt, b.weiss * (1.0 - 0.6 * smoothstep(0.45, 0.85, furche)));
        milch = b.milch * smoothstep(0.0, 0.5, b.gewicht);
    }
    // Auch ohne Lippe ist eine steile Front eine Wand aus Wasser: Licht kommt von
    // hinten hindurch, und Windwellen saessen darauf als senkrechte Streifen.
    var steil = smoothstep(0.35, 0.95, length(grob)) * (1.0 - ver.see) * smoothstep(0.05, 0.2, f.y)
        * (1.0 - smoothstep(25.0, 45.0, weg));
    // Steht der Spiegel schraeg, weil darunter ein Stein liegt, faellt das Wasser
    // ueber ihn hinab. Das ist zerrissen und weiss, keine glasige Wand.
    var sturz_weiss = 0.0;
    var haut = 1.0;
    // Auf flachem Wasser wirkt nichts davon, und das sind fast alle Bildpunkte.
    if ver.see < 1.0 && dot(g.xy, g.xy) > 0.06 {
        let sohle = sohle_gefaelle(e.ruhe);
        let am_stein = smoothstep(0.35, 0.9, sohle);
        sturz_weiss = am_stein * smoothstep(0.25, 0.7, length(g.xy)) * smoothstep(0.01, 0.05, f.y) * (1.0 - ver.see);
        steil *= 1.0 - am_stein;
        // An einer Felswand steigt das Wasser im Loeser als glatter Berg hoch. Dort
        // ist es ein zerrissener Schleier, durch den man den Stein sieht.
        let auf = smoothstep(0.7, 2.0, length(g.xy));
        if auf > 0.0 {
            var fels = -1000.0;
            for (var k = 0; k < 8; k++) {
                let w = f32(k) * 0.7854;
                fels = max(fels, stein_hoehe(e.ruhe + vec2f(cos(w), sin(w)) * select(0.7, 0.35, (k & 1) == 1)));
            }
            let nah = auf * smoothstep(-0.25, 0.05, fels - f.x);
            let q = vec3f(e.ort.x * 6.0, e.ort.y * 1.6 + bild.auge_zeit.w * 2.6, e.ort.z * 6.0);
            let straehne = 0.6 * wuerfel_rauschen(q) + 0.35 * wuerfel_rauschen(q * vec3f(2.7, 2.0, 2.7) + 5.0);
            haut = 1.0 - smoothstep(-0.15, 0.20, 1.5 * nah - 0.75 + 0.8 * straehne);
            sturz_weiss = max(sturz_weiss, nah);
        }
        // Eine steile Front im Flachen ist gebrochen, auch wo die Verfolgung der
        // Fronten abreisst. Sonst staende dort eine glasige Tafel in der Walze.
        // Faellt sie zur See hin ab, hat ein Fels sie zurueckgeworfen.
        var seicht = max(1.0 - smoothstep(0.8, 1.3, f.y), smoothstep(0.25, 0.55, g.y));
        // Im Sturm steht das Wasser ueberall hoeher. Dort ist jeder steile Wassersprung
        // gebrochen, sonst staende neben der Walze eine gruene Tafel.
        seicht = max(seicht, smoothstep(0.3, 2.0, netz.see.x) * smoothstep(0.40, 0.75, length(g.xy)));
        sturz_weiss = max(sturz_weiss, 1.3 * smoothstep(0.35, 0.70, length(g.xy)) * smoothstep(0.08, 0.20, f.y) * (1.0 - smoothstep(0.3, 0.8, welle)) * seicht);
        steil *= 1.0 - seicht;
    }
    if steil * (1.0 - welle) > 0.0 { wesen.x = mix(0.25, wesen.x, smoothstep(0.0, 0.3, welle)); }
    let wand = max(welle, steil);
    var n = normalize(glatt - vec3f(wind.neigung.x, 0.0, wind.neigung.y) * (1.0 - max(0.6 * welle, 0.9 * steil)));
    let n_auf = n;
    var nv = dot(n, v);
    // Abgewandte Flaechen sieht man nicht, sie stehen fuer ihre Nachbarn.
    if nv < 0.02 { n = normalize(n + v * (0.02 - nv)); nv = 0.02; }

    // Im Brecher laeuft das Muster ueber die gewoelbte Flaeche statt ueber die
    // gestreckten Ruhelagen. Dasselbe gilt fuer die Stufe im Loeser darunter.
    // Sie faellt mal zum Land, mal nach einem Fels zurueck zur See. Im
    // Flachen ist sie nur Zentimeter hoch, dort zoege der Versatz den Schaum zu Rippen.
    let steil_hier = length(g.xy);
    var muster = ver.xz + vec2f(0.0, bogen) + g.xy / max(steil_hier, 1e-4)
        * (1.2 * f.x * smoothstep(0.05, 0.13, f.y) * smoothstep(0.25, 0.8, steil_hier) * (1.0 - welle) * (1.0 - ver.see));
    // Weit draussen steht `ver.xz` fuer viele Orte. Das Kielwasser braucht den echten,
    // und seine Blasen sind feiner als die der Brandung.
    // Rauschen nur, wo ein Schiff Schaum hinterliess oder seine Bugwelle bricht.
    var luft = kielwasser_luft_bei(e.ruhe) * step(1.0, ver.see);
    // Was ueber das Schanzkleid schlaegt, ist zerrissen und weiss.
    luft.y = max(luft.y, 0.62 * step(1.0, ver.see) * smoothstep(0.0, 0.15, an_bord(e.ort).y));
    if ver.see >= 1.0 && (kiel.w > 0.25 || luft.y > 0.0) {
        // Wirbel verziehen das Netz, manche Oeffnung wird doppelt so gross wie andere.
        let q = vec3f(0.7 * e.ruhe, 7.5);
        muster = 1.4 * e.ruhe + 0.6 * vec2f(wuerfel_rauschen(q), wuerfel_rauschen(q + 19.0));
    }
    let kniehoch = 1.0 - smoothstep(0.35, 0.8, f.y);
    // Ohne verfolgte Walze steht hier die Wand des Loesers. Sie bekommt dieselben Ballen,
    // sonst saehe man, wo die Verfolgung abreisst.
    let ohne_walze = min(sturz_weiss, 1.0) * (1.0 - smoothstep(0.0, 0.4, welle)) * ballen_anteil(f.y);
    // Laengs zum Ufer laeuft jede Wand durch das Muster hindurch, ausser man kennt ihre
    // Front. Sonst zaehlt der Weg dort weniger.
    if ohne_walze > kornort.w {
        ballen_hoch = f.y;
        kornort = vec4f(0.0, 0.0, 0.3 * e.ort.z, ohne_walze);
    } else { kornort.z = e.ort.z - 0.88 * kornort.z; }
    kornort.x = e.ort.x;
    kornort.y = e.ort.y + 1.6 * bild.auge_zeit.w;
    if kornort.w > 0.004 {
        let stark = ballen_anteil(ballen_hoch);
        let d = clamp(0.003 * weg, 0.03, 0.12);
        let s = walzenballen(kornort.xyz, stark);
        let hang = vec3f(walzenballen(kornort.xyz + vec3f(d, 0.0, 0.0), stark).x, walzenballen(kornort.xyz + vec3f(0.0, d, 0.0), stark).x,
            walzenballen(kornort.xyz + vec3f(0.0, 0.0, d), stark).x) - s.x;
        furche = kornort.w * s.y;
        glatt = normalize(glatt - (hang - dot(hang, glatt) * glatt) / d * kornort.w);
    }
    if sturz_weiss > 0.05 {
        // Aufgeworfenes Wasser ist nie glatt, es stuerzt in Ballen.
        let q = vec3f(e.ort.x, e.ort.y + 1.5 * bild.auge_zeit.w, e.ort.z);
        let g1 = q * 3.1;
        let g2 = q * 8.3 + 4.0;
        let ballen = vec3f(wuerfel_rauschen(g1), wuerfel_rauschen(g1 + 21.0), wuerfel_rauschen(g1 + 43.0)) * 0.45
            + vec3f(wuerfel_rauschen(g2), wuerfel_rauschen(g2 + 21.0), wuerfel_rauschen(g2 + 43.0)) * 0.32;
        // Eine kniehohe Front ist im Loeser eine glatte Rampe. In Wirklichkeit rollt dort
        // ein Wulst aus Blasen, der sein Licht von allen Seiten bekommt. Als glatte
        // Schraege im Schatten sah er aus wie Glas.
        let g3 = q * 21.0 + 9.0;
        let fein_da = kniehoch * (1.0 - smoothstep(6.0, 14.0, weg));
        let krumen = vec3f(wuerfel_rauschen(g3), wuerfel_rauschen(g3 + 21.0), wuerfel_rauschen(g3 + 43.0)) * 0.55 * fein_da;
        glatt = normalize(mix(glatt, vec3f(0.0, 1.0, 0.0), 0.75 * kniehoch * min(sturz_weiss, 1.0))
            + (ballen + krumen) * min(sturz_weiss, 1.0));
    }
    // Auf See ist das Muster feiner, siehe oben.
    let fein = select(1.0, 1.4, ver.see >= 1.0);
    var lage = schaum_bei(ver, muster, (1.0 - ver.see) * (1.0 - 0.82 * wesen.z), max(max(smoothstep(0.22, 0.60, wesen.w), mix(0.76, 0.58, kniehoch) * min(sturz_weiss, 1.3)), 0.85 * luft.y), kielwasser_schaum(kiel),
        select(fein * dx, dpdx(muster), treu_x), select(fein * dy, dpdy(muster), treu_y));
    // Am Grund der tiefsten Furchen reisst der Schaum auf, darunter ist das Wasser gruen
    // und voller Blasen.
    lage.deckung *= 1.0 - 0.60 * smoothstep(0.50, 0.85, furche);
    // Hohe Brecher sind dichter, matter Schaum. Er spiegelt nichts, und sein Muster haengt an
    // der Walze statt am mitgezogenen Teppich.
    fest = smoothstep(0.05, 0.55, kornort.w * max(smoothstep(0.1, 0.6, wesen.w), min(sturz_weiss, 1.0)));
    schaum_dicht = fest;
    if fest > 0.0 {
        let k = walzenkorn(kornort.xyz, 1.2 * weg / bild.aufloesung.y);
        // Scharfe Loecher, fast nur in den Furchen. Flecken, keine Linien: Deshalb zaehlt
        // das Rauschen selbst und nicht seine Kerben.
        let loch = 1.0 - smoothstep(-0.04, 0.04, k.x + mix(0.95, 0.22, furche));
        lage.deckung = mix(lage.deckung, 1.0 - 0.55 * loch, fest);
        lage.weiss = mix(lage.weiss, vec3f(0.90, 0.92, 0.93) * (0.92 + 0.45 * k.y), fest);
        lage.offen = mix(lage.offen, 1.0 - 0.72 * furche, fest);
        // Fiele in den Kerben nur der blaue Himmel weg, blieben sie braun von der Sonne.
        wesen.y = mix(wesen.y, 1.0, 0.8 * fest);
        lage.neigung *= 1.0 - fest;
        lage.glanz *= 1.0 - fest;
        wesen.w = max(wesen.w, fest);
    }
    if ver.see > 0.0 || f.y > 0.2 {
        let vom_wind = seeschaum(e.ruhe, dx, dy, max(length(dx), length(dy)), ver.see, lee.x * lee.y);
        let weiss = vom_wind.x * mix(smoothstep(0.2, 0.9, f.y), 1.0, ver.see) * (1.0 - lage.deckung);
        let neu = weiss / max(weiss + lage.deckung, 1e-4);
        lage.weiss = mix(lage.weiss, vec3f(0.80, 0.82, 0.83) * mix(0.78, 1.0, vom_wind.y), neu);
        lage.offen = mix(lage.offen, mix(0.7, 1.0, vom_wind.y), neu);
        lage.deckung += weiss;
    }
    // Weg bis zur trockenen Kante, aus Tiefe und Gefaelle der Tiefe. Die Zellen sind
    // fuer einen Rand von zwei Zentimetern zu grob. Ein duenner Film hat fast kein Gefaelle und
    // liegt weit vor der Kante.
    let tief_hub = vec2f(select(0.0, dpdx(f.y), treu_x), select(0.0, dpdy(f.y), treu_y));
    let flaeche_da = dx.x * dy.y - dx.y * dy.x;
    let tief_auf = vec2f(tief_hub.x * dy.y - tief_hub.y * dx.y, tief_hub.y * dx.x - tief_hub.x * dy.x)
        / select(flaeche_da, 1e-12, abs(flaeche_da) < 1e-12);
    lage = mit_saum(lage, ver, (f.y - 0.0004) / max(length(tief_auf), 0.003), tief_auf / max(length(tief_auf), 1e-5), max(length(dx), length(dy)));
    // Steigt das Wasser, rueckt die Kante aufs Land, und die Blasen mit ihr.
    let steigt = (f.x - f.z) / max(bild.sonne_dt.w, 1e-4);
    let rueckt = -tief_auf / max(length(tief_auf), 1e-5) * clamp(steigt / max(length(tief_auf), 0.02), -1.5, 1.5);
    let kante_tempo = vec3f(rueckt.x * ver.seite, steigt, rueckt.y);
    // Hinter einem Schiff liegen die Blasen dicht unter der Flaeche, sie trueben
    // nicht die ganze Tiefe.
    let flaum = lage.blasen * step(1.0, ver.see);
    lage.blasen -= flaum;

    if von_unten {
        let vorher = mix(tempo_im_bild(ver, f, g, lage.deckung), kante_tempo, lage.rand);
        return WasserAus(vec4f(unterseite(e.ort, n_auf, -v, 0.5 * (s2.x + s2.y), lage, e.pos.xy), 1.0),
            bewegung_von(e.ort, e.ort - vorher * bild.sonne_dt.w));
    }

    // --- Dicke der Schicht
    let uv = e.pos.xy * bild.aufloesung.zw;
    let t_hinten = textureLoad(szene_tiefe, vec2u(e.pos.xy), 0);
    let hinten = welt_aus_tiefe(uv, max(t_hinten, 1e-7));
    var dicke = e.ort.y - hinten.y;
    // Ragt ein Kamm ueber das Auge, liegt der Himmel oder eine Klippe hinter ihm hoeher als er
    // selbst. Dann zaehlt der Weg bis dorthin, sonst gaelte die ganze Welle als hauchduenn.
    if dicke < 0.0 { dicke = distance(hinten, e.ort); }
    if haut < 1.0 {
        // Aufreissen darf der Schleier nur vor Fels, sonst klafft ein Loch bis auf
        // den Sand.
        haut = mix(1.0, haut, smoothstep(0.02, 0.10, hinten.y - boden_hoehe(hinten.xz))
            * (1.0 - smoothstep(0.4, 0.8, distance(hinten, e.ort))));
    }
    haut *= hier.rest;
    if ver.see < 1.0 {
        let feld = mix(f.y, dicke, smoothstep(0.004, 0.03, f.y));
        dicke = mix(feld, dicke, ver.see);
    }
    let deckung = max(smoothstep(0.0002, 0.003, dicke), smoothstep(0.02, 0.2, welle));
    if max(deckung, lage.deckung) * haut <= 0.01 { discard; }

    // Meniskus: Die letzten Zentimeter vor dem trockenen Rand woelben sich zum
    // Sand hinab, an Steinen zieht sich das Wasser hoch. Ein schmaler Saum
    // spiegelt dadurch eine andere Stelle des Himmels.
    let hub = vec2f(select(0.0, dpdx(dicke), treu_x), select(0.0, dpdy(dicke), treu_y));
    let det = dx.x * dy.y - dx.y * dy.x;
    let rand_da = (1.0 - smoothstep(0.0025, 0.0070, dicke)) * (1.0 - ver.see) * (1.0 - smoothstep(5.0, 12.0, weg))
        * (1.0 - lage.deckung)
        // Nur wo daneben wirklich trockener Sand liegt. Der Rand einer Welle, die
        // ueber einen alten Film laeuft, bekaeme sonst eine gerade Lichtlinie.
        * (1.0 - smoothstep(0.70, 0.97, f.w));
    if rand_da > 0.01 && abs(det) > 1e-12 {
        let auf = vec2f(hub.x * dy.y - hub.y * dx.y, hub.y * dx.x - hub.x * dy.x) / det;
        let am_stein = select(1.0, -1.0, stein_hoehe(hinten.xz) > boden_hoehe(hinten.xz) + 0.01);
        let kipp = auf / max(length(auf), 1e-4) * 0.5 * am_stein * rand_da * smoothstep(0.01, 0.05, length(auf));
        n = normalize(n - vec3f(kipp.x, 0.0, kipp.y));
        nv = max(dot(n, v), 0.02);
    }

    let l = bild.sonne_dt.xyz;
    // Duenne Flecken streuen wenige Millimeter weit, eine Walze mehrere Zentimeter. Ohne
    // Schaum bleibt der Halbschatten: Ein Spalt zwischen zwei Segeln laesst sonst einen
    // schnurgeraden grellen Streifen aufs Wasser.
    let streuweg = select(0.002, mix(0.008, 0.06, clamp(max(wesen.w, lage.deckung * lage.deckung), 0.0, 1.0)),
        lage.deckung > 0.05);
    // Zwischen den Ballen kommt weniger Sonne und weniger Himmel an.
    let im_schaum = sonne_im_schaum(e.ort + vec3f(0.0, 0.03, 0.0), streuweg, streumuster(e.pos.xy)) * (1.0 - 0.90 * furche);
    lage.offen *= 1.0 - 0.45 * furche;
    let schatten = im_schaum.g;
    if lage.deckung * haut > 0.975 {
        // Unter geschlossenem Schaum sieht man weder Grund noch Spiegelbild.
        let vorher = mix(tempo_im_bild(ver, f, g, lage.deckung), kante_tempo, lage.rand);
        let schein = feuer_auf_wasser(e.ort, glatt, vec2f(0.1), v, max(dot(glatt, v), 0.03), streumuster(e.pos.xy + 5.0)).schein;
        return WasserAus(vec4f(schaum_licht(lage, glatt, ver.seite, im_schaum, wesen) + lage.weiss / PI * schein, 1.0),
            bewegung_von(e.ort, e.ort - vorher * bild.sonne_dt.w));
    }

    // --- Brechung zum Grund
    var sanft = normalize(vec3f(-neigung.x, 1.0, -neigung.y) + vec3f(0.0, 0.4, 0.0));
    // Draussen verzerren auch die kurzen Wellen, was unter Wasser liegt. Ohne sie
    // haette ein Rumpf dort schnurgerade Kanten wie unter Glas.
    if ver.see >= 1.0 { sanft = normalize(n_auf + vec3f(0.0, 0.15, 0.0)); }
    let t = refract(-v, sanft, 1.0 / BRECHZAHL);
    // Der gebrochene Strahl laeuft schrittweise durch das Tiefenbild bis zum
    // ersten Treffer, hoechstens bis zum Sand. Ein Versatz allein aus der Tiefe
    // unter dem Bildpunkt zoege jeden Stein am Rand zu einer Saeule aus.
    let sandboden = boden_hoehe(e.ort.xz);
    // Vor einem Rumpf laeuft der Strahl meist unter ihm durch bis zum Sand. Wer ihn
    // kurz unter dem Rumpf abbricht, sieht den hellen Sand wie durch duennes Wasser.
    let vor_rumpf = ver.see >= 1.0 && hinten.y > sandboden + 0.4;
    let lot = max(e.ort.y - select(max(sandboden, hinten.y - 0.6), sandboden, vor_rumpf), 0.002);
    let weg_ab = min(lot / max(-t.y, 0.2), 20.0);
    let pixel = length((bild_uv(e.ort + t * weg_ab).xy - uv) * bild.aufloesung.xy);
    var ziel_uv = uv;
    var grund = hinten;
    // Durch die Wand eines Brechers sieht man den Himmel dahinter, nicht den Grund.
    // Auch ein kleiner Stein darf nicht zwischen zwei Schritte fallen, sonst erscheint
    // er mit jedem Schritt noch einmal.
    let teile = max(i32(ceil(lot / 0.025)), i32(ceil(pixel / 6.0)));
    let schritte = clamp(teile, 1, select(select(12, 3, weg > 25.0 && !vor_rumpf), 1, welle > 0.9));
    var verdeckt = false;
    var davor_uv = uv;
    var davor_luecke = weg - distance(hinten, auge);
    for (var i = 1; i <= schritte; i++) {
        let p = e.ort + t * weg_ab * f32(i) / f32(schritte);
        // Zum Bildrand hin laeuft der Versatz aus, denn dahinter fehlt der Grund. Er
        // bleibt unter einem Viertel des Abstands zum Rand, so wird der Grund dort
        // hoechstens auf das 1,33-Fache gestreckt.
        let versatz_uv = bild_uv(p).xy - uv;
        let platz = select(1.0 - uv, uv, versatz_uv < vec2f(0.0));
        let bedarf = abs(versatz_uv) / max(platz, vec2f(1e-4));
        let hin = uv + versatz_uv * (1.0 - exp(-0.25 / max(max(bedarf.x, bedarf.y), 1e-4)));
        let q = welt_aus_tiefe(hin, max(tiefe_bei(hin), 1e-7));
        let luecke = distance(p, auge) - distance(q, auge);
        if luecke >= 0.0 {
            var vor = vec2f(0.0, davor_luecke);
            var nach = vec2f(1.0, luecke);
            for (var k = 0; k < 4; k++) {
                let m = 0.5 * (vor.x + nach.x);
                let r = mix(davor_uv, hin, m);
                let strahl = e.ort + t * weg_ab * (f32(i) - 1.0 + m) / f32(schritte);
                let hier = distance(strahl, auge) - distance(welt_aus_tiefe(r, max(tiefe_bei(r), 1e-7)), auge);
                if hier < 0.0 { vor = vec2f(m, hier); } else { nach = vec2f(m, hier); }
            }
            // Auf einer Flaeche schrumpft die Luecke mit jeder Halbierung. Bleibt sie,
            // laeuft der Strahl hinter der Kante eines Steins durch.
            let sprung = nach.y - vor.y;
            // Was deutlich aus dem Wasser ragt, trifft er ebenfalls nie.
            let treffer = mix(davor_uv, hin, nach.x);
            if sprung > max(0.015, 0.3 * (luecke - davor_luecke))
                || welt_aus_tiefe(treffer, max(tiefe_bei(treffer), 1e-7)).y > e.ort.y + 0.03 {
                verdeckt = true;
                break;
            }
            ziel_uv = treffer;
            grund = welt_aus_tiefe(ziel_uv, max(tiefe_bei(ziel_uv), 1e-7));
            break;
        }
        ziel_uv = hin;
        grund = q;
        davor_uv = hin;
        davor_luecke = luecke;
    }
    // Der Sand ist nur ein Stueck weit gezeichnet. Dahinter steht im Bild der Himmel,
    // und als Grund genommen leuchtete er tuerkis durch die See.
    // Den Grund dicht hinter einem Stein sieht das Bild nicht. Seine Farbe kommt dann
    // von dort, wo der ungebrochene Blick ihn trifft, sein Ort bleibt der wahre. Der
    // letzte freie Bildpunkt vor dem Stein zoege sich zu Streifen und Kaestchen aus.
    if verdeckt {
        ziel_uv = uv;
        grund = e.ort + t * weg_ab;
    }
    // Steht dort der naechste Stein, faerbte er den Sand davor als dunkle Tafel. Dann
    // gilt der erste freie Sand vor beiden.
    if verdeckt && ver.see < 1.0 && hinten.y > boden_hoehe(hinten.xz) + 0.03 {
        let ganz = bild_uv(grund).xy - uv;
        for (var i = 1; i <= 5; i++) {
            let dort = uv + ganz * (1.0 + 0.4 * f32(i));
            let q = welt_aus_tiefe(dort, max(tiefe_bei(dort), 1e-7));
            if q.y < boden_hoehe(q.xz) + 0.01 {
                ziel_uv = dort;
                break;
            }
        }
    }
    let grund_fehlt = tiefe_bei(ziel_uv) <= 0.0;
    if grund_fehlt && !verdeckt { grund = e.ort + t * lot / max(-t.y, 0.2); }
    // Der gefundene Punkt liegt selten genau auf dem gebrochenen Strahl. Laenger
    // als bis zum Grund unter dieser Stelle ist der Weg aber nie viel.
    var s = min(distance(grund, e.ort), 1.25 * weg_ab);
    let ls = -refract(-l, vec3f(0.0, 1.0, 0.0), 1.0 / BRECHZAHL);
    let sonne_voll = sonne_einstrahlung() * max(l.y, 0.0);
    var im_wasser = schatten;
    let am_schiff = ver.see >= 1.0 && schiffsschatten_moeglich(e.ort.xz);
    if am_schiff {
        let dichte = (ABSORPTION.g + 4.0 * RUECKSTREUUNG.g) * (1.0 + max(-t.y, 0.1) / ls.y);
        im_wasser = sonne_in_der_tiefe(e.ort, t, ls, dichte, streumuster(e.pos.xy + 11.0));
    }
    let sonne = sonne_voll * im_wasser;
    let feuer = feuer_auf_wasser(e.ort, n, s2, v, nv, streumuster(e.pos.xy + 5.0));
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)) + feuer.schein;
    let ein_sonne = sonne * (1.0 - 0.02 - 0.98 * pow(1.0 - l.y, 5.0));
    let ein_himmel = himmel * 0.94;

    // Schwebender Sand truebt braun, Luftblasen trueben hell.
    let schweb = lage.schweb;
    let bb = RUECKSTREUUNG + schweb * vec3f(0.5, 0.36, 0.2) + lage.blasen * vec3f(0.9);
    let k = ABSORPTION + bb * 4.0 + schweb * vec3f(0.3, 0.6, 1.1);
    let boden_tief = min(max(e.ort.y - grund.y, 0.0), 1.25 * lot);
    let anteil_sonne = sonne / max(sonne + himmel, vec3f(1e-6));
    // Auf dem Weg durch truebes Wasser verwischt das Lichtnetz.
    var buendel = 1.0;
    if wand < 0.95 {
        buendel = mix(1.0, min(kaustik_bei(grund.xz), 5.0), exp(-(0.55 + schweb) * boden_tief))
            * feinnetz(grund.xz, ver.see, boden_tief, dx, dy);
    }
    let licht_unten = (1.0 - 0.75 * lage.schatten * (1.0 - smoothstep(0.05, 0.25, boden_tief))) * anteil_sonne * (ein_sonne / max(sonne, vec3f(1e-6))) * exp(-k * boden_tief / ls.y) * buendel
        + (1.0 - anteil_sonne) * 0.94 * exp(-k * boden_tief * 1.2);
    // Im Bild ohne Wasser glaenzt der nasse Grund zur Sonne hin. Unter Wasser gibt
    // es diesen Glanz nicht, er faerbte die See unter der Sonne tuerkis.
    var grund_hell = hell_bei(ziel_uv);
    if grund_fehlt { grund_hell = NASSER_SAND / PI * (sonne + himmel); }
    else if am_schiff && im_wasser < 0.995 && boden_tief > 0.3 {
        // Das Bild ohne Wasser zeigt auf dem Grund den scharfen Schatten des Schiffs. Auf
        // dem Weg nach oben verwischt ihn das Wasser ebenso.
        var summe = vec4f(grund_hell, 1.0);
        for (var i = 0; i < 5; i++) {
            let z = (f32(i) + streumuster(e.pos.xy + 23.0)) / 5.0;
            let w = z * 5.0 * 2.39996323 + 40.0 * streumuster(e.pos.yx + 31.0);
            let hin = bild_uv(grund + 0.35 * boden_tief * sqrt(z) * vec3f(cos(w), 0.0, sin(w))).xy;
            if any(hin != saturate(hin)) { continue; }
            // Nur was auch Grund ist, nicht der Rumpf daneben.
            if abs(welt_aus_tiefe(hin, max(tiefe_bei(hin), 1e-7)).y - grund.y) > 0.5 { continue; }
            summe += vec4f(hell_bei(hin), 1.0);
        }
        grund_hell = summe.rgb / summe.w;
    }
    let matt = 0.42 / PI * dot(sonne_einstrahlung() * max(l.y, 0.0) + himmel, vec3f(0.33));
    let zu_hell = dot(grund_hell, vec3f(0.33)) / max(matt, 1e-6);
    grund_hell *= mix(1.0, min(1.0, 1.0 / max(zu_hell, 1e-3)), smoothstep(0.01, 0.06, boden_tief));
    if ver.see >= 1.0 && grund.y > boden_hoehe(grund.xz) + 0.15 { grund_hell = wand_unter_wasser(grund_hell, ziel_uv, grund, v, ls); }
    var unten = grund_hell * licht_unten * exp(-k * s);
    // Die duenne Zunge fuehrt viele Gramm Sand je Liter mit. Von der Sonne
    // beschienene Koerner im Wasser sind heller und waermer als der nasse Grund.
    let koerner = (1.0 - exp(-22.0 * schweb * s)) * (1.0 - smoothstep(0.08, 0.35, tiefe));
    unten = mix(unten, vec3f(0.27, 0.205, 0.135) / PI * (ein_sonne + ein_himmel), koerner);
    // Luftblasen im obersten halben Meter werfen das Licht zurueck, das Wasser
    // darueber faerbt es tuerkis.
    unten = mix(unten, 0.45 * exp(-3.0 * ABSORPTION) / PI * (ein_sonne + ein_himmel), 0.6 * (1.0 - exp(-1.6 * luft.x)));
    unten = mix(unten, 0.75 * exp(-1.2 * ABSORPTION) / PI * (ein_sonne + ein_himmel), 0.55 * min(flaum, 1.0));
    if wand > 0.0 {
        // Durch Lippe und steile Flanke sieht man den Himmel dahinter.
        let durch = refract(-v, n, 1.0 / BRECHZAHL);
        var hinter = himmel_strahl(normalize(vec3f(durch.x, abs(durch.y) + 0.12, durch.z)));
        // Der Hof um die Sonne faellt nicht gebuendelt durch bewegtes Wasser. Er
        // faerbte sonst ganze Wellen vor der Sonne leuchtend gruen.
        let grenze = 1.6 / PI * dot(himmel, vec3f(0.33));
        hinter *= min(1.0, grenze / max(dot(hinter, vec3f(0.33)), 1e-6));
        // Nach unten gebrochen kommt das Licht aus dem Wasser vor dem Grund und
        // ist schwaecher. Der Uebergang bleibt weich, sonst stehen helle und
        // dunkle Tafeln nebeneinander.
        let hell_hinter = mix(0.16, 0.58, smoothstep(-0.95, 0.35, durch.y));
        // Unter der Lippe liegt ein Hohlraum, in den kaum Licht faellt.
        hinter *= wesen.y * wesen.y;
        let weg_durch = wesen.x * 3.5 + 0.05;
        unten = mix(unten, hinter * hell_hinter * exp(-(k + vec3f(0.22, 0.10, 0.16)) * weg_durch), wand);
        s = mix(s, min(s, weg_durch), wand);
        // Von hinten beschienen leuchtet der duenne Kamm gruen auf.
        let mu = max(dot(-v, l), 0.0);
        let durch_sonne = (0.10 + 0.9 * mu * mu) * exp(-vec3f(3.8, 0.5, 0.75) * wesen.x * 1.6);
        unten += sonne_einstrahlung() * schatten * durch_sonne * vec3f(0.013, 0.022, 0.017) * wand
            * (1.0 - 0.7 * wesen.w) * (1.0 - smoothstep(0.3, 0.9, abs(n.y)));
    }
    // Einfachstreuung laengs des Sichtwegs, Sonne und Himmel laufen mit.
    let ks = k * (1.0 + max(-t.y, 0.1) / ls.y);
    let streu = (ein_sonne + ein_himmel) * bb / (k + bb) * 0.33 / PI * 1.4 * (1.0 - exp(-ks * s));
    var innen = unten + streu;
    // Ein brechender Kamm ist voll feiner Luftblasen und leuchtet hell blaugruen, wie
    // auf Aufnahmen im Seitenlicht. Klares Wasser allein waere dort flaschengruen.
    if welle > 0.0 {
        let luft = welle * mix(0.30, 0.62, wesen.z) * (1.0 - 0.45 * smoothstep(-0.2, 0.6, wesen.y - 0.9));
        innen = mix(innen, vec3f(0.20, 0.40, 0.36) / PI * (0.75 * ein_sonne + ein_himmel) * max(wesen.y, 0.65), luft);
        innen = mix(innen, vec3f(0.50, 0.62, 0.58) / PI * (0.75 * ein_sonne + ein_himmel) * max(wesen.y, 0.5), 0.85 * milch);
    }

    // --- Spiegelung
    let sigma = sqrt(0.5 * (s2.x + s2.y));
    var fr = wasser_spiegelt(nv, sigma);
    // Flach gesehen zeigen sich vor allem die zugewandten Wellenflanken.
    // Ein duenner Film liegt glatt auf dem Sand und spiegelt den hellen Himmel
    // knapp ueber dem Horizont, nicht das Blau darueber.
    let zu = normalize(n + v * sigma * mix(0.15, 0.9, smoothstep(0.01, 0.10, max(f.y, ver.see))) * (1.0 - smoothstep(0.0, 3.0 * sigma + 0.05, nv)));
    var r = reflect(-v, zu);
    r = normalize(vec3f(r.x, abs(r.y) + 0.002, r.z));
    var oben = himmel_strahl_rau(r, sigma);
    // Unter Schaum und bei steilem Blick traegt die Spiegelung nichts bei. In der
    // Ferne verwischen die Wellen jedes Spiegelbild.
    let nah = 1.0 - smoothstep(35.0, 50.0, weg);
    if fr * (1.0 - lage.deckung) * nah > 0.06 && welle < 0.9 {
        // Ein Spiegelbild folgt den groesseren Wellen. Aus den Neigungen einzelner
        // Bildpunkte wuerde nur Korn.
        let ns = normalize(mix(zu, glatt, 0.55 * smoothstep(4.0, 14.0, weg)));
        // Wellen, die kleiner sind als ein Bildpunkt, ziehen das Bild eines Schiffs in
        // die Laenge. Ein einzelner Strahl zeigte es als scharf begrenzten Fleck. Nah am
        // Auge sieht man die Wellen einzeln, dort zerlegen sie das Bild.
        let streut = smoothstep(14.0, 27.0, weg);
        let schiff = ver.see >= 1.0 && schiff_im_weg(e.ort.xz, reflect(-v, ns).xz);
        let strahlen = select(1, 3, schiff && streut > 0.0);
        let zum_auge = normalize(vec3f(v.x, 0.0, v.z) + vec3f(1e-5, 0.0, 0.0));
        var summe = vec4f(0.0);
        for (var k = 0; k < strahlen; k++) {
            // Gleich verteilt ueber 1,7 Streuungen hat dieselbe Varianz wie die Wellen.
            let kipp = select(0.0, 1.73 * streut * sigma * (2.0 * (f32(k) + streumuster(e.pos.yx + 17.0)) / 3.0 - 1.0), strahlen > 1);
            var rs = reflect(-v, normalize(ns + zum_auge * kipp));
            rs.y = abs(rs.y) + 0.002;
            let treffer = spiegelung(e.ort + vec3f(0.0, 0.01, 0.0), normalize(rs), 0.03 + 0.012 * weg, schiff);
            summe += vec4f(treffer.rgb * treffer.a, treffer.a);
        }
        summe /= f32(strahlen);
        oben = mix(oben, summe.rgb / max(summe.a, 1e-4), summe.a * nah);
    }
    oben = flammen_im_spiegel(oben, e.ort, v, r);
    // Auf nassem Sand spiegelt bis zu dieser Tiefe schon dessen eigener Film, siehe
    // `licht`. Beide zusammen legten den Himmel doppelt auf und faerbten ihn violett.
    let eigen = mix(smoothstep(0.002, 0.010, f.y), 1.0, max(ver.see, welle));
    fr *= eigen * (1.0 - 0.6 * milch) * (1.0 - fest);
    // Auf duennem Wasser spiegelt der Film des Sands darunter und kennt keine Ringe.
    // Hier kommt nur dazu, was sie an seinem Spiegelbild aendern.
    if eigen < 1.0 && dot(regen.xy, regen.xy) > 1e-6 {
        let eben = normalize(n + vec3f(regen.x, 0.0, regen.y));
        let nv_eben = max(dot(eben, v), 0.02);
        let f_ring = 0.02 + 0.98 * pow(1.0 - nv, 5.0);
        let f_eben = 0.02 + 0.98 * pow(1.0 - nv_eben, 5.0);
        let r_ring = reflect(-v, n);
        let r_eben = reflect(-v, eben);
        let mehr = (1.0 - eigen) * (himmel_strahl_rau(vec3f(r_ring.x, abs(r_ring.y) + 0.002, r_ring.z), 0.02) * f_ring
            - himmel_strahl_rau(vec3f(r_eben.x, abs(r_eben.y) + 0.002, r_eben.z), 0.02) * f_eben);
        // `fr` ist hier klein. Der Grund wird dabei nie ganz schwarz.
        innen = max(innen + mehr, 0.3 * innen);
    }
    let glanz = eigen * sonnenglanz(n, s2 + 1.2e-5, v, nv) * step(0.0, dot(n, l)) * schatten * (1.0 - fest);

    var farbe = innen * (1.0 - fr) + oben * fr * wesen.y + sonne_einstrahlung() * min(glanz, 400.0) * (1.0 - 0.8 * rand_da)
        + eigen * feuer.glanz;

    let weiss = schaum_licht(lage, glatt, ver.seite, im_schaum, wesen) + lage.weiss / PI * feuer.schein;
    farbe = mix(farbe, weiss, lage.deckung);
    if lage.glanz > 0.0 {
        // Aussen spiegelt eine Blase die Sonne auf der einen Seite, ihre
        // Rueckwand auf der anderen.
        let halb = normalize(l + v);
        let vorn = max(dot(normalize(vec3f(lage.kuppel.x * ver.seite, 1.0, lage.kuppel.y)), halb), 0.0);
        let hinten_ = max(dot(normalize(vec3f(-lage.kuppel.x * ver.seite, 1.0, -lage.kuppel.y)), halb), 0.0);
        farbe += sonne_einstrahlung() * schatten * lage.glanz * (pow(vorn, max(500.0 / lage.punkt, 12.0)) * 9.0 + pow(hinten_, max(400.0 / lage.punkt, 12.0)) * 2.0) / max(lage.punkt, 1.0);
    }
    farbe = mix(hell_bei(uv), farbe, max(deckung, lage.deckung) * haut);

    let vorher = mix(tempo_im_bild(ver, f, g, lage.deckung), kante_tempo, lage.rand);
    // Ringe und der Blasenrand laufen schneller, als die Glaettung mittelt. Alpha ueber 1 sagt ihr, wie viel
    // das neue Bild dort zaehlt, sonst genau 1.
    let ringe_da = 0.45 * smoothstep(0.015, 0.10, length(regen.xy)) * (1.0 - lage.deckung);
    return WasserAus(vec4f(farbe, 1.0 + max(ringe_da, 0.45 * lage.rand)), bewegung_von(e.ort, e.ort - vorher * bild.sonne_dt.w));
}
