// Licht der Flammen und Laternen im halben Bild: Menge, mittlere Richtung und Schatten. Es
// aendert sich langsam, erst die feine Normale in licht.wgsl macht daraus Relief.

@group(3) @binding(1) var h_tiefe: texture_2d<f32>;
@group(3) @binding(2) var h_normale: texture_2d<f32>;
@group(3) @binding(3) var l_tiefe: texture_depth_2d;
@group(3) @binding(4) var l_stoff: texture_2d<f32>;
@group(3) @binding(5) var aus_flammen: texture_storage_2d<rgba16float, write>;
@group(3) @binding(6) var aus_flammenort: texture_storage_2d<rgba16float, write>;

// Abstand zum Hindernis in m vor der Lampe, 0 bei freier Sicht. Der Strahl laeuft durchs
// Tiefenbild. Er zielt jedes Bild auf eine andere
// Stelle der Flamme, der Filter unten macht daraus den Halbschatten.
//
// Bekannte Luecke: Was nicht im Bild oder dort verdeckt ist, wirft keinen Schatten.
//
// `lang` begrenzt den Strahl in m. Steht die Feuerkarte, schliesst er nur noch den Spalt, den
// ihre Texel am Fuss der Dinge lassen.
fn lampe_sicht(l: Lampe, ort: vec3f, n: vec3f, z: f32, zufall: vec3f, lang: f32, schritte: i32) -> f32 {
    let start = ort + n * (0.002 + 0.0015 * z);
    let weg = l.ort.xyz + (zufall - 0.5) * 1.2 * l.ort.w - start;
    let weit = length(weg);
    // Die Scheite in der Flamme selbst nehmen ihr nichts.
    var bis = min(1.0 - 1.3 * l.ort.w / weit, lang / weit);
    if bis <= 0.0 { return 0.0; }
    let a = bild.proj_sicht * vec4f(start, 1.0);
    let b = bild.proj_sicht * vec4f(start + weg, 1.0);
    if b.w < 0.05 { bis = min(bis, (a.w - 0.05) / max(a.w - b.w, 1e-4)); }
    // Hinter dem Bildrand weiss das Tiefenbild nichts. Alle Schritte bleiben darum davor.
    let innen = vec4f(a.w + a.xy, a.w - a.xy);
    let hinaus = innen - vec4f(b.w + b.xy, b.w - b.xy);
    let rand = select(vec4f(1.0), innen / max(hinaus, vec4f(1e-6)), hinaus > innen);
    bis = min(bis, min(min(rand.x, rand.y), min(rand.z, rand.w)));
    if bis <= 0.0 { return 0.0; }
    let ende = vec2i(bild.aufloesung.xy) - 1;
    for (var k = 0; k < schritte; k++) {
        let y = (f32(k) + zufall.x) / f32(schritte);
        // Am Anfang dichter, dort sitzen die Schatten von Koernern und Halmen.
        let x = bis * y * (0.25 + 0.75 * y);
        let c = mix(a, b, x);
        let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
        if any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) { break; }
        let q = clamp(vec2i(uv * bild.aufloesung.xy), vec2i(0), ende);
        let hinter = c.w - achsentiefe(textureLoad(l_tiefe, q, 0));
        if hinter < 0.0015 * c.w + 0.002 { continue; }
        let s = textureLoad(l_stoff, q, 0);
        let duenn = s.b > 0.002 && u32(s.a * 255.0 + 0.5) != 5u;
        // Wie dick ein Koerper ist, sagt das Tiefenbild nicht. Eine Handbreite passt zu
        // Steinen und Scheiten, dazu kommt, was zwischen zwei Schritten liegt.
        let schritt = weit * bis * (0.25 + 1.5 * y) / f32(schritte);
        if hinter < select(0.12 + schritt, 0.02, duenn) { return max(x * weit, 1e-3); }
    }
    return 0.0;
}
const LAMPE_SCHRITTE = 16;

// --- Karte um das hellste Feuer, siehe feuerkarte.rs ---------------------------------------

