// Nahe Verdeckung und erstes Ruecklicht in halber Aufloesung mit Bitmaske
// (Verfahren nach Therrien u. a. 2023). Die 32 Bits teilen den Kosinusanteil der
// Halbkugel gleichmaessig auf, damit jedes Bit gleich viel Licht traegt.

// --- Halbes Bild -------------------------------------------------------------

@group(3) @binding(5) var p_farbe: texture_2d<f32>;
@group(3) @binding(6) var p_normale: texture_2d<f32>;
@group(3) @binding(7) var p_tiefe: texture_depth_2d;
@group(3) @binding(8) var p_maske: texture_2d<f32>;
@group(3) @binding(9) var aus_tiefe: texture_storage_2d<r32float, write>;
@group(3) @binding(10) var aus_normale: texture_storage_2d<rgba16float, write>;
@group(3) @binding(11) var aus_glut: texture_storage_2d<rgba16float, write>;

@group(3) @binding(12) var v_nah: texture_2d<f32>;
@group(3) @binding(13) var v_frei: texture_2d<f32>;
@group(3) @binding(14) var p_bewegung: texture_2d<f32>;
// Feuerschein und seine Richtung, noch vom vorigen Bild
@group(3) @binding(15) var v_flammen: texture_2d<f32>;
@group(3) @binding(16) var v_flammenort: texture_2d<f32>;

const FERNTIEFE = 60000.0;

struct Vorher { rund: vec3f, flammen: vec3f }
// Einstrahlung ohne Sonne samt Verdeckung aus dem vorigen Bild. Ohne sie gaebe eine
// Wand im eigenen Schatten so viel Licht ab wie eine freie. Dazu die der Flammen.
fn rund_vorher(p: vec2u, ort: vec3f, n: vec3f, z: f32, wolken: f32, raum: Lichtraum, ritze: f32) -> Vorher {
    let k = kronenlicht_bei(ort);
    var fern = ferne_unter(k, kronen_laub_menge(k) * wolken, ort, n);
    if raum.drin > 0.0 { fern = mix(fern, lichtraum_einstrahlung(raum, n), raum.drin); }
    let uv = (vec2f(p) + 0.5) * bild.aufloesung.zw - textureLoad(p_bewegung, p, 0).xy;
    if eigen.lauf.x < 0.5 || any(uv < vec2f(0.0)) || any(uv >= vec2f(1.0)) { return Vorher(fern, vec3f(0.0)); }
    // Ein Texel steht fuer jeden zweiten Bildpunkt, auch wenn die Bildhoehe ungerade ist.
    let q = min(vec2u(max(round((uv * bild.aufloesung.xy - 0.5) * 0.5), vec2f(0.0))), textureDimensions(v_nah) - 1u);
    if abs(textureLoad(v_frei, q, 0).w - z) > 0.1 * z { return Vorher(fern, vec3f(0.0)); }
    let nah = textureLoad(v_nah, q, 0);
    var flammen = vec3f(0.0);
    if lampen.zahl > 0u && eigen.passat.w > 0.5 {
        // Wie `lampenschein`, ohne Glanz und ohne das Licht durch duennes Laub.
        let schein = textureLoad(v_flammen, q, 0);
        let r = okta_lesen(textureLoad(v_flammenort, q, 0).xy);
        let einig = sqrt(max(1.0 - schein.a * schein.a, 0.0));
        flammen = schein.rgb / eigen.ende.x * mix(0.25 * min(nah.a, ritze), lampe_auf(dot(n, r), schein.a), einig);
    }
    return Vorher(fern * nah.a + nah.rgb / eigen.ende.x, flammen);
}

