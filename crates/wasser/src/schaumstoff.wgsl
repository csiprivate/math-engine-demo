// Schaum als Stoff. Eingang ist die Dicke der Lage in mm, daraus folgen
// Deckkraft, Farbe, Neigung und Durchlicht.
//
// Dicker als etwa 6 mm liegen viele Blasen uebereinander und streuen jedes
// Licht: weiss, mit feinen Poren. Unter 3 mm liegt nur eine Schicht: Man sieht
// durch die Kuppeln auf den Grund, hell sind die Waende und Glanzpunkte.

fn blasen_zufall(p: vec2i, k: u32) -> vec3f {
    var x = vec3u(bitcast<vec2u>(p), k) * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return vec3f(x >> vec3u(8u)) / 16777216.0;
}

struct Blase {
    // Ort in Halbmessern ab der Mitte. Laenge ueber 1: keine Blase hier.
    lage: vec2f,
    keim: f32,
}

// Die Blase, die den Ort bedeckt, aus einem Gitter der Kante `zelle` in m.
// `anteil` der Zellen ist besetzt, der Halbmesser liegt zwischen `von` und `bis`
// Zellen und bleibt unter einer halben, damit sich Nachbarn kaum schneiden.
fn blase_bei(p: vec2f, zelle: f32, anteil: f32, von: f32, bis: f32, k: u32) -> Blase {
    let q = vec2f(0.829 * p.x + 0.559 * p.y, -0.559 * p.x + 0.829 * p.y) / zelle;
    let zeile = i32(floor(q.y));
    var b = Blase(vec2f(9.0), 0.0);
    for (var y = -1; y <= 1; y++) {
        // Jede Zeile liegt anders, sonst staenden die Blasen in Reih und Glied.
        let quer = q.x + 7.0 * blasen_zufall(vec2i(zeile + y, 913), k).x;
        let spalte = i32(floor(quer));
        for (var x = -1; x <= 1; x++) {
            let z = vec2i(spalte + x, zeile + y);
            let w = blasen_zufall(z, k);
            if fract(w.z * 57.0) > anteil { continue; }
            let r = mix(von, bis, w.z * w.z);
            let d = (vec2f(quer, q.y) - vec2f(z) - 0.5 - 0.5 * (w.xy * 2.0 - 1.0)) / r;
            if dot(d, d) < dot(b.lage, b.lage) { b = Blase(d, w.x); }
        }
    }
    return b;
}

struct Stoff {
    // Anteil, der den Grund verdeckt, und Rueckstrahlung der Lage.
    deckung: f32,
    weiss: vec3f,
    // Gefaelle der Oberflaeche.
    neigung: vec2f,
    // Glanz auf den Kuppeln: Staerke und Gefaelle der Kuppel.
    glanz: f32,
    kuppel: vec2f,
    // Anteil des Sonnenlichts, der nach unten durchkommt.
    durch: f32,
}

// `dicke` in mm, `gefaelle` der Oberflaeche in m je m, `mass` Groesse eines
// Bildpunkts am Ort in m, `p` mitgefuehrter Ort in m.
fn schaumstoff(p: vec2f, dicke: f32, gefaelle: vec2f, mass: f32) -> Stoff {
    var s: Stoff;
    s.durch = 1.0;
    if dicke <= 0.05 { return s; }
    // Mehrere Lagen uebereinander.
    let lage = smoothstep(1.5, 8.0, dicke);
    // Grosse Blasen sitzen in der duennen Lage und am Rand, in frischem dickem
    // Schaum sind alle klein.
    let anteile = vec3f(mix(0.42, 0.02, lage), mix(0.75, 0.12, lage), mix(0.92, 0.60, lage));
    var b = Blase(vec2f(9.0), 0.0);
    var gross = 0.0;
    // Was kleiner als zwei Bildpunkte ist, zaehlt nur noch im Mittel.
    if mass < 0.0030 { b = blase_bei(p, 0.0150, anteile.x, 0.22, 0.47, 3u); gross = 0.0055; }
    if dot(b.lage, b.lage) > 1.0 && mass < 0.0014 { b = blase_bei(p + 0.37, 0.0068, anteile.y, 0.25, 0.49, 5u); gross = 0.0026; }
    if dot(b.lage, b.lage) > 1.0 && mass < 0.0007 { b = blase_bei(p.yx + 0.71, 0.0031, anteile.z, 0.30, 0.50, 9u); gross = 0.0013; }
    let scharf = 1.0 - smoothstep(0.25, 0.9, mass / max(gross, 1e-5));
    let r2 = dot(b.lage, b.lage);
    let drin = step(r2, 1.0) * scharf;
    // Durch die Kuppel sieht man auf den Grund. Zum Rand hin liegt die Haut
    // schraeg, dort sammelt sich Wasser und sie wird hell.
    let rand = pow(min(r2, 1.0), 5.0);
    let duenn = mix(0.46, 0.05 + 0.75 * rand, drin);
    // Streuweg rund 3 mm.
    let dicht = 1.0 - exp(-dicke / 2.8);
    s.deckung = mix(duenn * smoothstep(0.05, 1.6, dicke), dicht, lage);
    let tau = dicke / 1.6;
    // In der dicken Lage sind die Blasen kleine graue Gruben.
    let grube = 1.0 - 0.18 * drin * (1.0 - rand);
    s.weiss = vec3f(0.90, 0.925, 0.935) * mix(0.62, (0.34 + 0.72 * tau / (3.2 + tau)) * grube, lage);
    s.kuppel = b.lage * drin / sqrt(max(1.0 - 0.92 * min(r2, 1.0), 0.05));
    s.neigung = -gefaelle + s.kuppel * mix(0.30, 0.10, lage);
    s.glanz = mix(1.0, 0.25, lage) * drin * mix(0.4, 1.0, b.keim);
    s.durch = exp(-dicke / 5.0) * (1.0 - 0.35 * s.deckung);
    return s;
}
