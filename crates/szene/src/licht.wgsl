// Lichtzugriff fuer alle Shader, Gruppe 2. Setzt gemeinsam.wgsl voraus.
// Alle Helligkeiten sind cd/m2 mal Belichtung.

// wolken: Weg der Luft xz in m, z 1 mit Haufenwolken, w mittlerer Anteil der Sonne.
// kronen: Fenster des Kronenlichts, Ecke xz in m, Kehrwert der Kante, Hoehe oder 0.
struct LichtDaten { sonne: vec4f, himmel_sh: array<vec4f, 9>, wolken: vec4f, kronen: vec4f }

// Baum der bewegten Lichter, siehe lampen.rs: ort.w Halbmesser in m, staerke in cd, w Weite
// der Gruppe in m, weiter die Nummer hinter allen Kindern, a Laengsachse der Gruppe in m.
struct Lampe { ort: vec4f, staerke: vec4f, weiter: u32, ax: f32, ay: f32, az: f32 }
struct Lampen { zahl: u32, frei_a: u32, frei_b: u32, frei_c: u32, liste: array<Lampe> }

@group(2) @binding(0) var<uniform> licht: LichtDaten;
@group(2) @binding(1) var licht_himmel: texture_2d<f32>;
@group(2) @binding(2) var licht_umgebung: texture_cube<f32>;
@group(2) @binding(3) var licht_schatten: texture_depth_2d_array;
@group(2) @binding(4) var licht_filter: sampler;
@group(2) @binding(5) var licht_vergleich: sampler_comparison;
@group(2) @binding(6) var licht_wolken: texture_2d<f32>;
@group(2) @binding(7) var licht_kronen: texture_3d<f32>;
@group(2) @binding(8) var licht_kronenboden: texture_2d<f32>;
@group(2) @binding(9) var<storage, read> lampen: Lampen;
// Hohlraeume, siehe lichtraum.rs: die Zahl, je Raum ein Kopf zu 7 Worten, dann die Raster.
@group(2) @binding(10) var<storage, read> raeume: array<vec4u>;

const SCHATTEN_STUFEN = 7u;

// Himmelsansicht: u laeuft einmal um den Horizont, v ist am Horizont gedehnt.
fn himmel_uv(r: vec3f) -> vec2f {
    let hoehe = asin(clamp(r.y, -1.0, 1.0));
    let v = 0.5 - 0.5 * sign(hoehe) * sqrt(abs(hoehe) / (PI * 0.5));
    return vec2f(atan2(r.x, -r.z) / (2.0 * PI) + 0.5, v);
}
fn himmel_richtung(uv: vec2f) -> vec3f {
    let l = 1.0 - 2.0 * uv.y;
    let hoehe = sign(l) * l * l * PI * 0.5;
    let a = (uv.x - 0.5) * 2.0 * PI;
    return vec3f(sin(a) * cos(hoehe), sin(hoehe), -cos(a) * cos(hoehe));
}
fn himmel_strahl(r: vec3f) -> vec3f {
    return textureSampleLevel(licht_himmel, licht_filter, himmel_uv(r), 0.0).rgb;
}
// Himmel im Spiegel einer bewegten Flaeche, `neigung` ist die Streuung ihrer Steigungen.
// Flach gesehen zieht sie jedes Spiegelbild in die Hoehe auseinander. Ein klarer Himmel
// aendert sich darin kaum, einzelne Wolken stuenden sonst als Kloetze auf dem Meer.
fn himmel_strahl_rau(r: vec3f, neigung: f32) -> vec3f {
    if licht.wolken.z <= 0.0 { return himmel_strahl(r); }
    let hoehe = asin(clamp(r.y, -1.0, 1.0));
    let quer = r.xz / max(length(r.xz), 1e-4);
    var summe = vec3f(0.0);
    var gewicht = 0.0;
    for (var k = -3; k <= 3; k++) {
        let x = f32(k) * 0.75;
        // Was unter den Horizont zeigte, trifft die naechste Welle und kommt von oben.
        let e = clamp(abs(hoehe + 2.0 * neigung * x), 0.01, 1.5);
        let g = exp(-0.5 * x * x) * cos(e);
        // Seitlich weicht der Strahl umso mehr ab, je steiler man aufs Wasser schaut.
        let a = 2.0 * neigung * 0.75 * f32((k + 3) * 3 % 7 - 3) * (sin(abs(hoehe)) + 0.08);
        let q = quer + vec2f(-quer.y, quer.x) * a / max(cos(e), 0.2);
        summe += g * himmel_strahl(normalize(vec3f(q.x * cos(e), sin(e), q.y * cos(e))));
        gewicht += g;
    }
    return summe / gewicht;
}
fn umgebung_strahl(r: vec3f, rauheit: f32) -> vec3f {
    return textureSampleLevel(licht_umgebung, licht_filter, r, rauheit * 5.0).rgb;
}
// Einstrahlung in lx mal Belichtung.
fn himmel_einstrahlung(n: vec3f) -> vec3f {
    let s = licht.himmel_sh;
    let e = s[0].rgb * 0.282095
        + 0.488603 * (s[1].rgb * n.y + s[2].rgb * n.z + s[3].rgb * n.x)
        + 1.092548 * (s[4].rgb * n.x * n.y + s[5].rgb * n.y * n.z + s[7].rgb * n.x * n.z)
        + 0.315392 * s[6].rgb * (3.0 * n.z * n.z - 1.0)
        + 0.546274 * s[8].rgb * (n.x * n.x - n.y * n.y);
    return max(e, vec3f(0.0)) * licht.sonne.w;
}
fn sonne_einstrahlung() -> vec3f { return licht.sonne.rgb * licht.sonne.w; }

