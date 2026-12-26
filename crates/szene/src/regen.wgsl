// Naesse durch Regen, je Klasse gleich im ganzen Gebiet. Bedeutung und Nummern
// stehen in szene::regen.

const NASS_SAND = 0u;
const NASS_ERDE = 1u;
const NASS_HUMUS = 2u;
const NASS_FELS = 3u;
const NASS_POROES = 4u;
const NASS_HOLZ = 5u;
const NASS_TUCH = 6u;
const NASS_LAUB = 7u;
const NASS_DICHT = 8u;

// Richtung, in der die Tropfen fallen. Der Wind nimmt sie mit, in Bodennaehe mit drei
// Vierteln seiner Staerke in 10 m Hoehe, wie `REGENWIND` im Spiel.
fn regen_richtung() -> vec3f {
    let tempo = 9.65 - 10.3 * exp(-0.6 * max(bild.regen.y, 1.0));
    return normalize(vec3f(0.75 * bild.regenwind.x, -tempo, 0.75 * bild.regenwind.y));
}

// Wie viel Regen eine Flaeche mit dieser Normale abbekommt, 0 bis 1. An
// senkrechten Waenden laeuft Wasser von oben nach, Unterseiten bleiben trocken.
fn regen_trifft(n: vec3f) -> f32 {
    return smoothstep(-0.70, -0.05, dot(n, -regen_richtung()));
}

// Kommt der Regen bis zu dieser Stelle in der Welt? 1 im Freien, 0 unter Dach oder
// Ueberhang, dazwischen am weichen Rand der Traufe und unter lichtem Laub. Die Karte
// reicht rund 12 m weit, dahinter gilt 1. `krone` ist der Anteil des Himmels, den
// Baumkronen verdecken: Unter ihnen tropft es nach dem ersten Millimeter durch.
// `herum` ist die Strecke in m, die das Wasser an der Rueckseite einer Kante herablaeuft,
// 0 bei Waenden, die innen trocken bleiben sollen.
fn regen_frei(ort: vec3f, n: vec3f, krone: f32, herum: f32) -> f32 {
    let q = bild.in_regenkarte * vec4f(ort, 1.0);
    if q.w <= 0.0 { return 1.0; }
    let rand = max(abs(q.x), abs(q.y));
    if rand >= 0.98 { return 1.0; }
    let mass = vec2f(textureDimensions(tiefe_im_regen));
    let mitte = (q.xy * vec2f(0.5, -0.5) + 0.5) * mass;
    let zu = dot(n, -regen_richtung());
    let weit = 4.0 * clamp(zu, 0.15, 1.0);
    // Wie die Flaeche selbst in der Karte ansteigt, in Tiefe je Kartenpunkt. Ein blosser
    // Zuschlag liesse an steilen Waenden den Regen durchs Deck.
    let m = bild.in_regenkarte;
    let rechts = vec3f(m[0].x, m[1].x, m[2].x);
    let hinauf = vec3f(m[0].y, m[1].y, m[2].y);
    let tiefer = vec3f(m[0].z, m[1].z, m[2].z);
    var steigt = vec2f(0.0);
    if zu > 0.05 {
        let quer = vec2f(dot(n, rechts) / dot(rechts, rechts), dot(n, hinauf) / dot(hinauf, hinauf));
        steigt = -quer * vec2f(2.0, -2.0) / mass * dot(tiefer, tiefer) / dot(n, tiefer);
    }
    let spiel = select(max(herum, 0.005), 0.02 + 0.25 * herum + 0.004 / max(zu, 0.05), zu > 0.05);
    var frei = 0.0;
    for (var k = 0; k < 5; k++) {
        let w = 1.2566 * f32(k) + 0.4;
        let i = floor(mitte + weit * vec2f(cos(w), sin(w)));
        let selbst = q.z + dot(steigt, i + 0.5 - mitte);
        let davor = (textureLoad(tiefe_im_regen, vec2i(i), 0) - selbst) * 128.0;
        frei += 0.2 * (1.0 - smoothstep(spiel, 1.6 * spiel, davor));
    }
    frei = max(frei, smoothstep(0.05, 0.4, krone) * smoothstep(0.4, 1.0, bild.boden.z));
    return mix(frei, 1.0, smoothstep(0.85, 0.98, rand));
}