// mitte: xyz, w vordere Ebene in m. werte: wie weit die Karte gilt, Umkreis des Feuers in m,
// Weichheit, wie stark der Schatten mit der Flamme tanzt.
// mitten: von wo aus jede Seite entstand, w halbe Breite im Verhaeltnis zum Abstand. Eine
// getragene Fackel ist inzwischen weiter.
struct Feuer { mitte: vec4f, werte: vec4f, seiten: array<mat4x4f, 6>, mitten: array<vec4f, 6> }
@group(3) @binding(9) var feuer_karte: texture_depth_2d_array;
@group(3) @binding(10) var<uniform> feuer: Feuer;
const FEUER_N = 1024.0;
const FEUER_SCHRITTE = 6;
// So viele Stellen der Flamme sieht jeder Punkt in einem Bild. Ein Blick in die Karte kostet
// wenig, und breite Halbschatten im Laub rauschen mit einer einzigen zu stark.
const FEUER_STRAHLEN = 4;

fn feuer_seite(r: vec3f) -> u32 {
    let a = abs(r);
    if a.y >= a.x && a.y >= a.z { return select(4u, 5u, r.y > 0.0); }
    if a.x >= a.z { return select(0u, 1u, r.x < 0.0); }
    return select(2u, 3u, r.z < 0.0);
}
// Ob diese Lampe das Feuer der Karte ist.
fn ist_feuer(l: Lampe) -> bool {
    return feuer.werte.x > 0.0 && distance(l.ort.xyz, feuer.mitte.xyz) < feuer.werte.y + 0.5 * l.staerke.w;
}
// Kante eines Texels auf der Flaeche, in m, laengs des Lichts gemessen.
fn feuer_texel(ort: vec3f, n: vec3f, mitte: vec3f) -> f32 {
    let r = mitte - ort;
    let weit = length(r);
    return 2.0 / FEUER_N * weit / max(abs(dot(n, r)) / weit, 0.04);
}
// Mittlerer Abstand zum Hindernis in m und verdeckter Teil der Flamme.
fn feuer_schatten(l: Lampe, ort: vec3f, n: vec3f, zufall: vec3f) -> vec2f {
    var weit = 0.0;
    var zu = 0.0;
    for (var k = 0; k < FEUER_STRAHLEN; k++) {
        let d = feuer_sicht(l, ort, n, fract(zufall + f32(k) * vec3f(0.81917251, 0.67104361, 0.54970048)));
        weit += d;
        zu += select(0.0, 1.0, d > 0.0);
    }
    return vec2f(weit / max(zu, 1.0), zu / f32(FEUER_STRAHLEN));
}
// Abstand zum Hindernis in m wie `lampe_sicht`. Der Strahl laeuft vom Ort zu einer Stelle der
// Flamme, je Schritt sagt die Karte, ob von der Mitte aus etwas davor steht.
//
// Was die Karte im Texel trifft, liegt mit dem Boden selbst nie genau gleich weit weg. Darum
// gilt je Texel, wo sein eigener Strahl die Ebene der Flaeche schneidet: Erst was davor liegt,
// ist ein Hindernis (nach Dou u. a. 2014).
fn feuer_sicht(l: Lampe, ort: vec3f, n: vec3f, zufall: vec3f) -> f32 {
    let mitte = feuer.mitte.xyz;
    var ziel = mix(mitte, l.ort.xyz, feuer.werte.w) + (zufall - 0.5) * 1.2 * l.ort.w * feuer.werte.z;
    // Eine Stelle der Flamme unter der eigenen Flaeche saehe nur diese.
    ziel += n * clamp(-dot(n, ziel - ort), 0.0, l.ort.w * max(1.0, feuer.werte.z));
    let weg = ziel - ort;
    let weit = length(weg);
    let bis = 1.0 - 1.3 * l.ort.w / weit;
    if bis <= 0.0 { return 0.0; }
    var davor = 0.0;
    for (var k = 0; k < FEUER_SCHRITTE; k++) {
        let x = bis * (f32(k) + zufall.y) / f32(FEUER_SCHRITTE);
        let dort = ort + weg * x;
        // Jede Seite hat ihren eigenen Ursprung. Von dem der ersten aus kann der Punkt schon in
        // der Nachbarin liegen.
        var seite = feuer_seite(dort - mitte);
        var q = feuer.seiten[seite] * vec4f(dort, 1.0);
        if max(abs(q.x), abs(q.y)) > q.w {
            seite = feuer_seite(dort - feuer.mitten[seite].xyz);
            q = feuer.seiten[seite] * vec4f(dort, 1.0);
            // Dicht an der Fackel bleibt zwischen zwei Seiten eine Luecke. Dort weiss die Karte
            // nichts, die uebrigen Schritte entscheiden.
            if max(abs(q.x), abs(q.y)) > q.w { continue; }
        }
        if q.w <= feuer.mitte.w { continue; }
        // Stand die Fackel damals hinter dieser Flaeche, saehe die Seite nur deren Rueckseite.
        // Wer sich auch heute abwendet, bleibt im Schatten. Sonst hellte ein abgewandtes Blatt
        // ueber den Filter den ganzen Boden hinter einem Stamm auf.
        let von = feuer.mitten[seite];
        let hoch = dot(n, ort - von.xyz);
        if hoch >= 0.0 && dot(n, ort - mitte) < 0.0 { continue; }
        let texel = clamp(floor((q.xy / q.w * vec2f(0.5, -0.5) + 0.5) * FEUER_N), vec2f(0.0), vec2f(FEUER_N - 1.0));
        let t = textureLoad(feuer_karte, vec2u(texel), seite, 0);
        if t <= 0.0 { continue; }
        let karte = feuer.mitte.w / t;
        // Richtung durch die Mitte des Texels, laengs der Achse der Seite 1 lang. Die Zeilen
        // der Matrix sind deren Achsen, denn der Blickwinkel ist 90 Grad.
        let m = feuer.seiten[seite];
        let p = (texel + 0.5) / FEUER_N * vec2f(2.0, -2.0) - vec2f(1.0, -1.0);
        let achsen = p * von.w * von.w;
        let durch = vec3f(m[0].x, m[1].x, m[2].x) * achsen.x + vec3f(m[0].y, m[1].y, m[2].y) * achsen.y
            + vec3f(m[0].w, m[1].w, m[2].w);
        let schraeg = dot(n, durch);
        var grenze = q.w;
        // Nur dicht am Ort. Weiter vorn ist der Strahl schon von ihm weg, und bei geneigten
        // Koernern laege die Ebene weit davor. Mitten im Schatten blieben dann helle Punkte.
        if x * weit < 2.0 * feuer_texel(ort, n, von.xyz) && schraeg * hoch > 0.0 { grenze = min(grenze, hoch / schraeg); }
        // Laub und Koerner stehen etwas vor ihrer Ebene.
        if karte < grenze - 0.004 - 0.004 * grenze { davor = max(x * weit, 1e-3); }
    }
    return davor;
}
// Ab so vielen Knoten im Baum lohnt das Gitter. Wie in `flaechen.rs`.
const GITTER_AB = 63u;

