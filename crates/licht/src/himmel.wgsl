// Rechnet die Tabellen des Himmels. Jede hat einen eigenen Einsprung und liest
// die frueheren ueber tabellen.wgsl.

// --- Durchlass bis zum Rand der Luft -------------------------------------

@group(3) @binding(1) var aus_durchlass: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8) fn durchlass_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let l = durchlass_lage((vec2f(i.xy) + 0.5) / vec2f(256.0, 64.0));
    let weg = luft_weg(l.x, l.y);
    var tau = vec3f(0.0);
    var salz = 0.0;
    var vorher = 0.0;
    for (var k = 1; k <= 64; k++) {
        let x = f32(k) / 64.0;
        let t = weg * x * x;
        let st = luft_stoffe(max(luft_hoehe(l.x, l.y, 0.5 * (t + vorher)), 0.0));
        tau += st.verlust * (t - vorher);
        salz += eigen.gischt.w * st.dunst.g * (t - vorher);
        vorher = t;
    }
    textureStore(aus_durchlass, i.xy, vec4f(exp(-tau), exp(-salz)));
}

// --- Mehrfachstreuung ------------------------------------------------------

@group(3) @binding(4) var aus_mehrfach: texture_storage_2d<rgba16float, write>;
const BODEN_RUECK = vec3f(0.15);

@compute @workgroup_size(8, 8) fn mehrfach_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let x = vec2f(i.xy) / 31.0;
    let mu = x.x * 2.0 - 1.0;
    let h0 = clamp(x.y * x.y * LUFT, 0.001, LUFT - 0.001);
    let sonne = vec3f(sqrt(max(1.0 - mu * mu, 0.0)), mu, 0.0);
    var zweite = vec3f(0.0);
    var anteil = vec3f(0.0);
    for (var k = 0; k < 64; k++) {
        // Gleichverteilte Richtungen auf der Kugel, 8 x 8 geschichtet.
        let c = 1.0 - (f32(k % 8) + 0.5) / 4.0;
        let a = (f32(k / 8) + 0.5) / 8.0 * 2.0 * PI;
        let r = vec3f(sqrt(1.0 - c * c) * cos(a), c, sqrt(1.0 - c * c) * sin(a));
        let b = (ERDE + h0) * r.y;
        let grund2 = b * b - h0 * (2.0 * ERDE + h0);
        let trifft = r.y < 0.0 && grund2 > 0.0;
        let weg = select(luft_weg(h0, r.y), -b - sqrt(max(grund2, 0.0)), trifft);
        var sicht = vec3f(1.0);
        var vorher = 0.0;
        for (var s = 1; s <= 40; s++) {
            // Der Dunst liegt in den untersten Kilometern, gleich lange Schritte
            // spraengen darueber hinweg.
            let y = f32(s) / 40.0;
            let bis = weg * mix(y * y, y, clamp(h0 * 0.05, 0.0, 1.0));
            let t = 0.5 * (vorher + bis);
            let strecke = bis - vorher;
            vorher = bis;
            let h = max(luft_hoehe(h0, r.y, t), 0.0);
            let ort_mu = ((ERDE + h0) * mu + t * dot(r, sonne)) / (ERDE + h);
            let st = luft_stoffe(h);
            let gerade = SALZ_GERADE * eigen.gischt.w * st.dunst;
            let verlust = st.verlust - gerade;
            let schritt = exp(-verlust * strecke);
            let streu = st.rayleigh + st.mie + st.dunst - gerade;
            let teil = (1.0 - schritt) / verlust * sicht;
            zweite += teil * streu * sonne_gestreut(h, ort_mu) / (4.0 * PI);
            anteil += teil * streu;
            sicht *= schritt;
        }
        if trifft {
            let n = normalize(vec3f(0.0, ERDE + h0, 0.0) + r * weg);
            let c_s = dot(n, sonne);
            zweite += sicht * sonne_gestreut(0.0, c_s) * max(c_s, 0.0) * BODEN_RUECK / PI;
        }
    }
    let psi = zweite / 64.0 / (1.0 - min(anteil / 64.0, vec3f(0.98)));
    textureStore(aus_mehrfach, i.xy, vec4f(psi, 1.0));
}

