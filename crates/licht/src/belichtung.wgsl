// Belichtung aus dem Histogramm und Streuung heller Quellen.

// boden: So hell ist beschienener Boden hoechstens, Helleres ist Flamme.
// frei: Schaerfeebene in m. warm: Farbstich des Feuerscheins in Blenden, Rot und Blau gegen
// Gruen, a wie sehr das Auge ihn sieht. gruen: Wie viel Rot und Blau dem Licht unter Laub
// gegen Gruen fehlt, verglichen mit dem Freien, in Blenden.
struct Belichtung { rest: f32, ziel: f32, mittel: f32, frei: f32, warm: vec4f, boden: f32, gruen: vec2f }

@group(3) @binding(1) var e_bild: texture_2d<f32>;
@group(3) @binding(2) var<storage, read_write> klassen: array<atomic<u32>, 259>;
@group(3) @binding(3) var<storage, read_write> belichtung: Belichtung;

// Von 1 cd/m2 im tiefen Schatten bei Tag bis zur Flamme bei Nacht.
const LOG_VON = -20.0;
const LOG_WEITE = 32.0;
// So viele Blenden regelt das Auge gegenueber der Grundbelichtung nach. Vom Strand in den
// Wald faellt das Licht um bis zu 7,6, neben einem Feuer bei Nacht steigt es um rund 7.
const NACH = 8.0;
// So hell duerfen bei Nacht die hellsten 3 % und das hellste Prozent hoechstens werden, in
// Blenden ueber Weiss. Die zweite Grenze gilt dem Feuer, das im Bild klein ist. Der Boden
// daneben muss unter Weiss bleiben, sonst hebt sich die Flamme nicht von ihm ab.
const SCHEIN_WEISS = -1.8;
const KERN_WEISS = -1.5;
// Weiter oeffnet es nie, das entspricht EV -6. Im Sternenlicht sieht man damit gerade
// noch Umrisse. Wo gar kein Licht ist, bleibt es schwarz.
fn hoechstens() -> f32 { return min(log2(53.0 / eigen.sonne.w), NACH); }

// Weiter schliesst es nie. Die Grundbelichtung der Nacht ist EV 2, ein brennender Wald macht
// es daneben taghell. Bis EV 16 kommt das Auge immer mit.
fn tiefstens() -> f32 { return min(-NACH, -16.26 - log2(eigen.sonne.w)); }

// Ob in diese Richtung eine Flamme steht. Sie zaehlt nicht mit, sonst schloesse sich das Auge
// vor einer Fackel in der Hand, bis der Boden davor schwarz waere. Steht man im Feuer, fuellt
// sie den Blick und zaehlt doch.
fn in_der_flamme(r: vec3f) -> bool {
    var i = 0u;
    while i < lampen.zahl {
        let l = lampen.liste[i];
        let hin = l.ort.xyz - bild.auge_zeit.xyz;
        let d = max(length(hin), 0.05);
        // Steht das Auge in einer Gruppe, liegt ihre Mitte vielleicht hinter ihm und eine ihrer
        // Flammen trotzdem davor.
        if l.staerke.w > 0.05 * d && l.staerke.w + l.ort.w >= 0.7 * d { i++; continue; }
        // Kleine Flammen schlagen weit ueber ihre Lampe hinaus. Mehr als 44 Grad um sie fallen
        // nie weg, sonst bliebe neben der Fackel kein Boden zum Messen.
        let gross = min((l.staerke.w + 2.5 * l.ort.w + 0.25) / d, 0.7);
        let trifft = dot(hin, r) > d * sqrt(1.0 - gross * gross);
        // Einzelne Flammen haben keine Ausdehnung als Gruppe.
        if trifft && l.staerke.w > 0.05 * d { i++; continue; }
        // Ob man im Feuer steht, sagt seine wahre Groesse ohne den Zuschlag.
        if trifft && l.staerke.w + l.ort.w < 0.7 * d { return true; }
        i = l.weiter;
    }
    return false;
}