// x Saettigung, y Deckkraft des Films, z Anteil unter Pfuetzen, w deren Tiefe in m.
fn regen_nass(klasse: u32, n: vec3f) -> vec4f {
    let w = bild.nass[klasse];
    if w.x + w.y <= 0.0 { return vec4f(0.0); }
    let da = regen_trifft(n);
    // Pfuetzen stehen nur auf fast ebenen Flaechen.
    return vec4f(w.xy * da, w.z * smoothstep(0.90, 0.985, n.y), w.w);
}

// Anteil der Flaeche, den bei so viel mm Regen schon ein Tropfen getroffen hat. Je mm
// fallen rund 240 000 Tropfen auf den Quadratmeter, jeder naesst rund 40 mm2.
fn regen_getroffen(mm: f32) -> f32 { return 1.0 - exp(-9.0 * mm); }

// Die ersten Tropfen als einzelne Flecken, bis alles nass ist. `p` haengt am Ding in m,
// `breit` ist die Breite eines Bildpunkts dort in m. Kugeln in einem Raster schneiden
// jede Flaeche, gleich wie sie liegt. Verdunstet das Wasser, verschwinden sie einzeln.
fn regen_fleck(p: vec3f, getroffen: f32, breit: f32) -> f32 {
    if getroffen <= 0.001 { return 0.0; }
    let voll = smoothstep(0.70, 0.985, getroffen);
    if voll >= 1.0 { return 1.0; }
    let fern = smoothstep(0.004, 0.014, breit);
    var da = 0.0;
    if fern < 1.0 {
        var feld = 0.0085;
        var ort = p;
        for (var k = 0; k < 3; k++) {
            // Jede Lage steht schief zur vorigen, sonst reihen sich die Flecken auf.
            ort = vec3f(0.36 * ort.x + 0.48 * ort.y - 0.80 * ort.z, -0.80 * ort.x + 0.60 * ort.y, 0.48 * ort.x + 0.64 * ort.y + 0.60 * ort.z);
            let q = ort / feld + 17.3 * f32(k);
            let c = vec3i(floor(q));
            let z = zufall3(c + vec3i(4099 * k, 0, 0));
            if z.x < getroffen {
                let y = zufall3(c + vec3i(4099 * k, 7919, 0));
                let r = 0.24 + 0.22 * z.y * z.y;
                let d = distance(fract(q), 0.5 + (y - 0.5) * (1.0 - 2.0 * r));
                let rand = 0.5 * breit / feld;
                da = max(da, 1.0 - smoothstep(0.78 * r - rand, r + rand, d));
            }
            feld *= 1.6;
        }
    }
    return max(mix(da, getroffen, fern), voll);
}

// Wasser in mm, wenn die Poren der obersten Schicht voll sind, und im vollen Film, je
// Klasse. Aus wetter::wasser.
const REGEN_FASST = array<vec2f, 9>(vec2f(21.0, 0.10), vec2f(27.0, 0.15), vec2f(31.0, 0.35), vec2f(0.15, 0.11),
    vec2f(5.0, 0.15), vec2f(1.2, 0.13), vec2f(0.7, 0.10), vec2f(0.0, 0.15), vec2f(0.0, 0.09));

