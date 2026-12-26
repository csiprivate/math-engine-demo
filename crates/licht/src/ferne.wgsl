// Fernes Licht an einem Ort: offener Himmel aus den Kugelfunktionen, dazu die
// Abweichung durch Steine, Boden und Schatten aus dem Sondenfeld. Die Sonden
// tragen nur diese Abweichung, freies Gelaende bleibt deshalb rauschfrei.
// Belegt vier Bindungen der eigenen Gruppe, FERNE_0 bis FERNE_3. Die Nummern setzt
// `Sonden::wgsl` ein.

@group(3) @binding(FERNE_0) var s_rot: texture_3d<f32>;
@group(3) @binding(FERNE_1) var s_gruen: texture_3d<f32>;
@group(3) @binding(FERNE_2) var s_blau: texture_3d<f32>;
@group(3) @binding(FERNE_3) var s_basis: texture_2d<f32>;

const SONDEN = vec3u(64u, 64u, 4u);

// Hoehe der Schicht k ueber dem Boden, nach oben weiter gestaffelt.
fn sonden_hoehe(k: f32) -> f32 { return 0.15 + 0.35 * k + 0.25 * k * k; }

// Lichthof senkrecht zur Sonne in lx mal Belichtung.
fn hof_licht() -> vec3f {
    let s = licht.himmel_sh;
    return max(vec3f(s[0].w, s[1].w, s[2].w), vec3f(0.0)) * licht.sonne.w;
}
// Der Hof ist breit, er streift auch leicht abgewandte Flaechen.
fn hof_einstrahlung(n: vec3f) -> vec3f {
    let c = dot(n, bild.sonne_dt.xyz);
    let rand = c + 0.3;
    return hof_licht() * select(max(c, 0.0), rand * rand / 1.2, abs(c) < 0.3);
}
// Was die Kugelfunktionen fuer den Hof enthalten.
fn hof_in_kugelfunktionen(n: vec3f) -> vec3f {
    let c = dot(n, bild.sonne_dt.xyz);
    return hof_licht() * (0.25 + 0.48 * c + 0.27 * (1.5 * c * c - 0.5));
}

// Fernes Licht ohne den Lichthof der Sonne.
fn ferne_einstrahlung(p: vec3f, n: vec3f) -> vec3f {
    let k = kronenlicht_bei(p);
    return ferne_unter(k, kronen_laub_menge(k) * wolken_sonne(p), p, n);
}
// Dasselbe, wenn Kronenlicht und Licht durchs Laub am Ort schon bekannt sind. Beides kostet
// zusammen neun Zugriffe. `laub` ist `kronen_laub_menge` unter den Wolken.
fn ferne_unter(k: vec4f, laub: vec3f, p: vec3f, n: vec3f) -> vec3f {
    return ferne_ohne_laub(p, n, kronen_himmel(k, n)) + laub * (0.6 + 0.4 * n.y);
}
// `krone` ist der Anteil des Himmels, den Baeume uebrig lassen. Er gilt nur fuer den Himmel.
// Was Boden und Steine zurueckwerfen, kommt von unten und nicht durchs Dach: Unter dichten
// Kronen ist das Licht der Sonnenflecken das meiste, was Unterseiten und Staemme trifft.
fn ferne_ohne_laub(p: vec3f, n: vec3f, krone: vec3f) -> vec3f {
    let ganz = himmel_einstrahlung(n);
    let offen = max(ganz - hof_in_kugelfunktionen(n), ganz * 0.05) * krone;
    let rand = bis_rand(p.xz, bild.bereich.xy);
    // Zum Rand hin laufen die Sonden selbst aus, siehe `sonden_ablegen`. Erst dahinter liegt
    // die Naht.
    if rand <= 0.5 { return offen; }
    // Ein Stueck vor der Flaeche, sonst liest sie das Dunkel hinter sich.
    let q = p + n * 0.3;
    let uv = feld_uv(q.xz);
    let h = max(q.y - textureSampleLevel(s_basis, feld_ring, uv, 0.0).r - 0.15, 0.0);
    let k = clamp(2.0 * (sqrt(0.1225 + h) - 0.35), 0.0, f32(SONDEN.z) - 1.0);
    let uvw = vec3f(uv, (k + 0.5) / f32(SONDEN.z));
    let y = vec4f(0.282095 * PI, 0.488603 * 2.0 * PI / 3.0 * vec3f(n.y, n.z, n.x));
    let mehr = vec3f(dot(textureSampleLevel(s_rot, feld_ring, uvw, 0.0), y),
        dot(textureSampleLevel(s_gruen, feld_ring, uvw, 0.0), y),
        dot(textureSampleLevel(s_blau, feld_ring, uvw, 0.0), y));
    // Hoch ueber dem Boden verliert sich der Einfluss des Gelaendes.
    let nahe = 1.0 - smoothstep(3.3, 9.0, h);
    return max(offen + mehr * nahe, offen * 0.02);
}
