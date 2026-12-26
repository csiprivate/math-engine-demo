// Optik klaren Wassers fuer Meer, Bach und Lagune. Setzt gemeinsam und licht voraus. Der
// Aufrufer bindet `szene_hell` und `szene_tiefe`, das Bild ohne Wasser und seine Tiefe.

const BRECHZAHL = 1.34;
// Absorption und Rueckstreuung von leicht gruenlichem Kuestenwasser in 1/m.
const ABSORPTION = vec3f(0.42, 0.165, 0.150);
const RUECKSTREUUNG = vec3f(0.0032, 0.0042, 0.0046);
const NAHE_EBENE = 0.02;

// Was `c` kg/m3 Feinstoff aus der roten Erde der Insel im Wasser schluckt und zurueckwirft,
// in 1/m. Schon 1 kg/m3 laesst nur wenige cm tief blicken, das Wasser ist dann rotbraun.
fn schweb_schluckt(c: f32) -> vec3f { return c * vec3f(1.5, 12.5, 30.0); }
fn schweb_streut(c: f32) -> vec3f { return c * vec3f(7.0, 2.5, 0.5); }

fn bild_uv(p: vec3f) -> vec3f {
    let c = bild.proj_sicht * vec4f(p, 1.0);
    return vec3f(c.xy / c.w * vec2f(0.5, -0.5) + 0.5, c.w);
}

fn tiefe_bei(uv: vec2f) -> f32 {
    let p = vec2i(clamp(uv, vec2f(0.0), vec2f(0.99999)) * bild.aufloesung.xy);
    return textureLoad(szene_tiefe, p, 0);
}

fn hell_bei(uv: vec2f) -> vec3f {
    return textureSampleLevel(szene_hell, licht_filter, uv, 0.0).rgb;
}

// Gleichmaessig verteiltes Muster, das die zeitliche Glaettung gut mittelt.
fn streumuster(p: vec2f) -> f32 {
    let q = p + 5.588238 * (bild.versatz_nr_schnitt.z % 64.0);
    return fract(52.9829189 * fract(dot(q, vec2f(0.06711056, 0.00583715))));
}

// Sucht den gespiegelten Strahl im Bild. w ist 0 ohne Treffer. `schiff`: Eines kann
// im Weg liegen.
fn spiegelung(p: vec3f, r: vec3f, start: f32, schiff: bool) -> vec4f {
    // Ein gerader Strahl bleibt auch in homogenen Bildkoordinaten gerade.
    let a = bild.proj_sicht * vec4f(p, 1.0);
    let b = bild.proj_sicht * vec4f(r, 0.0);
    let mass = vec2f(0.5, -0.5);
    var t = start * (0.85 + 0.15 * streumuster((a.xy / a.w * mass + 0.5) * bild.aufloesung.xy));
    var davor = 0.0;
    for (var i = 0; i < 14; i++) {
        let q = a + b * t;
        let uv = q.xy / q.w * mass + 0.5;
        if q.w < NAHE_EBENE || any(uv != saturate(uv)) { break; }
        let dort = tiefe_bei(uv);
        // Ueber der Silhouette kommt nur noch Himmel, ausser unter dem Segel eines
        // Schiffs: Zwischen Reling und Baum ist eine Luecke.
        if dort <= 0.0 {
            if !schiff { break; }
            davor = t;
            t *= 1.42;
            continue;
        }
        let wand = NAHE_EBENE / dort;
        if q.w > wand && q.w - wand < (t - davor) * 1.2 + 0.05 {
            var nah = davor;
            var fern = t;
            for (var k = 0; k < 6; k++) {
                let m = 0.5 * (nah + fern);
                let s = a + b * m;
                if s.w > NAHE_EBENE / max(tiefe_bei(s.xy / s.w * mass + 0.5), 1e-9) { fern = m; } else { nah = m; }
            }
            let s = a + b * fern;
            let ziel = s.xy / s.w * mass + 0.5;
            let rand = smoothstep(vec2f(0.0), vec2f(0.04), ziel) * smoothstep(vec2f(0.0), vec2f(0.04), 1.0 - ziel);
            return vec4f(hell_bei(ziel), rand.x * rand.y);
        }
        davor = t;
        t *= 1.42;
    }
    return vec4f(0.0);
}

// Schattenwurf der Wellen untereinander nach Smith fuer Neigungsstreuung s2.
fn verdeckung(cos_t: f32, s2: f32) -> f32 {
    let a = cos_t / sqrt(max(2.0 * s2 * (1.0 - cos_t * cos_t), 1e-9));
    if a > 1.6 { return 0.0; }
    return (1.0 - 1.259 * a + 0.396 * a * a) / (3.535 * a + 2.181 * a * a);
}

// Sonnenspiegelung aus der Verteilung der Wellenneigungen.
fn sonnenglanz(n: vec3f, s2: vec2f, v: vec3f, nv: f32) -> f32 {
    let l = bild.sonne_dt.xyz;
    // Halbvektor in den Achsen der Flaeche, deren Normale nach y zeigt.
    let x = normalize(vec3f(n.y, -n.x, 0.0) + vec3f(1e-5, 0.0, 0.0));
    let z = cross(x, n);
    let w = normalize(l + v);
    let h = vec3f(dot(w, x), dot(w, n), dot(w, z));
    if h.y <= 0.02 { return 0.0; }
    let d = h.xz / h.y;
    let p = exp(-0.5 * (d.x * d.x / s2.x + d.y * d.y / s2.y)) / (2.0 * PI * sqrt(s2.x * s2.y));
    let m = 0.5 * (s2.x + s2.y);
    let f = 0.02 + 0.98 * pow(1.0 - max(dot(v, w), 0.0), 5.0);
    let sicht = 1.0 / (1.0 + verdeckung(nv, m) + verdeckung(max(dot(n, l), 0.01), m));
    return p * f * sicht / (4.0 * max(nv, 0.03) * pow(h.y, 4.0));
}

// Anteil des Lichts, den die Flaeche spiegelt. `nv` ist der Kosinus zum Auge, `sigma` die
// Streuung der Neigungen.
fn wasser_spiegelt(nv: f32, sigma: f32) -> f32 {
    return clamp(0.02 + 0.98 * pow(1.0 - nv, 5.0 * exp(-2.69 * sigma)) / (1.0 + 22.7 * pow(sigma, 1.5)), 0.0, 1.0);
}
