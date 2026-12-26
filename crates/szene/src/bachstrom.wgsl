// Stroemung von Bach und Lagune. Gefuellt von szene::bachstrom.

// Eintrag 0: xy Ecke des Suchgitters in m, z Weite einer Zelle, w Zellen je Zeile. Eintrag 1:
// x Zeilen des Gitters, y erster Eintrag der Punkte, z ihre Zahl. Danach das Gitter, je Zelle
// in x die Nummer des naechsten Bachpunkts, ohne Bach in der Naehe -1. Zuletzt je Punkt sechs
// Eintraege: Ort, Fluss und Gefaelle, dann Richtung, Spiegel und Breite, dann die
// Staende je Zufluss, siehe `Stromstelle::stand`, zuletzt Menge und `frei`.
@group(1) @binding(37) var feld_bachstrom: texture_2d<f32>;

const BACHPUNKT = 6;
fn bachstrom_lesen(i: i32) -> vec4f {
    const BREITE = 256;
    return textureLoad(feld_bachstrom, vec2i(i % BREITE, i / BREITE), 0);
}

// In m/s, ueber `tiefe` gemittelt
fn land_strom(xz: vec2f, tiefe: f32) -> vec2f { return land_strom_sturz(xz, tiefe).xy; }

// Dazu in z, wie viel Hoehe das Wasser je Sekunde verliert, in m/s. Danach wird es weiss.
fn land_strom_sturz(xz: vec2f, tiefe: f32) -> vec3f {
    if im_bach(xz) {
        let w = textureSampleLevel(feld_bach, feld_filter, bach_uv(xz), 0.0);
        let s = textureSampleLevel(feld_bachschaum, feld_filter, bach_uv(xz), 0.0);
        return vec3f(w.yz / max(w.x, 0.002) * smoothstep(0.0, 0.002, w.x), s.y);
    }
    return kartenstrom_bei(xz, tiefe, bach_zufluss());
}
// Eine Stelle des naechsten Bachs. `da` ist 0, wo keiner in der Naehe ist.
struct Bachstelle { da: f32, abstand: f32, fluss: f32, steil: f32, nach: vec2f, spiegel: f32, breite: f32, eintrag: i32, teil: f32 }
fn bachstelle(xz: vec2f) -> Bachstelle {
    let keine = Bachstelle(0.0, 1e9, 0.0, 0.0, vec2f(0.0), 0.0, 0.0, 0, 0.0);
    let kopf = bachstrom_lesen(0);
    if kopf.z <= 0.0 { return keine; }
    let masse = bachstrom_lesen(1);
    let c = vec2i(floor((xz - kopf.xy) / kopf.z));
    if any(c < vec2i(0)) || any(vec2f(c) >= vec2f(kopf.w, masse.x)) { return keine; }
    let nr = i32(bachstrom_lesen(2 + c.y * i32(kopf.w) + c.x).x);
    if nr < 0 { return keine; }
    // Von der Mitte der Zelle aus gesucht, der naechste Abschnitt liegt darum einige Punkte
    // daneben.
    const WEIT = 5;
    let ab = i32(masse.y);
    let erster = max(nr - WEIT, 0);
    let letzter = min(nr + WEIT, i32(masse.z) - 1);
    var nah = 1e9;
    var wo = vec2f(0.0);
    var a = bachstrom_lesen(ab + BACHPUNKT * erster);
    for (var i = erster; i < letzter; i++) {
        let b = bachstrom_lesen(ab + BACHPUNKT * (i + 1));
        // Zwischen zwei Baechen steht ein leerer Punkt.
        if a.z > 0.0 && b.z > 0.0 {
            let s = b.xy - a.xy;
            let t = saturate(dot(xz - a.xy, s) / max(dot(s, s), 1e-6));
            let d = distance(xz, a.xy + t * s);
            if d < nah { nah = d; wo = vec2f(f32(i), t); }
        }
        a = b;
    }
    if nah > 1e8 { return keine; }
    let i = ab + BACHPUNKT * i32(wo.x);
    let p = mix(bachstrom_lesen(i), bachstrom_lesen(i + BACHPUNKT), wo.y);
    let q = mix(bachstrom_lesen(i + 1), bachstrom_lesen(i + BACHPUNKT + 1), wo.y);
    return Bachstelle(1.0, nah, p.z, p.w, q.xy, q.z, q.w, i, wo.y);
}
// Um so viele m steht der Spiegel bei diesem Vielfachen des gewoehnlichen Abflusses anders als
// auf der Landkarte, siehe `Stromstelle::stand`.
fn bach_stand(s: Bachstelle, zufluss: f32) -> f32 {
    if s.da <= 0.0 { return 0.0; }
    let stufe = clamp(log2(max(zufluss, 0.001)) + 4.0, 0.0, 11.0);
    let k = min(i32(stufe), 10);
    return mix(bachkurve(s, k), bachkurve(s, k + 1), stufe - f32(k));
}
fn bachkurve(s: Bachstelle, k: i32) -> f32 {
    let i = s.eintrag + 2 + k / 4;
    return mix(bachstrom_lesen(i)[k % 4], bachstrom_lesen(i + BACHPUNKT)[k % 4], s.teil);
}

// Gewoehnlicher Abfluss des naechsten Bachs in m^3/s, 0 ohne Bach in der Naehe
fn bach_grundabfluss(xz: vec2f) -> f32 {
    let s = bachstelle(xz);
    if s.da <= 0.0 { return 0.0; }
    return bachstrom_lesen(s.eintrag + 5).x;
}
// Dasselbe ohne das gerechnete Bachstueck, beim gewoehnlichen Abfluss
fn kartenstrom(xz: vec2f, tiefe: f32) -> vec3f { return kartenstrom_bei(xz, tiefe, 1.0); }
// Bei `zufluss`-mal so viel. `tiefe` gehoert zu demselben Zufluss.
fn kartenstrom_bei(xz: vec2f, tiefe: f32, zufluss: f32) -> vec3f {
    if tiefe <= 0.0 { return vec3f(0.0); }
    let s = bachstelle(xz);
    if s.da <= 0.0 { return vec3f(0.0); }
    // Abseits des Bachs steht das Wasser. Das trifft nur die Enden der Lagunen.
    var fluss = s.fluss * (1.0 - smoothstep(14.0, 24.0, s.abstand));
    if zufluss != 1.0 {
        // Wo der Spiegel nicht folgen kann, aendert sich das Tempo, siehe `Stromstelle::frei`.
        let z = clamp(zufluss, 0.0625, 128.0);
        let f = mix(bachstrom_lesen(s.eintrag + 5), bachstrom_lesen(s.eintrag + 5 + BACHPUNKT), s.teil).yz;
        fluss *= pow(z, 1.0 - mix(f.x, f.y, saturate((log2(z) - 2.0) / 4.0)));
    }
    var tempo = min(fluss * pow(tiefe, 0.6667), 3.0);
    if bachlage().w > 0.5 {
        // Gestaut ist das Wasser tiefer als auf der Karte, und es fliesst nicht mehr hindurch.
        let sonst = max(hochwasserlage(xz, zufluss), 0.0);
        if sonst < tiefe { tempo = min(fluss * pow(max(sonst, 1e-4), 0.6667), 3.0) * sonst / tiefe; }
    }
    return vec3f(s.nach / max(length(s.nach), 1e-3) * tempo, tempo * s.steil);
}
