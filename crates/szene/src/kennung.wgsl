// Kennungen schreiben und auswerten, siehe szene::kennung. Setzt gemeinsam.wgsl voraus.

@group(3) @binding(0) var kennung_bild: texture_2d<u32>;
@group(3) @binding(1) var kennung_tiefe: texture_depth_2d;

fn kennung_packen(gruppe: u32, dreieck: u32) -> u32 { return (gruppe << 8u) | dreieck; }

// Gruppen einer Oberflaeche: ab der ersten bis vor die letzte.
struct Eigene { ab: u32, bis: u32 }

// Ausserhalb des Bilds liest die Karte 0, also nichts Eigenes.
fn kennung_lesen(p: vec2i) -> u32 { return textureLoad(kennung_bild, p, 0).x; }
fn ist_eigen(k: u32, e: Eigene) -> bool { return (k >> 8u) >= e.ab && (k >> 8u) < e.bis; }
fn kennung_ort(p: vec2i) -> vec3f {
    return welt_aus_tiefe((vec2f(p) + 0.5) * bild.aufloesung.zw, textureLoad(kennung_tiefe, p, 0));
}

// Ein Bildpunkt auf einer Oberflaeche. `rechts` und `unten` fuehren auf ihr zum
// naechsten Bildpunkt, wie dpdx und dpdy beim gewoehnlichen Zeichnen.
struct Sichtpunkt {
    ort: vec3f,
    rechts: vec3f,
    unten: vec3f,
    // Die Oberflaeche liegt hier vorn.
    eigen: bool,
    // Sie liegt hier oder im selben Viererblock vorn. Nur dann lohnt das Rechnen, ohne
    // `eigen` allein fuer die Ableitungen der Nachbarn.
    noetig: bool,
}

// Weg zum Bildpunkt in Richtung `o`. Vorrang hat ein Nachbar auf demselben Dreieck,
// zuerst der im selben Viererblock. Sonst gilt der naehere auf derselben Oberflaeche,
// hinter einer Kuppe ginge es sonst weit weg weiter.
fn kennung_schritt(p: vec2i, k: u32, hier: vec3f, o: vec2i, e: Eigene) -> vec3f {
    let gerade = dot(p & vec2i(1), o) == 0;
    let zuerst = select(-o, o, gerade);
    let kz = kennung_lesen(p + zuerst);
    let vz = select(-1.0, 1.0, gerade);
    if kz == k { return (kennung_ort(p + zuerst) - hier) * vz; }
    let kd = kennung_lesen(p - zuerst);
    if kd == k { return (hier - kennung_ort(p - zuerst)) * vz; }
    var weg = vec3f(1e18);
    if ist_eigen(kz, e) { weg = (kennung_ort(p + zuerst) - hier) * vz; }
    if ist_eigen(kd, e) {
        let b = (hier - kennung_ort(p - zuerst)) * vz;
        if dot(b, b) < dot(weg, weg) { weg = b; }
    }
    if weg.x < 1e18 { return weg; }
    // Ganz allein steht ein Bildpunkt quer zum Blick.
    let t = textureLoad(kennung_tiefe, p, 0);
    return welt_aus_tiefe((vec2f(p + o) + 0.5) * bild.aufloesung.zw, t) - hier;
}

fn sichtpunkt(p: vec2i, e: Eigene) -> Sichtpunkt {
    var q = p;
    var k = kennung_lesen(p);
    let eigen = ist_eigen(k, e);
    for (var i = 1; i < 4 && !ist_eigen(k, e); i++) {
        q = p ^ vec2i(i & 1, i >> 1u);
        k = kennung_lesen(q);
    }
    if !ist_eigen(k, e) { return Sichtpunkt(vec3f(0.0), vec3f(0.0), vec3f(0.0), false, false); }
    let ort = kennung_ort(q);
    let rechts = kennung_schritt(q, k, ort, vec2i(1, 0), e);
    let unten = kennung_schritt(q, k, ort, vec2i(0, 1), e);
    // Neben der Oberflaeche geht sie fuer die Nachbarn eben weiter.
    let d = vec2f(p - q);
    return Sichtpunkt(ort + d.x * rechts + d.y * unten, rechts, unten, eigen, true);
}

// Kippt die Normale nach einer Erhebung in m, wie `stoff_normale` aus `stoffe`, aber mit
// den Wegen aus `s`. Springt die Flaeche im Viererblock, sagt der Unterschied der Hoehen
// nichts, dann bleibt die Richtung in dieser Achse, wie sie ist.
fn sichtpunkt_normale(s: Sichtpunkt, normale: vec3f, hoehe: f32) -> vec3f {
    let zx = length(dpdxFine(s.ort) - s.rechts) <= length(s.rechts);
    let zy = length(dpdyFine(s.ort) - s.unten) <= length(s.unten);
    let hx = select(0.0, dpdxFine(hoehe), zx);
    let hy = select(0.0, dpdyFine(hoehe), zy);
    let rx = cross(s.unten, normale);
    let ry = cross(normale, s.rechts);
    let det = dot(s.rechts, rx);
    let kipp = sign(det) * (hx * rx + hy * ry) / max(abs(det), 1e-12);
    // Steile Kanten laufen weich gegen 50 Grad.
    return normalize(normale - kipp / sqrt(1.0 + dot(kipp, kipp) / 1.44));
}