// --- Gitter fuer entfernte Feuer ------------------------------------------------------
//
// Brennt der ganze Wald, traegt jeder Bildpunkt Licht von Hunderten Flammen. Was weiter weg
// ist, aendert sich von einem Punkt zum naechsten kaum. Ein Raumgitter um das Auge nimmt
// dieses ferne Licht auf, seine Kosten haengen nicht am Bild. Nur nahe Flammen
// rechnet jeder Bildpunkt selbst.
//
// Drei Gitter, jedes zweieinhalbmal groeber als das vorige. Zwischen `nah` und dem Doppelten geht eine Flamme
// gleitend vom Bildpunkt ins Gitter ueber: Beide Anteile ergeben immer 1.
const GITTER = vec3u(40u, 16u, 40u);
const GITTER_STUFEN = 3u;
const GITTER_KANTE = 1.0;
const GITTER_GROB = 2.5;

fn gitter_kante(stufe: u32) -> f32 { return GITTER_KANTE * pow(GITTER_GROB, f32(stufe)); }
// Ab hier uebernimmt das Gitter, drei Zellen weit. Naeher verlaeuft das Licht zu krumm fuer
// das Mischen zwischen den Punkten.
fn gitter_nah(stufe: u32) -> f32 { return 3.0 * gitter_kante(stufe); }
fn gitter_anteil(d: f32, nah: f32) -> f32 { return smoothstep(nah, 2.0 * nah, d); }
// Ecke des Gitters, auf ganze Zellen gerastet, damit beim Gehen nichts wandert.
fn gitter_ecke(stufe: u32) -> vec3f {
    let kante = gitter_kante(stufe);
    // Mehr Raum ueber als unter dem Auge, dort brennen die Kronen.
    let mitte = vec3f(GITTER) * vec3f(0.5, 0.35, 0.5);
    return (floor(bild.auge_zeit.xyz / kante) - floor(mitte)) * kante;
}