// --- Himmel unter Baeumen ---------------------------------------------------------------
// Ein Raumraster rund um das Auge, siehe licht/src/kronen.rs. xyz Seite, von der das Licht
// kommt, w offener Himmel im Mittel. Ohne Baeume ist er offen. Das Raster fasst alle Waelder,
// reicht aber nur gut 100 m weit. Dahinter gilt freier Himmel, der Rand gleitet dorthin.
fn kronenlicht_bei(p: vec3f) -> vec4f {
    if licht.kronen.w <= 0.0 { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let uv = (p.xz - licht.kronen.xy) * licht.kronen.z;
    let rand = min(min(uv.x, uv.y), 1.0 - max(uv.x, uv.y)) / licht.kronen.z;
    let drin = smoothstep(2.0, 22.0, rand);
    if drin <= 0.0 { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let n = vec2f(textureDimensions(licht_kronenboden));
    let q = clamp(uv * n - 0.5, vec2f(0.0), n - 1.001);
    let i = vec2i(floor(q));
    let f = fract(q);
    let boden = mix(mix(textureLoad(licht_kronenboden, i, 0).r, textureLoad(licht_kronenboden, i + vec2i(1, 0), 0).r, f.x),
        mix(textureLoad(licht_kronenboden, i + vec2i(0, 1), 0).r, textureLoad(licht_kronenboden, i + 1, 0).r, f.x), f.y);
    let hoch = (p.y - boden) / licht.kronen.w;
    let k = textureSampleLevel(licht_kronen, licht_filter, vec3f(uv.x, clamp(sqrt(max(hoch, 0.0)), 0.0625, 0.9375), uv.y), 0.0);
    // Ueber den hoechsten Kronen ist alles frei.
    return mix(vec4f(0.0, 0.0, 0.0, 1.0), k, drin * (1.0 - smoothstep(0.94, 1.1, hoch)));
}
// Laub schwaecht Rot und Blau staerker als Gruen. Die Hochzahlen folgen aus seiner
// Streuung, 0,12 / 0,28 / 0,08.
fn kronen_farbe(offen: f32) -> vec3f { return pow(vec3f(max(offen, 1e-4)), vec3f(1.105, 1.0, 1.130)); }
// Anteil des Himmelslichts, der eine Flaeche mit der Normalen n erreicht.
fn kronen_himmel(k: vec4f, n: vec3f) -> vec3f {
    return kronen_farbe(clamp(k.w + dot(k.xyz, n) * (2.0 / 3.0), 0.0, 1.0));
}
// Dasselbe fuer einen Strahl. Ueber den Kosinus gemittelt ergibt es genau `kronen_himmel`.
fn kronen_strahl(k: vec4f, r: vec3f) -> vec3f { return kronen_farbe(clamp(k.w + dot(k.xyz, r), 0.0, 1.0)); }
// Dasselbe fuer einen einzelnen Blick, etwa eine Spiegelung.
//
// Flach geht der Blick durch viel mehr Laub als steil: Bei der Dichte t bleibt exp(-t / r.y).
// Im Mittel ueber den Himmel ist das E2(t), die Zeile mit der Wurzel kehrt es um, auf
// 0,05 in t genau. Rauhe Flaechen mitteln ueber viele Richtungen, nach unten sieht man Boden
// im selben Licht.
fn kronen_blick(k: vec4f, r: vec3f, rauheit: f32) -> vec3f {
    if k.w >= 0.999 { return vec3f(1.0); }
    let x = -log(clamp(k.w, 1e-3, 1.0));
    let dicht = x * (0.24 + 0.21 * sqrt(x));
    let seite = max(1.0 + dot(k.xz, r.xz) / max(k.w, 1e-3), 0.0);
    let glatt = mix(exp(-dicht / max(r.y, 1e-3)) * seite, k.w, smoothstep(0.0, 0.2, -r.y));
    let rauh = k.w * mix(0.65, 1.0, abs(r.y)) * seite;
    return kronen_farbe(clamp(mix(glatt, rauh, rauheit * rauheit), 0.0, 1.0));
}
// Sonne, die besonntes Laub hindurchlaesst und nach unten streut, als Einstrahlung. Das
// Dach leuchtet am staerksten, wo es weder zu duenn noch zu dicht ist.
fn kronen_laub(k: vec4f, n: vec3f) -> vec3f { return kronen_laub_menge(k) * (0.6 + 0.4 * n.y); }
// Ohne die Richtung. Wer mehrere Richtungen am selben Ort braucht, rechnet es einmal.
fn kronen_laub_menge(k: vec4f) -> vec3f {
    if k.w >= 0.999 { return vec3f(0.0); }
    let auf = max(bild.sonne_dt.y, 0.0);
    if auf <= 0.0 { return vec3f(0.0); }
    // Laub ueber dem Ort aus dem offenen Himmel, dann die Streuung aller Schichten.
    let dicht = -log(clamp(k.w + k.y * (2.0 / 3.0), 1e-3, 1.0)) / 1.35;
    let sonne = 1.0 / max(auf, 0.05);
    // (exp(-1,35 d) - exp(-sonne d)) / (sonne - 1,35), so geschrieben, dass bei 48 Grad Hoehe,
    // wo beide Hochzahlen gleich sind, der Grenzwert herauskommt.
    let x = (sonne - 1.35) * dicht;
    let rest = dicht * exp(-1.35 * dicht) * sonne * select((1.0 - exp(-x)) / x, 1.0 - 0.5 * x, abs(x) < 0.01);
    // Farbe nach 238 im Wald gemessenen Spektren (Chiao u. a. 2000, JOSA A 17): Am gruensten ist
    // der Schatten dort bei x 0,325, y 0,380. Mit 2 % offenem Himmel dazu kommt unserer auf
    // 0,325 und 0,387, knapp daneben. Durchlass und Rueckwurf der Blaetter allein ergaeben 0,423.
    return sonne_einstrahlung() * auf * vec3f(0.083, 0.102, 0.037) * max(rest, 0.0);
}

// Gibt es gerade keinen Raum, laeuft eine Fassung mit `false`, siehe `Werk::modul_ohne_raeume`
// im Licht. Schon der ungenutzte Rest kostete 0,12 ms in 5120 x 1440.
const LICHTRAEUME = true;

// --- Hohlraeume -------------------------------------------------------------------------
// Unter Deck, im Haus und in der Hoehle kommt Himmelslicht nur durch die Oeffnungen.
//
// drin: 1 im Raum, 0 draussen. Dort gilt alles wie sonst, die Frage kostet dann nur einen
// Zugriff. offen: Raumwinkel ins Freie, geteilt durch die Halbkugel. hin: Schwerpunkt der
// Oeffnungen, so lang wie offen, wenn alle in einer Richtung liegen. hall: Licht der Waende
// in lx mal Belichtung, von allen Seiten gleich.
struct Lichtraum { drin: f32, offen: f32, hin: vec3f, hall: vec3f }

// p Ort, n Senkrechte der Flaeche. Sie entscheidet, auf welcher Seite der Planke man ist. Die
// Innenform darf bis 8 cm vor der Wand liegen, etwa an den Spanten.
fn lichtraum_bei(p: vec3f, n: vec3f) -> Lichtraum {
    var raum = Lichtraum(0.0, 1.0, vec3f(0.0), vec3f(0.0));
    if !LICHTRAEUME { return raum; }
    let zahl = raeume[0].x;
    for (var i = 0u; i < zahl; i++) {
        let k = 1u + 7u * i;
        let ax = bitcast<vec4f>(raeume[k]);
        let ay = bitcast<vec4f>(raeume[k + 1u]);
        let az = bitcast<vec4f>(raeume[k + 2u]);
        let ecke = bitcast<vec4f>(raeume[k + 3u]);
        let mass = raeume[k + 4u];
        let w = vec4f(p + n * 0.08, 1.0);
        let q = (vec3f(dot(ax, w), dot(ay, w), dot(az, w)) - ecke.xyz) / ecke.w;
        if any(q < vec3f(0.0)) || any(q >= vec3f(mass.xyz) - 1.0) { continue; }
        let e = vec3u(q);
        let f = q - vec3f(e);
        var sicht = vec4f(0.0);
        var weit = 0.0;
        var alle = 0.0;
        var innen = 1e-4;
        for (var j = 0u; j < 8u; j++) {
            let o = vec3u(j & 1u, (j >> 1u) & 1u, j >> 2u);
            let g = mix(1.0 - f, f, vec3f(o));
            let c = e + o;
            let punkt = raeume[mass.w + c.x + mass.x * (c.y + mass.y * c.z)];
            let gewicht = g.x * g.y * g.z;
            let hier = bitcast<f32>(punkt.z);
            weit += hier * gewicht;
            // Ein Punkt hinter der Wand sieht anderes als der Raum.
            let gilt = gewicht * select(0.02, 1.0, hier < 0.0) + 1e-6;
            sicht += vec4f(unpack2x16snorm(punkt.x), unpack2x16snorm(punkt.y)) * gilt;
            alle += gilt;
        }
        let drin = 1.0 - smoothstep(0.02, 0.09, weit);
        if drin <= raum.drin { continue; }
        sicht /= alle;
        let hin = ax.xyz * sicht.x + ay.xyz * sicht.y + az.xyz * sicht.z;
        // Was durch die Oeffnungen auf eine Wandflaeche entfaellt, mal alle Rueckwuerfe.
        let herein = bitcast<vec4f>(raeume[k + 5u]);
        let licht_herein = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)) * herein.w
            + sonne_einstrahlung() * max(dot(herein.xyz, bild.sonne_dt.xyz), 0.0);
        raum = Lichtraum(drin, sicht.w, hin, licht_herein * bitcast<vec4f>(raeume[k + 6u]).rgb);
    }
    return raum;
}
// Wie tief p in einem Raum liegt, in m, draussen negativ. An Ecken, die in den Raum ragen, etwa
// zwischen Deck und Aufbau, irrt das Raster um bis zu 0,6 Zellen nach aussen.
fn raum_tiefe(p: vec3f) -> f32 {
    var tief = -1e3;
    if !LICHTRAEUME { return tief; }
    for (var i = 0u; i < raeume[0].x; i++) {
        let k = 1u + 7u * i;
        let w = vec4f(p, 1.0);
        let ecke = bitcast<vec4f>(raeume[k + 3u]);
        let mass = raeume[k + 4u];
        let innen = vec3f(dot(bitcast<vec4f>(raeume[k]), w), dot(bitcast<vec4f>(raeume[k + 1u]), w), dot(bitcast<vec4f>(raeume[k + 2u]), w));
        let q = (innen - ecke.xyz) / ecke.w;
        if any(q < vec3f(0.0)) || any(q >= vec3f(mass.xyz) - 1.0) { continue; }
        let e = vec3u(q);
        let f = q - vec3f(e);
        var weit = 0.0;
        for (var j = 0u; j < 8u; j++) {
            let o = vec3u(j & 1u, (j >> 1u) & 1u, j >> 2u);
            let g = mix(1.0 - f, f, vec3f(o));
            let c = e + o;
            weit += bitcast<f32>(raeume[mass.w + c.x + mass.x * (c.y + mass.y * c.z)].z) * g.x * g.y * g.z;
        }
        tief = max(tief, -weit);
    }
    return tief;
}
// Wo keine Oeffnung zu sehen ist, scheint auch die Sonne nicht hin. 1 draussen.
fn lichtraum_sonne(r: Lichtraum) -> f32 {
    return mix(1.0, smoothstep(0.0, 5e-4, r.offen), r.drin);
}
// Einstrahlung im Raum auf eine Flaeche mit der Senkrechten n in lx mal Belichtung.
fn lichtraum_einstrahlung(r: Lichtraum, n: vec3f) -> vec3f {
    let dort = normalize(r.hin + vec3f(0.0, 1e-5, 0.0));
    return himmel_einstrahlung(dort) * 2.0 * max(dot(r.hin, n), 0.0) + r.hall;
}
// Was sich im Raum spiegelt: die Oeffnungen und sonst die Waende.
fn lichtraum_strahl(r: Lichtraum, weg: vec3f, rauheit: f32) -> vec3f {
    let dort = normalize(r.hin + vec3f(0.0, 1e-5, 0.0));
    // Oeffnung und Glanzkeule als Kegel. Gleich viel Licht verteilt sich auf beide.
    let a = rauheit * rauheit;
    let keule = 0.5 * a * a + 1e-3;
    let trifft = pow(max(dot(weg, dort), 0.0), 1.0 / (r.offen + keule)) * r.offen / (r.offen + keule);
    return umgebung_strahl(dort, rauheit) * trifft + r.hall / PI;
}

