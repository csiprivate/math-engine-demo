
// --- Wind ------------------------------------------------------------------
// Dieselbe Rechnung wie in wind.rs, eine Pruefung vergleicht beide.

// Wohin der Wind im Mittel weht, xz, Laenge 1.
const WIND_RICHTUNG = vec2f(0.4077605, 0.9130889);
const WIND_BOEEN = 0.14;
const WIND_KACHEL = 2048.0;
const WIND_RAUHEIT = 0.005;
// Wellenzahl in x und z je Kachel, Staerke, Phase.
const WIND_WIRBEL = array<vec4f, 20>(
    vec4f(2.0, 1.0, 0.3818, 0.0),
    vec4f(-3.0, 0.0, 0.432, 0.7549),
    vec4f(2.0, -2.0, 0.4219, 0.5098),
    vec4f(0.0, 4.0, 0.4802, 0.2646),
    vec4f(-3.0, -4.0, 0.5135, 0.0195),
    vec4f(7.0, 1.0, 0.5508, 0.7744),
    vec4f(-7.0, 5.0, 0.5611, 0.5293),
    vec4f(2.0, -10.0, 0.5628, 0.2841),
    vec4f(7.0, 12.0, 0.5503, 0.039),
    vec4f(-16.0, -5.0, 0.5346, 0.7939),
    vec4f(20.0, -9.0, 0.5055, 0.5488),
    vec4f(-11.0, 26.0, 0.474, 0.3037),
    vec4f(-12.0, -33.0, 0.4456, 0.0585),
    vec4f(40.0, 21.0, 0.4131, 0.8134),
    vec4f(-55.0, 15.0, 0.3841, 0.5683),
    vec4f(39.0, -61.0, 0.3558, 0.3232),
    vec4f(16.0, 90.0, 0.3298, 0.078),
    vec4f(-92.0, -71.0, 0.3048, 0.8329),
    vec4f(148.0, -12.0, 0.2811, 0.5878),
    vec4f(-128.0, 138.0, 0.2599, 0.3427),
);

// Anteil des Winds in 10 m Hoehe, der `hoehe` m ueber dem Boden weht.
fn wind_profil(hoehe: f32) -> f32 {
    return log(1.0 + max(hoehe, 0.0) / WIND_RAUHEIT) / log(1.0 + 10.0 / WIND_RAUHEIT);
}

// Streuung der Boeen, im Sturm mehr.
fn wind_boeen(tempo: f32) -> f32 { return WIND_BOEEN + 0.05 * smoothstep(10.0, 30.0, tempo); }

// Schwaechung durch Salzdunst und Gischt je km, wie `salzdunst` in wind.rs.
fn salzdunst(tempo: f32) -> f32 {
    let sturm = 1.0 + 0.01 * max(tempo - 35.0, 0.0);
    return max(0.004 * (exp(0.16 * min(tempo, 35.0) + 1.45) - exp(2.25)) * sturm * sturm, 0.0);
}

// Wind in m/s. `wind` ist mittlerer Wind und Weg, wie `bild.wind`.
fn wind_feld(wind: vec4f, xz: vec2f, hoehe: f32) -> vec2f {
    let q = (xz - wind.zw) / WIND_KACHEL;
    var boe = vec2f(0.0);
    for (var i = 0u; i < 20u; i++) {
        let w = WIND_WIRBEL[i];
        boe += vec2f(-w.y, w.x) * (w.z * inverseSqrt(dot(w.xy, w.xy)) * cos(2.0 * PI * fract(dot(w.xy, q) + w.w)));
    }
    let tempo = length(wind.xy);
    return (wind.xy + boe * (wind_boeen(tempo) * tempo)) * wind_profil(hoehe);
}

// Wind zum Zeitpunkt des Bilds, `hoehe` ueber dem Boden.
fn wind_bei(xz: vec2f, hoehe: f32) -> vec2f { return wind_feld(bild.wind, xz, hoehe); }
