// Was das Schanzkleid eines Schiffs vom Meer abhaelt und was darueber schlaegt. Setzt trocken.wgsl
// aus schwimmkoerper samt Bindungen voraus, dazu das Rauschen aus wuerfel_feld.wgsl.

// So weit innerhalb des Umrisses steht das Schanzkleid in m. Wie in trocken.rs.
const SCHANZKLEID = 0.01;

// Wie `trocken_rand`, aber y zaehlt ab dem Schanzkleid. Nur fuer das Schiff, ueber dessen Deck
// `p` liegt, sonst ist y negativ.
fn an_bord(p: vec3f) -> vec3f {
    for (var i = 0u; i < arrayLength(&trocken_lagen); i++) {
        let gilt = trocken_lagen[i].zahl_ab.w;
        if gilt == 0u { break; }
        if gilt < 2u { continue; }
        let b = trocken_rand(trocken_lagen[i], p) - vec3f(0.0, SCHANZKLEID, 0.0);
        if b.y > 0.0 && b.z > -0.1 { return b; }
    }
    return vec3f(0.0, -1.0, 0.0);
}

// Bug- und Schiffswellen kennt nur das Bild. `p` ist ein Punkt der Flaeche und `eigen` ihr Anteil
// daran. Zurueck kommt, um wie viel sie zu hoch sind: Ueber die Kante schlaegt nur die See selbst,
// denn nur deren Wasser rechnet das Schiff an Deck.
fn eigene_zu_hoch(p: vec3f, eigen: f32) -> f32 {
    if eigen <= 0.0 { return 0.0; }
    var hoch = 0.0;
    for (var i = 0u; i < arrayLength(&trocken_lagen); i++) {
        let gilt = trocken_lagen[i].zahl_ab.w;
        if gilt == 0u { break; }
        if gilt < 2u { continue; }
        let b = trocken_rand(trocken_lagen[i], p);
        hoch = max(hoch, clamp(b.x + 0.05, 0.0, eigen) * (1.0 - smoothstep(0.3, 2.5, -b.y)));
    }
    return hoch;
}

// Um so viel faellt eine See, die ueber das Schanzkleid schlaegt, bis hierher auf das Deck.
// Sie schiesst mit rund der Wurzel aus g mal Ueberhoehung hinueber und faellt dann frei.
fn ueberschwappen(p: vec3f) -> f32 {
    let b = an_bord(p);
    if b.y <= 0.0 { return 0.0; }
    // In Zungen, nicht als glatter Wulst.
    let q = vec3f(1.7 * p.x, 1.4 * bild.auge_zeit.w, 1.7 * p.z);
    let weit = b.y * (1.15 + 0.7 * wuerfel_rauschen(q) + 0.4 * wuerfel_rauschen(2.7 * q + 5.0));
    return min(weit * weit / (2.0 * max(b.x, 0.03)), 3.0);
}

// Haelt das Schanzkleid das Meer hier ab? `p` ist der Ort ohne den Fall.
fn abgehalten(p: vec3f) -> bool {
    let b = an_bord(p);
    return b.y > 0.0 && b.x <= 0.0;
}