// Anteil der Sonne unter den Haufenwolken. Die Karte liegt auf Meereshoehe, umfasst
// 16 384 m und laeuft in beide Richtungen um.
fn wolken_sonne(p: vec3f) -> f32 {
    if licht.wolken.z <= 0.0 { return 1.0; }
    let s = bild.sonne_dt.xyz;
    let q = (p.xz - s.xz * (p.y / max(s.y, 0.04)) - licht.wolken.xy) / 16.0 - 0.5;
    let i = vec2i(floor(q));
    let f = smoothstep(vec2f(0.0), vec2f(1.0), q - floor(q));
    let a = textureLoad(licht_wolken, i & vec2i(1023), 0).r;
    let b = textureLoad(licht_wolken, (i + vec2i(1, 0)) & vec2i(1023), 0).r;
    let c = textureLoad(licht_wolken, (i + vec2i(0, 1)) & vec2i(1023), 0).r;
    let d = textureLoad(licht_wolken, (i + vec2i(1, 1)) & vec2i(1023), 0).r;
    // Die Karte reicht 8 km um das Auge und beginnt dahinter von vorn. Dort gilt das Mittel.
    let ab = abs(p.xz - bild.auge_zeit.xz);
    let fern = smoothstep(6500.0, 7900.0, max(ab.x, ab.y));
    return mix(mix(mix(a, b, f.x), mix(c, d, f.x), f.y), licht.wolken.w, fern);
}

