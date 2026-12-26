// Tropfen als kleine, in Flugrichtung gestreckte Flecken.

struct Tropfen { ort: vec3f, leben: f32, tempo: vec3f, radius: f32 }
@group(3) @binding(0) var<storage, read> tropfen: array<Tropfen>;
// Wasserspiegel am Auge, siehe auge.wgsl.
@group(3) @binding(1) var<uniform> auge_stand: vec4f;
@group(3) @binding(2) var<storage, read> trocken_lagen: array<Trockenlage>;
@group(3) @binding(3) var<storage, read> trocken_grenzen: array<vec2f>;

struct TropfenAus {
    @builtin(position) pos: vec4f,
    @location(0) ecke: vec2f,
    @location(1) @interpolate(flat) hell: vec4f,
    // 0 bei Tropfen, sonst der Keim fuer die Fransen der Nebelwolke.
    @location(2) @interpolate(flat) keim: f32,
    @location(3) ort: vec3f,
}

@vertex fn tropfen_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> TropfenAus {
    let t = tropfen[k];
    var aus: TropfenAus;
    // Die Tropfen kennen Schiffe nicht und floegen sonst durch das Deck.
    if t.leben <= 0.0 || im_rumpf(t.ort) {
        aus.pos = vec4f(0.0, 0.0, -1.0, -1.0);
        return aus;
    }
    let ecke = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let sicht = t.ort - bild.auge_zeit.xyz;
    let weg = length(sicht);
    let v = sicht / weg;
    let nebel = t.radius > 0.02;
    // Belichtungszeit 1/125 s streckt schnelle Tropfen zu Strichen.
    var laengs = t.tempo - v * dot(t.tempo, v);
    let strich = select(length(laengs) / 250.0, 0.0, nebel);
    laengs = normalize(laengs + vec3f(1e-4, 2e-4, 0.0));
    let quer = cross(laengs, v);
    // Unter einem Bildpunkt Breite wird der Tropfen blasser statt schmaler.
    let punkt = weg * 2.0 / (bild.aufloesung.y * bild.proj_sicht_ruhig[1][1] + 1e-6) ;
    let halb = max(t.radius, 0.7 * punkt);
    var deckung = min(t.radius / halb, 1.0);
    deckung *= select(0.75, 0.20 * smoothstep(0.0, 0.5, t.leben), nebel);
    let gross = select(halb, t.radius * (2.2 - 1.7 * t.leben), nebel);
    // Dicht vor dem Auge ist ein Tropfen im Nu vorbei. Als grosse weiche Scheibe
    // staende er wie ein Fleck am Himmel.
    deckung *= 1.0 - select(smoothstep(0.02, 0.05, gross / weg), smoothstep(0.35, 0.90, gross / weg), nebel);
    if deckung <= 0.0 {
        aus.pos = vec4f(0.0, 0.0, -1.0, -1.0);
        return aus;
    }
    // Nebel rueckt um seinen Radius vor, sonst schneidet ihn die Wasserflaeche
    // sichtbar an.
    let vor = select(0.0, min(gross, 0.5 * weg), nebel);
    let p = t.ort - v * vor + quer * ecke.x * gross + laengs * ecke.y * (gross + strich);
    aus.pos = bild.proj_sicht * vec4f(p, 1.0);
    aus.ecke = ecke;
    aus.ort = p;
    aus.keim = select(0.0, 1.0 + f32(k % 997u) * 3.7, nebel);
    // Wasser streut stark nach vorn, im Gegenlicht leuchtet die Gischt.
    let mu = dot(v, bild.sonne_dt.xyz);
    let phase = 0.6 + 2.2 * pow(max(mu, 0.0), 12.0);
    let licht_t = sonne_einstrahlung() * wolken_sonne(t.ort) * phase * 0.22 + himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)) * 0.30
        + 2.0 * lampen_streulicht(t.ort, v, 0.5);
    aus.hell = vec4f(licht_t, deckung);
    return aus;
}

@fragment fn tropfen_farbe(e: TropfenAus) -> @location(0) vec4f {
    var a = e.hell.a * pow(max(1.0 - dot(e.ecke, e.ecke), 0.0), 2.0);
    if a <= 0.002 { discard; }
    // Unterhalb der Wasserlinie auf der Linse, siehe unterwasser.wgsl.
    if auge_stand.x > -900.0 {
        let r = 0.05 * normalize(e.ort - bild.auge_zeit.xyz);
        if bild.auge_zeit.y + r.y - auge_stand.x - dot(auge_stand.yz, r.xz) < 0.0 { discard; }
    }
    if e.keim > 0.0 {
        // Ein paar schiefe Wellen genuegen, denn viele Wolken liegen uebereinander.
        let q = e.ecke * 3.1 + vec2f(e.keim, e.keim * 1.7);
        let n = sin(q.x + 1.3 * sin(q.y * 1.7)) + sin(q.y * 1.4 + 1.6 * sin(q.x * 2.1 + e.keim));
        a *= 1.5 * smoothstep(-0.3, 1.5, n);
    }
    return vec4f(e.hell.rgb * a, a);
}