// Wie `regen_nass`, aber mit einzelnen Flecken, solange noch nicht alles getroffen ist.
// `frei` kommt aus `regen_frei`.
fn regen_nass_fein(klasse: u32, n: vec3f, p: vec3f, breit: f32, frei: f32) -> vec4f {
    let roh = bild.nass[klasse];
    if roh.x + roh.y <= 0.0 { return vec4f(0.0); }
    let da = regen_trifft(n) * frei;
    if da <= 0.0 { return vec4f(0.0); }
    var w = vec4f(roh.xy * da, roh.z * smoothstep(0.90, 0.985, n.y) * frei, roh.w);
    if klasse <= NASS_HUMUS {
        // Loser Boden saugt zuerst den obersten Millimeter voll.
        let fleck = regen_fleck(p, regen_getroffen(bild.boden.z * da), breit);
        return vec4f(max(w.x, 0.82 * fleck), w.y * fleck, w.zw);
    }
    // Stein und Lack fassen weniger als den halben Millimeter, nach dem die Flecken
    // ineinanderlaufen. Bei ihnen zaehlt, wie voll sie sind.
    let fasst = REGEN_FASST[klasse];
    let getroffen = regen_getroffen(dot(fasst, roh.xy) * da * max(1.0, 0.5 / (fasst.x + fasst.y)));
    // Das Wasser steckt in den Flecken, nicht dazwischen.
    let dicht = regen_fleck(p, getroffen, breit) / max(getroffen, 0.02);
    w.x = min(w.x * dicht, 1.0);
    w.y = min(w.y * dicht, 1.0);
    return w;
}

// Klare Tropfen auf einem Blatt mit Wachsschicht. `p` haengt am Blatt in m, `z` ist sein
// eigener Zufall, `menge` das Wasser darauf 0 bis 1, `sammelt` 1 an Mittelrippe und Spitze.
// x: Hoehe der Woelbung in m, y: Anteil des Bildpunkts unter Tropfen.
fn regen_perlen(p: vec2f, z: f32, menge: f32, sammelt: f32, breit: f32) -> vec2f {
    let nah = 1.0 - smoothstep(0.0010, 0.0030, breit);
    if nah <= 0.0 || menge <= 0.01 { return vec2f(0.0); }
    var aus = vec2f(0.0);
    var feld = 0.0125;
    for (var k = 0; k < 2; k++) {
        let q = p / feld + vec2f(0.37, 0.71) * f32(k);
        let c = vec3i(vec2i(floor(q)), i32(z * 4096.0) + 8191 * k);
        let w = zufall3(c);
        if w.x < menge * mix(0.30, 0.85, sammelt) {
            let y = zufall3(c + vec3i(0, 0, 4093));
            let r = (0.10 + 0.26 * y.z * y.z) * mix(0.8, 1.2, sammelt);
            let d = distance(fract(q), 0.5 + (y.xy - 0.5) * (1.0 - 2.0 * r)) / r;
            let rand = 0.5 * breit / (feld * r);
            let da = 1.0 - smoothstep(1.0 - rand, 1.0 + rand, d);
            if da > aus.y { aus = vec2f(0.45 * r * feld * max(1.0 - d * d, 0.0), da); }
        }
        feld *= 0.45;
    }
    return aus * nah;
}

// Naesse an einem Stamm oder Ast. `p` haengt am Baum in m mit y nach oben, `n` ist die
// Normale in der Welt, `offen` der Anteil des Himmels, den die Krone darueber frei laesst.
// x: Saettigung der Rinde, y: Film, z: Wasser, das in Streifen herablaeuft, alle 0 bis 1.
// Zuerst wird die Seite im Wind nass, dann laufen Streifen, zuletzt ist alles nass.
fn regen_am_stamm(p: vec3f, n: vec3f, offen: f32, breit: f32) -> vec3f {
    let roh = bild.nass[NASS_HOLZ];
    let mm = dot(REGEN_FASST[NASS_HOLZ], roh.xy);
    if mm <= 0.0 { return vec3f(0.0); }
    let quer = bild.regenwind.xy / max(length(bild.regenwind.xy), 0.1);
    let luv = smoothstep(-0.4, 0.8, dot(n.xz, -quer)) * smoothstep(0.5, 4.0, length(bild.regenwind.xy));
    let oben = smoothstep(0.1, 0.6, n.y);
    // So viel mm fallen, bevor es hier ankommt.
    let spaet = 0.45 * (1.0 - max(luv, oben)) + 0.60 * (1.0 - clamp(offen, 0.0, 1.0));
    let da = max(mm - spaet, 0.0);
    // Rinnsale: quer ein paar cm breit, laengs weit gezogen, dem Rest etwas voraus.
    let bahn = rauschen3(vec3f(p.x * 11.0, p.y * 0.7, p.z * 11.0)).w + 0.5 * rauschen3(vec3f(p.x * 27.0, p.y * 1.6, p.z * 27.0)).w;
    let grenze = mix(0.38, -0.10, smoothstep(0.05, 0.9, mm));
    let streifen = smoothstep(grenze, grenze + 0.10, bahn) * smoothstep(0.03, 0.12, mm) * (1.0 - oben);
    let fleck = regen_fleck(p, regen_getroffen(da), breit);
    let nass = max(fleck, streifen) * min(1.0, 0.35 + max(roh.x, roh.y));
    // Fliesst noch etwas nach, glitzert der Streifen und wandert.
    let zug = 0.75 + 0.5 * rauschen3(vec3f(p.x * 11.0, p.y * 3.0 + 0.9 * bild.auge_zeit.w, p.z * 11.0)).w;
    return vec3f(nass, max(roh.y * fleck, streifen * zug * roh.y), streifen * roh.y);
}