// Freie Sicht zur Sonne, 0..1, aus den Schattenkarten und unter den Wolken.
fn sonne_sicht(p: vec3f, n: vec3f) -> f32 { return sonne_sicht_nah(p, n) * wolken_sonne(p); }
// Kante eines Texels der Stufe in m. Beim Buecken und Zoomen wird die feinste Karte kleiner.
fn schatten_texel(i: u32) -> f32 {
    let m = bild.schatten[i];
    // Steht keine Sonne am Himmel, ist die Abbildung null, und niemand liest die Karte.
    return 2.0 / 2048.0 / max(length(vec3f(m[0].x, m[1].x, m[2].x)), 1e-6);
}
fn sonne_sicht_nah(p: vec3f, n: vec3f) -> f32 {
    // Am Rand einer Stufe geht der Schatten ueber eine Strecke in die naechste ueber,
    // hinter der groebsten ins Freie. Ein Wechsel an einer Linie waere zu sehen.
    var fertig = 0.0;
    var rest = 1.0;
    for (var i = 0u; i < SCHATTEN_STUFEN; i++) {
        let texel = schatten_texel(i);
        let q = bild.schatten[i] * vec4f(p + n * texel * 1.5, 1.0);
        if all(abs(q.xy) < vec2f(0.98)) && q.z > 0.0 && q.z < 1.0 {
            let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
            var summe = 0.0;
            for (var y = -1; y <= 1; y++) {
                for (var x = -1; x <= 1; x++) {
                    summe += textureSampleCompareLevel(licht_schatten, licht_vergleich,
                        uv + vec2f(f32(x), f32(y)) / 2048.0, i, q.z);
                }
            }
            let rand = max(abs(q.x), abs(q.y));
            let gilt = rest * (1.0 - smoothstep(0.80, 0.98, rand));
            fertig += gilt * summe / 9.0;
            rest -= gilt;
            if rest < 0.004 { return fertig; }
        }
    }
    return fertig + rest;
}

