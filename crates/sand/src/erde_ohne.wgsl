// Gebiete ganz aus Sand. Nur wo jemand bis auf den Fels grub, liegt etwas anderes da.
// Setzt aussehen.wgsl und stoffe voraus.

@group(2) @binding(18) var<uniform> gestein: Stoffwerte;

// Ob dieser Shader den Fels am Grund zeichnet oder den Rest, siehe `bild_aushub`.
override AUSHUB: bool = true;
fn am_wasser() -> bool { return true; }
fn am_meer() -> bool { return true; }
fn sandart_bei(xz: vec2f) -> vec2f { return vec2f(0.0); }
fn sand_obenauf(f: StoffFlaeche, ort: vec3f, n: vec3f, breit: f32, punkt: f32, korn: f32, nass: f32, ganz: f32, frei: f32) -> Obenauf { return Obenauf(f, vec2f(0.0), 1.0); }
fn ueber_fels(ort: vec3f) -> f32 { return ort.y - textureSampleLevel(feld_grund, feld_ring, feld_uv(ort.xz), 0.0).x; }
fn zug_bei(ort: vec3f, dx: vec2f, dy: vec2f) -> u32 { return 0u; }
fn umgegraben_bei(ort: vec3f) -> bool { return im_gebiet(ort.xz) && ueber_fels(ort) < 0.03; }

fn boden_bild(ort: vec3f, dx: vec2f, dy: vec2f, lage: Lage) -> BildAus {
    let sand = sand_bild(ort, dx, dy, lage);
    if !AUSHUB || lage.an > 0.5 { return sand; }
    let g = makro(ort.xz).g;
    let n = normale_aus(g);
    let rechts = vec3f(dx.x, dot(g, dx), dx.y);
    let unten = vec3f(dy.x, dot(g, dy), dy.y);
    let breit = max(length(rechts), length(unten));
    let punkt = max(sqrt(breit * min(length(rechts), length(unten))), 0.25 * breit);
    stoff_flach = breit / punkt;
    // Am Grund ist der Fels immer nass.
    let o = StoffOrt(ort, n, punkt, 0.37, 0.6, 0.75, vec3f(0.0, -1.0, 0.0));
    let f = stoff_fertig(stoff_muster(gestein, o));
    // In den Vertiefungen haelt sich der letzte Sand, die Kuppen liegen zuerst frei.
    let form = stoff_lagen(ort + 87.0, vec3f(0.16), 4, punkt);
    let da = stoff_deckung(form, mix(-0.55, 0.60, smoothstep(0.002, 0.030, ueber_fels(ort))), 0.03);
    let fels = BildAus(vec4f(f.farbe, sand.farbe.w), okta_packen(erd_normale(ort, rechts, unten, n, f.hoehe)),
        vec4f(f.rauheit, sand.stoff.yzw), sand.bewegung);
    return BildAus(mix(sand.farbe, fels.farbe, da), mix(sand.normale, fels.normale, da), mix(sand.stoff, fels.stoff, da), sand.bewegung);
}
