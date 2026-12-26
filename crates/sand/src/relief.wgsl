// Zugriff auf das gebackene Relief. Setzt zone.wgsl sowie relief_tex und
// relief_filter voraus.

const RELIEF_KACHEL = 3.072;
const RELIEF_TEXEL = 0.003;
const MULDEN_MASS = 2.6;
const WELLENRICHTUNG = vec2f(-0.139, 0.990);

// Ort im gedrehten und sanft verbogenen Kachelraum samt Ableitung nach x und z.
// Die Biegung verdeckt die Wiederholung und laesst die Kaemme schwingen.
struct ReliefOrt { p: vec2f, dx: vec2f, dz: vec2f }
fn relief_ort(xz: vec2f, achse: vec2f, s: u32) -> ReliefOrt {
    let quer = vec2f(-achse.y, achse.x);
    // Laengs der Achse aendert sich der Abstand der Kaemme, quer dazu ihre Richtung.
    let l = vec2f(dot(xz, achse), dot(xz, quer));
    let mass = vec2f(6.5, 11.0);
    let a = rausch2(l / mass, 51u + s);
    let b = rausch2(l / 7.9 + 17.3, 57u + s);
    // Ableitungen der beiden Orte nach laengs und quer.
    let da = vec2f(1.0, 0.0) + a.xy * 1.1 / mass;
    let db = vec2f(0.0, 1.0) + b.xy * 0.9 / 7.9;
    return ReliefOrt(l + vec2f(a.z * 1.1, b.z * 0.9),
        vec2f(da.x * achse.x + da.y * quer.x, db.x * achse.x + db.y * quer.x),
        vec2f(da.x * achse.y + da.y * quer.y, db.x * achse.y + db.y * quer.y));
}

// Kraefte der drei Reliefs in Metern.
fn relief_kraft(zone: vec4f, y: f32, erde: f32) -> vec3f {
    let m = muldenkraft(y) * (1.0 - erde);
    return vec3f(HOEHE_WIND * zone.x * (1.0 - 0.45 * m), HOEHE_WELLE * zone.y, HOEHE_MULDEN * m);
}

// Feine Dellen und Kruemel auf trockenem Sand, am staerksten, wo keine Rippeln
// stehen, und fleckweise verschieden: `x` ist der Wert der grossen Mulden dort.
// Kachel in m, Hoehe in m.
const DELLEN_MASS = 0.31;
fn dellenkraft(kraft: vec3f, x: f32) -> f32 {
    return 0.0062 * smoothstep(0.25, 0.75, x) * clamp(kraft.z / HOEHE_MULDEN, 0.0, 1.0) * (1.0 - 0.75 * min(2.0 * kraft.x / HOEHE_WIND, 1.0));
}

// Hoehe des Reliefs, 0 im Mittel, gemittelt ueber `breite` Meter.
fn relief_hoehe(xz: vec2f, kraft: vec3f, breite: f32) -> f32 {
    let stufe = log2(max(breite, RELIEF_TEXEL) / RELIEF_TEXEL);
    var h = 0.0;
    if kraft.x > 1e-5 {
        let o = relief_ort(xz, WIND_RICHTUNG, 0u);
        h += kraft.x * (textureSampleLevel(relief_tex, relief_filter, o.p / RELIEF_KACHEL, 0, stufe).x - 0.5);
    }
    if kraft.y > 1e-5 {
        let o = relief_ort(xz, WELLENRICHTUNG, 2u);
        h += kraft.y * (textureSampleLevel(relief_tex, relief_filter, o.p / RELIEF_KACHEL, 1, stufe).x - 0.4);
    }
    if kraft.z > 1e-5 {
        let gross = textureSampleLevel(relief_tex, relief_filter, xz / (RELIEF_KACHEL * MULDEN_MASS), 2,
            max(stufe - 1.38, 0.0)).x;
        h += kraft.z * (gross - 0.45);
        h += dellenkraft(kraft, gross) * (textureSampleLevel(relief_tex, relief_filter, xz / (RELIEF_KACHEL * DELLEN_MASS), 2,
            stufe + 1.69).x - 0.45);
    }
    return h;
}
