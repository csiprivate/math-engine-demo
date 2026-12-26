// Wie viel hoeher das gerechnete Wasser an der Naht zum Neuland steht als auf der Landkarte.
// Neues Land beginnt so viel hoeher, sonst entstuende an der Naht eine Stufe, und die liefe als
// Welle durchs ganze Stueck. Setzt gemeinsam und felder voraus.
//
// Zeile 0 fuer die Naht quer zu x, Zeile 1 quer zu z, je Zelle entlang der Naht x Summe und
// y Zahl der Stellen, z Summe gegen den Bachstand, der dem Loeser folgt. Der trifft im Gefaelle
// besser, eben wie eine Lagune ist nur die Landkarte. w Summe der wirklichen Spiegel.
// Zeile 2 und 3 ebenso: x Summe der Tempi, z der Tiefen, y und w dasselbe nach der Landkarte.
// Daraus folgt, wie steil der Spiegel wirklich liegt.

@group(2) @binding(0) var stand: texture_2d<f32>;
@group(2) @binding(1) var naht_neu: texture_storage_2d<rgba32float, write>;
// Wie in bachumzug.wgsl
struct Direkt { ecke: vec2f, weg: i32, zufluss: f32 }
var<immediate> direkt: Direkt;

const ZELLE = 0.064;
const N = 512;
// Der Rand selbst haelt seinen Spiegel fest und sagt nichts, gemessen wird dahinter.
const AB = 8;
const BIS = 40;

@compute @workgroup_size(8, 2) fn naht_messen(@builtin(global_invocation_id) i: vec3u) {
    let weg = vec2i(extractBits(direkt.weg, 0u, 16u), extractBits(direkt.weg, 16u, 16u));
    let quer = i32(i.y);
    var summe = vec4f(0.0);
    var strom = vec4f(0.0);
    if weg[quer] != 0 && all(abs(weg) < vec2i(N)) {
        for (var k = AB; k < BIS; k++) {
            var q = vec2i(0);
            q[quer] = select(k, N - 1 - k, weg[quer] > 0);
            let p1 = i32(i.x);
            q[1 - quer] = p1 + weg[1 - quer];
            if any(q < vec2i(0)) || any(q >= vec2i(N)) { continue; }
            let c = textureLoad(stand, q, 0);
            if c.x < 0.02 { continue; }
            let xz = direkt.ecke + (vec2f(q - weg) + 0.5) * ZELLE;
            let land = land_hoehe(xz);
            let lage = hochwasserlage(xz, direkt.zufluss);
            let roh = ringlage_wasser(xz).x;
            // Auf Bloecken und neben dem Bett laesst sich nichts vergleichen.
            if min(lage, roh) < 0.02 || abs(c.w - land) > 0.05 { continue; }
            let steht = c.x + c.w - land;
            summe += vec4f(steht - roh, 1.0, steht - lage, c.x + c.w);
            let sonst = length(kartenstrom_bei(xz, lage, direkt.zufluss).xy);
            strom += vec4f(length(c.yz), sonst, c.x, lage);
        }
    }
    textureStore(naht_neu, i.xy, summe);
    textureStore(naht_neu, i.xy + vec2u(0u, 2u), strom);
}
