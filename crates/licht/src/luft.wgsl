// Lufthuelle nach dem Verfahren von Hillaire 2020. Laengen in km, Streuung je km.
// Gruppe 3, Bindung 0 gehoert in allen Shadern dieses Pakets den eigenen Werten.

struct Eigen {
    rayleigh: vec4f,   // Streuung, Skalenhoehe
    mie: vec4f,        // Streuung, Ausloeschung, Skalenhoehe, Vorwaertsanteil g
    dunst: vec4f,      // ebenso, fuer den Dunst ueber dem Meer
    ozon: vec4f,       // Absorption, w 1: der vorgegebene Himmel ist bedeckt statt gleich hell
    sonne: vec4f,      // Sonne oder Mond, je nachdem, wer fuehrt: lx ausserhalb der Luft, w Belichtung
    wolken: vec4f,     // Menge, Versatz in km, Hoehe in km
    lauf: vec4f,       // Bilder seit dem Schnitt, Pruefhimmel in cd/m2, Bildnummer, Bilddauer
    ende: vec4f,       // Belichtung alt / neu, feste Restbelichtung oder 0, Schaerfe, Schein
    passat: vec4f,     // x 1: Haufenwolken als Koerper, das Rundbild zeigt die ganze Halbkugel,
                       // y 1: Sonne oder Wolken werden gerade verstellt, Licht folgt rasch
                       // z Schmerz des Spielers von 0 bis 1, siehe abschluss.wgsl
                       // w 1: im vorigen Bild brannte etwas, sein Feuerschein gilt noch
    kamera: vec4f,     // Kennlinie der Kamera ab 0,5, im Bild nach dem Wechsel 2 oder -2, Objektiv und Korn 0 oder 1, Anteil oertlicher
                       // Belichtung, Vielfaches von Weiss fuer die hellsten 5 %
    gischt: vec4f,     // Streulicht der Gischt in lx, w Anteil des Meersalzes am Dunst
    neben: vec4f,      // Richtung der Sonne, solange der Mond fuehrt, w: lx ausserhalb der Luft, sonst 0
    sterne: array<vec4f, 3>, // Achsen des Sternhimmels in der Szene
    pruefen: vec4f,    // Pruefschalter, 1 laesst weg: kurzer Schattenstrahl, Schattenkarten, Verwerfen des
                       // Verlaufs bei Schattenwechsel. w 1: Maske fragt wie frueher die gemalte Normale
}
@group(3) @binding(0) var<uniform> eigen: Eigen;

const ERDE = 6360.0;
// Die Lufthuelle rechnet einfarbig bei 610, 545 und 450 nm, erst das Ergebnis geht
// ueber `nach_farbe` nach sRGB. Herleitung und Pruefung stehen in luft.rs.
// Feiner Dunst schwaecht Blau staerker als Rot, Angstroem-Exponent 1,2.
const DUNST_FARBE = vec3f(0.883, 1.011, 1.272);
// Salzkoerner sind groesser als die Wellenlaenge und schwaechen alle Farben gleich.
fn dunst_farbe() -> vec3f { return mix(DUNST_FARBE, vec3f(1.0), eigen.gischt.w); }
const BAND_NACH_SRGB = mat3x3f(
    1.6138, -0.0884, -0.0179,
    -0.6845, 1.1197, -0.0729,
    0.0707, -0.0312, 1.0908);
// Tiefe Sonne liegt ausserhalb von sRGB, der negative Anteil faellt weg.
fn nach_farbe(band: vec3f) -> vec3f { return max(BAND_NACH_SRGB * band, vec3f(0.0)); }
const LUFT = 100.0;
const KANTE2 = LUFT * (2.0 * ERDE + LUFT);

struct Stoffe { rayleigh: vec3f, mie: f32, dunst: vec3f, verlust: vec3f }

