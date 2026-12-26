// Der Boden gehoert dem wandernden Bereich. Wo er ueber dem Bachstueck liegt, sieht der
// Loeser jede Rinne und jeden Damm sofort. Anderswo bleibt der zuletzt gesehene Stand, ein
// Damm haelt also auch, wenn der Spieler weggeht.

@group(0) @binding(0) var feld_grund: texture_2d<f32>;
@group(0) @binding(1) var feld_sand: texture_2d<f32>;
@group(0) @binding(2) var grund: texture_storage_2d<r32float, write>;
@group(0) @binding(3) var sand: texture_storage_2d<r32float, write>;
struct Direkt { ecke: vec2i, erste: vec2i }
// Ecke des Bereichs in Umzugsschritten und erste Bodenzelle des Stuecks in der Welt.
var<immediate> direkt: Direkt;

const N = 2048;

@compute @workgroup_size(8, 8) fn boden_holen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let welt = direkt.erste + p;
    let im = welt - (direkt.ecke - MITTIG) * (N / 16);
    if any(im < vec2i(0)) || any(im >= vec2i(N)) { return; }
    let platz = welt & vec2i(N - 1);
    textureStore(grund, p, textureLoad(feld_grund, platz, 0));
    textureStore(sand, p, textureLoad(feld_sand, platz, 0));
}