// --- Einfachstreuung entlang eines Strahls ----------------------------------

// Beides in Baendern, `licht` geht am Ende durch `nach_farbe`.
struct Strahlung { licht: vec3f, durch: vec3f }

// Dunst streut zum groessten Teil fast geradeaus. Dieser Anteil geht dem Strahl
// nicht verloren. Ohne ihn bliebe der Horizont bis zu 30 % zu dunkel und braun,
// abgeglichen mit examples/himmelsreferenz.rs.
const GERADEAUS = 0.38;

// Was am Ort `t` km weit auf dem Strahl r in Richtung Auge gestreut wird, je lx der Quelle.
fn streuung(s: Stoffe, h0: f32, h: f32, r: vec3f, t: f32, hin: vec3f) -> vec3f {
    let c = dot(r, hin);
    let mu = ((ERDE + h0) * hin.y + t * c) / (ERDE + h);
    let sonne = sonne_hier(h, mu);
    let gestreut = sonne_gestreut(h, mu);
    // Was schon einmal geradeaus gestreut kam, ist verschmiert und bildet keine Spitze mehr.
    return gestreut * (s.rayleigh * phase_rayleigh(c) + s.mie * phase_mie(c, eigen.mie.w))
        + s.dunst * (sonne * phase_dunst(c) + (gestreut - sonne) * phase_mie(c, 0.42))
        + mehrfach(h, mu) * (s.rayleigh + s.mie + s.dunst * (1.0 - SALZ_GERADE * eigen.gischt.w));
}
// Leuchten der hohen Luft und ungezaehlte schwache Sterne in cd/m2, auch ohne Mond da.
const NACHTLEUCHTEN = vec3f(2.0e-4, 2.4e-4, 2.8e-4);

// Beitrag eines Abschnitts von t0 bis t1 in cd/m2, abgeschwaecht um `durch`.
fn abschnitt(st: ptr<function, Strahlung>, h0: f32, r: vec3f, t0: f32, t1: f32) {
    let t = 0.5 * (t0 + t1);
    let h = max(luft_hoehe(h0, r.y, t), 0.0);
    let s = luft_stoffe(h);
    let verlust = s.verlust - GERADEAUS * (s.mie + s.dunst) - (SALZ_GERADE - GERADEAUS) * eigen.gischt.w * s.dunst;
    let schritt = exp(-verlust * (t1 - t0));
    var quelle = streuung(s, h0, h, r, t, bild.sonne_dt.xyz) * eigen.sonne.rgb;
    // In der Daemmerung scheint der Mond schon, waehrend die Sonne den Himmel noch faerbt.
    if eigen.neben.w > 0.0 { quelle += streuung(s, h0, h, r, t, eigen.neben.xyz) * eigen.neben.w; }
    (*st).licht += (*st).durch * quelle * (1.0 - schritt) / verlust;
    (*st).durch *= schritt;
}

fn himmel_messen(r: vec3f) -> vec3f {
    if eigen.lauf.y > 0.0 { return vec3f(himmel_vorgabe(r)); }
    var st = Strahlung(vec3f(0.0), vec3f(1.0));
    let h0 = auge_hoehe();
    let weg = luft_weg(h0, r.y);
    var vorher = 0.0;
    for (var k = 1; k <= 32; k++) {
        let x = f32(k) / 32.0;
        let t = weg * x * x;
        abschnitt(&st, h0, r, vorher, t);
        vorher = t;
    }
    // Flach laeuft der Blick laenger durch die leuchtende Schicht in 95 km Hoehe. Was die
    // Luft davon wegstreut, kommt zum grossen Teil aus anderen Richtungen wieder herein.
    let flach = ERDE / (ERDE + 95.0);
    let laenger = 1.0 / sqrt(1.0 - flach * flach * (1.0 - r.y * r.y));
    let klar = nach_farbe(st.durch);
    return nach_farbe(st.licht) + NACHTLEUCHTEN * (laenger * klar + 0.7 * (1.0 - klar));
}

// --- Obere Haelfte ohne Wolken ----------------------------------------------