@compute @workgroup_size(8, 8) fn halb_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let p = min(i.xy * 2u, vec2u(bild.aufloesung.xy) - 1u);
    let t = textureLoad(p_tiefe, p, 0);
    if t <= 0.0 {
        textureStore(aus_tiefe, i.xy, vec4f(FERNTIEFE));
        textureStore(aus_normale, i.xy, vec4f(0.0));
        textureStore(aus_glut, i.xy, vec4f(0.0));
        return;
    }
    let z = achsentiefe(t);
    let ort = bild.auge_zeit.xyz + blick_strahl((vec2f(p) + 0.5) * bild.aufloesung.zw) * z;
    let okta = textureLoad(p_normale, p, 0).xy;
    let n = okta_lesen(okta);
    let gemalt = textureLoad(p_farbe, p, 0);
    let farbe = gemalt.rgb / PI;
    let raum = lichtraum_bei(ort, n);
    let sicht = textureLoad(p_maske, p, 0);
    let sonne = farbe * sonne_einstrahlung() * max(dot(n, bild.sonne_dt.xyz), 0.0) * sicht.r * lichtraum_sonne(raum);
    let vorher = rund_vorher(p, ort, n, z, sicht.b, raum, gemalt.a);
    let rund = farbe * vorher.rund;
    let flammen = farbe * vorher.flammen;
    var hof = 1.0;
    if !tief_unter_wasser(ort) {
        // Der Hof erreicht eine Flaeche nur bis 17 Grad hinter der Kante. Dahinter steht der
        // Koerper selbst davor. Eine Rille darin kann der Sonne trotzdem zugewandt sein, die
        // feine Normale kennt erst das volle Bild. Sie darf hier keine freie Sicht erben.
        hof = 0.0;
        if dot(n, bild.sonne_dt.xyz) > -0.3 { hof = hof_sicht(ort, n, bildrauschen(i.xy, bild.versatz_nr_schnitt.z)); }
    }
    let alles = sonne + rund + flammen + farbe * hof_einstrahlung(n) * hof * (1.0 - raum.drin);
    let hell = vec3f(0.2126, 0.7152, 0.0722);
    textureStore(aus_tiefe, i.xy, vec4f(z));
    textureStore(aus_normale, i.xy, vec4f(okta, hof, raum.drin));
    // In a steht der Anteil ohne Sonne. So hell ist etwa die abgewandte Seite. Beschienene
    // Seiten geben ihr Licht nur nach vorn ab, das gilt auch fuers Feuer. Nur in Raeumen
    // zaehlt es hier mit, sonst traefe es das lange Mittel und hinkte dem Flackern nach.
    textureStore(aus_glut, i.xy, vec4f(min(alles, vec3f(60000.0)), dot(rund + flammen * raum.drin, hell) / max(dot(alles, hell), 1e-9)));
}

// --- Verkleinerungen -----------------------------------------------------------

@group(3) @binding(1) var ein_tiefe: texture_2d<f32>;
@group(3) @binding(2) var ein_glut: texture_2d<f32>;
@group(3) @binding(3) var klein_tiefe: texture_storage_2d<r32float, write>;
@group(3) @binding(4) var klein_glut: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8) fn halb_verkleinern(@builtin(global_invocation_id) i: vec3u) {
    let rand = vec2u(textureDimensions(ein_tiefe)) - 1u;
    var ecke = array<vec2u, 4>(vec2u(0, 0), vec2u(1, 0), vec2u(0, 1), vec2u(1, 1));
    // Eine echte Tiefe statt eines Mittels, sonst schweben an Kanten Geister.
    let wahl = ecke[(i.x + 2u * i.y) & 3u];
    let z = textureLoad(ein_tiefe, min(i.xy * 2u + wahl, rand), 0).r;
    var summe = vec4f(0.0);
    var gewicht = 0.0;
    for (var k = 0; k < 4; k++) {
        let q = min(i.xy * 2u + ecke[k], rand);
        let w = 1.0 / (1e-3 + abs(textureLoad(ein_tiefe, q, 0).r - z) / z);
        summe += w * textureLoad(ein_glut, q, 0);
        gewicht += w;
    }
    textureStore(klein_tiefe, i.xy, vec4f(z));
    textureStore(klein_glut, i.xy, summe / gewicht);
}

// --- Bitmaske --------------------------------------------------------------------

@group(3) @binding(1) var h_tiefe: texture_2d<f32>;
@group(3) @binding(2) var h_normale: texture_2d<f32>;
@group(3) @binding(3) var h_glut: texture_2d<f32>;
@group(3) @binding(4) var aus_nah: texture_storage_2d<rgba16float, write>;
@group(3) @binding(5) var aus_frei: texture_storage_2d<rgba16float, write>;
// Was besonnte Nachbarn abgeben, fuer sich allein. Der Filter mittelt es laenger.
@group(3) @binding(6) var aus_sonnig: texture_storage_2d<rgba16float, write>;