@group(3) @binding(1) var aus_gitter: texture_storage_3d<rgba16float, write>;
@group(3) @binding(2) var aus_gitterrichtung: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(4, 4, 4) fn gitter_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let stufe = i.y / GITTER.y;
    let zelle = vec3u(i.x, i.y % GITTER.y, i.z);
    let ort = gitter_ecke(stufe) + (vec3f(zelle) + 0.5) * gitter_kante(stufe);
    let nah = gitter_nah(stufe);
    var menge = vec4f(0.0);
    var hin = vec4f(0.0);
    var k = 0u;
    while k < lampen.zahl {
        let lampe = lampen.liste[k];
        let d = distance(lampe.ort.xyz, ort);
        // Was ganz nah steht, rechnet jeder Bildpunkt selbst.
        if d + lampe.staerke.w <= nah { k = lampe.weiter; continue; }
        // Dieselbe Grenze wie im Bildpunkt. Groebere Gruppen gaelten als breiter und verdeckten
        // einander mehr, siehe `lampen_zusammen`.
        if !lampe_reicht(lampe, ort, 0.5) { k++; continue; }
        k = lampe.weiter;
        let anteil = gitter_anteil(d, nah);
        if anteil <= 0.0 { continue; }
        let q = lampe_bei(lampe, ort);
        let hell = dot(q.menge, vec3f(0.2126, 0.7152, 0.0722)) * anteil;
        menge += vec4f(q.menge * anteil, q.winkel * q.winkel * anteil);
        hin += vec4f(q.hin, q.winkel) * hell;
    }
    textureStore(aus_gitter, i, min(menge, vec4f(60000.0)));
    textureStore(aus_gitterrichtung, i, clamp(hin, vec4f(-60000.0), vec4f(60000.0)));
}

@group(3) @binding(7) var l_gitter: texture_3d<f32>;
@group(3) @binding(8) var l_gitterrichtung: texture_3d<f32>;

struct Fernfeuer { menge: vec4f, hin: vec4f, nah: f32 }

// Licht der entfernten Feuer an einem Ort. `nah` sagt, bis wohin der Bildpunkt selbst rechnet.
// Am Rand eines Gitters wuerfelt `zufall`, so gleitet der Wechsel.
fn gitter_lesen(ort: vec3f, zufall: f32) -> Fernfeuer {
    for (var stufe = 0u; stufe < GITTER_STUFEN; stufe++) {
        let q = (ort - gitter_ecke(stufe)) / gitter_kante(stufe);
        let rand = min(q, vec3f(GITTER) - q);
        if min(rand.x, min(rand.y, rand.z)) < 0.5 + 3.0 * zufall { continue; }
        let uvw = vec3f(q.x, q.y + f32(stufe * GITTER.y), q.z) / vec3f(vec3u(GITTER.x, GITTER_STUFEN * GITTER.y, GITTER.z));
        return Fernfeuer(textureSampleLevel(l_gitter, licht_filter, uvw, 0.0),
            textureSampleLevel(l_gitterrichtung, licht_filter, uvw, 0.0), gitter_nah(stufe));
    }
    return Fernfeuer(vec4f(0.0), vec4f(0.0), 1e9);
}