@group(3) @binding(4) var aus_himmel: texture_storage_2d<rgba16float, write>;
@group(3) @binding(8) var aus_ansicht: texture_storage_2d<rgba16float, write>;

fn oben_richtung(uv: vec2f) -> vec3f {
    let hoehe = uv.y * uv.y * PI * 0.5;
    let a = (uv.x - 0.5) * 2.0 * PI;
    return vec3f(sin(a) * cos(hoehe), sin(hoehe), -cos(a) * cos(hoehe));
}
@compute @workgroup_size(8, 8) fn oben_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let uv = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(aus_himmel));
    textureStore(aus_himmel, i.xy, vec4f(himmel_messen(oben_richtung(uv)) * eigen.sonne.w, 1.0));
}

// --- Licht auf ebenem Boden -------------------------------------------------

@group(3) @binding(7) var<storage, read_write> aus_boden: array<vec4f, 2>;

var<workgroup> teil_boden: array<vec3f, 64>;

@compute @workgroup_size(64) fn boden_rechnen(@builtin(local_invocation_index) i: u32) {
    var summe = vec3f(0.0);
    for (var k = i; k < 256u; k += 64u) {
        // Kosinusverteilt, damit jede Probe gleich viel zaehlt.
        let s = sqrt((f32(k / 16u) + 0.5) / 16.0);
        let a = (f32(k % 16u) + 0.5) / 16.0 * 2.0 * PI;
        summe += oben_mit_wolken(vec3f(s * cos(a), sqrt(1.0 - s * s), s * sin(a)), 0.1).licht;
    }
    teil_boden[i] = summe;
    workgroupBarrier();
    if i != 0u { return; }
    for (var k = 1u; k < 64u; k++) { summe += teil_boden[k]; }
    let sonne = bild.sonne_dt.xyz;
    aus_boden[0] = vec4f(summe / 256.0 * PI, 0.0);
    aus_boden[1] = vec4f(nach_farbe(sonne_hier(auge_hoehe(), sonne.y)) * eigen.sonne.rgb * eigen.sonne.w * max(sonne.y, 0.0), 0.0);
}

// --- Gemeinsame Himmelsansicht ----------------------------------------------

@group(3) @binding(7) var<storage, read> t_boden: array<vec4f, 2>;

const SAND_RUECK = vec3f(0.40, 0.33, 0.24);

@compute @workgroup_size(8, 8) fn himmel_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let uv = (vec2f(i.xy) + 0.5) / vec2f(textureDimensions(aus_ansicht));
    let r = himmel_richtung(uv);
    // Der gleich helle Pruefhimmel hat auch unten kein Land.
    if eigen.lauf.y > 0.0 && eigen.ozon.w <= 0.0 {
        textureStore(aus_ansicht, i.xy, vec4f(vec3f(eigen.lauf.y * eigen.sonne.w), 1.0));
        return;
    }
    if r.y >= 0.0 {
        textureStore(aus_ansicht, i.xy, vec4f(oben_mit_wolken(r, 0.012).licht, 1.0));
        return;
    }
    // Unter dem Horizont liegt im Mittel Meer auf der einen und Sand auf der
    // anderen Seite. Wellen kippen die Meeresflaeche, daher nie ganz spiegelnd.
    let alles = t_boden[0].rgb + t_boden[1].rgb;
    let steil = -r.y;
    let spiegel = 0.02 + 0.98 * pow(1.0 - clamp(steil + 0.06, 0.0, 1.0), 5.0);
    let meer = oben_mit_wolken(normalize(vec3f(r.x, steil + 0.03, r.z)), 0.03).licht * spiegel
        + alles * vec3f(0.012, 0.028, 0.034) / PI * (1.0 - spiegel);
    let land = alles * SAND_RUECK / PI;
    let boden = mix(meer, land, smoothstep(-0.15, 0.25, r.z / max(length(r.xz), 1e-3)) * smoothstep(0.0, 0.06, steil));
    textureStore(aus_ansicht, i.xy, vec4f(boden, 1.0));
}

// --- Kugelfunktionen --------------------------------------------------------