// Rinnsale auf gespanntem Tuch, 0 bis 1. `p` haengt am Tuch in m mit y nach oben. Sie
// entstehen erst, wenn es sich vollgesogen hat, und versiegen mit dem Film.
fn regen_rinnen(p: vec2f, breit: f32) -> f32 {
    let w = bild.nass[NASS_TUCH];
    let fliesst = w.y * smoothstep(0.5, 0.95, w.x);
    if fliesst <= 0.0 { return 0.0; }
    // Ein paar cm breit, sie weichen leicht aus und laufen nach unten zusammen.
    let x = p.x + 0.05 * rauschen3(vec3f(p.x * 1.3, p.y * 1.7, 5.0)).w;
    let bahn = rauschen3(vec3f(x * 9.0, p.y * 0.45, 3.0)).w + 0.5 * rauschen3(vec3f(x * 23.0, p.y * 0.9, 7.0)).w;
    let zug = 0.75 + 0.5 * rauschen3(vec3f(x * 9.0, p.y * 2.5 + 0.8 * bild.auge_zeit.w, 11.0)).w;
    let nah = smoothstep(0.10, 0.24, bahn) * zug;
    return fliesst * clamp(mix(nah, 0.25, smoothstep(0.02, 0.08, breit)), 0.0, 1.0);
}

// x: Tiefe des Regenwassers in einer Senke in m, neben dem Wasser unter 0. y: wie nass die Erde
// rundum ist, 0 bis 1.
fn regen_pfuetze(xz: vec2f) -> vec2f {
    let voll = bild.pfuetzen.w;
    if voll <= 0.0 { return vec2f(-1.0, 0.0); }
    let n = vec2f(textureDimensions(senken));
    let q = (xz - bild.pfuetzen.xy) / bild.pfuetzen.z * n - 0.5;
    if any(q < vec2f(0.0)) || any(q >= n - 1.0) { return vec2f(-1.0, 0.0); }
    let i = vec2i(floor(q));
    let f = fract(q);
    let w = mix(mix(textureLoad(senken, i, 0).xy, textureLoad(senken, i + vec2i(1, 0), 0).xy, f.x),
        mix(textureLoad(senken, i + vec2i(0, 1), 0).xy, textureLoad(senken, i + 1, 0).xy, f.x), f.y);
    if w.y <= 0.0 { return vec2f(-1.0, 0.0); }
    // Am Rand des Fensters laufen sie aus, dort entsteht beim Gehen das naechste.
    let rand = min(min(q.x, q.y), min(n.x - q.x, n.y - q.y));
    // Tiefer als 35 cm fuellt der Regen keine Senke, wie in szene::pfuetzen.
    let t = w.x - w.y + voll * smoothstep(0.0, 20.0, rand) * min(w.y, 0.35);
    return vec2f(t, smoothstep(-0.05, 0.0, t));
}

