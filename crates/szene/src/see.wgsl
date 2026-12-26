// Die offene See ausserhalb des Gebiets, dieselben Wellen wie im Bild und am Rand des
// Loesers. Setzt seegang.wgsl und felder.wgsl voraus. Der Aufrufer bindet
// `seegang_wellen` und `lange_wellen`, beide legt `wasser` an.

struct LangeWellen { wellen: array<LangeWelle, LANGE>, hoehen: array<array<f32, LANGE>, 4>, stau: array<Stau, 4> }
// Takt der Duenung, dazu Platz und Ueberblendung der langen Wellen wie in loeser.wgsl.
// wind zeigt, wohin die See laeuft.
struct Seezeit { takt: u32, lange: u32, wind: vec2f }

// Spiegel in m, seine Neigung und die Stroemung an der Oberflaeche in m/s.
struct See { hoehe: f32, neigung: vec2f, tempo: vec2f }

// Stroemung einer Welle an der Oberflaeche je Meter Auslenkung in 1/s.
fn wellentempo(umlaeufe: u32, k: f32, tiefe: f32) -> f32 {
    let omega = 6.2831853 * f32(umlaeufe) * TAKTE / f32(UMLAUF);
    return omega / tanh(max(k * tiefe, 0.05));
}
const TAKTE = 240.0;

fn see_bei(xz: vec2f, tiefe: f32, zeit: Seezeit) -> See {
    let d = duenung(xz, zeit.takt, 0.0);
    var s = See(d.hoehe, d.neigung, d.tempo);
    let l = langstand(zeit.lange);
    if !l.da { return s; }
    var energie = 0.0;
    var hoehe = 0.0;
    var neigung = vec2f(0.0);
    var tempo = vec2f(0.0);
    for (var i = 0u; i < LANGE; i++) {
        let a = mix(lange_wellen.hoehen[l.alt][i], lange_wellen.hoehen[l.neu][i], l.t);
        if a <= 0.0 { continue; }
        let w = lange_wellen.wellen[i];
        let kb = length(w.k);
        let lauf = f32((w.umlaeufe * zeit.takt) % UMLAUF) / f32(UMLAUF);
        let p = dot(w.k, xz) + 6.2831853 * (w.phase - lauf);
        let c = a * cos(p);
        energie += a * a;
        hoehe += c;
        neigung -= w.k * (a * sin(p));
        tempo += w.k / kb * (c * wellentempo(w.umlaeufe, kb, tiefe));
    }
    var schutz = 1.0;
    if hat_blatt() { schutz = ufer_schutz_bei(xz, zeit.wind / max(length(zeit.wind), 1e-3)); }
    // Im Sturm steht das Wasser hoeher, wie am Rand des Loesers und im Bild.
    let kennzeichnend = 4.0 * sqrt(0.5 * energie) * schutz;
    let stand = stau_mischen(lange_wellen.stau[l.alt], lange_wellen.stau[l.neu], l.t);
    let stau = stau_hoehe(stand, tiefengrenze(kennzeichnend, tiefe), tiefe);
    let da = schutz * tiefengrenze(kennzeichnend, tiefe + stau);
    s.hoehe += hoehe * da + stau;
    s.neigung += neigung * da;
    s.tempo += tempo * da;
    return s;
}

// Wasser an einem Ort ausserhalb des Gebiets: Tiefe, Fluss je Meter Breite. `see` gilt
// ringsum einen Koerper, `mitte` ist sein Ort.
fn wasser_draussen(xz: vec2f, grund: f32, mitte: vec2f, see: See) -> vec4f {
    let v = vertreter(xz);
    var w = vec4f(0.0);
    // Neben einer Insel rechnet niemand das Feld fuer draussen. Wer dort in der Bucht treibt,
    // waehrend der Bereich anderswo liegt, schwimmt auf der offenen See.
    let offen = select(v.see, 1.0, hat_blatt());
    if offen < 1.0 {
        w = textureSampleLevel(feld_wasser_fern, feld_filter, feld_uv(v.xz), 0.0);
        w.y *= v.seite;
    }
    let tief = max(see.hoehe + dot(see.neigung, xz - mitte) - grund, 0.0);
    // Bach und Lagune. Auf See kostet das nichts, tiefer liegt keine Muendung.
    if im_bach(xz) {
        let bach = textureSampleLevel(feld_bach, feld_filter, bach_uv(xz), 0.0);
        return vec4f(bach.xyz, 0.0);
    }
    if grund > -1.5 && hat_blatt() {
        let suess = land_wasser(xz);
        if suess > tief { return vec4f(suess, land_strom(xz, suess) * suess, 0.0); }
    }
    return mix(vec4f(w.xyz, 0.0), vec4f(tief, see.tempo * tief, 0.0), offen);
}