@group(3) @binding(1) var t_himmel: texture_2d<f32>;
@group(3) @binding(2) var<storage, read_write> aus_sh: array<vec4f, 9>;

const TEILE = 64u;
const PROBEN = 4608u;
var<workgroup> teil_sh: array<array<vec3f, 9>, TEILE>;
var<workgroup> teil_hof: array<vec3f, TEILE>;

@compute @workgroup_size(TEILE) fn sh_rechnen(@builtin(local_invocation_index) i: u32) {
    var s: array<vec3f, 9>;
    var hof = vec3f(0.0);
    for (var k = i; k < PROBEN; k += TEILE) {
        let y = 1.0 - (f32(k / 96u) + 0.5) / 24.0;
        let a = (f32(k % 96u) + 0.5) / 96.0 * 2.0 * PI;
        let w = sqrt(1.0 - y * y);
        let r = vec3f(w * cos(a), y, w * sin(a));
        let l = textureSampleLevel(t_himmel, t_filter, himmel_uv(r), 0.0).rgb;
        hof += l * hof_gewicht(r) * dot(r, bild.sonne_dt.xyz);
        s[0] += l * 0.282095;
        s[1] += l * 0.488603 * r.y;
        s[2] += l * 0.488603 * r.z;
        s[3] += l * 0.488603 * r.x;
        s[4] += l * 1.092548 * r.x * r.y;
        s[5] += l * 1.092548 * r.y * r.z;
        s[6] += l * 0.315392 * (3.0 * r.z * r.z - 1.0);
        s[7] += l * 1.092548 * r.x * r.z;
        s[8] += l * 0.546274 * (r.x * r.x - r.y * r.y);
    }
    teil_sh[i] = s;
    teil_hof[i] = hof;
    workgroupBarrier();
    if i >= 9u { return; }
    var summe = vec3f(0.0);
    hof = vec3f(0.0);
    for (var k = 0u; k < TEILE; k++) {
        summe += teil_sh[k][i];
        hof += teil_hof[k];
    }
    // Faltung mit dem Kosinus je Band und zurueck auf lx ohne Belichtung.
    var band = PI;
    if i > 0u { band = 2.0 * PI / 3.0; }
    if i > 3u { band = PI / 4.0; }
    // In w der ersten drei Werte steht der Lichthof, senkrecht zur Sonne in lx.
    let teil = 4.0 * PI / f32(PROBEN) / eigen.sonne.w;
    var wert = summe * band * teil;
    // Was die Gischt der Sonne nimmt, kommt zum Teil von ueberall wieder.
    if i == 0u { wert += eigen.gischt.rgb / 0.282095; }
    aus_sh[i] = vec4f(wert, select(0.0, hof[i % 3u] * teil, i < 3u));
}

// --- Umgebungswuerfel -------------------------------------------------------

struct Seite { nr: f32, rauheit: f32, frei0: f32, frei1: f32 }
@group(3) @binding(2) var<uniform> seite: Seite;

fn wuerfel_richtung(nr: u32, uv: vec2f) -> vec3f {
    let p = uv * 2.0 - 1.0;
    switch nr {
        case 0u: { return normalize(vec3f(1.0, -p.y, -p.x)); }
        case 1u: { return normalize(vec3f(-1.0, -p.y, p.x)); }
        case 2u: { return normalize(vec3f(p.x, 1.0, p.y)); }
        case 3u: { return normalize(vec3f(p.x, -1.0, -p.y)); }
        case 4u: { return normalize(vec3f(p.x, -p.y, 1.0)); }
        default: { return normalize(vec3f(-p.x, -p.y, -1.0)); }
    }
}
@compute @workgroup_size(8, 8) fn wuerfel_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let n_px = vec2f(textureDimensions(aus_himmel));
    if any(vec2f(i.xy) >= n_px) { return; }
    let n = wuerfel_richtung(u32(seite.nr), (vec2f(i.xy) + 0.5) / n_px);
    if seite.rauheit <= 0.0 {
        textureStore(aus_himmel, i.xy, vec4f(textureSampleLevel(t_himmel, t_filter, himmel_uv(n), 0.0).rgb, 1.0));
        return;
    }
    let hilf = select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let t = normalize(cross(hilf, n));
    let b = cross(n, t);
    let a = seite.rauheit * seite.rauheit;
    var summe = vec4f(0.0);
    for (var k = 0u; k < 96u; k++) {
        let x = vec2f((f32(k) + 0.5) / 96.0, f32(reverseBits(k)) * 2.3283064e-10);
        let c = sqrt((1.0 - x.x) / (1.0 + (a * a - 1.0) * x.x));
        let s = sqrt(1.0 - c * c);
        let h = (t * cos(2.0 * PI * x.y) + b * sin(2.0 * PI * x.y)) * s + n * c;
        let l = 2.0 * dot(n, h) * h - n;
        let nl = dot(n, l);
        if nl > 0.0 {
            summe += vec4f(textureSampleLevel(t_himmel, t_filter, himmel_uv(l), 0.0).rgb, 1.0) * nl;
        }
    }
    textureStore(aus_himmel, i.xy, vec4f(summe.rgb / summe.w, 1.0));
}

