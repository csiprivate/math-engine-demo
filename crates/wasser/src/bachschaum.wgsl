// Weisswasser im Bach. Es entsteht, wo die Stroemung Energie verliert, also vor und hinter
// Steinen, an Stufen und im Wassersprung, treibt mit und vergeht.
//
// Daneben traegt das Feld den Spiegel ein Stueck ueber die Ufer hinaus, damit Steine und Boden
// wissen, wie hoch sie ueber dem Wasser liegen. x Schaum, y Hoehenverlust in m/s, z Tiefe,
// am Ufer unter 0 und weitab -0,5, w Hoehe des Spiegels in m, auch unter Bloecken, und weitab
// -1000. Von Schritt zu Schritt gemerkt: x, y, z der Spiegel, w Zellen bis zum Wasser.

@group(0) @binding(0) var wasser: texture_2d<f32>;
@group(0) @binding(1) var alt: texture_2d<f32>;
@group(0) @binding(2) var neu: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var feld: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var glatt: sampler;
// Fuers Bild: xy Neigung des Spiegels, z Zellen bis zum Wasser, w dessen Spiegel in m
@group(0) @binding(5) var neigung: texture_storage_2d<rgba16float, write>;
// Oberkante der Bloecke von oben gesehen, ohne Block -1000, zwei Zellen je Wasserzelle
@group(0) @binding(6) var sohle: texture_2d<f32>;
// `schwere` ist ihr Betrag in m/s^2, nie 0.
struct Direkt { takt: u32, schwere: f32, frei: vec2u }
var<immediate> direkt: Direkt;

const DT = 1.0 / 60.0;
const ZELLE = 0.064;

fn tempo(c: vec4f) -> vec2f { return select(vec2f(0.0), c.yz / max(c.x, 0.002), c.x > 0.002); }
// Energiehoehe in m. Trockenes zaehlt nicht mit.
fn kopf(p: vec2i, sonst: f32) -> f32 {
    let n = vec2i(textureDimensions(wasser));
    if any(p < vec2i(0)) || any(p >= n) { return sonst; }
    let c = textureLoad(wasser, p, 0);
    if c.x < 0.004 { return sonst; }
    let u = tempo(c);
    return c.x + c.w + dot(u, u) / (2.0 * direkt.schwere);
}

// So viele Zellen weit gilt der Spiegel am Ufer.
const UFERWEIT = 40.0;
const WEITAB = -0.5;
// Spiegel des naechsten Wassers und Zellen bis dorthin
fn ufer(p: vec2i) -> vec2f {
    let n = vec2i(textureDimensions(wasser));
    var nah = UFERWEIT;
    var spiegel = 0.0;
    for (var k = 0; k < 4; k++) {
        let q = p + array(vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[k];
        if any(q < vec2i(0)) || any(q >= n) { continue; }
        let s = textureLoad(alt, q, 0);
        if s.w > nah || s.w >= UFERWEIT { continue; }
        // Zwischen Film oben auf dem Block und Becken daneben zaehlt das Becken. Es laeuft
        // unter dem Stein weiter.
        spiegel = select(s.z, min(s.z, spiegel), s.w == nah);
        nah = s.w;
    }
    if nah >= UFERWEIT { return vec2f(-1000.0, UFERWEIT); }
    return vec2f(spiegel, nah + 1.0);
}

// Hoeher springt der Spiegel von Zelle zu Zelle nur zwischen zwei Flaechen, etwa vom Film auf
// einem Block ins Becken daneben. Ebenso in `suesswasser.wgsl`.
const SPRUNG = 0.10;
// Hoehe des Spiegels neben einer nassen Zelle. Trockenes zaehlt nicht, sonst kippte das Wasser
// an jedem Stein, und eine andere Flaeche auch nicht.
fn spiegel(p: vec2i, sonst: f32) -> f32 {
    let c = textureLoad(wasser, clamp(p, vec2i(0), vec2i(textureDimensions(wasser)) - 1), 0);
    return select(sonst, c.x + c.w, c.x > 0.004 && abs(c.x + c.w - sonst) < 2.0 * SPRUNG);
}

// Ob das Wasser dieser Zelle auf einem Block steht.
fn auf_block(p: vec2i, boden: f32) -> bool {
    for (var k = 0; k < 4; k++) {
        let oben = textureLoad(sohle, 2 * p + vec2i(k & 1, k >> 1), 0).x;
        if oben > boden - 0.05 { return true; }
    }
    return false;
}

@compute @workgroup_size(8, 8) fn schaeumen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let c = textureLoad(wasser, p, 0);
    var aus = vec4f(0.0, 0.0, ufer(p));
    var lage = clamp(aus.z - c.w, WEITAB, 0.0);
    if c.x > 0.002 {
        let u = tempo(c);
        let hier = kopf(p, 0.0);
        let gefaelle = vec2f(kopf(p + vec2i(1, 0), hier) - kopf(p - vec2i(1, 0), hier),
            kopf(p + vec2i(0, 1), hier) - kopf(p - vec2i(0, 1), hier)) / (2.0 * ZELLE);
        // Hoehe, die das Wasser je Sekunde verliert, in m/s
        let verlust = max(-dot(u, gefaelle), 0.0);
        let uv = (vec2f(p) + 0.5) / vec2f(textureDimensions(wasser));
        let s = textureSampleLevel(alt, glatt, uv - u * DT / (ZELLE * vec2f(textureDimensions(wasser))), 0.0);
        // Ueber einige Zehntelsekunden gemittelt, einzelne Zellen schwanken stark.
        let wild = mix(s.y, verlust, 1.0 - exp(-DT / 0.15));
        let bricht = smoothstep(0.09, 0.36, wild) * smoothstep(0.008, 0.03, c.x);
        var dicht = s.x + (1.0 - s.x) * (1.0 - exp(-DT * 22.0 * bricht));
        // Dichter Schaum faellt rasch zusammen, einzelne Flecken und Faeden treiben weit.
        dicht *= exp(-DT * (1.0 - bricht) * mix(0.4, 2.0, smoothstep(0.25, 0.6, dicht)));
        let becken = ufer(p);
        aus = vec4f(dicht, wild, c.x + c.w, 0.0);
        lage = c.x;
        // Film oben auf einem Block. Ueberhaengende Bloecke sieht der Loeser nur von oben,
        // darunter laeuft das Becken weiter.
        if becken.x > -900.0 && c.x + c.w > becken.x + SPRUNG && auf_block(p, c.w) { aus = vec4f(aus.xy, becken); }
    }
    var kipp = vec2f(0.0);
    if c.x > 0.004 {
        let h = c.x + c.w;
        // Ueber drei Reihen gemittelt, sonst zeichnet sich das Raster ab.
        for (var k = -1; k <= 1; k++) {
            let w = select(0.25, 0.5, k == 0) / (2.0 * ZELLE);
            kipp.x += w * (spiegel(p + vec2i(1, k), h) - spiegel(p + vec2i(-1, k), h));
            kipp.y += w * (spiegel(p + vec2i(k, 1), h) - spiegel(p + vec2i(k, -1), h));
        }
    }
    textureStore(neigung, p, vec4f(kipp, aus.w, aus.z));
    textureStore(neu, p, aus);
    textureStore(feld, p, vec4f(aus.xy, lage, aus.z));
}
