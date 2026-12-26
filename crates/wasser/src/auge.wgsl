// Wasserspiegel genau am Auge, mit denselben Wellen wie das Netz im Bild.
// Danach entscheidet jeder Bildpunkt, ob sein Strahl im Wasser beginnt.

// x Spiegel in m, -1000 ohne Wasser, yz Neigung der Flaeche, w Grund in m.
@group(3) @binding(26) var<storage, read_write> auge_aus: vec4f;

// Die Wellen schieben Punkte auch zur Seite. Gesucht ist deshalb der ruhende
// Ort, der ueber `xz` zu liegen kommt.
fn spiegel_ueber(xz: vec2f) -> f32 {
    var q = xz;
    var y = -1000.0;
    for (var i = 0; i < 4; i++) {
        let f = flaechenpunkt(q, 0.02);
        y = f.p.y;
        q += xz - f.p.xz;
    }
    return y;
}

@compute @workgroup_size(1) fn auge_messen() {
    let xz = bild.auge_zeit.xz;
    const D = 0.06;
    var seiten = array(vec2f(0.0), vec2f(D, 0.0), vec2f(-D, 0.0), vec2f(0.0, D), vec2f(0.0, -D));
    // Eine Schleife mit einem Aufruf. Die Karte setzt jeden Aufruf samt allen Wellen und
    // Brechern ein, fuenf davon verlaengerten den ersten Start.
    var h: array<f32, 5>;
    for (var i = 0; i < 5; i++) { h[i] = spiegel_ueber(xz + seiten[i]); }
    let g = vec2f(h[1] - h[2], h[3] - h[4]) / (2.0 * D);
    auge_aus = vec4f(h[0], clamp(g, vec2f(-1.5), vec2f(1.5)), boden_hoehe(xz));
}