// Einer je Bild genuegt, die Winkel wechseln ueber 4 x 4 Felder und von Bild zu Bild.
const SCHNITTE = 1;
const PROBEN = 5;
const REICHWEITE = 1.6;
const DICKE = 0.25;

// Kosinusgewogene Flaeche eines Schnitts von der Blickrichtung bis zum Winkel h.
fn teilflaeche(h: f32, cos_g: f32, sin_g: f32, g: f32) -> f32 {
    return 0.25 * (cos_g - cos(2.0 * h - g) + 2.0 * h * sin_g);
}
fn winkel(c: f32) -> f32 { return acos(clamp(c, -1.0, 1.0)); }

@compute @workgroup_size(8, 8) fn nah_rechnen(@builtin(global_invocation_id) i: vec3u) {
    // Jedes Bild rechnet die Felder einer Farbe des Schachbretts, das naechste die anderen.
    // Der Filter nimmt nur die eben gerechneten. Alte Werte mitzutragen gaebe hinter bewegten
    // Blaettern Schlieren.
    let q0 = vec2u(2u * i.x + ((i.y + u32(bild.versatz_nr_schnitt.z)) & 1u), i.y);
    let mass = vec2f(textureDimensions(h_tiefe));
    if any(vec2f(q0) >= mass) { return; }
    let z = textureLoad(h_tiefe, q0, 0).r;
    if z >= FERNTIEFE {
        textureStore(aus_nah, q0, vec4f(0.0, 0.0, 0.0, 1.0));
        textureStore(aus_sonnig, q0, vec4f(0.0));
        textureStore(aus_frei, q0, vec4f(0.0));
        return;
    }
    let mitte = (vec2f(q0) * 2.0 + 0.5) * bild.aufloesung.zw;
    let hier = blick_strahl(mitte) * z;
    let v = -normalize(hier);
    let n = okta_lesen(textureLoad(h_normale, q0, 0).xy);
    if tief_unter_wasser(bild.auge_zeit.xyz + hier) {
        textureStore(aus_nah, q0, vec4f(0.0, 0.0, 0.0, 1.0));
        textureStore(aus_sonnig, q0, vec4f(0.0));
        textureStore(aus_frei, q0, vec4f(n, 1.0));
        return;
    }
    let rechts = normalize(bild.proj_sicht_invers[0].xyz);
    let oben = normalize(bild.proj_sicht_invers[1].xyz);
    let pixel = pixelmass() * 2.0 * z;
    let weit_px = min(REICHWEITE / pixel, mass.y * 0.45);
    let nr = bild.versatz_nr_schnitt.z;
    // Felder mit verschiedenen Winkeln, der raeumliche Filter mittelt acht davon.
    let feld = i.xy & vec2u(3u);
    // Jedes Fenster des Filters fasst zwei Spalten und vier Zeilen davon, also alle acht Achtel.
    let reihe = f32((feld.x & 1u) * 8u + (feld.y & 1u) * 4u + ((feld.y >> 1u) & 1u) * 2u + ((feld.x >> 1u) & 1u)) / 16.0;
    let dreh = fract(reihe + nr * 0.61803399);
    let schieben = fract(reihe * 7.0 + f32(feld.x) * 0.25 + 0.03 + nr * 0.75487767);
    var licht_nah = vec3f(0.0);
    var sonnig = vec3f(0.0);
    var frei = 0.0;
    var alles = 0.0;
    var offen = vec3f(0.0);
    for (var s = 0; s < SCHNITTE; s++) {
        let phi = (f32(s) + dreh) * PI / f32(SCHNITTE);
        let px = vec2f(cos(phi), sin(phi));
        let dw = rechts * px.x - oben * px.y;
        let quer = dw - v * dot(dw, v);
        let achse = normalize(cross(dw, v));
        let np = n - achse * dot(n, achse);
        let laenge = max(length(np), 1e-4);
        let cos_g = clamp(dot(np, v) / laenge, -1.0, 1.0);
        let g = select(-1.0, 1.0, dot(quer, np) >= 0.0) * winkel(cos_g);
        let sin_g = sin(g);
        let von = max(g - PI * 0.5, -PI);
        let bis = min(g + PI * 0.5, PI);
        let links = teilflaeche(von, cos_g, sin_g, g);
        let ganz = links + teilflaeche(bis, cos_g, sin_g, g);
        let w = laenge * ganz;
        if w < 1e-5 { continue; }
        var bits = 0u;
        for (var seite = -1.0; seite < 2.0; seite += 2.0) {
            var d_vor = vec3f(0.0);
            var ab_vor = 0.0;
            var winkel_vor = select(von, bis, seite > 0.0);
            for (var k = 0; k < PROBEN; k++) {
                let x = (f32(k) + schieben) / f32(PROBEN);
                let ab = 1.0 + x * x * weit_px;
                let q = vec2f(q0) + 0.5 + seite * px * ab;
                if any(q < vec2f(0.0)) || any(q >= mass) { break; }
                let stufe = clamp(log2(ab * 0.18), 0.0, 4.0);
                let st = u32(stufe);
                // Geht die Hoehe nicht auf, fehlt kleinen Stufen die letzte Zeile. Daneben gelesen
                // kaeme 0, also eine Wand dicht vor dem Auge.
                let qs = min(vec2u(q) >> vec2u(st), textureDimensions(h_tiefe, st) - 1u);
                let zs = textureLoad(h_tiefe, qs, st).r;
                // Der gelesene Texel steht fuer seinen eigenen Bildort.
                let uv = ((vec2f(qs) + 0.5) * f32(1u << st) * 2.0 - select(0.5, 0.0, st > 0u)) * bild.aufloesung.zw;
                let d = blick_strahl(uv) * zs - hier;
                let weg = length(d);
                if weg > REICHWEITE || weg < 1e-5 { continue; }
                let vorn = seite * winkel(dot(d, v) / weg);
                var hinten = seite * winkel(dot(normalize(d - v * DICKE), v));
                let ns = okta_lesen(textureLoad(h_normale, min(vec2u(q), vec2u(mass) - 1u), 0).xy);
                // Liegt die Probe auf derselben Flaeche wie die vorige, ist auch alles
                // dazwischen verdeckt. Sonst schiene der Himmel durch die Luecken.
                let schraeg = clamp(dot(ns, -normalize(hier + d)), 0.08, 1.0);
                if distance(d, d_vor) < 1.8 * (ab - ab_vor) * pixel / schraeg {
                    hinten = select(max(hinten, winkel_vor), min(hinten, winkel_vor), seite < 0.0);
                }
                d_vor = d;
                ab_vor = ab;
                winkel_vor = vorn;
                let a = clamp(min(vorn, hinten), von, bis);
                let b = clamp(max(vorn, hinten), von, bis);
                let fa = (links + sign(a) * teilflaeche(a, cos_g, sin_g, g)) / ganz * 32.0;
                let fb = (links + sign(b) * teilflaeche(b, cos_g, sin_g, g)) / ganz * 32.0;
                let ab_bit = u32(clamp(floor(fa + schieben), 0.0, 32.0));
                let bis_bit = u32(clamp(floor(fb + schieben), 0.0, 32.0));
                if bis_bit <= ab_bit { continue; }
                let neu = insertBits(0u, 0xffffffffu, ab_bit, bis_bit - ab_bit) & ~bits;
                if neu == 0u { continue; }
                bits |= neu;
                let glut = textureLoad(h_glut, qs, st);
                let zugewandt = smoothstep(-0.05, 0.15, dot(ns, -d / weg));
                let mehr = glut.rgb * f32(countOneBits(neu)) * w;
                licht_nah += mehr * glut.a;
                sonnig += mehr * (1.0 - glut.a) * zugewandt;
            }
        }
        let t = quer / max(length(quer), 1e-5);
        for (var k = 0u; k < 4u; k++) {
            let anzahl = f32(countOneBits(extractBits(~bits, k * 8u, 8u)));
            let a = g + (f32(k) - 1.5) * 0.62;
            offen += (v * cos(a) + t * sin(a)) * anzahl * w;
        }
        frei += f32(32u - countOneBits(bits)) * w;
        alles += 32.0 * w;
    }
    let teil = 1.0 / max(alles, 1e-5);
    // Beide Schnitte koennen entarten, dann gilt die Flaeche als frei.
    if alles < 1e-4 {
        textureStore(aus_nah, q0, vec4f(0.0, 0.0, 0.0, 1.0));
        textureStore(aus_sonnig, q0, vec4f(0.0));
        textureStore(aus_frei, q0, vec4f(n, 1e-3));
        return;
    }
    let richtung = select(n, offen * teil, dot(offen, offen) > 1e-6);
    textureStore(aus_nah, q0, vec4f(licht_nah * teil * PI, frei * teil));
    textureStore(aus_sonnig, q0, vec4f(sonnig * teil * PI, 0.0));
    // In a steht, wie viel vom Licht der Halbkugel in diesen Schnitt faellt. Zaehlten alle
    // gleich, waere das Mittel ueber die Winkel falsch.
    textureStore(aus_frei, q0, vec4f(richtung, max(alles / 32.0, 1e-3)));
}

