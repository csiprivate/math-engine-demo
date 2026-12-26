// Traegt Brett und Stock als gefuehrte Koerper ein, damit Steine, Kiesel und
// Wasser sie spueren. Setzt gemeinsam.wgsl voraus. Lage wie in
// holz.wgsl.

struct Direkt { schritt: u32 }
var<immediate> direkt: Direkt;

// Anfang von `Zustand` in nah_bindung.wgsl.
struct Zustand {
    kopf: array<vec4u, 1>,
    vorn: array<vec4f, 9>,
    brett_ort: vec4f,
    brett_lage: vec4f,
    brett_weg: vec4f,
    brett_stein: vec4f,
    stock_ort: vec4f,
    stock_alt: vec4f,
    stock_weg: vec4f,
    stock_vor: vec4f,
}
struct Gefuehrt { ort: vec4f, lage: vec4f, halb: vec4f, tempo: vec4f, drehung: vec4f }

@group(1) @binding(0) var<storage, read> zustand: Zustand;
@group(1) @binding(1) var<storage, read_write> gefuehrt: array<Gefuehrt, 32>;

const BRETT = 0u;
const STOCK = 1u;
const HALB_DICK = 0.010;
const HALB_BREIT = 0.060;
const STOCKLANG = 1.55;
// So fest druecken die Haende, in N.
const BRETT_KRAFT = 250.0;
const STOCK_KRAFT = 60.0;
// Stein auf geschliffenem Holz.
const REIBUNG = 0.45;

fn quat_aus(x: vec3f, y: vec3f, z: vec3f) -> vec4f {
    let s = x.x + y.y + z.z;
    if s > 0.0 {
        let w = sqrt(1.0 + s) * 2.0;
        return vec4f((y.z - z.y) / w, (z.x - x.z) / w, (x.y - y.x) / w, 0.25 * w);
    }
    if x.x > y.y && x.x > z.z {
        let w = sqrt(1.0 + x.x - y.y - z.z) * 2.0;
        return vec4f(0.25 * w, (y.x + x.y) / w, (z.x + x.z) / w, (y.z - z.y) / w);
    }
    if y.y > z.z {
        let w = sqrt(1.0 + y.y - x.x - z.z) * 2.0;
        return vec4f((y.x + x.y) / w, 0.25 * w, (z.y + y.z) / w, (z.x - x.z) / w);
    }
    let w = sqrt(1.0 + z.z - x.x - y.y) * 2.0;
    return vec4f((z.x + x.z) / w, (z.y + y.z) / w, 0.25 * w, (x.y - y.x) / w);
}

// Tempo und Drehung folgen aus dem Stand des vorigen Schritts. Nach einem Sprung
// ruht der Koerper einen Schritt, sonst fegte er alles dazwischen weg.
fn eintragen(platz: u32, ort: vec3f, art: f32, lage: vec4f, halb: vec3f, kraft: f32) {
    let alt = gefuehrt[platz];
    var neu = Gefuehrt(vec4f(ort, art), lage, vec4f(halb, REIBUNG), vec4f(0.0, 0.0, 0.0, kraft), vec4f(0.0));
    if alt.ort.w == art && distance(alt.ort.xyz, ort) < 0.06 {
        neu.tempo = vec4f((ort - alt.ort.xyz) * 120.0, kraft);
        let a = vec4f(-alt.lage.xyz, alt.lage.w);
        let d = vec4f(lage.w * a.xyz + a.w * lage.xyz + cross(lage.xyz, a.xyz), lage.w * a.w - dot(lage.xyz, a.xyz));
        neu.drehung = vec4f(d.xyz * 2.0 * 120.0 * select(-1.0, 1.0, d.w >= 0.0), 0.0);
    }
    neu.drehung.w = f32(direkt.schritt % 4096u);
    gefuehrt[platz] = neu;
}

@compute @workgroup_size(1) fn geraete_eintragen() {
    let b = zustand.brett_ort;
    if b.w > 0.0 {
        let l = zustand.brett_lage;
        let laengs = normalize(vec3f(-l.y, l.z + zustand.brett_stein.w, l.x));
        let quer = normalize(vec3f(l.x, l.w, l.y));
        var hoch = normalize(cross(quer, laengs));
        if hoch.y < 0.0 { hoch = -hoch; }
        let lage = normalize(quat_aus(laengs, hoch, cross(laengs, hoch)));
        eintragen(BRETT, b.xyz + hoch * HALB_DICK, 1.0, lage, vec3f(b.w, HALB_DICK, HALB_BREIT), BRETT_KRAFT);
    } else { gefuehrt[BRETT].ort.w = 0.0; }

    let s = zustand.stock_ort;
    if s.w > 0.0 {
        let auge = bild.auge_zeit.xyz;
        let vor = normalize(vec3f(s.x - auge.x, 0.0, s.z - auge.z) + vec3f(0.0, 0.0, 1e-5));
        let v = zustand.stock_weg.xy;
        let zug = v * min(0.10, 0.22 / max(length(v), 1e-3));
        let hand = auge + vor * 0.10 + vec3f(-vor.z, 0.0, vor.x) * 0.34 - vec3f(0.0, 0.55, 0.0) + vec3f(zug.x, 0.0, zug.y);
        let achse = normalize(hand - s.xyz);
        let r = clamp(1.15 * s.w, 0.007, 0.038);
        let x = normalize(cross(achse, vec3f(0.0, 1.0, 0.01)));
        let lage = normalize(quat_aus(x, achse, cross(x, achse)));
        let halb = 0.5 * STOCKLANG - r;
        eintragen(STOCK, s.xyz + achse * (halb + r), 2.0, lage, vec3f(r, halb, r), STOCK_KRAFT);
    } else { gefuehrt[STOCK].ort.w = 0.0; }
}
