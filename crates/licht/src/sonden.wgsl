// Sondenfeld ueber dem Gebiet: Strahlen durch das Relief aus Sand und Steinen.

// --- Relief -------------------------------------------------------------------

@group(3) @binding(1) var aus_relief: texture_storage_2d<r32float, write>;
@group(3) @binding(2) var ein_relief: texture_2d<f32>;

@compute @workgroup_size(8, 8) fn relief_rechnen(@builtin(global_invocation_id) i: vec3u) {
    var h = -1000.0;
    for (var k = 0u; k < 4u; k++) {
        let p = i.xy * 2u + vec2u(k & 1u, k >> 1u);
        h = max(h, max(textureLoad(feld_grund, p, 0).r + textureLoad(feld_sand, p, 0).r,
            textureLoad(feld_hindernis, p, 0).r));
    }
    textureStore(aus_relief, i.xy, vec4f(h));
}
@compute @workgroup_size(8, 8) fn relief_verkleinern(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy * 2u;
    let h = max(max(textureLoad(ein_relief, p, 0).r, textureLoad(ein_relief, p + vec2u(1, 0), 0).r),
        max(textureLoad(ein_relief, p + vec2u(0, 1), 0).r, textureLoad(ein_relief, p + vec2u(1, 1), 0).r));
    textureStore(aus_relief, i.xy, vec4f(h));
}
@compute @workgroup_size(8, 8) fn basis_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let xz = feld_ort(i.xy, SONDEN.x);
    var h = 0.0;
    for (var k = 0; k < 9; k++) {
        h += boden_hoehe(xz + vec2f(f32(k % 3 - 1), f32(k / 3 - 1)) * 0.4) / 9.0;
    }
    textureStore(aus_relief, i.xy, vec4f(h));
}

// --- Strahlen -------------------------------------------------------------------

// stand: Gelaende im Umkreis beim letzten Mal, Laeufe seit seiner letzten Aenderung, Weltzelle.
// zaehlt: Wie stark sie im Bild mitzaehlt, 0 bis 1, siehe `sonden_ablegen`.
struct Sonde { farben: array<vec4f, 3>, stand: vec4f, zaehlt: vec4f }
@group(3) @binding(8) var<storage, read_write> speicher: array<Sonde>;
// Welche Sonden dieses Bild rechnet, siehe `Sonden::laufen`.
struct Faellig { ecke: vec2i, frei: vec2i, nummern: array<u32> }
@group(3) @binding(9) var<storage, read> faellig: Faellig;

const STRAHLEN = 64u;

var<workgroup> teil: array<array<vec4f, 3>, STRAHLEN>;

@compute @workgroup_size(STRAHLEN) fn sonden_rechnen(@builtin(workgroup_id) g: vec3u,
        @builtin(local_invocation_index) i: u32) {
    let schritt = u32(eigen.lauf.x);
    let nr = faellig.nummern[g.x];
    let platz = vec3u(nr % SONDEN.x, (nr / SONDEN.x) % SONDEN.y, nr / (SONDEN.x * SONDEN.y));
    let xz = feld_ort(platz.xy, SONDEN.x);
    var ort = vec3f(xz.x, textureLoad(s_basis, platz.xy, 0).r + sonden_hoehe(f32(platz.z)), xz.y);
    // Steckt die Sonde in einem Stein, steht sie obenauf.
    ort.y = max(ort.y, textureSampleLevel(t_relief, feld_ring, feld_uv(xz), 1.0).r + 0.12);

    let dreh = zufall3(vec3i(vec3u(nr, schritt, 77u)));
    let c = 1.0 - 2.0 * fract((f32(i) + 0.5) / f32(STRAHLEN) + dreh.x / f32(STRAHLEN));
    let a = f32(i) * 2.39996323 + dreh.y * 2.0 * PI;
    let s = sqrt(max(1.0 - c * c, 0.0));
    let r = vec3f(s * cos(a), c, s * sin(a));
    let weg = relief_strahl(ort, r);
    var mehr = vec3f(0.0);
    // Unter Baeumen fehlt nur der Himmel, den sie uebrig lassen. Sonst zoege der Boden dort
    // Licht ab, das nie ankam.
    let dach = kronenlicht_bei(ort);
    let krone = kronen_strahl(dach, r);
    let himmel = himmel_strahl(r) * (1.0 - hof_gewicht(r)) * krone;
    // Was naeher als die Reichweite der Bitmaske ueber dem Boden steht, verdeckt den
    // Himmel schon dort. Beide zusammen naehmen dem Schatten sein Blau doppelt.
    if weg >= 0.0 {
        // Auf dem Weg vom Boden herauf steht das Unterholz. Es laesst so viel durch, wie der
        // Boden weniger Himmel sieht als die Sonde.
        let ziel = ort + r * weg;
        let unterholz = min(kronenlicht_bei(ziel).w / max(dach.w, 1e-3), 1.0);
        mehr = (treffer_licht(ziel) * unterholz - himmel) * select(1.0, smoothstep(0.8, 2.0, weg), r.y > 0.0);
    } else {
        let k = klippe_licht(ort, r);
        mehr = (k.rgb * krone - himmel) * k.a;
    }
    // Vier Werte je Farbe geben den Kosinus nur grob wieder: Eine Klippe knapp ueber
    // dem Horizont naehme ebenem Boden dreimal so viel Himmel wie wirklich. Das
    // Gewicht nach oben ist deshalb so gewaehlt, dass waagrechte Flaechen genau
    // stimmen, senkrechte bleiben unveraendert. Ungenau werden nur Unterseiten.
    let auf = 2.0 * max(r.y, 0.0) - 0.5;
    let y = vec4f(0.282095, 0.488603 * vec3f(auf, r.z, r.x)) * 4.0 * PI / f32(STRAHLEN);
    teil[i] = array<vec4f, 3>(y * mehr.r, y * mehr.g, y * mehr.b);
    workgroupBarrier();
    if i != 0u { return; }
    var summe = teil[0];
    for (var k = 1u; k < STRAHLEN; k++) {
        for (var f = 0; f < 3; f++) { summe[f] += teil[k][f]; }
    }
    let alt = speicher[nr];
    // Verschwindet ein Stein in der Naehe, gilt das gesammelte Licht nicht mehr.
    var umkreis = 0.0;
    for (var k = 0u; k < 9u; k++) {
        let q = feld_uv(xz + (vec2f(f32(k % 3u), f32(k / 3u)) - 1.0) * 0.9);
        umkreis += textureSampleLevel(t_relief, feld_ring, q, 3.0).r / 9.0;
    }
    var laeufe = min(alt.stand.y + 1.0, 100.0);
    // Nach einem Umzug steht auf dem Platz eine Sonde eines anderen Orts.
    let zelle = vec2f(feld_zelle(platz.xy, SONDEN.x, bild.bereich.xy));
    if schritt == 0u || abs(umkreis - alt.stand.x) > 0.02 || any(alt.stand.zw != zelle) { laeufe = 0.0; }
    // Verstellt jemand die Sonne, folgt das Licht rasch und rauscht dafuer kurz.
    let anteil = max(1.0 / (laeufe + 1.0), mix(0.08, 0.4, eigen.passat.y));
    for (var f = 0; f < 3; f++) {
        // Gespeichert wird mal Belichtung, die sich zwischen den Bildern aendern darf.
        speicher[nr].farben[f] = mix(alt.farben[f] / eigen.ende.x, summe[f], anteil);
    }
    // Eine Sonde an einem neuen Ort beginnt unsichtbar.
    if any(alt.stand.zw != zelle) { speicher[nr].zaehlt = vec4f(0.0); }
    speicher[nr].stand = vec4f(umkreis, laeufe, zelle);
}