// flammen: rgb Menge, a Streuung. flammenort: Richtung, Abstand zum Hindernis, und welcher
// Teil der Flamme verdeckt ist. Die Tiefe dazu steht in `h_tiefe`.
//
// Alle Flammen zaehlen, aber nur zu einer geht ein Schattenstrahl. Sie wird nach ihrem
// Anteil gewuerfelt, darum stimmt das Mittel, und viele kosten nicht mehr Strahlen als eine.
@compute @workgroup_size(8, 8) fn flammen_rechnen(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(aus_flammen)) { return; }
    let z = textureLoad(h_tiefe, i.xy, 0).r;
    var menge = vec3f(0.0);
    var hin = vec3f(0.0);
    var winkel = 0.0;
    var davor = 0.0;
    var zu = 0.0;
    if z < 50000.0 {
        let p = vec2f(i.xy) * 2.0 + 0.5;
        let ort = bild.auge_zeit.xyz + blick_strahl(p * bild.aufloesung.zw) * z;
        let n = okta_lesen(textureLoad(h_normale, i.xy, 0).xy);
        let nr = i32(bild.versatz_nr_schnitt.z % 64.0);
        // Kein freier Wurf: Nachbarn und aufeinander folgende Bilder treffen die Flamme an
        // verschiedenen Stellen. So mitteln sich schon wenige davon zum ruhigen Halbschatten.
        let zufall = fract(vec3f(bildrauschen(i.xy, 0.0), bildrauschen(i.yx + 37u, 0.0), bildrauschen(i.xy + 113u, 0.0))
            + (bild.versatz_nr_schnitt.z % 1024.0) * vec3f(0.81917251, 0.67104361, 0.54970048));
        let wuerfel = zufall3(vec3i(vec2i(i.yx) + 311, nr));
        var los = wuerfel.x;
        var wahl: Lampe;
        var gewicht = 0.0;
        var licht_summe = 0.0;
        var deckt = 0.0;
        // Wenige Flammen gehen ohne Gitter, siehe `Flaechen::beleuchten`.
        var fern = Fernfeuer(vec4f(0.0), vec4f(0.0), 1e9);
        if lampen.zahl > GITTER_AB { fern = gitter_lesen(ort, wuerfel.z); }
        let heiter = dot(fern.menge.rgb, vec3f(0.2126, 0.7152, 0.0722));
        if heiter > 0.0 {
            menge = fern.menge.rgb;
            deckt = fern.menge.a;
            hin = fern.hin.xyz;
            winkel = fern.hin.w;
            licht_summe = heiter;
            // Fuer den Schatten steht das ferne Feuer als eines in seiner mittleren Richtung.
            let r = normalize(hin + vec3f(0.0, 1e-6, 0.0));
            let gross = min(winkel / heiter + 1.0 - length(hin) / heiter, 1.0);
            // Steckt es halb unter der Flaeche, zaehlt nur die Haelfte darueber, siehe
            // `lampe_auf`. Der Strahl darf dann nicht in den eigenen Boden zielen.
            let halb = gross * fern.nah;
            let hebung = max(0.65 * halb - dot(n, r) * 2.0 * fern.nah, 0.0);
            wahl.ort = vec4f(ort + r * 2.0 * fern.nah + n * hebung, halb);
            gewicht = heiter * (lampe_auf(dot(n, r), gross) + 0.03);
        }
        var k = 0u;
        while k < lampen.zahl {
            let lampe = lampen.liste[k];
            let d = distance(lampe.ort.xyz, ort);
            // Diese ganze Gruppe steckt schon im Gitter.
            if d - lampe.staerke.w >= 2.0 * fern.nah { k = lampe.weiter; continue; }
            if !lampe_reicht(lampe, ort, wuerfel.y) { k++; continue; }
            k = lampe.weiter;
            let anteil = 1.0 - gitter_anteil(d, fern.nah);
            if anteil <= 0.0 { continue; }
            var q = lampe_bei(lampe, ort);
            q.menge *= anteil;
            let hell = dot(q.menge, vec3f(0.2126, 0.7152, 0.0722));
            if hell <= 0.0 { continue; }
            menge += q.menge;
            deckt += q.winkel * q.winkel * anteil;
            hin += q.hin * hell;
            winkel += q.winkel * hell;
            licht_summe += hell;
            // Abgewandte zaehlen etwas mit, daneben kann eine Flaeche zu ihnen zeigen.
            let w = hell * (lampe_auf(dot(n, q.hin), q.winkel) + 0.03);
            gewicht += w;
            let teil = w / gewicht;
            if los < teil { wahl = lampe; los /= teil; } else { los = (los - teil) / max(1.0 - teil, 1e-6); }
        }
        if licht_summe > 0.0 {
            menge *= lampen_zusammen(deckt);
            // Wie weit das Licht streut: Groesse der Flammen und wie verschieden ihre
            // Richtungen sind.
            let einig = min(length(hin) / licht_summe, 1.0);
            winkel = min(winkel / licht_summe + sqrt(1.0 - einig * einig), 1.0);
            hin = normalize(hin + vec3f(0.0, 1e-6, 0.0));
            // Bei Tag sieht man den Schein nicht, dann auch keinen Schatten darin.
            let sonst = sonne_einstrahlung().g + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)).g;
            if menge.g > 0.01 * sonst {
                if ist_feuer(wahl) && wuerfel.y < feuer.werte.x {
                    let s = feuer_schatten(wahl, ort, n, zufall);
                    davor = s.x;
                    zu = s.y;
                    if zu < 1.0 {
                        let nah = lampe_sicht(wahl, ort, n, z, zufall, min(1.5 * feuer_texel(ort, n, feuer.mitte.xyz), 0.4), 6);
                        if nah > 0.0 { davor = nah; zu = 1.0; }
                    }
                } else {
                    davor = lampe_sicht(wahl, ort, n, z, zufall, 1e6, LAMPE_SCHRITTE);
                    zu = select(0.0, 1.0, davor > 0.0);
                }
            }
        }
    }
    textureStore(aus_flammen, i.xy, vec4f(min(menge, vec3f(60000.0)), winkel));
    textureStore(aus_flammenort, i.xy, vec4f(okta_packen(hin), davor, zu));
}