// Einschlagkrater in losem Boden: Neigung in xy, in z die Varianz dessen, was feiner als
// ein Bildpunkt ist. Jeder neue Tropfen loescht den Krater vor ihm. Schraeger Regen
// schlaegt laengliche.
fn regen_krater(xz: vec2f, breit: f32) -> vec3f {
    let oben = bild.boden.z;
    if oben <= 0.0 { return vec3f(0.0); }
    let getroffen = regen_getroffen(oben);
    let sicht = 1.0 - smoothstep(0.0012, 0.0032, breit);
    var aus = vec3f(0.0, 0.0, 0.010 * getroffen * (1.0 - sicht));
    if sicht <= 0.0 { return aus; }
    let tempo = length(bild.regenwind.xy);
    let lee = bild.regenwind.xy / max(tempo, 0.1);
    let lang = 1.0 + 1.3 * smoothstep(8.0, 45.0, tempo);
    var feld = 0.016;
    for (var k = 0; k < 2; k++) {
        let q = xz / feld + 9.7 * f32(k);
        let c = vec2i(floor(q));
        let eigen = zufall3(vec3i(c, 1301 + k));
        // So viele Tropfen treffen dieses Feld, die groesseren sind selten.
        let lauf = eigen.x + bild.boden.y * 240000.0 * feld * feld * select(0.45, 0.06, k == 1);
        let z = zufall3(vec3i(c, 1303 + k + 2 * (i32(floor(lauf)) & 0xffff)));
        if eigen.y < getroffen {
            let r = mix(0.0022, 0.0040, z.z) * f32(k + 1);
            let d = (fract(q) - 0.5 - (z.xy - 0.5) * 0.35) * feld;
            let laengs = dot(d, lee) / lang;
            let e = (d - lee * dot(d, lee) + lee * laengs) / r;
            let x = length(e);
            // Mulde, darum ein Wall, dahinter eben. Alte sind schon verwaschen. Flacher als
            // in Wirklichkeit, weil die Mulde hier kein Licht vom hellen Rand bekommt.
            let hang = 0.55 * x * exp(-1.4 * x * x) - 0.30 * (x - 1.35) * exp(-7.0 * (x - 1.35) * (x - 1.35));
            aus += vec3f(e / max(x, 1e-3) * hang * mix(1.0, 0.35, fract(lauf)) * sicht, 0.0);
        }
        feld *= 1.8;
    }
    // Nach dem Regen verwehen sie mit der obersten Lage.
    return aus * vec3f(vec2f(smoothstep(0.0, 0.02, oben)), 1.0);
}

// Film auf festem Relief. `glanz` gilt fuer die ganze Flaeche, `lage` reicht von 0
// in der tiefsten Mulde bis 1 auf dem Grat. Wasser steht zuerst in den Mulden, Grate
// laufen auch im Regen frei. Ohne Regen genau 0.
fn regen_film(glanz: f32, lage: f32, n: vec3f) -> f32 {
    if glanz <= 0.0 { return 0.0; }
    // Auf flachen Stellen steht mehr als an steilen, dort laeuft es ab.
    let steht = glanz * mix(0.85, 1.10, smoothstep(0.3, 0.95, n.y));
    const WEICH = 0.30;
    return smoothstep(-WEICH, WEICH, steht * (1.0 + 2.0 * WEICH) - WEICH - clamp(lage, 0.0, 1.0));
}

// Tiefe des freien Wassers auf losem Boden in m. `relief` ist 0 im Tal und 1 auf dem
// Kamm der Rippeln, `gefaelle` das des Bodens ohne Rippeln, `fleck` ein Rauschen um 0
// fuer flache Mulden. Ohne Regen genau 0.
fn regen_stand(glanz: f32, relief: f32, gefaelle: f32, fleck: f32) -> f32 {
    if glanz <= 0.0 { return 0.0; }
    let nachschub = min(2.2 * glanz, 1.0);
    let mulde = smoothstep(0.70, 0.22, relief + 0.45 * fleck) * (1.0 - smoothstep(0.10, 0.30, gefaelle));
    return nachschub * (0.00014 + 0.0013 * mulde);
}

