// Fuehrt mit, wo schon einmal gegraben wurde und wie viel Humus in der Erde steckt.
// Setzt gemeinsam.wgsl und zone.wgsl voraus.
//
// Je grober Zelle zaehlt die tiefste Grabung unter der unberuehrten Oberflaeche. Was
// darueber liegt, ist geschuettet und hat keine Schichten mehr. Graebt jemand eine
// zugeschuettete Grube wieder auf, kommt darum erst unter dem alten Grund wieder
// gewachsener Boden.

struct Direkt { nr: u32, saat: u32, ecke: vec2i, bereich: vec2i }
var<immediate> direkt: Direkt;

@group(0) @binding(0) var f_flaeche: texture_2d<f32>;
@group(0) @binding(1) var f_erde: texture_2d<f32>;
@group(0) @binding(2) var f_filter: sampler;
@group(0) @binding(3) var<storage, read> ruhe: array<f32>;
// Gepackt wie in `misch_packen`.
@group(0) @binding(4) var<storage, read_write> misch: array<u32>;
// `Zustand` aus nah_bindung.wgsl.
@group(0) @binding(5) var<storage, read> zustand: array<vec4f, 10>;

const N = 2048;
const G = 80;
const ORT = 1u;
const AUSHUB = 9u;
// `neben.x` ist das letzte Werkzeug, auch nachdem es weg ist.
const NEBEN = 4u;
const GRABEN = 1u;
const SCHUETTEN = 2u;
const FUSS = 4u;
// Flacher zaehlt es im reinen Sand nicht, so tief sinken Fuesse und Rippeln ein. In m.
const SAND_AB = 0.05;

@compute @workgroup_size(8, 8) fn umgraben(@builtin(global_invocation_id) i: vec3u) {
    // Das Nahfeld liegt immer ganz im Bereich, aber es kann ueber das Ende des Felds reichen.
    let c = (direkt.ecke + vec2i(i.xy)) & vec2i(N - 1);
    if any(i.xy >= vec2u(u32(G))) { return; }
    let xz = ort_im_bereich(vec2u(c), 2048u, direkt.bereich);
    let erde = textureSampleLevel(f_erde, f_filter, feld_uv(xz), 0.0);
    let k = u32(c.y * N + c.x);
    let alt = misch_lesen(misch[k]);
    let h = textureLoad(f_flaeche, c, 0).x;
    if erde.x <= 0.0 {
        // Sand hat keine Schichten, hier zaehlt nur, wie tief eine Wurzel freilag.
        let frei = ruhe[k] - h;
        if frei > max(alt.tief, SAND_AB) { misch[k] = misch_packen(Misch(frei, 0.0, 0.0, false)); }
        return;
    }
    // Verdichten und Runden senken die Flaeche um Mikrometer, das ist kein Graben.
    let tief = max(alt.tief, ruhe[k] - h - 0.0005);
    let dick = max(h - ruhe[k] + tief, 0.0);
    let art = bitcast<u32>(zustand[0].y);
    let nahe = distance(xz, zustand[ORT].xz) < 2.2 * zustand[ORT].w;
    var quelle = erde.y * exp(-tief / humus_dick(erde.y));
    if nahe && (art == GRABEN || art == SCHUETTEN) { quelle = zustand[AUSHUB].w; }
    // Was seit der letzten Runde dazukam, mischt sich nach seiner Menge ein.
    let humus = mix(alt.humus, quelle, clamp((dick - alt.dick) / max(dick, 0.001), 0.0, 1.0));
    // Neben einem Tritt setzt sich die Erde noch ein wenig, auch das ist kein Graben.
    let getreten = tief < 0.12 && ((nahe && u32(zustand[NEBEN].x) == FUSS) || tief < alt.tief + 0.002);
    misch[k] = misch_packen(Misch(tief, humus, dick, alt.gestochen || (tief > alt.tief && !getreten)));
}