// --- Halbschatten ----------------------------------------------------------------
//
// Ein Strahl je Punkt trifft oder nicht, das koernt. Wie breit der Halbschatten ist, sagen
// der Abstand zum Hindernis und die Groesse des Feuers. So weit wird gemittelt, dicht am
// Hindernis bleibt der Schatten scharf.

@group(3) @binding(3) var r_flammen: texture_2d<f32>;
@group(3) @binding(4) var r_flammenort: texture_2d<f32>;
// Verlauf der Sicht auf die Flammen: x sichtbarer Teil, y Tiefe, z gezaehlte Bilder, w Nummer
// des Bilds. Brannte dazwischen nichts, ist er veraltet. Der neue steht in `aus_flammenort`.
@group(3) @binding(7) var r_sicht: texture_2d<f32>;
@group(3) @binding(8) var r_bewegung: texture_2d<f32>;
const SICHT_BILDER = 16.0;

const FILTER_WEIT = 14.0;

@compute @workgroup_size(8, 8) fn flammen_glaetten(@builtin(global_invocation_id) i: vec3u) {
    if any(i.xy >= textureDimensions(aus_flammen)) { return; }
    let p = vec2i(i.xy);
    let menge = textureLoad(r_flammen, p, 0);
    let hier = textureLoad(r_flammenort, p, 0);
    let z = textureLoad(h_tiefe, p, 0).r;
    if menge.g <= 0.0 || z >= 50000.0 {
        textureStore(aus_flammen, p, menge);
        textureStore(aus_flammenort, p, vec4f(1.0, z, 0.0, -1.0));
        return;
    }
    let ende = vec2i(textureDimensions(r_flammen)) - 1;
    let n = okta_lesen(textureLoad(h_normale, p, 0).xy);
    let ort = blick_strahl((vec2f(p) * 2.0 + 0.5) * bild.aufloesung.zw) * z;
    let punkt = pixelmass() * 2.0 * z;
    var wuerfe = 1.0;
    let dreh = fract(bildrauschen(i.xy + 77u, 0.0) + (bild.versatz_nr_schnitt.z % 1024.0) * 0.61803399) * 2.0 * PI;
    var davor = hier.z * hier.w;
    var getroffen = hier.w;
    var weit = FILTER_WEIT;
    var frei = 1.0 - hier.w;
    var summe = 1.0;
    // Zuerst weit herum nach Hindernissen suchen, dann ueber den Halbschatten mitteln.
    for (var lauf = 0; lauf < 2; lauf++) {
        let zahl = select(12, 6, lauf == 0);
        for (var k = 0; k < zahl; k++) {
            let a = dreh + f32(k + lauf * 5) * 2.39996;
            let o = vec2f(cos(a), sin(a)) * weit * sqrt((f32(k) + 0.6) / f32(zahl));
            let q = clamp(p + vec2i(round(o)), vec2i(0), ende);
            let dort = textureLoad(r_flammenort, q, 0);
            let zq = textureLoad(h_tiefe, q, 0).r;
            let d = blick_strahl((vec2f(q) * 2.0 + 0.5) * bild.aufloesung.zw) * zq - ort;
            // Nur dieselbe Flaeche, sonst liefe der Schatten ueber Kanten. Laub und Erde sind
            // rau, dort liegt ein Nachbar um so weiter neben der Ebene, je ferner er ist. Mehr
            // als eine Handbreite zaehlt nie dazu, sonst leuchtete der Grund auf Zweige.
            let rau = 0.35 * min(length(d), 0.12);
            let nq = okta_lesen(textureLoad(h_normale, q, 0).xy);
            let gleich = smoothstep(0.1, 0.7, dot(n, nq));
            let w = gleich * exp(-abs(dot(d, n)) / (0.004 + punkt + rau)) * step(abs(zq - z), 0.1 * z + 0.05);
            if lauf == 0 {
                davor += dort.z * dort.w * w;
                getroffen += dort.w * w;
                wuerfe += w;
            } else {
                frei += w * (1.0 - dort.w);
                summe += w;
                wuerfe += w;
            }
        }
        if lauf == 0 {
            if getroffen < 0.01 { frei = 1.0; break; }
            weit = clamp(davor / getroffen * menge.a / punkt, 1.2, FILTER_WEIT);
        }
    }
    // Nur die Sicht wird gemittelt, Helligkeit und Farbe der Flamme folgen ohne Verzug.
    let jetzt = frei / summe;
    var sicht = jetzt;
    var bilder = 1.0;
    let nummer = bild.versatz_nr_schnitt.z % 1024.0;
    let uv = (vec2f(p) * 2.0 + 0.5) * bild.aufloesung.zw - textureLoad(r_bewegung, p * 2, 0).xy;
    if eigen.lauf.x > 0.5 && all(uv >= vec2f(0.0)) && all(uv < vec2f(1.0)) {
        // Gewuerfelt statt gerundet, siehe `nah_filtern`.
        let genau = (uv * bild.aufloesung.xy - 0.5) * 0.5;
        let nr = i32(bild.versatz_nr_schnitt.z % 1024.0);
        let q = clamp(vec2i(floor(genau + zufall3(vec3i(p, nr)).xy)), vec2i(0), ende);
        let alt = textureLoad(r_sicht, q, 0);
        let soll = (bild.proj_sicht_vorher * vec4f(bild.auge_zeit.xyz + ort, 1.0)).w;
        let daneben = min(abs(alt.y - z), abs(alt.y - soll)) / z;
        let gilt = (1.0 - smoothstep(0.02, 0.05, daneben)) * step(0.5, alt.z)
            * select(0.0, 1.0, alt.w == (nummer + 1023.0) % 1024.0);
        bilder = 1.0 + min(alt.z, SICHT_BILDER - 1.0);
        // So weit darf ein Bild vom wahren Wert abliegen, bei so vielen Wuerfen. Liegt der
        // Verlauf weiter weg, hat sich etwas bewegt, dann rueckt er bis an diese Spanne heran.
        // Verworfen wird er nie, sonst flimmerte es dort von vorn.
        let mitte = mix(jetzt, 0.5, 0.02);
        let spanne = 2.5 * sqrt(mitte * (1.0 - mitte) / wuerfe);
        if abs(alt.x - jetzt) > spanne { bilder = min(bilder, 4.0); }
        let neu = mix(1.0, 1.0 / bilder, gilt);
        sicht = mix(clamp(alt.x, jetzt - spanne, jetzt + spanne), jetzt, neu);
        bilder = 1.0 / neu;
    }
    textureStore(aus_flammen, p, vec4f(menge.rgb * sicht, menge.a));
    textureStore(aus_flammenort, p, vec4f(sicht, z, bilder, nummer));
}