@compute @workgroup_size(8, 8) fn histogramm(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy * 8u + ((i.yx * 5u) & vec2u(7u));
    if any(p >= textureDimensions(e_bild)) { return; }
    let l = dot(textureLoad(e_bild, p, 0).rgb, vec3f(0.2126, 0.7152, 0.0722));
    // Schwarz, die Sonnenscheibe und Flammen zaehlen nicht mit.
    // Der Boden neben einem brennenden Baum schon, er hat einige Tausend cd/m2, im
    // Waldbrand noch mehr.
    if l <= 1e-6 || l > max(max(500.0, 5000.0 * eigen.sonne.w), belichtung.boden) { return; }
    if lampen.zahl > 0u && in_der_flamme(normalize(welt_aus_tiefe((vec2f(p) + 0.5) / vec2f(textureDimensions(e_bild)), 0.5) - bild.auge_zeit.xyz)) { return; }
    let k = u32(clamp((log2(l) - LOG_VON) / LOG_WEITE * 256.0, 0.0, 255.0));
    atomicAdd(&klassen[k], 1u);
    // Farbe des Lichts, helle Stellen zaehlen mehr. Dahinter stehen Gewicht, Rot und Blau.
    let c = max(textureLoad(e_bild, p, 0).rgb, vec3f(1e-9));
    let w = min(l * belichtung.rest, 1.0) * 64.0;
    let stich = clamp(log2(c.rb / c.g), vec2f(-8.0), vec2f(8.0)) + 8.0;
    atomicAdd(&klassen[256], u32(w));
    atomicAdd(&klassen[257], u32(w * stich.x));
    atomicAdd(&klassen[258], u32(w * stich.y));
}