fn luft_stoffe(h: f32) -> Stoffe {
    let r = eigen.rayleigh.rgb * exp(-h / eigen.rayleigh.w);
    let m = exp(-h / eigen.mie.z);
    let d = exp(-h / eigen.dunst.z);
    let o = eigen.ozon.rgb * max(0.0, 1.0 - abs(h - 25.0) / 15.0);
    return Stoffe(r, eigen.mie.x * m, eigen.dunst.x * d * dunst_farbe(),
        r + eigen.mie.y * m + eigen.dunst.y * d * dunst_farbe() + o);
}
// Hoehe nach dem Weg t. Umgeformt, weil der Erdradius sonst die Meter verschluckt.
fn luft_hoehe(h0: f32, mu: f32, t: f32) -> f32 {
    let q = h0 * (2.0 * ERDE + h0) + t * t + 2.0 * (ERDE + h0) * t * mu;
    return q / (sqrt(max(ERDE * ERDE + q, 0.0)) + ERDE);
}
fn luft_weg(h0: f32, mu: f32) -> f32 {
    let b = (ERDE + h0) * mu;
    let c = KANTE2 - h0 * (2.0 * ERDE + h0);
    let w = sqrt(max(b * b + c, 0.0));
    // Fuer steile Blicke loescht sich die uebliche Form aus.
    return select(w - b, c / (w + b), b > 0.0);
}
// Vorgegebener Himmel in cd/m2, ueberall gleich oder dicht bedeckt nach CIE.
fn himmel_vorgabe(r: vec3f) -> f32 {
    return eigen.lauf.y * mix(1.0, (1.0 + 2.0 * max(r.y, 0.0)) / 3.0, eigen.ozon.w);
}
fn phase_rayleigh(c: f32) -> f32 { return 3.0 / (16.0 * PI) * (1.0 + c * c); }
fn phase_mie(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    return 3.0 / (8.0 * PI) * (1.0 - g2) * (1.0 + c * c)
        / ((2.0 + g2) * pow(1.0 + g2 - 2.0 * g * c, 1.5));
}
// Seesalz streut in einer engen Spitze und daneben breit. Eine einzelne Keule
// machte den halben Abendhimmel weiss.
fn phase_dunst(c: f32) -> f32 {
    return mix(phase_mie(c, 0.42), phase_mie(c, eigen.dunst.w), 0.62);
}

// Anteil einer Richtung am Lichthof der Sonne. Er traegt viel vom Himmelslicht und
// verschwindet fast immer zusammen mit ihr hinter demselben Stein. Im Schatten
// gilt er deshalb nicht als offener Himmel, siehe `hof_einstrahlung`.
fn hof_gewicht(r: vec3f) -> f32 {
    if eigen.lauf.y > 0.0 { return 0.0; }
    return smoothstep(0.80, 0.965, dot(r, bild.sonne_dt.xyz));
}

fn durchlass_uv(h: f32, mu: f32) -> vec2f {
    let rho = sqrt(max(h * (2.0 * ERDE + h), 0.0));
    let kante = sqrt(KANTE2);
    let d = luft_weg(h, max(mu, -rho / (ERDE + h)));
    let kurz = LUFT - h;
    let u = clamp((d - kurz) / max(rho + kante - kurz, 1e-4), 0.0, 1.0);
    return vec2f((u * 255.0 + 0.5) / 256.0, (rho / kante * 63.0 + 0.5) / 64.0);
}
fn durchlass_lage(uv: vec2f) -> vec2f {
    let x = clamp((uv * vec2f(256.0, 64.0) - 0.5) / vec2f(255.0, 63.0), vec2f(0.0), vec2f(1.0));
    let kante = sqrt(KANTE2);
    let rho = x.y * kante;
    let h = rho * rho / (sqrt(ERDE * ERDE + rho * rho) + ERDE);
    let kurz = LUFT - h;
    let d = kurz + x.x * (rho + kante - kurz);
    let mu = select((KANTE2 - rho * rho - d * d) / (2.0 * (ERDE + h) * d), 1.0, d <= 1e-4);
    return vec2f(h, clamp(mu, -1.0, 1.0));
}
// Nach unten hin feiner, der Dunst ist nur 900 m hoch.
fn mehrfach_uv(h: f32, mu: f32) -> vec2f {
    return (vec2f(mu * 0.5 + 0.5, sqrt(clamp(h / LUFT, 0.0, 1.0))) * 31.0 + 0.5) / 32.0;
}
// Anteil der Sonnenscheibe ueber dem Rand der Erde.
fn sonne_ueber_rand(h: f32, mu: f32) -> f32 {
    let rand = -sqrt(max(h * (2.0 * ERDE + h), 0.0)) / (ERDE + h);
    return smoothstep(-0.0047, 0.0047, mu - rand);
}

