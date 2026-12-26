// Trockene Innenraeume bewegter Traeger. Der Aufrufer bindet
//   var<storage, read> trocken_lagen: array<Trockenlage>;
//   var<storage, read> trocken_grenzen: array<vec2f>;
// Die Grenzen sind untere und obere Hoehe in m, siehe `Trockenraum`.

struct Trockenlage {
    zeilen: array<vec4f, 3>,
    ecke_je: vec4f,
    // Punkte in x und z, erster Platz in `trocken_grenzen`. Das unterste Bit von w ist
    // gesetzt, wenn die Lage gilt, darueber steht die Hoehe des Schanzkleids in mm.
    zahl_ab: vec4u,
}

// Hinter den Grenzen eines Traegers liegen ebenso viele Paare aus Abstand zum Umriss und
// Deckshoehe, dahinter der Anteil des Schanzkleids, der am naechsten Ort des Umrisses noch
// steht.
//
// x: Hoehe ueber der Kante des Schanzkleids, y: Abstand vom Umriss nach innen, aussen negativ,
// z: Hoehe ueber dem Deck, alles in m. Neben der Tafel gilt ihr naechster Rand.
fn trocken_rand(l: Trockenlage, p: vec3f) -> vec3f {
    let h = vec4f(p, 1.0);
    let q = vec3f(dot(l.zeilen[0], h), dot(l.zeilen[1], h), dot(l.zeilen[2], h));
    let frei = (q.xz - l.ecke_je.xy) * l.ecke_je.zw;
    let u = clamp(frei, vec2f(0.0), vec2f(l.zahl_ab.xy - 1u) - 0.001);
    let i = vec2u(u);
    let f = fract(u);
    let alle = l.zahl_ab.x * l.zahl_ab.y;
    let ab = l.zahl_ab.z + alle + i.y * l.zahl_ab.x + i.x;
    let g = mix(mix(trocken_grenzen[ab], trocken_grenzen[ab + 1u], f.x),
        mix(trocken_grenzen[ab + l.zahl_ab.x], trocken_grenzen[ab + l.zahl_ab.x + 1u], f.x), f.y);
    let da = ab + alle;
    let steht = mix(mix(trocken_grenzen[da].x, trocken_grenzen[da + 1u].x, f.x),
        mix(trocken_grenzen[da + l.zahl_ab.x].x, trocken_grenzen[da + l.zahl_ab.x + 1u].x, f.x), f.y);
    let ueber = q.y - g.y;
    let hoch = f32(l.zahl_ab.w >> 1u) * 0.001;
    return vec3f(ueber - hoch * steht, g.x - length((frei - u) / l.ecke_je.zw), ueber);
}

// Liegt der Szenenpunkt `p` im Hohlraum? Dort gehoert kein Meer hin.
fn trocken_in(l: Trockenlage, p: vec3f) -> bool {
    if l.zahl_ab.w == 0u { return false; }
    let h = vec4f(p, 1.0);
    let q = vec3f(dot(l.zeilen[0], h), dot(l.zeilen[1], h), dot(l.zeilen[2], h));
    let u = (q.xz - l.ecke_je.xy) * l.ecke_je.zw;
    if any(u < vec2f(0.0)) || any(u >= vec2f(l.zahl_ab.xy - 1u)) { return false; }
    let i = vec2u(u);
    let f = fract(u);
    let ab = l.zahl_ab.z + i.y * l.zahl_ab.x + i.x;
    let a = trocken_grenzen[ab];
    let b = trocken_grenzen[ab + 1u];
    let c = trocken_grenzen[ab + l.zahl_ab.x];
    let d = trocken_grenzen[ab + l.zahl_ab.x + 1u];
    if a.x > a.y || b.x > b.y || c.x > c.y || d.x > d.y { return false; }
    let g = mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
    return q.y > g.x && q.y < g.y;
}
