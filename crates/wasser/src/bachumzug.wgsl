// Das gerechnete Bachstueck zieht um. Was bleibt, wandert mit. Wo es schon einmal war, geht es
// weiter wie verlassen, sonst mit Spiegel und Stroemung der Landkarte. Setzt gemeinsam und felder voraus.
//
// `felder` kennt waehrenddessen noch die alte Lage, darum gelten hier nur Abfragen, die das
// gerechnete Stueck nicht kennen.

@group(2) @binding(0) var stand: texture_2d<f32>;
@group(2) @binding(1) var schaum: texture_2d<f32>;
@group(2) @binding(2) var stand_neu: texture_storage_2d<rgba32float, write>;
@group(2) @binding(3) var schaum_neu: texture_storage_2d<rgba16float, write>;
@group(2) @binding(4) var grund: texture_storage_2d<r32float, write>;
@group(2) @binding(5) var sand: texture_storage_2d<r32float, write>;
// Siehe bachnaht.wgsl
@group(2) @binding(6) var naht: texture_2d<f32>;
// `ecke` in m, `weg` in Zellen von der alten zur neuen Ecke, je 16 Bit. `zufluss` ist der Faktor
// zum gewoehnlichen.
struct Direkt { ecke: vec2f, weg: i32, zufluss: f32 }
var<immediate> direkt: Direkt;

const ZELLE = 0.064;
const N = 512;

// Spiegel der Landkarte ueber dem Land beim heutigen Zufluss
fn lage_heute(xz: vec2f) -> f32 { return kartenlage_bei(xz, direkt.zufluss); }

// Um so viel steht das Wasser auf neuem Land hoeher als auf der Landkarte, damit es an der Naht
// anschliesst: das Mittel der Stellen dort, die naechsten zaehlen am meisten. x gegen die
// Landkarte, y gegen den Bachstand, beides 0 ohne Naht. `sonst` sind deren Spiegel hier.
fn anschluss(p: vec2i, weg: vec2i, sonst: vec2f) -> vec2f {
    var s = vec4f(0.0);
    var strom = vec4f(0.0);
    for (var quer = 0; quer < 2; quer++) {
        if weg[quer] == 0 || abs(weg[quer]) >= N { continue; }
        // Zellen bis zur Naht. Negativ neben der anderen Naht, fuer den Abstand gleich.
        let tief = f32(select(-weg[quer] - p[quer], p[quer] - (N - 1 - weg[quer]), weg[quer] > 0));
        for (var j = 0; j < N; j++) {
            let m = textureLoad(naht, vec2i(j, quer), 0);
            if m.y == 0.0 { continue; }
            let d = vec2f(f32(j - p[1 - quer]), tief);
            let nah = 1.0 / (64.0 + dot(d, d));
            s += nah * nah * m;
            strom += nah * nah * textureLoad(naht, vec2i(j, quer + 2), 0);
        }
    }
    if s.y <= 0.0 { return vec2f(0.0); }
    strom /= s.y;
    s /= s.y;
    // Tiefer als sonst steht es, wenn weniger kommt, und das gilt bachauf wie bachab.
    // Hoeher laeuft der Spiegel mit seinem wirklichen Gefaelle weiter, bis er den gewoehnlichen
    // trifft: ein Teich waagrecht, ein Hochwasser gleich steil wie der Bach. Das Gefaelle folgt
    // nach Manning aus Tempo und Tiefe, am Spiegel selbst ginge es zwischen Bloecken unter.
    let tempo = strom.x / max(strom.y, 1e-3);
    let steil = min(tempo * tempo * pow(strom.w / strom.z, 4.0 / 3.0), 1.0);
    let hoeher = vec2f(1.0, 1.0 - steil) * abs(sonst - (s.w - s.xz));
    return select(s.xz, max(s.xz - hoeher, vec2f(0.0)), s.xz > vec2f(0.0));
}

fn weltzelle(p: vec2i) -> vec2i { return vec2i(round(direkt.ecke / ZELLE)) + p; }

@compute @workgroup_size(8, 8) fn umziehen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let xz = direkt.ecke + (vec2f(p) + 0.5) * ZELLE;
    let karte = lage_heute(xz);
    let bett = land_hoehe(xz);
    // Weitab vom Ufer sagt die Landkarte nichts ueber den Spiegel.
    let kennt = karte > -0.9 * UFERHOCH;
    let weg = vec2i(extractBits(direkt.weg, 0u, 16u), extractBits(direkt.weg, 16u, 16u));
    let q = p + weg;
    if all(q >= vec2i(0)) && all(q < vec2i(N)) {
        textureStore(stand_neu, p, textureLoad(stand, q, 0));
        textureStore(schaum_neu, p, textureLoad(schaum, q, 0));
    } else {
        var lage = karte;
        let sonst = hochwasserlage(xz, direkt.zufluss);
        if sonst > -0.9 * UFERHOCH {
            let ring = ringlage_wasser(xz).x;
            let mehr = anschluss(p, weg, bett + vec2f(ring, sonst));
            let stelle = bachstelle(xz);
            let eben = select(1.0 - smoothstep(0.002, 0.02, stelle.steil), 1.0, stelle.da <= 0.0);
            if any(mehr != vec2f(0.0)) { lage = mix(sonst + mehr.y, ring + mehr.x, eben); }
        }
        let tief = max(lage, 0.0);
        // Hoeher heisst nicht mehr Wasser, es fliesst nur langsamer.
        let strom = kartenstrom_bei(xz, max(karte, 0.0), direkt.zufluss) * min(max(karte, 0.0) / max(tief, 0.01), 1.5);
        let z = weltzelle(p);
        let platz = z & vec2i(1023);
        let alt = textureLoad(feld_bachgemerkt, platz, 0);
        let war_da = alt.w == bachgebiet(z);
        var neu = vec4f(tief, strom.xy, bett);
        if war_da {
            let mit = textureLoad(feld_bachgemerkt_bett, platz, 0).xy;
            neu = vec4f(alt.xyz, mit.x);
            // Seither regnet es mehr oder weniger. Der Spiegel folgt der Landkarte, die Menge
            // dem Zufluss.
            if alt.x > 0.0 && abs(mit.y - direkt.zufluss) > 0.02 * direkt.zufluss {
                neu.x = max(alt.x + hochwasserlage(xz, direkt.zufluss) - hochwasserlage(xz, mit.y), 0.0);
                let mehr = direkt.zufluss / max(mit.y, 0.01) * alt.x / max(neu.x, 0.01);
                neu = vec4f(neu.x, alt.yz * min(mehr, 3.0), mit.x);
            }
        }
        textureStore(stand_neu, p, neu);
        let weiss = 0.5 * smoothstep(0.03, 0.2, strom.z);
        let spiegel = select(vec2f(-1000.0, 40.0), vec2f(bett + lage, select(1.0, 0.0, lage > 0.0)), kennt);
        textureStore(schaum_neu, p, vec4f(weiss, strom.z, spiegel));
    }
}

// Bett der Landkarte, wie das Bild sie zeigt. Wo der Bereich liegt, gilt danach dessen Boden.
@compute @workgroup_size(8, 8) fn bett_legen(@builtin(global_invocation_id) i: vec3u) {
    let xz = direkt.ecke + (vec2f(i.xy) + 0.5) * 0.5 * ZELLE;
    textureStore(grund, i.xy, vec4f(land_hoehe(xz), 0.0, 0.0, 0.0));
    textureStore(sand, i.xy, vec4f(0.0));
}
