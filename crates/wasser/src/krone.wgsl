// Zeichnet Haut und Rueckstrahl der Einschlaege.

@group(3) @binding(18) var<storage, read> einschlaege: Einschlaege;

const RUND = 96u;
const LAENGS = 12u;

struct KroneAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    // Winkel, Stelle entlang der Haut, Alter in s, Keim.
    @location(1) stelle: vec4f,
    @location(2) @interpolate(flat) strahl: u32,
    // Flugzeit des Rands in s.
    @location(3) @interpolate(flat) flug: f32,
}

@vertex fn krone_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> KroneAus {
    var aus: KroneAus;
    aus.pos = vec4f(0.0, 0.0, -1.0, -1.0);
    if einschlaege.juengster == 0u { return aus; }
    let e = einschlaege.liste[k >> 1u];
    let t = seit(netz.takt, e.takt);
    if e.ort.w <= 0.0 || t > 1.4 || (k & 1u) == 0u && t > 1.15 * krone_flug(e) { return aus; }
    let q = i / 6u;
    let ecke = array(vec2u(0u, 0u), vec2u(1u, 0u), vec2u(0u, 1u), vec2u(0u, 1u), vec2u(1u, 0u), vec2u(1u, 1u))[i % 6u];
    let u = f32(q % RUND + ecke.x) / f32(RUND) * 2.0 * PI;
    let s = f32(q / RUND + ecke.y) / f32(LAENGS);
    var p: vec3f;
    if (k & 1u) == 0u {
        p = krone(e, u, s, t).ort;
    } else {
        // Der Strahl ist unten breit und oben zu einem Tropfen verdickt.
        let ts = t - strahl_beginn(e);
        let v = strahl_tempo(e);
        let spitze = v * ts - 4.905 * ts * ts;
        if ts <= 0.0 || spitze <= 0.0 { return aus; }
        let schmal = 0.60 * exp(-3.5 * (1.0 - s)) + 0.20 + 0.12 * exp(-pow((0.10 - s) * 11.0, 2.0));
        let keim_strahl = f32(e.takt % 31u);
        var r = e.ort.w * schmal * smoothstep(0.0, 0.05, s) * (1.0 - 0.5 * smoothstep(0.1, 0.5, ts));
        let knoten = 1.0 + 0.35 * sin(s * 17.0 + ts * 21.0 + keim_strahl) * smoothstep(0.05, 0.25, ts);
        r *= knoten;
        let schief = vec2f(sin(e.ort.x * 91.0), cos(e.ort.z * 77.0)) * 0.12 * (1.0 - s) * spitze;
        p = e.ort.xyz + vec3f(cos(u) * r + schief.x, spitze * (1.0 - s), sin(u) * r + schief.y);
    }
    // Der Fuss folgt dem Wasserspiegel, der sich inzwischen bewegt hat.
    let spiegel = textureSampleLevel(flaeche, licht_filter, meer_uv(p.xz), 0.0).x;
    p.y += clamp(spiegel - e.ort.y, -0.4, 0.4) * smoothstep(0.3, 1.0, s);
    p.y = max(p.y, min(spiegel, e.ort.y) - 0.03);
    aus.pos = bild.proj_sicht * vec4f(p, 1.0);
    aus.ort = p;
    aus.stelle = vec4f(u, s, t, f32(e.takt % 977u));
    aus.strahl = k & 1u;
    aus.flug = krone_flug(e);
    return aus;
}