// --- Raeumlicher Filter -------------------------------------------------------------

@group(3) @binding(1) var f_nah: texture_2d<f32>;
@group(3) @binding(2) var f_frei: texture_2d<f32>;
@group(3) @binding(3) var f_normale: texture_2d<f32>;
@group(3) @binding(6) var aus_hof: texture_storage_2d<rgba8unorm, write>;
@group(3) @binding(7) var f_tiefe: texture_2d<f32>;
@group(3) @binding(8) var f_nah_alt: texture_2d<f32>;
@group(3) @binding(9) var f_frei_alt: texture_2d<f32>;
@group(3) @binding(10) var f_bewegung: texture_2d<f32>;
@group(3) @binding(11) var f_hof_alt: texture_2d<f32>;
@group(3) @binding(12) var f_sonnig: texture_2d<f32>;
@group(3) @binding(13) var f_sonnig_alt: texture_2d<f32>;
@group(3) @binding(14) var aus_sonnig_glatt: texture_storage_2d<rgba16float, write>;

// So viel zaehlt das neue Bild. Acht Schnitte je Bild koernen zu stark, das Licht der
// Nachbarn aendert sich aber langsam.
const NAH_NEU = 0.3;
// Fuer besonnte Nachbarn reicht das nicht. Einen Lukenrand in der Sonne trifft nur jeder so
// vielte Strahl, an der Wand daneben flackerten davon blockige Flecken. Das lange Mittel gilt nur
// in Raeumen. Im Freien schwanken Himmel und Rueckwurf gegenlaeufig und heben sich nur auf, wenn
// beide gleich lange zaehlen.
const NAH_BILDER = 40.0;

