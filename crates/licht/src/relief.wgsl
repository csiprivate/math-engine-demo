// Strahlen durch das Relief aus Sand und Steinen. Setzt ferne.wgsl voraus und
// belegt FERNE_4 mit der Pyramide der Hoechstwerte, FERNE_5 mit den gesehenen
// Grundfarben und FERNE_6 mit dem Horizont der Klippen.

@group(3) @binding(FERNE_4) var t_relief: texture_2d<f32>;
@group(3) @binding(FERNE_5) var t_grundfarbe: texture_2d<f32>;
@group(3) @binding(FERNE_6) var t_horizont: texture_2d<f32>;

const RELIEF_N = 1024.0;
// Zellen bis 4,096 m, ein Umzugsschritt. Groessere laegen nach einem Umzug auf der Naht.
const RELIEF_STUFEN = 7u;

// Weg bis zum Relief, negativ ohne Treffer. Freie Kacheln ueberspringt die
// Pyramide der Hoechstwerte.
fn relief_strahl(o: vec3f, r: vec3f) -> f32 {
    let zelle = GEBIET / RELIEF_N;
    let kehr = 1.0 / select(r.xz, vec2f(1e-6), abs(r.xz) < vec2f(1e-6));
    // Ein Strahl, der so weit gestiegen ist, trifft kaum noch etwas. Von einem Hang hinunter
    // sieht jeder weiter, wie hoch er auch beginnt.
    let genug = select(1e9, max(o.y, 0.0) + 14.0, r.y > 0.0);
    var t = 0.0;
    var m = 2u;
    for (var k = 0; k < 72; k++) {
        let p = o + r * t;
        if !im_gebiet(p.xz) || p.y > genug { return -1.0; }
        let mass = zelle * f32(1u << m);
        let z = floor((p.xz + GEBIET * 0.5) / mass);
        let kante = (z + select(vec2f(0.0), vec2f(1.0), r.xz > vec2f(0.0))) * mass - GEBIET * 0.5;
        let bis = (kante - p.xz) * kehr;
        let aus_t = t + max(min(bis.x, bis.y), 0.0) + 0.001;
        let h = textureLoad(t_relief, vec2i(z) & vec2i((i32(RELIEF_N) >> m) - 1), m).r;
        let tief = min(p.y, o.y + r.y * aus_t);
        if tief > h {
            t = aus_t;
            m = min(m + 1u, RELIEF_STUFEN - 1u);
        } else if m == 0u {
            return select(t, clamp((h - o.y) / r.y, t, aus_t), p.y > h);
        } else {
            m -= 1u;
        }
    }
    return -1.0;
}

fn sonne_grob(p: vec3f) -> f32 {
    for (var i = 1u; i < SCHATTEN_STUFEN; i++) {
        let q = bild.schatten[i] * vec4f(p, 1.0);
        if all(abs(q.xy) < vec2f(0.98)) && q.z > 0.0 && q.z < 1.0 {
            return textureSampleCompareLevel(licht_schatten, licht_vergleich,
                q.xy * vec2f(0.5, -0.5) + 0.5, i, q.z);
        }
    }
    return 1.0;
}

fn treffer_licht(p: vec3f) -> vec3f {
    let uv = feld_uv(p.xz);
    let d = 0.125 / GEBIET;
    let n = normalize(vec3f(
        textureSampleLevel(t_relief, feld_ring, uv - vec2f(d, 0.0), 1.0).r
            - textureSampleLevel(t_relief, feld_ring, uv + vec2f(d, 0.0), 1.0).r, 0.25,
        textureSampleLevel(t_relief, feld_ring, uv - vec2f(0.0, d), 1.0).r
            - textureSampleLevel(t_relief, feld_ring, uv + vec2f(0.0, d), 1.0).r));
    let stein = textureSampleLevel(feld_hindernis, feld_ring, uv, 0.0).r > boden_hoehe(p.xz) + 0.02;
    let feucht = textureSampleLevel(feld_feuchte, feld_ring, uv, 0.0).r;
    let dach = kronenlicht_bei(p + n * 0.08);
    // Was noch nie im Bild war, bekommt mittlere Farben. Trockener Sand rund 0,37,
    // nass 0,18, Fels 0,20. Unter Baeumen liegt Laub, dreimal dunkler als Sand, siehe
    // STOFF_LAUBMITTEL in stoffe/src/wgsl/boden.wgsl.
    var farbe = mix(vec3f(0.42, 0.34, 0.25), vec3f(0.20, 0.155, 0.11), smoothstep(0.3, 0.8, feucht));
    farbe = mix(farbe, vec3f(0.120, 0.071, 0.037), 1.0 - smoothstep(0.2, 0.6, dach.w));
    if stein { farbe = vec3f(0.21, 0.20, 0.18); }
    let gesehen = textureLoad(t_grundfarbe, feld_platz(p.xz, textureDimensions(t_grundfarbe).x), 0);
    farbe = mix(farbe, gesehen.rgb * gesehen.rgb, gesehen.a);
    let nass = textureSampleLevel(feld_wasser, feld_ring, uv, 0.0).x;
    farbe = mix(farbe, vec3f(0.04, 0.06, 0.065), smoothstep(0.03, 0.8, nass));
    let q = p + n * 0.08;
    let sonne = sonne_einstrahlung() * max(dot(n, bild.sonne_dt.xyz), 0.0) * sonne_grob(q) * wolken_sonne(q);
    // Der Lichthof der Sonne kommt ebenso durchs Laub wie der Himmel.
    let krone = kronen_himmel(dach, n);
    return farbe / PI * (sonne + ferne_einstrahlung(q, n) + hof_einstrahlung(n) * krone);
}

const HORIZONT_N = 16u;
const HORIZONT_WINKEL = 64.0;

// Licht aus einer Richtung, in der das Relief frei ist. Ausserhalb des Gebiets
// stehen die Klippen im Weg. a ist 1, wenn sie es tun.
fn klippe_licht(o: vec3f, r: vec3f) -> vec4f {
    let platz = vec2u(feld_platz(o.xz, HORIZONT_N));
    let w = (atan2(r.x, -r.z) / (2.0 * PI) + 0.5) * HORIZONT_WINKEL;
    let i = platz.y * HORIZONT_N + platz.x;
    let a = textureLoad(t_horizont, vec2u(u32(w) % u32(HORIZONT_WINKEL), i), 0).r;
    let b = textureLoad(t_horizont, vec2u((u32(w) + 1u) % u32(HORIZONT_WINKEL), i), 0).r;
    if eigen.lauf.y > 0.0 || r.y <= 0.02 || r.y >= mix(a, b, fract(w)) { return vec4f(0.0); }
    // Die Wand schaut im Mittel zum Betrachter und leicht nach oben.
    let n = normalize(vec3f(-r.x, 0.5, -r.z));
    let licht_an = sonne_einstrahlung() * max(dot(n, bild.sonne_dt.xyz), 0.0) + himmel_einstrahlung(n);
    return vec4f(vec3f(0.33, 0.26, 0.18) / PI * licht_an, 1.0);
}