@compute @workgroup_size(1) fn belichten() {
    var summe = 0u;
    for (var k = 0u; k < 256u; k++) { summe += atomicLoad(&klassen[k]); }
    var am_auge = 0.0;
    var deckt = 0.0;
    var i = 0u;
    while i < lampen.zahl {
        let l = lampen.liste[i];
        if !lampe_genuegt(l, bild.auge_zeit.xyz, 0.5) { i++; continue; }
        i = l.weiter;
        let q = lampe_bei(l, bild.auge_zeit.xyz);
        deckt += q.winkel * q.winkel;
        am_auge += dot(q.menge, vec3f(0.2126, 0.7152, 0.0722));
    }
    am_auge *= lampen_zusammen(deckt);
    // Heller Sand wirft rund ein Zehntel davon als Leuchtdichte zurueck. Voraus kann es
    // viermal heller sein als am Auge.
    belichtung.boden = min(0.4 * am_auge, 60000.0);
    let farbig = vec3f(f32(atomicLoad(&klassen[256])), f32(atomicLoad(&klassen[257])), f32(atomicLoad(&klassen[258])));
    for (var k = 256u; k < 259u; k++) { atomicStore(&klassen[k], 0u); }
    // Unter dem Blaetterdach faerben Laub und Laubstreu das Licht gruen bis gelb. Gemessen
    // wird am Auge aus allen Richtungen, nicht im Bild: Blaetter werfen fast kein Blau zurueck,
    // ihr Glanz und der Dunst davor verfaelschten es. Verglichen wird mit dem Licht im Freien, ein Abendrot bleibt so auch im Wald rot. Im Freien aendert sich
    // nichts, bei Nacht auch nicht, dort leuchtet hoechstens Feuer.
    var gruen = vec2f(0.0);
    let dach = 1.0 - smoothstep(0.15, 0.6, kronenlicht_bei(bild.auge_zeit.xyz).w);
    if dach > 0.0 {
        let frei = max(sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)), vec3f(1e-9));
        var hier = vec3f(1e-9);
        for (var k = 0u; k < 6u; k++) {
            let n = vec3f(vec3u(k / 2u) == vec3u(0u, 1u, 2u)) * select(-1.0, 1.0, k % 2u == 0u);
            hier += ferne_einstrahlung(bild.auge_zeit.xyz, n);
        }
        let fehlt = log2(frei.rb / frei.g) - log2(hier.rb / hier.g);
        // Mehr fehlt auch in 238 gemessenen Waldspektren nicht (Chiao u. a. 2000, JOSA A 17).
        gruen = clamp(fehlt, vec2f(-0.35), vec2f(0.35, 0.7)) * dach * smoothstep(-0.02, 0.1, bild.sonne_dt.y);
    }
    var warm = vec4f(0.0);
    var ab = f32(summe) * 0.4;
    var bis = f32(summe) * 0.95;
    var wert = 0.0;
    var zahl = 0.0;
    var alle = 0.0;
    var gezaehlt = 0.0;
    var licht_oben = LOG_VON;
    var schein_oben = LOG_VON;
    var kern_oben = LOG_VON;
    for (var k = 0u; k < 256u; k++) {
        var n = f32(atomicLoad(&klassen[k]));
        let stufe = LOG_VON + (f32(k) + 0.5) / 256.0 * LOG_WEITE;
        alle += n * stufe;
        if gezaehlt < 0.95 * f32(summe) { licht_oben = stufe; }
        if gezaehlt < 0.97 * f32(summe) { schein_oben = stufe; }
        if gezaehlt < 0.99 * f32(summe) { kern_oben = stufe; }
        gezaehlt += n;
        let weg = min(n, ab);
        ab -= weg;
        n = min(n - weg, max(bis - weg, 0.0));
        bis -= weg + n;
        wert += n * (LOG_VON + (f32(k) + 0.5) / 256.0 * LOG_WEITE);
        zahl += n;
        atomicStore(&klassen[k], 0u);
    }
    if zahl > 0.0 {
        // Helles bleibt etwas heller, Dunkles etwas dunkler, wie auf einem Foto.
        belichtung.mittel = wert / zahl;
        // Unter rund 2000 cd/m2 bleibt das Bild dunkler, sonst saehe Daemmerung wie Tag aus.
        let absolut = belichtung.mittel - log2(eigen.sonne.w);
        belichtung.ziel = clamp((log2(0.36) - belichtung.mittel) * 0.75
            + clamp((absolut - 11.0) * 0.16, -1.6, 0.0), -NACH, hoechstens());
        // Am Feuer stellt sich das Auge auf den Schein ein, auch wenn ringsum Nacht ist.
        // Bei Tag zaehlt das Hellste nicht, dort waere es das Glitzern im Wasser.
        var nachts = 1.0 - smoothstep(4.0, 8.0, absolut);
        // Streng gilt das nur, wo das Feuer allein Licht gibt. In der Daemmerung ist das Bild
        // im Ganzen nicht warm, dort dunkelte ein kleines Nest sonst Strand und Himmel ab.
        let stich = farbig.yz / max(farbig.x, 1.0) - 8.0;
        let allein = select(0.0, smoothstep(1.5, 3.5, stich.x - stich.y), lampen.zahl > 0u && farbig.x > 0.0);
        // Ein grosser Brand macht es taghell. Nacht ist trotzdem, das sagen Sonne und Himmel.
        let himmel = dot(sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)), vec3f(0.2126, 0.7152, 0.0722));
        nachts = max(nachts, allein * (1.0 - smoothstep(4.0, 8.0, log2(max(0.1 * himmel / eigen.sonne.w, 1e-9)))));
        // Mitten im Feuer gilt es auch am Tag, wenn unter Baeumen sonst wenig Licht ist.
        let raum = lichtraum_bei(bild.auge_zeit.xyz, vec3f(0.0));
        let dort = himmel * mix(kronenlicht_bei(bild.auge_zeit.xyz).w, raum.offen, raum.drin);
        nachts = max(nachts, allein * smoothstep(0.5, 3.0, am_auge / max(dort, 1e-6)));
        // Unter 128 cd/m2 bleibt das Auge weiter offen. Eine Fackel macht nahe Blaetter hell,
        // man sieht damit trotzdem den Boden einige Meter weit.
        let locker = 0.3 * clamp(7.0 - (vec2f(schein_oben, kern_oben) - log2(eigen.sonne.w)), vec2f(0.0), vec2f(7.0));
        var grenze = min(mix(1.0, SCHEIN_WEISS + locker.x, allein) - schein_oben, mix(2.0, KERN_WEISS + locker.y, allein) - kern_oben);
        // Neben einer Flamme gewoehnt sich das Auge nie ganz an die Dunkelheit dahinter. Bei
        // 6 lx, einer Fackel in 2 m, steht Weiss bei 6 cd/m2. Mehr Licht blendet staerker.
        let lux = log2(max(am_auge / eigen.sonne.w, 0.01));
        grenze = min(grenze, mix(NACH, -1.8 - 0.25 * lux - log2(eigen.sonne.w), allein));
        belichtung.ziel = max(mix(belichtung.ziel, min(belichtung.ziel, grenze), nachts), tiefstens());
        // An warmes Licht passt sich das Auge an, aber nur, wenn es vom Feuer kommt. Das
        // Abendrot soll rot bleiben.
        if lampen.zahl > 0u && farbig.x > 0.0 {
            warm = vec4f(max(stich.x, 0.0), min(stich.y, 0.0), 0.0, nachts * allein);
        }
    }
    if eigen.kamera.x > 0.5 && gezaehlt > 0.0 {
        // Eine Kamera misst das ganze Bild und schont die Lichter. Im Gegenlicht
        // wird der Vordergrund deshalb dunkel.
        let absolut = alle / gezaehlt - log2(eigen.sonne.w);
        belichtung.ziel = clamp(min(log2(0.19) - alle / gezaehlt, log2(eigen.kamera.w) - licht_oben)
            + clamp((absolut - 11.0) * 0.16, -1.6, 0.0), -NACH, hoechstens());
        // Autofokus auf die untere Bildmitte, in m.
        var weit = 0.0;
        for (var k = 0; k < 9; k++) {
            let uv = vec2f(0.42 + 0.08 * f32(k % 3), 0.48 + 0.1 * f32(k / 3));
            weit += log2(clamp(textureLoad(e_bild, vec2u(uv * vec2f(textureDimensions(e_bild))), 0).a, 0.4, 60.0)) / 9.0;
        }
        let nach = select(1.0 - exp(-4.0 * eigen.lauf.w), 1.0, eigen.lauf.x < 6.0 || belichtung.frei <= 0.0);
        belichtung.frei = mix(belichtung.frei, exp2(weit), nach);
    }
    if eigen.ende.y > 0.0 { belichtung.ziel = log2(eigen.ende.y); }
    let jetzt = log2(max(belichtung.rest, 1e-4)) + log2(eigen.ende.x);
    // Nach einem Schwenk von der Sonne weg bliebe das kontrastreichere Kamerabild
    // sonst sekundenlang duester.
    let gemach = select(5.0, 2.5, eigen.kamera.x > 0.5);
    // Aus der Sonne unter Deck fehlen viele Blenden. Den groessten Teil davon holt das Auge rasch
    // auf, sonst waere es dort sekundenlang schwarz. Der Rest und kleine Wechsel gehen gemach,
    // vorbeiziehende Sonnenflecken lassen das Bild deshalb nicht pumpen.
    let hellt_auf = mix(gemach, 0.8, smoothstep(1.5, 3.5, belichtung.ziel - jetzt));
    let zeit = select(hellt_auf, 1.0, belichtung.ziel < jetzt) * mix(1.0, 0.2, eigen.passat.y);
    var teil = 1.0 - exp(-2.303 * eigen.lauf.w / zeit);
    if eigen.lauf.x < 6.0 || belichtung.rest <= 0.0 || abs(eigen.kamera.x) > 1.5 { teil = 1.0; }
    belichtung.rest = exp2(mix(jetzt, belichtung.ziel, teil));
    belichtung.warm = mix(belichtung.warm, warm, teil);
    belichtung.gruen = mix(belichtung.gruen, gruen, teil);
}