// Ringe, die Tropfen auf stehendem Wasser ziehen. `dx` und `dy` sind die Schritte
// eines Bildpunkts auf der Flaeche in m. xy Neigung der Oberflaeche, z Varianz der
// Neigung je Achse, die feiner ist als ein Bildpunkt und in die Rauheit gehoert.
fn regen_ringe(xz: vec2f, dx: vec2f, dy: vec2f) -> vec3f {
    let rate = bild.regen.x;
    if rate <= 0.02 { return vec3f(0.0); }
    var g = vec2f(0.0);
    var streuung = 0.0;
    // Kleine Tropfen ziehen viele enge Ringe, grosse wenige weite.
    var lagen = array<vec4f, 4>(
        // Feld in m, Dauer in s, Wellenlaenge in m, Tropfen je m2, s und mm/h
        vec4f(0.055, 0.22, 0.0075, 24.0), vec4f(0.083, 0.27, 0.0100, 14.0),
        vec4f(0.125, 0.33, 0.0140, 7.0), vec4f(0.190, 0.42, 0.0190, 3.0));
    for (var k = 0; k < 4; k++) {
        let feld = lagen[k].x;
        let dauer = lagen[k].y;
        let lang = lagen[k].z;
        // Jede Lage ist anders gedreht, sonst saehe man das Raster.
        let w = 0.7 + 1.9 * f32(k);
        let dreh = mat2x2f(cos(w), sin(w), -sin(w), cos(w));
        let q = dreh * xz / feld;
        let c = floor(q);
        let lauf = zufall3(vec3i(vec2i(c), 211 + k)).x + bild.auge_zeit.w / dauer;
        let z = zufall3(vec3i(vec2i(c), i32(floor(lauf)) * 4 + k));
        // Bei schwachem Regen trifft nicht jedes Feld in jeder Runde ein Tropfen.
        let faellt = 1.0 - exp(-rate * feld * feld * dauer * lagen[k].w);
        let t = fract(lauf);
        let mitte = 0.5 + (z.xy - 0.5) * 0.24;
        let d = transpose(dreh) * ((fract(q) - mitte) * feld);
        let r = max(length(d), 1e-4);
        let weg = d / r;
        // Quer zum Blick loest das Bild feiner auf als laengs. Entscheidend ist
        // darum der Schritt in Laufrichtung der Welle.
        let breit = abs(dot(weg, dx)) + abs(dot(weg, dy));
        let sicht = 1.0 - smoothstep(0.40 * lang, 1.05 * lang, breit);
        streuung += faellt * 0.004 * (1.0 - sicht * sicht);
        if z.z > faellt || sicht <= 0.0 { continue; }
        // Kein Tropfen schlaegt ein wie der andere, und der Ring ist nie rundum gleich
        // hoch. Alte Ringe laufen flach aus.
        let wucht = zufall3(vec3i(vec2i(c), i32(floor(lauf)) * 4 + k + 7919));
        // Der Ring laeuft nach aussen und klingt ab. Vor dem Rand des Felds ist er weg.
        // Kleine Tropfen ziehen kleine Ringe, die frueher vergehen.
        let gross = mix(0.40, 1.0, wucht.z);
        let front = 0.004 + 0.36 * feld * gross * t;
        let paket = exp(-pow((r - front) / (0.8 * lang), 2.0));
        let rundum = 0.72 + 0.28 * dot(weg, vec2f(cos(6.2832 * wucht.x), sin(6.2832 * wucht.x)));
        // Der Krater des Einschlags ist steil, der auslaufende Ring flach.
        let stark = 1.2 * mix(0.35, 1.0, wucht.y) * rundum * pow(1.0 - t, 1.3) * paket * smoothstep(0.38 * feld, 0.30 * feld, r)
            * smoothstep(0.0, 0.05, t);
        g += weg * (cos((r - front) * 6.2832 / lang) * stark * sicht);
    }
    return vec3f(g, streuung);
}
