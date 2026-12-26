// Belichtung, Schein, Tonwerte und Dither.

struct Belichtung { rest: f32, ziel: f32, mittel: f32, frei: f32, warm: vec4f, boden: f32, gruen: vec2f }
@group(3) @binding(1) var e_bild: texture_2d<f32>;
@group(3) @binding(2) var e_schein: texture_2d<f32>;
@group(3) @binding(3) var<storage, read> belichtung: Belichtung;
@group(3) @binding(4) var e_filter: sampler;
@group(3) @binding(5) var e_lokal: texture_2d<f32>;

// Gerade bis zum Knie, darueber weiche Schulter bis Weiss. Wert und Steigung
// schliessen am Knie an. Die Schulter laeuft langsamer aus als eine
// Exponentialkurve, so bleibt um die Sonne herum ein Verlauf.
const KNIE = 0.42;
fn kurve(x: vec3f) -> vec3f {
    // Etwas Kontrast um das mittlere Grau, wie ihn ein Foto gegenueber der Szene hat.
    let k = 0.18 * pow(max(x, vec3f(0.0)) / 0.18, vec3f(1.14));
    let t = max(k - KNIE, vec3f(0.0)) / (1.0 - KNIE);
    let schulter = KNIE + (1.0 - KNIE) * t / pow(1.0 + pow(t, vec3f(1.5)), vec3f(1.0 / 1.5));
    return select(schulter, k, k <= vec3f(KNIE));
}

const NACH_LMS = mat3x3f(
    0.295764, 0.156192, 0.035114,
    0.623073, 0.727251, 0.156589,
    0.081167, 0.116557, 0.808303);
const VON_LMS = mat3x3f(
    6.173533, -1.324031, -0.011699,
    -5.320899, 2.560269, -0.264921,
    0.147354, -0.236238, 1.276522);
fn pq(x: vec3f) -> vec3f {
    let y = pow(max(x, vec3f(0.0)) * 0.01, vec3f(0.1593017578125));
    return pow((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y), vec3f(78.84375));
}
fn pq_zurueck(x: vec3f) -> vec3f {
    let y = pow(max(x, vec3f(0.0)), vec3f(1.0 / 78.84375));
    return pow(max(y - 0.8359375, vec3f(0.0)) / (18.8515625 - 18.6875 * y), vec3f(1.0 / 0.1593017578125)) * 100.0;
}
fn nach_ictcp(c: vec3f) -> vec3f {
    let l = pq(NACH_LMS * c);
    return vec3f(0.5 * l.x + 0.5 * l.y, 1.613769531 * l.x - 3.323486328 * l.y + 1.709716797 * l.z,
        4.378173828 * l.x - 4.245605469 * l.y - 0.132568359 * l.z);
}
fn von_ictcp(i: vec3f) -> vec3f {
    let l = vec3f(i.x + 0.008609037 * i.y + 0.111029625 * i.z, i.x - 0.008609037 * i.y - 0.111029625 * i.z,
        i.x + 0.560031336 * i.y - 0.320627175 * i.z);
    return VON_LMS * pq_zurueck(l);
}