// Sonnenlicht auf Wasser und Schaum, 0..1 je Farbe. Der Halbschatten waechst mit dem
// Abstand des Verdeckers. Dazu wandert das Licht zwischen den Blasen seitlich, Rot
// weniger weit als Blau, weil Wasser es staerker schluckt. `streuweg` ist diese
// Strecke fuer Blau in m, `z` ein Zufall 0..1. Die Flaeche gilt als waagrecht.
fn sonne_im_schaum(p: vec3f, streuweg: f32, z: f32) -> vec3f {
    return sonne_im_schaum_nah(p, streuweg, z) * wolken_sonne(p);
}
fn sonne_im_schaum_nah(p: vec3f, streuweg: f32, z: f32) -> vec3f {
    let s = bild.sonne_dt.xyz;
    let flach = max(s.y, 0.08);
    let entlang = s.xz / max(length(s.xz), 1e-4);
    let quer = vec2f(-entlang.y, entlang.x);
    let weg = streuweg * vec3f(0.6, 0.9, 1.0);
    for (var i = 0u; i < SCHATTEN_STUFEN; i++) {
        let m = bild.schatten[i];
        let texel = schatten_texel(i);
        let q = m * vec4f(p + vec3f(0.0, texel * 1.5, 0.0), 1.0);
        if any(abs(q.xy) > vec2f(0.96 - 0.06 * z)) || q.z <= 0.0 || q.z >= 1.0 { continue; }
        // Karte je m in x und z der Welt, Tiefe inbegriffen.
        let jx = m[0].xyz * vec3f(0.5, -0.5, 1.0);
        let jz = m[2].xyz * vec3f(0.5, -0.5, 1.0);
        let je_tiefe = 1.0 / length(vec3f(m[0].z, m[1].z, m[2].z));
        let ort = vec3f(q.xy * vec2f(0.5, -0.5) + 0.5, q.z);

        // Ein Verdecker in 40 m Abstand wirft einen Halbschatten von 19 cm Halbmesser.
        let suche = max(max(3.0 * streuweg, 4.0 * texel), 0.2);
        var summe = 0.0;
        var treffer = 0.0;
        for (var k = 0; k < 8; k++) {
            let a = (f32(k) + z * 7.0) * 2.39996323;
            let o = vec2f(cos(a), sin(a)) * suche * (f32(k) + z) / 8.0;
            let c = ort + jx * o.x + jz * o.y;
            let d = textureLoad(licht_schatten, vec2u(clamp(c.xy, vec2f(0.0), vec2f(0.9999)) * 2048.0), i, 0) - c.z;
            if d > 0.0 { summe += d; treffer += 1.0; }
        }
        if treffer < 0.5 { return vec3f(1.0); }
        let halb = min(summe / treffer * je_tiefe * 0.004651, 0.5) + texel;

        var licht_an = vec3f(0.0);
        var gewicht = vec3f(0.0);
        for (var k = 0; k < 14; k++) {
            let x = (f32(k) + fract(z * 13.0)) / 14.0;
            let a = (f32(k) + z * 11.0) * 2.39996323;
            // Radius nach exp(-r / Streuweg) verteilt, der Winkel zur Scheibe versetzt.
            let r = -streuweg * log(1.0 - 0.95 * x);
            let b = a * 1.7 + 1.0;
            let t = halb * sqrt(fract(x * 5.0 + z));
            let o = vec2f(cos(a), sin(a)) * r + quer * cos(b) * t + entlang * sin(b) * t / flach;
            let c = ort + jx * o.x + jz * o.y;
            let g = exp(r / streuweg - r / weg);
            licht_an += g * textureSampleCompareLevel(licht_schatten, licht_vergleich, c.xy, i, c.z);
            gewicht += g;
        }
        return licht_an / gewicht;
    }
    return vec3f(1.0);
}

