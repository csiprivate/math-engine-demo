// Grundbausteine der Stoffmuster. Setzt `zufall3` und `rauschen3` aus
// `gemeinsam.wgsl` voraus, dazu `stoff_raum` und `stoff_filter` aus
// raummuster.rs. Laengen in m, Farben linear.

// Entspricht `Stoffdaten` in daten.rs.
struct Stoffwerte {
    farbe_rauheit: vec4f,
    // w: Weg des Lichts im Stoff in mm.
    zweit_tiefe: vec4f,
    // w: Art der Naesse, 0 dicht, 1 Poren, 2 Faser, 3 Faktor.
    nass: vec4f,
    // w: 1 bei Metall.
    durchlicht_metall: vec4f,
    // x: Grundmuster, y: Nummer des Stoffs, zw: Hoehenspanne des Musters, siehe film.wgsl.
    muster: vec4u,
}

struct StoffOrt {
    // Ort im Stoff. Bei Holz und Rinde laeuft x in der Stammachse nach oben,
    // das Mark liegt bei y = z = 0. Bei Lava zeigt x in Fliessrichtung.
    p: vec3f,
    // Normale im selben Raum.
    n: vec3f,
    // Breite eines Bildpunkts auf der Flaeche in m.
    punkt: f32,
    // 0..1, je Stamm, Block oder Guss verschieden.
    saat: f32,
    // 0 frisch, 1 alt.
    alter: f32,
    // Wasser in den Poren der obersten Schicht, 0..1. Der freie Film zaehlt nicht.
    nass: f32,
    // Richtung der Schwerkraft im selben Raum, Laenge 1. Danach laufen Wasser,
    // Rost und Gruenspan.
    unten: vec3f,
}

struct StoffFlaeche {
    // Schon nass: Jede Schicht dunkelt nach ihrer eigenen Art.
    farbe: vec3f,
    rauheit: f32,
    // Erhebung in m, daraus kippt die Normale.
    hoehe: f32,
    // Anteil blanken Metalls. `farbe` ist dort die Spiegelfarbe.
    metall: f32,
    // Weggefilterte Streuung der Neigung, quadriert.
    streu: f32,
}

// --- Filterung ----------------------------------------------------------------

// Wie viel laenger der Bildpunkt auf der Flaeche ist als `StoffOrt.punkt`. Flach gesehen
// reicht er weit nach hinten. Farbe darf dort schaerfer sein, Hoehen nicht: Kuerzer als
// ein paar Laengen ergaeben sie in der Neigung ein Punktraster. Wer flach auf Boden
// schaut, setzt den Wert vor dem Muster.
var<private> stoff_flach: f32 = 1.0;

// 1, solange eine Welle dieser Laenge viele Bildpunkte breit ist. Bei zwei
// Bildpunkten je Welle ist sie ganz ausgeblendet.
fn stoff_sichtbar(welle: f32, punkt: f32) -> f32 { return 1.0 - smoothstep(0.2, 0.5, punkt / welle); }
// Dasselbe fuer Formen, die in die Hoehe gehen.
fn stoff_formsichtbar(welle: f32, punkt: f32) -> f32 { return 1.0 - smoothstep(0.1, 0.25, punkt / welle); }

// Standardabweichung von rauschen3().w, aus den Gewichten gerechnet:
// sqrt(8 a^2 b) mit a = 0,392 und b = 0,0297.
const STOFF_STREUUNG = 0.191;

struct StoffRausch {
    wert: f32,
    // Varianz, die durch die Filterung fehlt.
    fehlt: f32,
    // Derselbe Wert fuer die Hoehe: Wellen unter zehn Bildpunkten werden schwaecher, unter
    // vier fehlen sie. Aus schmaleren entstehen in der Neigung Punkte, die bei jeder
    // Bewegung kippen.
    glatt: f32,
}

