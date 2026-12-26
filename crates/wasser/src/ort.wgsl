// Wasserflaeche an jedem Ort der Welt, Gruppe 3.
//
// Im Gebiet gilt der Loeser, ausserhalb ein zweiter ohne Steine, siehe
// `vertreter`. Zur See hin gehen beide in dieselbe Duenung ueber, die ihren Rand
// treibt.

struct Netz {
    mitte: vec2f,
    winkel: f32,
    schritt: f32,
    sektoren: u32,
    takt: u32,
    ringe: u32,
    // Rauheit der kleinsten Wellen gegenueber der Vorgabe des Winds.
    rauh: f32,
    // Kennzeichnende Hoehe der langen Wellen in m, Staerke des Seewinds in m/s und
    // wohin er weht.
    see: vec4f,
    stau: Stau,
}

// Wassertiefe der offenen See in m. Die Karte der Ferne endet nach 512 m, der Grund
// faellt dahinter gleichmaessig weiter.
fn seetiefe(xz: vec2f) -> f32 {
    let t = -boden_hoehe(xz);
    if hat_blatt() { return t; }
    return max(t, step(480.0, -xz.y) * (2.1 - 0.012 * xz.y));
}
// Was von den langen Wellen hier ankommt: x an Schutz durch das Land vorbei, y so viel
// davon traegt die Tiefe. Der Rest davon ist gebrochen.
fn lange_da(xz: vec2f) -> f32 {
    let t = lange_teile(xz);
    return t.x * t.y;
}
fn lange_teile(xz: vec2f) -> vec2f {
    if netz.see.x <= 0.0 { return vec2f(0.0, 1.0); }
    // Hinter der Insel und in ihren Buchten kommt weniger an.
    var schutz = 1.0;
    if hat_blatt() { schutz = ufer_schutz_bei(xz, netz.see.zw); }
    let t = seetiefe(xz);
    let ruhig = tiefengrenze(netz.see.x * schutz, t);
    if netz.stau.grenze <= 0.0 { return vec2f(schutz, ruhig); }
    // Steht das Wasser hoeher, brechen sie spaeter.
    return vec2f(schutz, tiefengrenze(netz.see.x * schutz, t + stau_hoehe(netz.stau, ruhig, t)));
}
// So viel hoeher steht die offene See hier im Sturm. Am Rand rechnet der Loeser dasselbe.
fn stau_bei(xz: vec2f) -> f32 {
    if netz.stau.grenze <= 0.0 { return 0.0; }
    let t = seetiefe(xz);
    return stau_hoehe(netz.stau, tiefengrenze(netz.see.x, t), t);
}

@group(3) @binding(0) var<uniform> netz: Netz;
@group(3) @binding(1) var<storage, read> netz_ringe: array<f32>;
@group(3) @binding(3) var<storage, read> seegang_wellen: array<Welle, 40>;
@group(3) @binding(4) var flaeche: texture_2d<f32>;
@group(3) @binding(5) var gefaelle: texture_2d<f32>;
@group(3) @binding(6) var wellen_hoehe: texture_2d_array<f32>;
@group(3) @binding(7) var wellen_neigung: texture_2d_array<f32>;
@group(3) @binding(8) var wellen_filter: sampler;

// Kubische Glaettung aus vier gefilterten Zugriffen.
fn weich_lesen(t: texture_2d<f32>, xz: vec2f) -> vec4f {
    let n = vec2f(textureDimensions(t));
    let p = meer_uv(xz) * n - 0.5;
    let i = floor(p);
    let f = p - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let g0 = w0 + w1;
    let a = (i - 0.5 + w1 / g0) / n;
    let b = (i + 1.5 + w3 / (1.0 - g0)) / n;
    return mix(
        mix(textureSampleLevel(t, licht_filter, b, 0.0),
            textureSampleLevel(t, licht_filter, vec2f(a.x, b.y), 0.0), g0.x),
        mix(textureSampleLevel(t, licht_filter, vec2f(b.x, a.y), 0.0),
            textureSampleLevel(t, licht_filter, a, 0.0), g0.x), g0.y);
}

@group(3) @binding(12) var brecher_fronten: texture_2d<f32>;
@group(3) @binding(19) var flaeche_fern: texture_2d<f32>;
@group(3) @binding(20) var gefaelle_fern: texture_2d<f32>;
@group(3) @binding(2) var fronten_fern: texture_2d<f32>;
@group(3) @binding(21) var muster_fern: texture_2d<f32>;

fn flaeche_bei(v: Vertreter) -> vec4f {
    if v.fern <= 0.0 { return weich_lesen(flaeche, v.xz); }
    let fern = weich_lesen(flaeche_fern, v.xz);
    if v.fern >= 1.0 { return fern; }
    return mix(weich_lesen(flaeche, v.xz), fern, v.fern);
}
fn gefaelle_bei(v: Vertreter) -> vec4f {
    if v.fern <= 0.0 { return weich_lesen(gefaelle, v.xz); }
    let fern = weich_lesen(gefaelle_fern, v.xz);
    if v.fern >= 1.0 { return fern; }
    return mix(weich_lesen(gefaelle, v.xz), fern, v.fern);
}
// Ort und Flaeche fuers Bild. `rest` ist der Anteil, den man noch sieht.
//
// Neben dem Gebiet einer Insel gilt die offene See, und die endet an der
// Ruhewasserlinie. Ein Film, der hoeher am Strand liegt, tauchte beim Uebergang auf
// einer geraden Linie unter den Sand. Er bleibt liegen und wird durchsichtig.
struct Bildflaeche { v: Vertreter, f: vec4f, rest: f32 }
fn bildflaeche(xz: vec2f) -> Bildflaeche {
    var b = Bildflaeche(vertreter(xz), vec4f(0.0), 1.0);
    // Am Rand des Bereichs stuende sonst eine Kante, es zaehlt das gerechnete Meer.
    if hat_blatt() && b.v.see > 0.0 && all(abs(xz - meermitte()) < vec2f(0.5 * GEBIET - 2.0 * BODEN_ZELLE)) {
        let strand = smoothstep(-0.15, 0.0, boden_hoehe(xz));
        b.rest = 1.0 - strand * b.v.see;
        b.v.see *= 1.0 - strand;
    }
    b.f = flaeche_bei(b.v);
    return b;
}

fn schaum_an(v: Vertreter) -> vec4f {
    let uv = meer_uv(v.xz);
    if v.fern <= 0.0 { return textureSampleLevel(feld_schaum, licht_filter, uv, 0.0); }
    return mix(textureSampleLevel(feld_schaum, licht_filter, uv, 0.0),
        textureSampleLevel(feld_schaum_fern, licht_filter, uv, 0.0), v.fern);
}

// Welche der beiden Frontenlisten `front_lesen` liefert.
var<private> fronten_von_fern: bool = false;
fn front_mitte() -> f32 { return meermitte().x; }
fn front_lesen(spalte: i32, zeile: i32) -> vec4f {
    let p = vec2i(spalte, zeile);
    if fronten_von_fern { return textureLoad(fronten_fern, p, 0); }
    return textureLoad(brecher_fronten, p, 0);
}