// --- Flammen und Laternen -------------------------------------------------------
//
// Durch den Baum geht man so, `zufall` ist je Bildpunkt und Bild ein anderer:
//
//     var i = 0u;
//     while i < lampen.zahl {
//         let l = lampen.liste[i];
//         if !lampe_reicht(l, ort, zufall) { i++; continue; }
//         i = l.weiter;
//         ... mit lampe_bei(l, ort) rechnen
//     }

// Schwaecher als ein Tausendstel des dunkelsten Graus, das ein nachtgewohntes Auge zeigt.
const LAMPE_UNSICHTBAR = 1e-7;

// Ob diese Gruppe von hier aus klein genug erscheint, um als ein Licht zu gelten. Die
// Schwelle streut, so gehen die Stufen in der Glaettung ineinander ueber. Eine Gruppe, von
// der nichts mehr zu sehen ist, braucht niemand aufzuteilen.
//
// Brennt ein ganzer Wald, traegt keine einzelne Gruppe mehr viel bei. Dann duerfen sie
// groesser sein, sonst zaehlte jeder Bildpunkt Dutzende.
fn lampe_reicht(l: Lampe, ort: vec3f, zufall: f32) -> bool {
    let viele = smoothstep(100.0, 1500.0, f32(lampen.zahl));
    return lampe_genuegt(l, ort, mix(0.22, 0.34, zufall) * (1.0 + 0.8 * viele));
}
// Dasselbe mit eigener Grenze fuer das Verhaeltnis von Groesse zu Abstand. Eine doppelte
// Grenze braucht rund ein Viertel der Lichter.
fn lampe_genuegt(l: Lampe, ort: vec3f, grenze: f32) -> bool {
    let weg = l.ort.xyz - ort;
    let d = length(weg);
    let nah = max(d - l.staerke.w, l.ort.w);
    return l.staerke.w <= grenze * d
        || max(l.staerke.r, max(l.staerke.g, l.staerke.b)) * licht.sonne.w < LAMPE_UNSICHTBAR * nah * nah;
}