// Abruf aus dem vorgerechneten Raummuster, `q` in Zellen, `eng` Bildpunkt durch
// Wellenlaenge. r hat eine Welle je Einheit, g zwei, b vier, a Naepfe. Die
// Kachel ist acht Einheiten weit. Sie liegt gedreht, darum wiederholt sich auf
// keiner Flaeche etwas sichtbar.
// Dreht das Raummuster gegen die Achsen des Stoffs.
const STOFF_DREH = mat3x3f(0.7486, 0.4913, -0.4451, -0.2963, 0.8513, 0.4329, 0.5932, -0.1922, 0.7817);
fn stoff_abruf(q: vec3f, eng: f32) -> vec4f {
    return textureSampleLevel(stoff_raum, stoff_filter, STOFF_DREH * q * 0.125, log2(max(16.0 * eng, 1.0)));
}
// 1 nah, 0 ab einem Bildpunkt von 28 mm. Dort gilt statt des Musters sein Mittel.
fn stoff_nah(punkt: f32) -> f32 { return 1.0 - smoothstep(0.014, 0.028, punkt); }
// Bildpunkt fuer weite Felder in der Ferne, allmaehlich doppelt so gross. Dort liest sonst
// jeder Bildpunkt eigene Texel des Raummusters, das kostet mehr als alles Uebrige.
fn stoff_fernpunkt(punkt: f32) -> f32 { return punkt * (1.0 + smoothstep(0.010, 0.028, punkt)); }
fn stoff_mischen(a: StoffFlaeche, b: StoffFlaeche, t: f32) -> StoffFlaeche {
    return StoffFlaeche(mix(a.farbe, b.farbe, t), mix(a.rauheit, b.rauheit, t), mix(a.hoehe, b.hoehe, t), mix(a.metall, b.metall, t), mix(a.streu, b.streu, t));
}

// Ein Wert mit der Streuung STOFF_STREUUNG. Bewusst ohne Ruecksprung fuer feine
// Wellen: Eine Verzweigung um jeden Abruf kostet nah mehr, als sie fern spart.
fn stoff_wert(q: vec3f, eng: f32) -> f32 { return stoff_abruf(q, eng).r; }
// Gefaelle desselben Rauschens zum Verbiegen, Streuung je Achse rund 0,85.
fn stoff_schub(q: vec3f, eng: f32) -> vec3f {
    let g = textureSampleLevel(stoff_gefaelle, stoff_filter, STOFF_DREH * q * 0.125, log2(max(16.0 * eng, 1.0))).xyz;
    return g * STOFF_DREH;
}

// Rauschen mit eigener Wellenlaenge je Achse. Die kuerzeste entscheidet, wann
// es verschwindet. Was fehlt, geht als Varianz weiter.
fn stoff_rausch(p: vec3f, wellen: vec3f, punkt: f32) -> StoffRausch {
    let kurz = min(wellen.x, min(wellen.y, wellen.z));
    let an = stoff_sichtbar(kurz, punkt);
    let fehlt = STOFF_STREUUNG * STOFF_STREUUNG * (1.0 - an * an);
    if an <= 0.0 { return StoffRausch(0.0, fehlt, 0.0); }
    let wert = stoff_abruf(p / wellen, punkt / kurz).r;
    return StoffRausch(an * wert, fehlt, stoff_formsichtbar(kurz, punkt) * wert);
}

// Mehrere Lagen, jede halb so lang und halb so stark. Je drei kommen aus einem
// Abruf.
fn stoff_lagen(p: vec3f, wellen: vec3f, anzahl: i32, punkt: f32) -> StoffRausch {
    const STAERKE = vec3f(1.0, 0.5, 0.25);
    var summe = StoffRausch(0.0, 0.0, 0.0);
    var staerke = 1.0;
    var q = p / wellen;
    var eng = punkt / min(wellen.x, min(wellen.y, wellen.z));
    for (var i = 0; i < anzahl; i += 3) {
        let an = (1.0 - smoothstep(vec3f(0.2), vec3f(0.5), eng * vec3f(1.0, 2.0, 4.0)));
        let da = STAERKE * staerke * step(vec3f(0.5, 1.5, 2.5), vec3f(f32(anzahl - i)));
        if staerke * an.x > 0.01 {
            let wellen_da = stoff_abruf(q, eng).rgb * da;
            summe.wert += dot(wellen_da, an);
            summe.glatt += dot(wellen_da, 1.0 - smoothstep(vec3f(0.1), vec3f(0.25), eng * vec3f(1.0, 2.0, 4.0)));
        }
        summe.fehlt += STOFF_STREUUNG * STOFF_STREUUNG * dot(da * da, 1.0 - an * an);
        staerke *= 0.125;
        q = 7.7 * q + 3.17;
        eng *= 7.7;
    }
    return summe;
}