// Durchlass je Farbkanal ueber einen kurzen, geraden Weg nahe am Boden.
fn dunst_durchlass(h1: f32, h2: f32, weg: f32) -> vec3f {
    let skalen = vec3f(eigen.rayleigh.w, eigen.mie.z, eigen.dunst.z);
    let a = exp(-vec3f(max(h1, 0.0)) / skalen);
    let b = exp(-vec3f(max(h2, 0.0)) / skalen);
    let mittel = (a + b) * 0.5;
    // Hier geht es um Farben in sRGB. Fuer kurze Wege gilt die Matrix auch fuer den
    // Verlust, die Zeilen haben die Summe 1.
    return exp(-weg * (BAND_NACH_SRGB * (eigen.rayleigh.rgb * mittel.x + eigen.dunst.y * dunst_farbe() * mittel.z)
        + eigen.mie.y * mittel.y));
}

const FERN_WEITE = 32.0;
fn fern_uvw(r: vec3f, km: f32) -> vec3f {
    return vec3f(himmel_uv(r), sqrt(clamp(km / FERN_WEITE, 0.0, 1.0)));
}

// Hohe Schleierwolken. Eine gekachelte Dichte, zweimal verschieden gross gelesen,
// damit sich die Kachel nicht verraet.
fn wolken_ort(r: vec3f) -> vec3f {
    let h = eigen.wolken.w;
    let b = ERDE * max(r.y, 0.0);
    let t = h * (2.0 * ERDE + h) / (sqrt(b * b + h * (2.0 * ERDE + h)) + b);
    return vec3f(r.xz * t + eigen.wolken.yz, t);
}
fn wolken_dichte(bild_t: texture_2d<f32>, s: sampler, r: vec3f, winkel: f32) -> f32 {
    return wolken_dichte_ab(bild_t, s, r, winkel, vec2f(0.0));
}
// Dasselbe von einem Ort xz in km aus.
fn wolken_dichte_ab(bild_t: texture_2d<f32>, s: sampler, r: vec3f, winkel: f32, ort: vec2f) -> f32 {
    if r.y <= 0.0 || eigen.wolken.x <= 0.0 { return 0.0; }
    let o = wolken_ort(r) + vec3f(ort, 0.0);
    let schraeg = min(o.z / eigen.wolken.w, 30.0);
    // Die Schraege staucht nur eine Richtung, das Mittel haelt Streifen lesbar.
    let stufe = log2(o.z * winkel * sqrt(schraeg) * 2048.0 / 46.0) - 0.6;
    let fein = textureSampleLevel(bild_t, s, o.xy / 46.0, max(stufe, 0.0)).r;
    let grob = textureSampleLevel(bild_t, s, vec2f(o.x * 0.8 - o.y * 0.6, o.x * 0.6 + o.y * 0.8) / 173.0 + 0.37,
        max(stufe - 1.9, 0.0)).r;
    let d = fein * smoothstep(0.02, 0.34, grob) * 0.9;
    return eigen.wolken.x * d * min(schraeg, 8.0);
}

// Vom Feuer beleuchtete Luft, ein Viertel aufgeloest aus lampen.wgsl. Ohne Feuer steht darin Altes.
fn feuer_in_der_luft(t: texture_2d<f32>, p: vec2u) -> vec3f {
    if lampen.zahl == 0u { return vec3f(0.0); }
    return textureSampleLevel(t, licht_filter, (vec2f(p) + 0.5) * bild.aufloesung.zw, 0.0).rgb;
}