struct Schein { hin: vec3f, menge: vec3f, winkel: f32 }

// Richtung zur Lampe, Beleuchtung senkrecht dazu mit Grundbelichtung und der halbe Winkel,
// unter dem sie erscheint (als Sinus). Im Inneren der Flamme waechst nichts mehr.
fn lampe_bei(l: Lampe, ort: vec3f) -> Schein {
    let weg = l.ort.xyz - ort;
    let d2 = max(dot(weg, weg), 1e-8);
    let d = sqrt(d2);
    // Die nahen Flammen einer Gruppe zaehlen mehr, als die fernen weniger zaehlen.
    let achse = vec3f(l.ax, l.ay, l.az);
    let laengs = dot(achse, weg) / d;
    let mehr = clamp(1.0 + 1.5 * (3.0 * laengs * laengs - dot(achse, achse)) / d2, 0.6, 1.8);
    return Schein(weg / d, l.staerke.rgb * (mehr * licht.sonne.w) / max(d2, l.ort.w * l.ort.w), min(l.ort.w / d, 1.0));
}

// Nahe Flammen verdecken einander. `deckt` ist die Summe der `winkel` im Quadrat, also wie
// oft sie den Blick hinaus fuellen. Zusammen geben sie nie mehr als pi mal ihre Leuchtdichte.
fn lampen_zusammen(deckt: f32) -> f32 { return select(1.0, (1.0 - exp(-deckt)) / deckt, deckt > 0.001); }

// Licht einer Kugel auf eine Flaeche. Am Rand sinkt sie allmaehlich unter den Horizont.
fn lampe_auf(nl: f32, winkel: f32) -> f32 {
    let t = clamp((nl + winkel) / max(2.0 * winkel, 1e-4), 0.0, 1.0);
    return select(winkel * t * t, max(nl, 0.0), nl >= winkel);
}

// Was Rauch, Gischt oder Nebel am Ort vom Feuer ins Auge streut, je 1 der Albedo. `blick`
// zeigt vom Auge zum Ort. Troepfchen streuen etwas nach vorn. Ohne Schatten.
fn lampen_streulicht(ort: vec3f, blick: vec3f, zufall: f32) -> vec3f {
    var summe = vec3f(0.0);
    var i = 0u;
    while i < lampen.zahl {
        let l = lampen.liste[i];
        if !lampe_reicht(l, ort, zufall) { i++; continue; }
        i = l.weiter;
        let q = lampe_bei(l, ort);
        let g = 0.4;
        summe += q.menge * (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * dot(blick, q.hin), 1.5));
    }
    return summe;
}