// Feines, ausgefranstes Feld fuer Raender. Zu einem groben Feld gezaehlt macht es
// aus einem glatten Umriss Buchten, Zungen und einzelne Punkte davor.
fn stoff_fransen(p: vec3f, punkt: f32) -> StoffRausch { return stoff_lagen(p + 31.0, vec3f(0.0110), 4, punkt); }

// Flaechenanteil, auf dem `wert` ueber `grenze` liegt. Fehlende Streuung macht
// den Uebergang breiter, statt den Anteil zu verfaelschen.
fn stoff_deckung(r: StoffRausch, grenze: f32, weich: f32) -> f32 {
    let halb = sqrt(weich * weich + 3.2 * r.fehlt) + 1e-5;
    return smoothstep(grenze - halb, grenze + halb, r.wert);
}

// Stufe einer Schicht: 0 davor, 1 darauf, `d` Abstand zum Rand in m. Sie ist
// mindestens drei Bildpunkte breit. Schmalere Stufen zerfallen in der Normale zu
// gestrichelten Umrissen.
fn stoff_stufe(d: f32, breit: f32, punkt: f32) -> f32 {
    let halb = max(0.5 * breit, 1.5 * punkt);
    return smoothstep(-halb, halb, d);
}

// Anteil einer Linie mit halber Breite `halb` am Bildpunkt im Abstand `d`.
fn stoff_linie(d: f32, halb: f32, punkt: f32) -> f32 {
    let b = max(punkt, 1e-6);
    return clamp((min(d + 0.5 * b, halb) - max(d - 0.5 * b, -halb)) / b, 0.0, 1.0);
}

// Schmale Spalten entlang der Nullstellen eines Rauschens mit der kuerzesten
// Wellenlaenge `welle`. Fern bleibt der Anteil der Werte unter `weit`.
fn stoff_spalt(r: StoffRausch, welle: f32, weit: f32, punkt: f32) -> f32 {
    let da = 1.0 - smoothstep(0.0, 2.0 * weit, abs(r.wert));
    return mix(0.8 * weit / STOFF_STREUUNG, da, stoff_sichtbar(welle, punkt));
}

// Neigungsstreuung eines Reliefs mit Ausschlag `hoch`, das zu (1 - an) fehlt.
// Der Vorfaktor ist geschaetzt.
fn stoff_streu(hoch: f32, welle: f32, an: f32) -> f32 {
    let s = 0.85 * hoch / welle;
    return s * s * (1.0 - an * an);
}

// --- Zellen -------------------------------------------------------------------

struct StoffZelle {
    // Abstand zum Zellpunkt und zur Zellgrenze in Zellweiten.
    mitte: f32,
    rand: f32,
    wahl: vec3f,
    // Einheitsvektor quer zur naechsten Grenze.
    quer: vec3f,
    // Weg zum Zellpunkt in Zellweiten.
    weg: vec3f,
}

// Unregelmaessige Zellen mit Weite 1.
fn stoff_zellen(p: vec3f, saat: i32) -> StoffZelle {
    let i = vec3i(floor(p));
    var nah = 1e9;
    var zweit = 1e9;
    var zum_nahen = vec3f(0.0);
    var zum_zweiten = vec3f(0.0);
    var wahl = vec3i(0);
    for (var k = 0; k < 27; k++) {
        let z = i + vec3i(k % 3, (k / 3) % 3, k / 9) - 1;
        let v = vec3f(z) + 0.1 + 0.8 * zufall3(z + vec3i(saat, 0, 0)) - p;
        let d = dot(v, v);
        if d < nah {
            zweit = nah; zum_zweiten = zum_nahen;
            nah = d; zum_nahen = v; wahl = z;
        } else if d < zweit { zweit = d; zum_zweiten = v; }
    }
    // Abstand zur Mittelebene der beiden naechsten Punkte.
    let weg = zum_zweiten - zum_nahen;
    let lang = max(length(weg), 1e-4);
    return StoffZelle(sqrt(nah), 0.5 * (zweit - nah) / lang, zufall3(wahl + vec3i(saat, 977, 0)), weg / lang, zum_nahen);
}

