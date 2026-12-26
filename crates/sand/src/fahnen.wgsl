// Kolk, Sandfahne und verbogene Rippeln um lose Steine, einmal zu Beginn als
// Abweichung vom Relief in die Spurseiten geschrieben. Setzt gemeinsam.wgsl,
// zone.wgsl und relief.wgsl voraus.

struct Stein { ort: vec2f, radius: f32, hoch: f32 }
// Seite in der Tafel, dazu der Bereich ihrer Steine in `reihe`.
struct Seite { nr: u32, von: u32, bis: u32, leer: u32 }

@group(0) @binding(0) var<storage, read> steine: array<Stein>;
@group(0) @binding(1) var<storage, read> seiten: array<Seite>;
@group(0) @binding(2) var<storage, read> reihe: array<u32>;
@group(0) @binding(3) var grob_flaeche: texture_2d<f32>;
@group(0) @binding(4) var grob_zone: texture_storage_2d<rgba8unorm, read_write>;
@group(0) @binding(5) var relief_tex: texture_2d_array<f32>;
@group(0) @binding(6) var relief_filter: sampler;
@group(0) @binding(7) var aus_spur: texture_storage_2d<r16float, write>;

struct Direkt { bereich: vec2i }
var<immediate> direkt: Direkt;

// Ecke der Seite, die an diesem Platz der Tafel liegt.
fn seitenort(nr: u32) -> vec2f {
    return vec2f(feld_zelle(vec2u(nr % 256u, nr / 256u), 256u, direkt.bereich)) * GEBIET / 256.0 - GEBIET * 0.5;
}

@compute @workgroup_size(8, 8) fn fahnen(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let s = seiten[gruppe.y];
    let t = vec2u(gruppe.x % 16u, gruppe.x / 16u) * 8u + lokal.xy;
    let xz = seitenort(s.nr) + (vec2f(t) + 0.5) * 0.002;
    let c = feld_platz(xz, 2048u);
    let zone = textureLoad(grob_zone, c);
    let kraft = vec3f(relief_kraft(zone, textureLoad(grob_flaeche, c, 0).x, 0.0).x, 0.0, 0.0);
    let quer = vec2f(-WIND_RICHTUNG.y, WIND_RICHTUNG.x);
    var weg = 0.0;
    var ruhig = 1.0;
    var form = 0.0;
    var spuelform = 0.0;
    for (var k = s.von; k < s.bis; k++) {
        let st = steine[reihe[k]];
        let r = st.radius;
        // In Radien: x mit dem Wind, y quer dazu.
        let q = vec2f(dot(xz - st.ort, WIND_RICHTUNG), dot(xz - st.ort, quer)) / r;
        let d = length(q);
        // Vor dem Stein staut der Wind, die Kaemme weichen aus und schliessen erst
        // hinter der Fahne wieder an.
        weg += 1.3 * r * exp(-d * d / 3.2) * (1.0 - smoothstep(2.6, 3.4, d));
        let lang = 4.6;
        let lauf = clamp((q.x - 0.2) / (lang - 0.2), 0.0, 1.0);
        let breit = mix(0.95, 0.45, lauf) + 0.12 * rausch2(xz / (0.9 * r), 81u).z;
        let kamm = 0.10 * sin(q.x * 1.3 + f32(reihe[k]));
        let flanke = max(1.0 - abs(q.y - kamm) / breit, 0.0);
        let in_fahne = step(0.2, q.x) * smoothstep(0.0, 0.35, flanke) * (1.0 - smoothstep(0.7, 1.0, lauf));
        ruhig *= 1.0 - 0.85 * in_fahne;
        let hoch = min(0.46 * r, 0.8 * st.hoch);
        form += hoch * flanke * smoothstep(0.2, 0.8, q.x) * pow(1.0 - lauf, 1.4);
        // Der Kolk liegt vorn und an den Seiten, wo der Wind schneller wird.
        let vorn = 0.5 - 0.5 * q.x / max(d, 1e-3);
        let uneben = rausch2(q / 0.9 + st.ort * 7.0, 82u).z;
        let ring = (d - 0.80 - 0.12 * uneben) / 0.50;
        form -= min(0.19 * r, 0.025) * (1.0 + 0.5 * uneben) * exp(-ring * ring) * smoothstep(0.10, 0.80, vorn);
        // Im Auflauf kolkt das Wasser flach und ringsum, zum Meer hin tiefer. Was es
        // dort holt, liegt als niedriger Saum dahinter.
        let e = (xz - st.ort) / r;
        let um = length(e);
        let see = 0.5 - 0.5 * e.y / max(um, 1e-3);
        let grube = (um - 1.02 - 0.10 * uneben) / 0.34;
        let saum = (um - 1.62 - 0.18 * uneben) / 0.30;
        spuelform += min(r, 0.06) * ((0.035 + 0.030 * uneben) * (1.0 - see) * exp(-saum * saum)
            - 0.10 * (0.45 + 0.55 * see) * (1.0 + 0.4 * uneben) * exp(-grube * grube));
    }
    let wind = smoothstep(0.02, 0.35, zone.x);
    let neu = relief_hoehe(xz - WIND_RICHTUNG * weg * wind, kraft, 0.0) * mix(1.0, ruhig, wind) + mix(spuelform, form, wind);
    let ab = neu - relief_hoehe(xz, kraft, 0.0);
    let platz = gruppe.y;
    textureStore(aus_spur, vec2u(platz % 64u, platz / 64u) * 128u + t, vec4f(ab, 0.0, 0.0, 0.0));
}

// Erst danach gelten die Seiten: Die Kraft der Spuren steht im groben Feld.
@compute @workgroup_size(8, 8) fn fahnen_zone(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u) {
    let c = feld_platz(seitenort(seiten[gruppe.y].nr) + 0.01, 2048u) + vec2i(lokal.xy);
    var o = textureLoad(grob_zone, c);
    o.z = 1.0;
    textureStore(grob_zone, c, o);
}