@fragment fn krone_farbe(e: KroneAus) -> WasserAus {
    let v = normalize(bild.auge_zeit.xyz - e.ort);
    if auge_stand.x > -900.0 && linse_ueber(-v) < 0.0 { discard; }
    var n = normalize(cross(dpdx(e.ort), dpdy(e.ort)));
    // Straenge laufen vom Fuss zum Rand, dazwischen spannt sich duenne Haut.
    let rund = vec2f(cos(e.stelle.x), sin(e.stelle.x));
    let strang = rauschen3(vec3f(rund * 9.0, e.stelle.y * 1.3 + e.stelle.w));
    let duenn = rauschen3(vec3f(rund * 26.0, e.stelle.y * 3.0 - e.stelle.w));
    let fein = rauschen3(e.ort * 45.0 + e.stelle.w);
    n = normalize(n + vec3f(strang.x, 0.0, strang.y) * 0.45 + vec3f(duenn.x, 0.2 * duenn.z, duenn.y) * 0.40 + fein.xyz * 0.22);
    n *= sign(dot(n, v));
    var weiss = 0.45 + 0.3 * fein.w;
    if e.strahl == 0u {
        // Die Haut wird duenner und reisst vom Rand her auf. Zuletzt bleiben
        // Faeden, die in Tropfen zerfallen.
        let alter = e.stelle.z;
        let dick = 0.55 * strang.w + 0.40 * duenn.w + 0.35 * fein.w * smoothstep(0.05, 0.25, alter);
        let riss = mix(-1.3, 1.15, smoothstep(0.0, 0.95 * e.flug, alter));
        let rand = dick + 0.30 * sin(e.stelle.x * 2.0 + e.stelle.w * 1.3) + 1.1 * e.stelle.y - 0.25 - riss;
        if rand < 0.0 { discard; }
        // Oberflaechenspannung sammelt das Wasser am Rand zu einem Wulst, am Fuss
        // reisst der Aufprall Luft hinein.
        weiss = 0.10 + 0.80 * (1.0 - smoothstep(0.0, 0.16, rand)) + 0.45 * smoothstep(0.1, 0.7, dick)
            + 0.8 * smoothstep(0.65, 1.0, e.stelle.y + 0.25 * fein.w);
        weiss = min(weiss, 1.2);
    } else {
        // Der Strahl schnuert sich ein und zerfaellt, waehrend er zurueckfaellt.
        if 0.55 * fein.w + 0.3 * sin(e.stelle.y * 17.0 + e.stelle.w) + 1.25 < smoothstep(0.15, 0.75, e.stelle.z - 0.15) * 2.0 { discard; }
        weiss = 0.30 + 0.35 * fein.w + 0.5 * smoothstep(0.7, 1.0, e.stelle.y);
    }
    let nv = max(dot(n, v), 0.02);
    let l = bild.sonne_dt.xyz;
    let fr = 0.04 + 0.96 * pow(1.0 - nv, 5.0);
    let r = reflect(-v, n);
    let oben = himmel_strahl(normalize(vec3f(r.x, abs(r.y) + 0.02, r.z)));
    let schatten = sonne_sicht(e.ort, vec3f(0.0, 1.0, 0.0));
    // Kleine Tropfen und Wuelste streuen stark nach vorn.
    let mu = max(dot(-v, l), 0.0);
    let streu = (sonne_einstrahlung() * schatten * (0.16 + 0.70 * pow(mu, 6.0)) + himmel_einstrahlung(n) * 0.30) * weiss;
    let glanz = sonnenglanz(n, vec2f(0.004), v, nv) * step(0.0, dot(n, l)) * schatten;
    let sanft = 1.0 - smoothstep(0.86, 1.0, e.stelle.y);
    let a = clamp(fr + 0.55 * weiss + 0.06, 0.0, 0.95) * sanft;
    let farbe = (oben * fr + streu + sonne_einstrahlung() * min(glanz, 60.0)) * sanft;
    return WasserAus(vec4f(farbe, a), vec2f(0.0));
}

// Neigung der Ringe um alle Einschlaege.
fn ringe(xz: vec2f) -> vec2f {
    var g = vec2f(0.0);
    if einschlaege.juengster == 0u || seit(netz.takt, einschlaege.juengster - 1u) > EINSCHLAG_LEBEN { return g; }
    for (var k = 0u; k < EINSCHLAEGE; k++) {
        let e = einschlaege.liste[k];
        let t = seit(netz.takt, e.takt);
        let d = xz - e.ort.xz;
        let r = length(d);
        if e.ort.w <= 0.0 || t > EINSCHLAG_LEBEN || r > 0.3 + 1.6 * t || r < 1e-3 { continue; }
        // Drei Pakete verschiedener Laenge laufen auseinander.
        for (var j = 0; j < 3; j++) {
            let lang = clamp(e.ort.w * 3.2, 0.12, 0.7) * array(1.0, 0.55, 0.3)[j];
            let kz = 2.0 * PI / lang;
            // Schwere und Oberflaechenspannung.
            let om = sqrt(9.81 * kz + 7.4e-5 * kz * kz * kz);
            let gruppe = (9.81 + 2.2e-4 * kz * kz) / (2.0 * om);
            let breit = lang * (1.1 + 0.5 * t);
            let weg = (r - gruppe * t - e.ort.w) / breit;
            let stark = 0.26 * min(e.tempo.z / 3.0, 1.0) * exp(-weg * weg - t * (0.5 + 0.35 * f32(j)))
                * sqrt(e.ort.w / max(r, e.ort.w)) * smoothstep(0.0, 0.12, t);
            g += d / r * stark * sin(kz * r - om * t);
        }
    }
    return g;
}