struct StoffNetz {
    // Anteil der Fuge am Bildpunkt, scharf begrenzt.
    fuge: f32,
    // Dasselbe Mittel, aber vom Grund zum doppelten Abstand auslaufend.
    schatten: f32,
    // Form der Mulde, 1 am Grund, 0 ab dem doppelten Abstand und in der Ferne.
    mulde: f32,
    // Zufall je Zelle.
    wahl: f32,
    // Abstand zur Fuge in m.
    abstand: f32,
    // Richtung zur Fuge, Laenge 1.
    quer: vec3f,
}

// Fugennetz zwischen Zellen, `weite` je Achse und `halb` in m. Fern bleibt der
// Flaechenanteil: Bei zufaelligen Zellen kommen rund 2,9 Flaecheneinheiten Grenze
// auf eine Zelle, bei langen Saeulen noch 2 je Laenge.
fn stoff_netz(p: vec3f, weite: vec3f, halb: f32, punkt: f32, saat: i32) -> StoffNetz {
    let kurz = min(weite.x, min(weite.y, weite.z));
    let lang = max(weite.x, max(weite.y, weite.z));
    let an = stoff_sichtbar(kurz, punkt);
    let summe = min((4.0 + 1.8 * kurz / lang) * halb / kurz, 2.0);
    // An Ecken decken sich Fugen.
    let mittel = summe * (1.0 - 0.25 * summe);
    if an <= 0.0 { return StoffNetz(mittel, mittel, 0.0, 0.5, 0.2 * kurz, vec3f(0.0)); }
    let z = stoff_zellen(p / weite, saat);
    // In gestreckten Zellen zaehlt der Abstand in m, sonst wuerden Querfugen um
    // die Streckung breiter.
    let d = z.rand / length(z.quer / weite);
    let t = max(1.0 - d / max(2.0 * halb, 1e-6), 0.0);
    let nah = stoff_sichtbar(max(4.0 * halb, 1e-6), punkt);
    let fuge = stoff_linie(d, halb, punkt);
    return StoffNetz(mix(mittel, fuge, an), mix(mittel, mix(fuge, t, nah), an), t * t * nah, mix(0.5, z.wahl.x, an), mix(0.2 * kurz, d, an), normalize(z.quer / weite));
}

// Aneinanderstossende Naepfe mit scharfen Graten dazwischen: 0 am Grund, rund 0,6
// am Grat. Fern bleibt das Mittel.
fn stoff_naepfe(p: vec3f, weite: f32, punkt: f32) -> f32 {
    let an = stoff_sichtbar(weite, punkt);
    if an <= 0.0 { return 0.24; }
    return mix(0.24, stoff_abruf(p / weite, punkt / weite).a, an);
}

// Flache Dellen, die weich ineinander uebergehen wie Hammerschlaege: 0 am Grund,
// rund 0,35 zwischen ihnen. `hart` 6 bis 11, kleiner heisst weichere Grate. Fern
// bleibt das Mittel.
fn stoff_dellen(p: vec3f, weite: f32, hart: f32, punkt: f32, saat: i32) -> f32 {
    let an = stoff_sichtbar(weite, punkt);
    if an <= 0.0 { return 0.17; }
    let q = p / weite;
    let i = vec3i(floor(q));
    var summe = 0.0;
    for (var k = 0; k < 27; k++) {
        let z = i + vec3i(k % 3, (k / 3) % 3, k / 9) - 1;
        let h = zufall3(z + vec3i(saat, 0, 0));
        let v = vec3f(z) + 0.15 + 0.7 * h - q;
        // Jeder Schlag sitzt verschieden tief.
        summe += exp(-hart * (dot(v, v) + 0.15 * fract(h.x * 57.0)));
    }
    return mix(0.17, clamp(-log(max(summe, 1e-9)) / hart + 0.172 - 0.012 * hart, 0.0, 0.6), an);
}