@compute @workgroup_size(8, 8) fn nah_filtern(@builtin(global_invocation_id) i: vec3u) {
    let mass = vec2i(textureDimensions(f_nah));
    let p = vec2i(i.xy);
    if any(p >= mass) { return; }
    let z = textureLoad(f_tiefe, p, 0).r;
    if z >= FERNTIEFE {
        textureStore(aus_nah, i.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        textureStore(aus_frei, i.xy, vec4f(0.0));
        textureStore(aus_hof, i.xy, vec4f(1.0));
        textureStore(aus_sonnig_glatt, i.xy, vec4f(0.0));
        return;
    }
    let n = okta_lesen(textureLoad(f_normale, p, 0).xy);
    let strahl = blick_strahl((vec2f(p) * 2.0 + 0.5) * bild.aufloesung.zw);
    let hier = strahl * z;
    if tief_unter_wasser(bild.auge_zeit.xyz + hier) {
        textureStore(aus_nah, i.xy, vec4f(0.0, 0.0, 0.0, 1.0));
        textureStore(aus_frei, i.xy, vec4f(n, z));
        textureStore(aus_hof, i.xy, vec4f(1.0));
        textureStore(aus_sonnig_glatt, i.xy, vec4f(0.0));
        return;
    }
    let breit = pixelmass() * 2.0 * z;
    var nah = vec4f(0.0);
    var sonnig = vec3f(0.0);
    var frei = vec3f(0.0);
    var hof = 0.0;
    var summe = 0.0;
    let ebene = halbe_ebene(n);
    let hoch = dot(hier, n);
    let je = 1.0 / (breit * 1.5 + 0.002);
    // Aus 4 x 4 Nachbarn die acht gerechneten, jeder mit eigenem Winkel. Das Fenster hat keine
    // Mitte und liegt darum alle zwei Bilder auf der anderen Seite.
    let nr = i32(bild.versatz_nr_schnitt.z);
    let von = p - 1 - ((nr >> 1u) & 1);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 2; x++) {
            let q = von + vec2i(2 * x + ((von.x + von.y + y + nr) & 1), y);
            if any(q < vec2i(0)) || any(q >= mass) { continue; }
            let f = textureLoad(f_frei, q, 0);
            if f.w <= 0.0 { continue; }
            let ab = dot(ebene, vec3f(vec2f(q), 1.0)) * textureLoad(f_tiefe, q, 0).r - hoch;
            let nh = textureLoad(f_normale, q, 0);
            let nq = okta_lesen(nh.xy);
            // Abstand zur Tangentialebene statt Tiefe, damit flache Blicke mitteln.
            let gleich = max(dot(n, nq), 0.0) * max(dot(n, nq), 0.0);
            // Der Rest gilt, wo kein gerechneter Nachbar zur selben Flaeche gehoert, etwa auf
            // einem Halm von einem Bildpunkt.
            var w = exp(-abs(ab) * je) * gleich * gleich * gleich * gleich + 1e-4;
            w *= f.w;
            nah += textureLoad(f_nah, q, 0) * w;
            sonnig += textureLoad(f_sonnig, q, 0).rgb * w;
            frei += f.xyz * w;
            hof += nh.z * w;
            summe += w;
        }
    }
    nah /= max(summe, 1e-8);
    sonnig /= max(summe, 1e-8);
    frei /= max(summe, 1e-8);
    hof /= max(summe, 1e-8);
    // Dieselbe Stelle im vorigen Bild. Passt ihre Tiefe nicht, war dort ein Blatt davor oder
    // etwas anderes, dann gilt allein das neue Bild. So bleibt nichts hinter Bewegtem stehen.
    let uv = (vec2f(p) * 2.0 + 0.5) * bild.aufloesung.zw - textureLoad(f_bewegung, p * 2, 0).xy;
    // Neuere Bilder zaehlen mehr, am Ende das neue ein Zwanzigstel. Nach einem Schnitt baut
    // sich das zurueckgeworfene Licht erst auf, ein gleiches Mittel hinkte ihm nach.
    var laeufe = 0.0;
    if eigen.lauf.x > 0.5 && all(uv >= vec2f(0.0)) && all(uv < vec2f(1.0)) {
        // Gewuerfelt statt gerundet: Bei weniger als einem halben Feld je Bild bliebe der Verlauf
        // sonst stehen, waehrend die Flaeche weiterzieht.
        let genau = (uv * bild.aufloesung.xy - 0.5) * 0.5;
        let q = clamp(vec2i(floor(genau + zufall3(vec3i(p, nr)).xy)), vec2i(0), mass - 1);
        let alt = textureLoad(f_frei_alt, q, 0);
        // Wer geht, war der Wand eben noch ferner. Wer auf dem Schiff mitfaehrt, nicht.
        let soll = (bild.proj_sicht_vorher * vec4f(bild.auge_zeit.xyz + hier, 1.0)).w;
        let daneben = min(abs(alt.w - z), abs(alt.w - soll)) / z;
        let gilt = (1.0 - smoothstep(0.02, 0.05, daneben)) * step(1e-6, alt.w);
        let neu = mix(1.0, max(NAH_NEU, 1.0 / (eigen.lauf.x + 1.0)), gilt);
        let sonnig_alt = textureLoad(f_sonnig_alt, q, 0);
        // Jede Stelle zaehlt ihre Bilder selbst, eine eben erst sichtbare lernt darum rasch.
        let drin = textureLoad(f_normale, p, 0).w;
        laeufe = min(sonnig_alt.a, NAH_BILDER - 2.0) * gilt * drin;
        let vorher = textureLoad(f_nah_alt, q, 0);
        // Im Verlauf steht die Summe.
        let uebrig = max(vorher.rgb - sonnig_alt.rgb, vec3f(0.0)) / eigen.ende.x;
        nah = mix(vec4f(uebrig, vorher.a), nah, neu);
        sonnig = mix(sonnig_alt.rgb / eigen.ende.x, sonnig, min(neu, 2.0 / (laeufe + 2.0)));
        frei = mix(alt.xyz, frei, neu);
        hof = mix(textureLoad(f_hof_alt, q, 0).r, hof, neu);
    }
    textureStore(aus_nah, i.xy, vec4f(nah.rgb + sonnig, nah.a));
    textureStore(aus_sonnig_glatt, i.xy, vec4f(sonnig, laeufe + 1.0));
    textureStore(aus_frei, i.xy, vec4f(frei, z));
    textureStore(aus_hof, i.xy, vec4f(hof, 0.0, 0.0, 0.0));
}
