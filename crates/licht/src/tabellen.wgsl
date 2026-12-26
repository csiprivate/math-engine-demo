// Lesender Zugriff auf Durchlass, Mehrfachstreuung, Himmel und Wolken.
// Belegt die Bindungen 1 bis 6 der eigenen Gruppe.

@group(3) @binding(1) var t_durchlass: texture_2d<f32>;
@group(3) @binding(2) var t_mehrfach: texture_2d<f32>;
@group(3) @binding(3) var t_filter: sampler;
@group(3) @binding(4) var t_oben: texture_2d<f32>;
@group(3) @binding(5) var t_wolken: texture_2d<f32>;
@group(3) @binding(6) var t_haufen: texture_2d<f32>;

// Alle Tabellen der Lufthuelle stehen in Baendern, siehe `nach_farbe`.
fn durchlass(h: f32, mu: f32) -> vec3f {
    return textureSampleLevel(t_durchlass, t_filter, durchlass_uv(h, mu), 0.0).rgb;
}
fn mehrfach(h: f32, mu: f32) -> vec3f {
    return textureSampleLevel(t_mehrfach, t_filter, mehrfach_uv(h, mu), 0.0).rgb;
}
fn sonne_hier(h: f32, mu: f32) -> vec3f {
    return durchlass(h, mu) * sonne_ueber_rand(h, mu);
}
// Grosse Salzkoerner werfen das Licht zum groessten Teil fast geradeaus weiter. Fuer alles,
// was danach noch einmal streut, ist dieser Teil nicht verloren. Ohne ihn blieb der Horizont
// im Sturm braun und nur ein Drittel so hell wie in examples/himmelsreferenz.rs.
const SALZ_GERADE = 0.5;
fn sonne_gestreut(h: f32, mu: f32) -> vec3f {
    // In a steht, was das Salz allein durchlaesst.
    let t = textureSampleLevel(t_durchlass, t_filter, durchlass_uv(h, mu), 0.0);
    return t.rgb * pow(max(t.a, 1e-4), -SALZ_GERADE) * sonne_ueber_rand(h, mu);
}
fn auge_hoehe() -> f32 { return max(bild.auge_zeit.y, 0.5) * 0.001; }

fn oben_uv(r: vec3f) -> vec2f {
    return vec2f(atan2(r.x, -r.z) / (2.0 * PI) + 0.5, sqrt(asin(clamp(r.y, 0.0, 1.0)) / (PI * 0.5)));
}
fn wolken_licht_von(r: vec3f, sonne: vec3f) -> vec3f {
    let h = eigen.wolken.w;
    let phase = 0.55 * phase_mie(dot(r, sonne), 0.75) + 0.45 / (4.0 * PI);
    return nach_farbe(sonne_hier(h, sonne.y) * phase + mehrfach(h, sonne.y) * 2.0);
}
// Einmal gestreutes Sonnenlicht in einer duennen Eisschicht in cd/m2.
fn wolken_licht(r: vec3f, tau: f32) -> vec3f {
    var summe = wolken_licht_von(r, bild.sonne_dt.xyz) * eigen.sonne.rgb;
    if eigen.neben.w > 0.0 { summe += wolken_licht_von(r, eigen.neben.xyz) * eigen.neben.w; }
    return (1.0 - exp(-tau)) * summe;
}
// Rundbild der fernen Haufenwolken: einmal um den Horizont, 13 Grad hoch.
const HAUFEN_HOCH = 0.227;
fn haufen_richtung(uv: vec2f) -> vec3f {
    let hoehe = uv.y * HAUFEN_HOCH;
    let a = (uv.x - 0.5) * 2.0 * PI;
    return vec3f(sin(a) * cos(hoehe), sin(hoehe), -cos(a) * cos(hoehe));
}
fn haufen_davor(o: Oben, r: vec3f, winkel: f32) -> Oben {
    if eigen.lauf.y > 0.0 { return o; }
    if eigen.passat.x > 0.0 {
        let q = vec2f(atan2(r.x, -r.z) / (2.0 * PI) + 0.5, sqrt(asin(clamp(r.y, 0.0, 1.0)) / (PI * 0.5)));
        let w = textureSampleLevel(t_haufen, t_filter, vec2f(q.x, clamp(q.y, 0.002, 0.998)), 0.0);
        return Oben(o.licht * w.a + w.rgb, o.durch * w.a);
    }
    let v = asin(clamp(r.y, 0.0, 1.0)) / HAUFEN_HOCH;
    if v >= 1.0 || eigen.wolken.x <= 0.0 { return o; }
    let uv = vec2f(atan2(r.x, -r.z) / (2.0 * PI) + 0.5, v);
    var h = vec4f(0.0);
    // Grobe Abnehmer wie die Himmelsansicht mitteln ueber ihren Bildpunkt.
    let weit = vec2f(winkel / (2.0 * PI), winkel / HAUFEN_HOCH) * 0.5;
    for (var k = 0; k < 4; k++) {
        let q = uv + weit * (vec2f(f32(k & 1), f32(k >> 1)) - 0.5);
        h += textureSampleLevel(t_haufen, t_filter, vec2f(q.x, clamp(q.y, 0.004, 0.996)), 0.0) * 0.25;
    }
    // Am oberen Rand laeuft das Rundbild aus.
    h = mix(h, vec4f(0.0, 0.0, 0.0, 1.0), smoothstep(0.88, 1.0, v));
    return Oben(o.licht * h.a + h.rgb, o.durch * h.a * h.a);
}

struct Oben { licht: vec3f, durch: vec3f }

// Himmel mit Wolken, `durch` gilt fuer alles dahinter bis zur Sonne.
fn oben_mit_wolken(r: vec3f, winkel: f32) -> Oben { return haufen_davor(oben_mit_schleier(r, winkel), r, winkel); }
fn oben_mit_schleier(r: vec3f, winkel: f32) -> Oben {
    let klar = textureSampleLevel(t_oben, t_filter, oben_uv(r), 0.0).rgb;
    let luft = nach_farbe(durchlass(auge_hoehe(), max(r.y, 0.0)));
    if eigen.lauf.y > 0.0 { return Oben(klar, luft); }
    let tau = wolken_dichte(t_wolken, t_filter, r, winkel);
    if tau <= 0.0 { return Oben(klar, luft); }
    // Die Wolke verdeckt nur die Luft hinter sich. Zum Horizont hin liegt fast
    // alles Streulicht davor, dort hellt der Dunst sie auf.
    let hinten = klar * luft * 0.5;
    let o = Oben(klar - hinten * (1.0 - exp(-tau)) + wolken_licht(r, tau) * luft * eigen.sonne.w, luft * exp(-tau));
    return o;
}