// Ragt Blau ueber Weiss hinaus, wird die Farbe bei gleicher Helligkeit blasser. Nur
// abgeschnitten verloere heller Himmel sein Blau, behielte aber wenig Rot und kippte
// ins Olivgruene. Warme Toene werden abgeschnitten, das gibt um die Sonne herum das
// Gelb, das auch Kameras zeigen.
fn in_den_farbraum(c: vec3f) -> vec3f {
    let grau = clamp(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let teil = min(1.0, (1.0 - grau) / max(c.b - grau, 1e-5));
    return clamp(grau + (c - grau) * teil, vec3f(0.0), vec3f(1.0));
}

// Je Kanal gerechnet kippt Orange ins Gelbe, nur auf die Helligkeit gerechnet
// bleibt die Sonne ein satter Fleck. Ein kleiner Anteil je Kanal genuegt fuer einen sauberen Lauf nach Weiss.
fn tonwerte(c: vec3f) -> vec3f {
    let je_kanal = kurve(c);
    let farbe = nach_ictcp(c);
    let grau = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let ziel = kurve(vec3f(grau)).x;
    let blass = 1.0 - smoothstep(0.48, 0.95, ziel) * smoothstep(0.4, 4.0, grau);
    // Die Helligkeit eines Grautons, ohne Umweg ueber die drei Zapfen.
    let hell = pq(vec3f(ziel)).x;
    let je_helligkeit = von_ictcp(vec3f(hell, farbe.yz * blass * min(hell / max(farbe.x, 1e-6), 1.0)));
    return in_den_farbraum(mix(je_kanal, je_helligkeit, 0.88));
}

// Oertliche Belichtung in Blendenstufen. Grosse helle Flaechen ruecken naeher an
// das mittlere Grau, grosse dunkle ein wenig, Einzelheiten behalten ihren Kontrast.
// Eine festgehaltene Belichtung zeigt die Einheiten unverfaelscht.
fn oertlich(c: vec3f, uv: vec2f) -> f32 {
    if eigen.ende.y > 0.0 { return 1.0; }
    let halb = 0.5 / vec2f(textureDimensions(e_lokal));
    let g = textureSampleLevel(e_lokal, e_filter, clamp(uv, halb, 1.0 - halb), 0.0).xy;
    let l = log2(clamp(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 1e-6, 200.0));
    let d = g.x * l + g.y + log2(belichtung.rest / 0.34);
    let hell = 0.5 * (sqrt(d * d + 0.36) + d);
    let dunkel = 0.5 * (sqrt(d * d + 0.36) - d);
    // Direkt um die Sonne darf das Bild ausbrennen, sonst wirkt sie wie aufgeklebt.
    return exp2(-1.5 * (1.0 - exp(-0.33 * hell)) + 0.12 * dunkel);
}

// Kamera auf Tageslicht: Eine Graukarte unter klarem Himmel bei 45 Grad Sonnenhoehe
// ist neutral. Dort treffen im Verhaeltnis 1,018 : 1 : 0,956 Sonne und Himmel
// zusammen auf, gerechnet mit 48 Wellenlaengen.
const WEISSABGLEICH = vec3f(0.982, 1.0, 1.046);

// Feuerschein bei Nacht. Das Auge gleicht einen Teil des Farbstichs aus: Heller Sand am
// Feuer wirkt gelblich, zum dunklen Rand hin bleibt er roetlich. Weit ueber Weiss rueckt die
// Flamme zusammen, sonst waere sie ein weisser Fleck ohne Zungen. `x` ist fertig belichtet.
const FLAMME_AB = 1.0;
// Heller wird der beschienene Boden kaum, siehe KERN_WEISS. Was dunkler ist, hebt das Auge
// etwas an, sonst versaenke die Umgebung.
const BODEN_BIS = 0.4;
fn am_feuer(x: vec3f) -> vec3f {
    let a = belichtung.warm.a;
    if a <= 0.0 || eigen.ende.y > 0.0 { return x; }
    let grau = vec3f(0.2126, 0.7152, 0.0722);
    let l = max(dot(x, grau), 1e-9);
    // Nur was selbst warm beleuchtet ist. Der blaue Abendhimmel dahinter bleibt, wie er ist.
    let stich = max(belichtung.warm.x - belichtung.warm.y, 0.1);
    let warm = clamp(1.5 * log2(max(x.r, 1e-9) / max(x.b, 1e-9)) / stich, 0.0, 1.0);
    let teil = a * warm * (mix(0.12, 0.36, smoothstep(0.02, 0.35, l)) + 0.1 * smoothstep(1.0, 5.0, l));
    let c = x * exp2(-teil * vec3f(0.55 * belichtung.warm.x, 0.0, belichtung.warm.y));
    var hell = l;
    if l > FLAMME_AB { hell = FLAMME_AB * pow(l / FLAMME_AB, 0.2); }
    if l < BODEN_BIS { hell = BODEN_BIS * pow(l / BODEN_BIS, 0.75); }
    return c * mix(l, hell, a * max(warm, 1.0 - smoothstep(0.02, 0.12, l))) / max(dot(c, grau), 1e-9);
}

// Unter Blaettern gewoehnt sich das Auge an die Farbe des Lichts, aber nicht ganz. In einfarbigem
// Licht waeren es nach CIECAM02 rund 85 %. Im Wald liegen Sonnenflecken dazwischen, darum weniger,
// 60 % sind geschaetzt. Die Flecken selbst haben neutrales Licht und bleiben, wie sie sind.
const LAUB_AUSGLEICH = 0.6;
fn unter_laub(x: vec3f) -> vec3f {
    if all(belichtung.gruen == vec2f(0.0)) || eigen.ende.y > 0.0 { return x; }
    let grau = vec3f(0.2126, 0.7152, 0.0722);
    let schatten = 1.0 - smoothstep(0.08, 0.4, dot(x, grau));
    let mehr = exp2(LAUB_AUSGLEICH * schatten * belichtung.gruen);
    let c = x * vec3f(mehr.x, 1.0, mehr.y);
    return c * dot(x, grau) / max(dot(c, grau), 1e-9);
}

fn nach_srgb(c: vec3f) -> vec3f {
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}
fn von_srgb(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

fn lesen(p: vec2i) -> vec3f {
    return textureLoad(e_bild, clamp(p, vec2i(0), vec2i(textureDimensions(e_bild)) - 1), 0).rgb;
}

// Unter rund 3 cd/m2 uebernehmen die Staebchen. Sie sehen keine Farben, Blau heller und
// Rot fast schwarz. `c` ist das Licht im Bild, `x` dasselbe fertig belichtet.
fn nachtsicht(x: vec3f, c: vec3f) -> vec3f {
    if eigen.ende.y > 0.0 { return x; }
    let hell = max(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 1e-9) / eigen.sonne.w;
    let farbig = smoothstep(-2.5, 0.5, log2(hell) / 3.3219);
    if farbig >= 1.0 { return x; }
    return mix(dot(x, vec3f(0.062, 0.608, 0.330)) * vec3f(0.88, 1.01, 1.25), x, farbig);
}

// --- Abbildung einer Kamera ------------------------------------------------------

// Kleinbild, 24 mm hoher Sensor, Blende 8. Durchmesser des Zerstreuungskreises in
// Bildpunkten fuer Dinge in z m Entfernung.
fn unschaerfe(z: f32) -> f32 {
    let brennweite = 0.012 / length(bild.proj_sicht_invers[1].xyz);
    let s = max(belichtung.frei, 0.4);
    let kreis = brennweite * brennweite / 8.0 * abs(z - s) / (max(z, 0.05) * s);
    return min(kreis / 0.024 * f32(textureDimensions(e_bild).y), 8.0);
}
// Mittel ueber den Zerstreuungskreis. Scharfe Nachbarn laufen nicht hinein.
fn objektiv(p: vec2i, scharf: vec3f, kreis: f32) -> vec3f {
    if kreis < 0.8 { return scharf; }
    var summe = scharf;
    var gewicht = 1.0;
    for (var k = 0; k < 12; k++) {
        let a = f32(k) * 2.39996323;
        let r = 0.5 * kreis * sqrt((f32(k) + 0.7) / 12.0);
        let q = clamp(p + vec2i(round(vec2f(cos(a), sin(a)) * r)), vec2i(0), vec2i(textureDimensions(e_bild)) - 1);
        let c = textureLoad(e_bild, q, 0);
        let w = clamp(0.5 * unschaerfe(c.a) - r + 1.0, 0.0, 1.0);
        summe += c.rgb * w;
        gewicht += w;
    }
    return summe / gewicht;
}
// Kennlinie: steil um das mittlere Grau, Tiefen laufen zu, gut vier Blenden darueber
// ist Weiss erreicht.
const STEIL = 1.4;
fn kennlinie(x: vec3f) -> vec3f {
    let grau = pow(0.18, STEIL) * (1.0 / 0.18 - 1.0);
    let y = pow(max(x, vec3f(0.0)), vec3f(STEIL));
    let weiss = pow(5.0, STEIL);
    return min(y / (y + grau) * ((weiss + grau) / weiss), vec3f(1.0));
}
// Jeder Farbkanal laeuft durch dieselbe Kennlinie. Das hebt die Saettigung und laesst
// Lichter ueber Gelb nach Weiss ausbrennen. Ein Rest haelt den Farbton.
fn entwickeln(c: vec3f) -> vec3f {
    let je_kanal = kennlinie(c);
    let grau = max(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 1e-6);
    let ziel = kennlinie(vec3f(grau)).x;
    // Knapp unter Weiss abfangen und stetig ausbleichen, sonst bekaeme der
    // ausgebrannte Fleck um die Sonne einen harten Rand.
    let ton = in_den_farbraum(c / grau * min(ziel, 0.99));
    return mix(je_kanal, mix(ton, vec3f(1.0), smoothstep(0.75, 0.99, ziel)), 0.3);
}
fn kamera_bild(p: vec2i, uv: vec2f, scharf: vec3f, schein: vec3f) -> vec3f {
    if eigen.kamera.y < 0.5 {
        let klar = mix(scharf, schein, eigen.ende.w);
        return entwickeln(nachtsicht(unter_laub(am_feuer(klar * pow(oertlich(klar, uv), eigen.kamera.z) * belichtung.rest * WEISSABGLEICH)), klar));
    }
    let mitte = textureLoad(e_bild, p, 0);
    let kreis = unschaerfe(mitte.a);
    let c = objektiv(p, mix(scharf, mitte.rgb, smoothstep(0.5, 1.2, kreis)), kreis);
    let m = bild.proj_sicht_invers;
    let quer = (uv * 2.0 - 1.0) * vec2f(length(m[0].xyz), length(m[1].xyz));
    let kosinus2 = 1.0 / (1.0 + dot(quer, quer));
    let rand = mix(1.0, kosinus2 * kosinus2, 0.2);
    let x = mix(c, schein, eigen.ende.w);
    return entwickeln(unter_laub(am_feuer(x * pow(oertlich(x, uv), eigen.kamera.z) * rand * belichtung.rest * WEISSABGLEICH)));
}

// Schmerz engt den Blick ein: Der Rand wird dunkler und roetlich, die Mitte bleibt.
fn eingeengt(c: vec3f, uv: vec2f) -> vec3f {
    let aussen = smoothstep(0.55, 1.35, length(uv * 2.0 - 1.0));
    return c * mix(vec3f(1.0), vec3f(0.62, 0.3, 0.24), aussen * eigen.passat.z);
}

@fragment fn abschliessen(e: VollbildAus) -> @location(0) vec4f {
    let p = vec2i(e.pos.xy);
    let c = lesen(p);
    // Holt zurueck, was die Glaettung an Kanten nimmt, ohne neue Saeume.
    let l = lesen(p - vec2i(1, 0)); let r = lesen(p + vec2i(1, 0));
    let o = lesen(p - vec2i(0, 1)); let u = lesen(p + vec2i(0, 1));
    // Neben Feuer oder Sonne zoege der Unterschied einen Randpunkt bis ins Schwarze.
    let mehr = max(c + (c - 0.25 * (l + r + o + u)) * eigen.ende.z, 0.5 * c);
    let scharf = clamp(mehr,
        min(c, min(min(l, r), min(o, u))), max(c, max(max(l, r), max(o, u))));
    // Der Filter laeuft in der Breite um, am Bildrand bleibt deshalb ein halber Texel Abstand.
    let saum = 0.5 / vec2f(textureDimensions(e_schein));
    let uv = clamp(e.uv, saum, 1.0 - saum);
    let schein = textureSampleLevel(e_schein, e_filter, uv, 0.0).rgb;
    let x = nachtsicht(unter_laub(am_feuer(mix(scharf, schein, eigen.ende.w) * belichtung.rest * oertlich(c, uv) * WEISSABGLEICH)), c);
    let rauschen = zufall3(vec3i(p, i32(bild.versatz_nr_schnitt.z)));
    let zweiter = zufall3(vec3i(p.yx + 517, i32(bild.versatz_nr_schnitt.z)));
    if eigen.kamera.x > 0.5 {
        let y = nach_srgb(eingeengt(kamera_bild(p, e.uv, scharf, schein), e.uv));
        // Photonenrauschen: in den Tiefen am staerksten, in ausgebrannten Flaechen keines.
        let korn = (rauschen.x + rauschen.y - zweiter.x - zweiter.y) * 2.2 * eigen.kamera.y * (1.0 - y * y) + (rauschen - zweiter);
        return vec4f(von_srgb(clamp(y + korn / 255.0, vec3f(0.0), vec3f(1.0))), 1.0);
    }
    let bild_srgb = nach_srgb(eingeengt(tonwerte(x), e.uv)) + (rauschen - zweiter) / 255.0 * f32(any(x > vec3f(0.0)));
    return vec4f(von_srgb(clamp(bild_srgb, vec3f(0.0), vec3f(1.0))), 1.0);
}