// --- Dunst zwischen Auge und Gegenstand -------------------------------------

@group(3) @binding(4) var aus_fern: texture_storage_3d<rgba16float, write>;

@compute @workgroup_size(8, 8) fn fern_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let mass = textureDimensions(aus_fern);
    let r = himmel_richtung((vec2f(i.xy) + 0.5) / vec2f(mass.xy));
    var st = Strahlung(vec3f(0.0), vec3f(1.0));
    let h0 = auge_hoehe();
    var vorher = 0.0;
    for (var k = 0u; k < mass.z; k++) {
        let x = (f32(k) + 0.5) / f32(mass.z);
        let t = FERN_WEITE * x * x;
        var licht = vec3f(0.0);
        if eigen.lauf.y > 0.0 {
            // Unter vorgegebenem Himmel streut der Dunst, was knapp ueber dem Horizont
            // steht. So laufen Meer und Himmel in der Ferne zusammen.
            let durch = dunst_durchlass(h0, luft_hoehe(h0, r.y, t), t);
            licht = himmel_vorgabe(vec3f(r.x, 0.0, r.z)) * (1.0 - durch);
        } else {
            abschnitt(&st, h0, r, vorher, t);
            licht = nach_farbe(st.licht);
        }
        textureStore(aus_fern, vec3u(i.xy, k), vec4f(licht * eigen.sonne.w, 1.0));
        vorher = t;
    }
}

// --- Glanz der Umgebung -------------------------------------------------------

@group(3) @binding(1) var aus_glanz: texture_storage_2d<rg16float, write>;

// Vorgerechneter Anteil der GGX-Spiegelung: F0 * r + g.
@compute @workgroup_size(8, 8) fn glanz_backen(@builtin(global_invocation_id) i: vec3u) {
    let x = vec2f(i.xy) / 63.0;
    let nv = max(x.x, 0.002);
    let rauheit = max(x.y, 0.02);
    let a = rauheit * rauheit;
    let v = vec3f(sqrt(1.0 - nv * nv), nv, 0.0);
    var summe = vec2f(0.0);
    for (var k = 0u; k < 512u; k++) {
        let e = vec2f((f32(k) + 0.5) / 512.0, f32(reverseBits(k)) * 2.3283064e-10);
        let c = sqrt((1.0 - e.x) / (1.0 + (a * a - 1.0) * e.x));
        let s = sqrt(1.0 - c * c);
        let h = vec3f(s * cos(2.0 * PI * e.y), c, s * sin(2.0 * PI * e.y));
        let vh = max(dot(v, h), 1e-4);
        let nl = 2.0 * vh * h.y - v.y;
        if nl <= 0.0 { continue; }
        let g = 4.0 * ggx_sicht(nv, nl, rauheit) * nl * vh / max(h.y, 1e-4);
        let f = pow(1.0 - vh, 5.0);
        summe += vec2f(1.0 - f, f) * g;
    }
    textureStore(aus_glanz, i.xy, vec4f(summe / 512.0, 0.0, 0.0));
}
