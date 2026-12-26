// Spritzwasser am Bug. Setzt kielwasser.wgsl voraus.
//
// Bei ruhiger Fahrt loesen sich vom brechenden Kamm nur einzelne Tropfen. Taucht der
// Bug in eine Welle ein, verdraengt er das Wasser ploetzlich und wirft es hoch.

@group(0) @binding(4) var<storage, read_write> tropfen: array<Tropfen>;
@group(0) @binding(5) var<storage, read_write> kopf: Tropfenkopf;
var<immediate> saat: vec4u;

fn vier(v: vec3u) -> vec4f {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return vec4f(vec4u(x, x.x ^ (x.y >> 5u)) >> vec4u(8u)) / 16777216.0;
}

// Je Aufruf eine Stelle auf einer Seite eines Schiffs, 60-mal je Sekunde.
@compute @workgroup_size(12, 2, 1) fn spritzen(@builtin(global_invocation_id) i: vec3u) {
    let s = i.z;
    let jetzt = schiffe[s].punkte[0];
    let u = jetzt.tempo;
    // Hoehe des Wassers am Steven und wie schnell er eintaucht.
    let spiegel = schiffe[s].bug.x;
    let stoss = max(schiffe[s].bug.y, 0.0);
    let faellt = smoothstep(0.4, 1.8, stoss) * smoothstep(0.3, 1.5, u + stoss);
    let staerke = 0.25 * smoothstep(1.8, 3.6, u) + 3.0 * faellt;
    if staerke < 0.01 { return; }
    let w = vier(vec3u(i.x + 12u * i.y, s, saat.x));
    // Es spritzt in Buendeln, nicht die ganze Bordwand entlang gleich.
    let zeit = f32(saat.x) / 120.0;
    let b = rauschen(vec2f(f32(i.x) * 0.45 + 37.0 * f32(i.y), zeit * 5.0 + 11.0 * f32(s)));
    let form = 0.02 + 0.20 * (f32(i.x) + w.x) / 12.0;
    let zahl = min(u32(staerke * 30.0 * b * b * b * (1.0 - 0.6 * f32(i.x) / 12.0) + w.w), 16u);
    let mass = schiffe[s].mass;
    let seite = select(-1.0, 1.0, i.y == 1u);
    let quer = vec2f(-jetzt.voraus.y, jetzt.voraus.x) * seite;
    let welle = bugwelle(s);
    // Auf dem Kamm der Bugwelle, darunter blieben sie im Wasser. Ort und Hoehe wie in
    // `kielwasser_rechnen`.
    let ab_bug = form * mass.x;
    let kante = max(bordwand(s, form) + 0.12 + 0.12 * ab_bug, 0.10 + 0.42 * ab_bug);
    let kamm = welle * exp(-ab_bug / (0.5 + 2.5 * u * u / G)) + 0.04;
    let p = jetzt.ort + jetzt.voraus * mass.x * (0.5 - form) + quer * kante;
    // Der Kamm hat den Stau schon verbraucht. Beim Brechen bleibt ein Teil der Fahrt,
    // der Schlag kommt dazu.
    let hoch = 0.45 * u + 1.3 * stoss;
    for (var k = 0u; k < zahl; k++) {
        let a = vier(vec3u(i.x + 12u * i.y + 64u * k, s + 77u, saat.x));
        let c = vier(vec3u(i.x + 12u * i.y + 64u * k, s + 991u, saat.x));
        let weg = quer * (0.35 * u + 0.5 * stoss) * (0.4 + 0.9 * a.x) + jetzt.voraus * u * (0.2 + 0.5 * a.y);
        var t: Tropfen;
        t.ort = vec3f(p.x, spiegel + kamm + 0.05 * c.x, p.y)
            + vec3f(jetzt.voraus.x, 0.0, jetzt.voraus.y) * (c.y - 0.5) * 0.3;
        t.tempo = vec3f(weg.x, hoch * (0.45 + 0.65 * a.z), weg.y);
        // Feinen Nebel gibt ein so langsamer Schlag nicht her.
        // Das Wasser reisst erst zu Fetzen von ein, zwei Zentimetern und dann zu Tropfen.
        t.radius = 0.0018 + 0.0140 * c.w * c.w * c.w;
        t.leben = 2.0;
        tropfen_ablegen(t);
    }
}