// --- Schein ----------------------------------------------------------------------

@group(3) @binding(2) var aus_schein: texture_storage_2d<rgba16float, write>;
@group(3) @binding(3) var e_grob: texture_2d<f32>;

// Obergrenze je Bildpunkt vor dem Streuen, sonst flackert um einzelne Glitzerpunkte
// im Wasser ein Hof. Die Sonne selbst steht ruhig und zaehlt mit ihrer vollen
// Leuchtdichte. Erst ihr Streulicht macht aus der Scheibe von 0,53 Grad den
// ausgebrannten Fleck, den jede Kamera zeigt.
const SCHEIN_GRENZE = 240.0;

// Bildort der Sonne in uv, z Halbmesser der Scheibe in Bildpunkten, 0 hinter der Kamera.
fn sonnenort() -> vec3f {
    var s = bild.sonne_dt.xyz;
    var halb = 0.004651;
    // Aus dem Wasser gesehen steht sie gebrochen im Himmelsfenster, und die Wellen
    // verschmieren sie auf einige Grad.
    if bild.auge_zeit.y < -0.1 {
        s = -refract(-s, vec3f(0.0, 1.0, 0.0), 1.0 / 1.34);
        halb = 0.07;
    }
    let q = bild.proj_sicht_ruhig * vec4f(s, 0.0);
    if q.w <= 0.0 { return vec3f(0.0); }
    let pixel = length(bild.proj_sicht_invers[1].xyz) * 2.0 * bild.aufloesung.w * q.w;
    return vec3f(q.xy / q.w * vec2f(0.5, -0.5) + 0.5, halb / pixel);
}
fn quelle(uv: vec2f, sonne: vec3f, texel: vec2f) -> vec3f {
    let c = textureSampleLevel(e_bild, licht_filter, uv, 0.0).rgb;
    // In groben Stufen reicht die Sonne ein paar Texel ueber ihre Scheibe hinaus.
    let weg = length((uv - sonne.xy) * bild.aufloesung.xy);
    if sonne.z > 0.0 && weg < sonne.z * 1.3 + 3.0 * texel.y * bild.aufloesung.y { return c; }
    return c / max(1.0, max(c.r, max(c.g, c.b)) / SCHEIN_GRENZE);
}
@compute @workgroup_size(8, 8) fn schein_hinab(@builtin(global_invocation_id) i: vec3u) {
    let texel = 1.0 / vec2f(textureDimensions(e_bild));
    let uv = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(aus_schein));
    let sonne = sonnenort();
    // Fuenf sich ueberlappende Vierergruppen, Mitte doppelt gewogen.
    var summe = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0 * 0.5;
            summe += quelle(uv + vec2f(f32(x), f32(y)) * 2.0 * texel, sonne, texel) * w;
        }
    }
    for (var k = 0; k < 4; k++) {
        summe += quelle(uv + (vec2f(f32(k & 1), f32(k >> 1)) * 2.0 - 1.0) * texel, sonne, texel) * 0.125;
    }
    textureStore(aus_schein, i.xy, vec4f(summe, 1.0));
}
@compute @workgroup_size(8, 8) fn schein_hinauf(@builtin(global_invocation_id) i: vec3u) {
    let texel = 1.0 / vec2f(textureDimensions(e_grob));
    let uv = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(aus_schein));
    var summe = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            summe += textureSampleLevel(e_grob, licht_filter, uv + vec2f(f32(x), f32(y)) * texel, 0.0).rgb * w;
        }
    }
    let fein = textureSampleLevel(e_bild, licht_filter, uv, 0.0).rgb;
    textureStore(aus_schein, i.xy, vec4f(mix(fein, summe, 0.62), 1.0));
}
