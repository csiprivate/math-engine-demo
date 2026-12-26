// Kennwerte des Bachs je Kachel fuer den Klang.

struct Messwert { ort: vec3f, leistung: f32, weiss: f32, nass: f32, tiefe: f32, frei: f32 }
@group(0) @binding(0) var wasser: texture_2d<f32>;
@group(0) @binding(1) var schaum: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> werte: array<Messwert>;
// xy Ecke in m, z Gewicht eines Kubikmeters Wasser in N
var<immediate> direkt: vec4f;

const ZELLE = 0.064;
const KACHEL = 32;
const JE_ZEILE = 16u;

@compute @workgroup_size(1) fn bach_messen(@builtin(global_invocation_id) i: vec3u) {
    let von = vec2i(i.xy) * KACHEL;
    let flaeche = ZELLE * ZELLE;
    var m = Messwert(vec3f(0.0), 0.0, 0.0, 0.0, 0.0, 0.0);
    var schwer = 0.0;
    for (var k = 0; k < KACHEL * KACHEL; k++) {
        let p = von + vec2i(k % KACHEL, k / KACHEL);
        let c = textureLoad(wasser, p, 0);
        if c.x < 0.004 { continue; }
        let s = textureLoad(schaum, p, 0);
        let watt = direkt.z * c.x * s.y * flaeche;
        m.leistung += watt;
        m.weiss += s.x * flaeche;
        m.nass += flaeche;
        m.tiefe += c.x * flaeche;
        // Der Schall kommt von dort, wo das Wasser tost. Stilles zaehlt nur ein wenig mit.
        let w = watt + 1e-4;
        m.ort += w * vec3f(direkt.x + (f32(p.x) + 0.5) * ZELLE, c.x + c.w, direkt.y + (f32(p.y) + 0.5) * ZELLE);
        schwer += w;
    }
    if schwer > 0.0 {
        m.ort /= schwer;
        m.tiefe /= m.nass;
    }
    werte[i.y * JE_ZEILE + i.x] = m;
}

// Was unten und im Westen hinauslaeuft, in m^3/s, steht in `leistung`. Beide Raender halten
// den Spiegel der Lagune, gezaehlt wird knapp davor.
@compute @workgroup_size(1) fn bach_abfluss() {
    const REIHE = 12;
    var m = Messwert(vec3f(0.0), 0.0, 0.0, 0.0, 0.0, 0.0);
    var schwer = 0.0;
    let n = i32(textureDimensions(wasser).x);
    for (var k = 0; k < 2 * (n - REIHE); k++) {
        let westen = k >= n - REIHE;
        let p = select(vec2i(REIHE + k, REIHE), vec2i(REIHE, 2 * REIHE + k - n), westen);
        let c = textureLoad(wasser, p, 0);
        if c.x < 0.004 { continue; }
        m.leistung -= select(c.z, c.y, westen) * ZELLE;
        m.ort += c.x * vec3f(direkt.x + (f32(p.x) + 0.5) * ZELLE, c.x + c.w, direkt.y + (f32(p.y) + 0.5) * ZELLE);
        schwer += c.x;
    }
    if schwer > 0.0 { m.ort /= schwer; }
    werte[JE_ZEILE * JE_ZEILE] = m;
}
