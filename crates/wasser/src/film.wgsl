// Wasser, das an Steinen ablaeuft: ein klarer Film und einzelne Rinnsale.
//
// Das Netz der Wasserflaeche kennt senkrechte Waende nicht. Der Film liegt
// deshalb direkt auf der gezeichneten Steinflaeche.

@group(3) @binding(14) var puffer_normale: texture_2d<f32>;
@group(3) @binding(15) var puffer_stoff: texture_2d<f32>;

// Mit der Tiefe des Steins faellt weg, was unter Bach oder Lagune liegt. Die sind schon gezeichnet.
struct FilmBild {
    @location(0) hell: vec4f,
    @location(1) bewegung: vec2f,
    @builtin(frag_depth) tiefe: f32,
}
struct FilmAus { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn film_ecken(@builtin(vertex_index) i: u32) -> FilmAus {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return FilmAus(vec4f(p * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), p);
}

fn ort_bei(p: vec2i) -> vec3f {
    let q = clamp(p, vec2i(0), vec2i(bild.aufloesung.xy) - 1);
    return welt_aus_tiefe((vec2f(q) + 0.5) * bild.aufloesung.zw, max(textureLoad(szene_tiefe, q, 0), 1e-7));
}

// Wasser je Meter Breite, das in der Naehe laeuft, in m2/s.
fn ablauf_bei(xz: vec2f) -> f32 {
    let uv = feld_uv(xz);
    let d = 0.09 / GEBIET;
    var q = 0.0;
    for (var k = 0; k < 4; k++) {
        let s = vec2f(select(-d, d, (k & 1) == 1), select(-d, d, k > 1));
        let w = textureSampleLevel(feld_wasser, feld_filter, uv + s, 0.0);
        q += length(w.yz);
    }
    return 0.25 * q;
}

@fragment fn film_farbe(e: FilmAus) -> FilmBild {
    let p = vec2i(e.pos.xy);
    let stoff = textureLoad(puffer_stoff, p, 0);
    if u32(stoff.w * 255.0 + 0.5) != 2u || stoff.y < 0.03 { discard; }
    let t = textureLoad(szene_tiefe, p, 0);
    let o = welt_aus_tiefe(e.uv, max(t, 1e-7));
    if t <= 0.0 || o.y > 3.0 || !im_gebiet(o.xz) { discard; }
    // Auf Kieseln traegt schon ihr eigener nasser Glanz, Rinnsale haben dort
    // keinen Platz.
    let gross = smoothstep(0.12, 0.20, max(stein_hoehe(o.xz), o.y) - boden_hoehe(o.xz));
    if gross <= 0.0 { discard; }
    let auge = bild.auge_zeit.xyz;
    let weg = distance(o, auge);
    let v = (auge - o) / weg;
    let n0 = okta_lesen(textureLoad(puffer_normale, p, 0).xy);
    let lauf_jetzt = smoothstep(2e-4, 6e-3, ablauf_bei(o.xz + n0.xz * 0.06));
    let zeit = bild.auge_zeit.w;

    // Fugen aus der Kruemmung im Bild: Liegt die Umgebung vor dieser Stelle,
    // sammelt sich dort das Wasser.
    let r = max(i32(0.045 * bild.aufloesung.y * bild.proj_sicht_ruhig[1][1] * 0.5 / weg), 2);
    var fuge = 0.0;
    if r < 160 {
        for (var k = 0; k < 4; k++) {
            let a = 0.6 + 1.5708 * f32(k);
            let s = vec2i(vec2f(cos(a), sin(a)) * f32(r));
            let paar = 0.5 * (ort_bei(p + s) + ort_bei(p - s)) - o;
            if dot(paar, paar) < 0.01 { fuge += 0.25 * dot(paar, v); }
        }
        fuge = clamp(fuge / 0.010, -1.0, 1.0);
    }
    // Rinnsale: senkrecht lange, quer schmale Bahnen, die leicht maeandern.
    let zug = rauschen3(o * vec3f(5.0, 3.0, 5.0));
    let q = o + vec3f(zug.x, 0.0, zug.z) * 0.012;
    let steil = 1.0 - smoothstep(0.55, 0.9, n0.y);
    let hoch = mix(16.0, 1.3, steil);
    let bahn = rauschen3(vec3f(q.x * 17.0, q.y * hoch + zeit * 0.9 * steil, q.z * 17.0));
    let fein = rauschen3(vec3f(q.x * 46.0, q.y * hoch * 2.5 + zeit * 3.0 * steil, q.z * 46.0));
    // Der Stein merkt sich den letzten Schlag und laeuft danach einige Sekunden
    // weiss ab, oben zuerst leer.
    let innen = meer_uv(o.xz - n0.xz * 0.08);
    let schlag = textureSampleLevel(feld_schaum, feld_filter, innen, 0.0).w * f32(im_meer(o.xz));
    let ueber = o.y - max(textureSampleLevel(flaeche, licht_filter, meer_uv(o.xz + n0.xz * 0.15), 0.0).x, 0.0);
    let guss = schlag * (1.0 - smoothstep(0.25, 0.45, ueber - 1.1 * schlag * schlag)) * smoothstep(0.02, 0.25, stoff.y);
    let lauf = max(lauf_jetzt, guss);
    let menge = 0.45 * fuge + 0.75 * bahn.w + 0.22 * fein.w + 0.62 * lauf - 0.42;
    let rinne = smoothstep(0.0, 0.22, menge) * max(lauf, 0.25 * stoff.y);
    let film = clamp(max(0.55 * stoff.y, rinne), 0.0, 1.0) * gross;
    if film < 0.02 { discard; }

    // Der Film fuellt feine Poren, das Rinnsal woelbt sich quer zum Lauf.
    let wulst = vec3f(bahn.x, 0.0, bahn.z) * 0.10 + vec3f(fein.x, 0.3 * fein.y, fein.z) * 0.06;
    let n = normalize(n0 - (wulst - n0 * dot(wulst, n0)) * rinne);
    let nv = max(dot(n, v), 0.03);
    let l = bild.sonne_dt.xyz;
    let schatten = sonne_sicht(o + n0 * 0.02, n0);
    let fr = 0.02 + 0.98 * pow(1.0 - nv, 5.0);
    let s = reflect(-v, n);
    // Unter dem Horizont spiegelt sich dunkles Wasser und Stein.
    let oben = himmel_strahl(normalize(vec3f(s.x, abs(s.y) + 0.02, s.z))) * mix(0.25, 1.0, smoothstep(-0.25, 0.2, s.y));
    let glanz = sonnenglanz(n, vec2f(mix(0.02, 0.006, rinne)), v, nv) * step(0.0, dot(n, l)) * schatten;
    let hinter = hell_bei(e.uv + (n - n0).xz * vec2f(1.0, -1.0) * 0.06 / weg * rinne);
    var farbe = hinter * mix(1.0, 0.86, rinne) * (1.0 - fr) + oben * fr + sonne_einstrahlung() * min(glanz, 60.0);
    // Weiss wird nur, was gerade schnell und wirbelnd ablaeuft.
    let weiss = smoothstep(0.10, 0.55, 1.15 * guss - 0.38 + 0.55 * fein.w + 0.65 * bahn.w + 0.25 * fuge) * smoothstep(0.05, 0.3, guss);
    let hell = 0.75 / PI * (sonne_einstrahlung() * schatten * max(dot(n0, l), 0.0) + himmel_einstrahlung(n0));
    farbe = mix(farbe, hell, 0.85 * weiss);
    return FilmBild(vec4f(mix(hell_bei(e.uv), farbe, max(film, 0.9 * weiss * gross)), 1.0), vec2f(0.0), t);
}