// --- Ablage in Texturen fuer das Mischen der Hardware -----------------------------

@group(3) @binding(1) var aus_rot: texture_storage_3d<rgba16float, write>;
@group(3) @binding(2) var aus_gruen: texture_storage_3d<rgba16float, write>;
@group(3) @binding(3) var aus_blau: texture_storage_3d<rgba16float, write>;
@group(3) @binding(4) var<storage, read_write> fertig: array<Sonde>;
@group(3) @binding(5) var<storage, read> lage: Faellig;

// So schnell kommt eine Sonde nach einem Umzug ins Bild, je s.
const KOMMT = 1.0;
// So schnell geht sie. Ein Umzug steht 0,53 s vorher fest, bis dahin muss sie weg sein.
const GEHT = 2.5;

// Zum Rand hin zaehlen die Sonden immer weniger, dahinter gilt der offene Himmel. Beim Umzug
// springt der Rand um 4 m. Das Gewicht folgt ihm darum allmaehlich, und zwar dem Rand, der nach
// dem angekuendigten Umzug gelten wird.
@compute @workgroup_size(8, 8, 4) fn sonden_ablegen(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.x + SONDEN.x * (i.y + SONDEN.y * i.z);
    let s = fertig[nr].farben;
    let ziel = smoothstep(1.0, 4.0, bis_rand(feld_ort(i.xy, SONDEN.x), lage.ecke));
    let dt = bild.sonne_dt.w;
    var w = clamp(ziel, fertig[nr].zaehlt.x - GEHT * dt, fertig[nr].zaehlt.x + KOMMT * dt);
    if eigen.lauf.x < 0.5 { w = ziel; }
    fertig[nr].zaehlt.x = w;
    textureStore(aus_rot, i, s[0] * w);
    textureStore(aus_gruen, i, s[1] * w);
    textureStore(aus_blau, i, s[2] * w);
}

// --- Gesehene Grundfarben -----------------------------------------------------------

@group(3) @binding(8) var p_farbe: texture_2d<f32>;
@group(3) @binding(9) var p_tiefe: texture_depth_2d;
@group(3) @binding(10) var aus_farbe: texture_storage_2d<rgba8unorm, write>;

// Jeder sechzehnte Bildpunkt legt seine Farbe von oben gesehen ab, als Wurzel,
// weil acht Bit sonst im Dunkeln Stufen haetten. Sonden und Spiegelbilder
// ausserhalb des Bilds lesen sie.
@compute @workgroup_size(8, 8) fn farben_merken(@builtin(global_invocation_id) i: vec3u) {
    let nr = u32(bild.versatz_nr_schnitt.z);
    let p = i.xy * 4u + vec2u(nr & 3u, (nr >> 2u) & 3u);
    if any(vec2f(p) >= bild.aufloesung.xy) { return; }
    let t = textureLoad(p_tiefe, p, 0);
    if t <= 0.0 { return; }
    let uv = (vec2f(p) + 0.5) * bild.aufloesung.zw;
    let ort = welt_aus_tiefe(uv, t);
    if !im_gebiet(ort.xz) { return; }
    // Was unter einem Ueberhang liegt, trifft kein Strahl des Reliefs.
    if ort.y < textureSampleLevel(t_relief, feld_ring, feld_uv(ort.xz), 1.0).r - 0.25 { return; }
    var farbe = vec3f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2f(f32(k & 1), f32(k >> 1)) * 6.0 - 3.0;
        farbe += textureSampleLevel(p_farbe, licht_filter, uv + o * bild.aufloesung.zw, 0.0).rgb * 0.25;
    }
    textureStore(aus_farbe, feld_platz(ort.xz, textureDimensions(aus_farbe).x), vec4f(sqrt(farbe), 1.0));
}