// Senkrechte Laeufer von `breit` Breite. Auf waagrechten Flaechen laeuft nichts.
fn stoff_laeufer(p: vec3f, o: StoffOrt, breit: f32, lang: f32) -> StoffRausch {
    let steil = sqrt(max(1.0 - dot(o.n, o.unten) * dot(o.n, o.unten), 0.0));
    let t = dot(p, o.unten);
    let quer = (p - t * o.unten) + 0.42 * breit * stoff_schub(p / (2.5 * breit), o.punkt / (2.5 * breit));
    var summe = StoffRausch(0.0, 0.0, 0.0);
    var staerke = steil;
    var weite = breit;
    for (var i = 0; i < 3; i++) {
        let r = stoff_rausch(quer / weite + o.unten * (t / lang) + 7.0 * f32(i), vec3f(1.0), o.punkt / weite);
        summe.wert += staerke * r.wert;
        summe.fehlt += staerke * staerke * r.fehlt;
        summe.glatt += staerke * r.glatt;
        staerke *= 0.65;
        weite *= 0.42;
    }
    return summe;
}

// Punkte in der Ebene: x Abstand zum naechsten in Zellweiten, y Zufall.
fn stoff_punkte(p: vec2f, saat: i32) -> vec2f {
    let i = vec2i(floor(p));
    var nah = 1e9;
    var wahl = 0.0;
    for (var k = 0; k < 9; k++) {
        let z = i + vec2i(k % 3, k / 3) - 1;
        let h = zufall3(vec3i(z, saat));
        let d = distance(vec2f(z) + 0.15 + 0.7 * h.xy, p);
        if d < nah { nah = d; wahl = h.z; }
    }
    return vec2f(nah, wahl);
}

// --- Naesse, Rauheit, Normale -------------------------------------------------

// Wie `Naesse::farbe` in naesse.rs. Der freie Film kommt getrennt dazu.
fn stoff_nass(s: Stoffwerte, trocken: vec3f, saettigung: f32) -> vec3f {
    let q = clamp(saettigung, 0.0, 1.0);
    switch u32(s.nass.w + 0.5) {
        case 1u: {
            let p = s.nass.x * q;
            return (1.0 - 0.02 * q) * (1.0 - p) * trocken / (1.0 - p * trocken);
        }
        case 2u: { return pow(max(trocken, vec3f(1e-5)), vec3f(1.0 + s.nass.x * q)); }
        case 3u: { return trocken * mix(vec3f(1.0), s.nass.xyz, q); }
        default: { return trocken; }
    }
}

// Verlorene Neigung macht die Flaeche rauher, Farbe und Rauheit bleiben gueltig.
fn stoff_fertig(f: StoffFlaeche) -> StoffFlaeche {
    var g = f;
    let r = clamp(f.rauheit, 0.02, 1.0);
    g.rauheit = clamp(pow(r * r * r * r + 2.0 * max(f.streu, 0.0), 0.25), 0.02, 1.0);
    g.farbe = clamp(f.farbe * (1.0 - 0.45 * stoff_verdeckt), vec3f(0.0), vec3f(1.0));
    return g;
}

// Normale aus dem Gefaelle der Erhebung im Bild (Mikkelsen 2010). Nur im
// Bildteil.
fn stoff_normale(ort: vec3f, normale: vec3f, hoehe: f32) -> vec3f {
    let px = dpdx(ort);
    let py = dpdy(ort);
    let rx = cross(py, normale);
    let ry = cross(normale, px);
    let det = dot(px, rx);
    let steigt = sign(det) * (dpdxFine(hoehe) * rx + dpdyFine(hoehe) * ry);
    let kipp = steigt / max(abs(det), 1e-12);
    // Steile Kanten laufen weich gegen 50 Grad.
    return normalize(normale - kipp / sqrt(1.0 + dot(kipp, kipp) / 1.44));
}