// --- Schein der Luft ---------------------------------------------------------------
//
// Weich genug fuer ein Viertel der Aufloesung und grosse Gruppen.

@group(3) @binding(2) var aus_luftschein: texture_storage_2d<rgba16float, write>;

// Was Dunst, Regen und Nebel vom Feuer ins Auge streuen. Laengs des Blicks faellt das Licht
// einer Lampe mit dem Quadrat des Abstands, die Summe darueber ist ein Winkel. Ohne Schatten.
fn luftschein(r: vec3f, weit: f32, zufall: f32) -> vec3f {
    let auge = bild.auge_zeit.xyz;
    // Bei vielen Feuern genuegen groessere Gruppen, wie in `lampe_reicht`.
    let grenze = mix(0.5, 0.9, zufall) * (1.0 + 0.8 * smoothstep(100.0, 1500.0, f32(lampen.zahl)));
    var summe = vec3f(0.0);
    var i = 0u;
    while i < lampen.zahl {
        let l = lampen.liste[i];
        let hin = l.ort.xyz - auge;
        let s = dot(hin, r);
        if !lampe_genuegt(l, auge + r * clamp(s, 0.0, weit), grenze) { i++; continue; }
        i = l.weiter;
        let d = max(length(hin - r * s), l.ort.w);
        summe += l.staerke.rgb * (atan((weit - s) / d) + atan(s / d)) / d
            * exp(-(eigen.mie.y + eigen.dunst.y) * 0.001 * length(hin));
    }
    return summe * licht.sonne.w * (eigen.mie.x + eigen.dunst.x) * 0.001 / (4.0 * PI);
}

@compute @workgroup_size(8, 8) fn luft_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let mass = textureDimensions(aus_luftschein);
    if any(i.xy >= mass) { return; }
    let uv = (vec2f(i.xy) + 0.5) / vec2f(mass);
    // Die Tiefe steht je vier Bildpunkte, auch wenn die Bildhoehe darin nicht aufgeht.
    let z = textureLoad(h_tiefe, min(vec2u(uv * bild.aufloesung.xy * 0.25), textureDimensions(h_tiefe) - 1u), 0).r;
    let strahl = blick_strahl(uv);
    let lang = length(strahl);
    let zufall = zufall3(vec3i(vec2i(i.xy) + 91, i32(bild.versatz_nr_schnitt.z % 64.0))).x;
    textureStore(aus_luftschein, i.xy, vec4f(luftschein(strahl / lang, min(lang * z, 2000.0), zufall), 1.0));
}
