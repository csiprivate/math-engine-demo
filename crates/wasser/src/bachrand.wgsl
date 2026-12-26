// Was am Rand des gerechneten Bachstuecks gilt, in zwei Durchgaengen. Nach jedem Umzug und
// sobald sich der Zufluss aendert. Setzt gemeinsam und felder voraus.
//
// Der Rand soll nicht zu sehen sein. Darum haelt er im Gefaelle den Spiegel, der dort eben
// wirklich stand, und laesst genau den Abfluss des Bachs herein, gleich wo er ihn schneidet.

// Erst der Stand des Loesers, im zweiten Durchgang das Ergebnis des ersten
@group(2) @binding(0) var quelle: texture_2d<f32>;
// Je Zelle am Rand: x Zufluss, unter 0 Abfluss, in m/s beim gewoehnlichen Abfluss, y gehaltener
// Spiegel, w wie fest. z ueberall der Spiegel zu Beginn. Ohne Angabe -1000.
@group(2) @binding(1) var ziel: texture_storage_2d<rgba32float, write>;
// Im ersten Durchgang der Rand, wie er bisher galt, im zweiten der Stand des Loesers
@group(2) @binding(2) var dazu: texture_2d<f32>;
// `vorher` ist der Zufluss, fuer den der Rand bisher galt, 0 gleich nach einem Umzug.
struct Direkt { ecke: vec2f, vorher: f32, zufluss: f32 }
var<immediate> direkt: Direkt;

const ZELLE = 0.064;
const N = 512;
const RAND = 8;
// So viel fester als im ebenen Wasser. Der Loeser holt dort 0,2 je Sekunde nach.
const FEST = 30.0;
// Je Umzug naehert sich ebenes Wasser am Rand um hoechstens so viele m der Landkarte. Das ist
// im Bild nicht zu sehen und haelt den Bach ueber viele Umzuege auf seiner Hoehe.
const ZUG = 0.003;

// Naechste Kante: xy nach innen, z Abstand in Zellen
fn kante(p: vec2i) -> vec3i {
    let ab = vec4i(p, N - 1 - p);
    let nah = min(min(ab.x, ab.y), min(ab.z, ab.w));
    if ab.x == nah { return vec3i(1, 0, nah); }
    if ab.y == nah { return vec3i(0, 1, nah); }
    if ab.z == nah { return vec3i(-1, 0, nah); }
    return vec3i(0, -1, nah);
}
fn weltort(p: vec2i) -> vec2f { return direkt.ecke + (vec2f(p) + 0.5) * ZELLE; }

@compute @workgroup_size(8, 8) fn rand_legen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let xz = weltort(p);
    let lage = kartenlage_bei(xz, direkt.zufluss);
    var am = vec4f(0.0, -1000.0, -1000.0, 0.0);
    if lage > 0.0 {
        am.z = land_hoehe(xz) + lage;
        let k = kante(p);
        if k.z < RAND {
            let strom = kartenstrom_bei(xz, lage, direkt.zufluss);
            am.x = dot(strom.xy, vec2f(k.xy)) * lage / (f32(RAND) * ZELLE * max(direkt.zufluss, 0.01));
            am.y = am.z;
            let eben = 1.0 - smoothstep(0.002, 0.02, strom.z / max(length(strom.xy), 1e-4));
            // Herein kommt es nach Menge. Hielte dort auch der Spiegel fest, kaeme bei Regen ein
            // Viertel zu viel.
            let ruhig = select(1.0, 0.0, am.x > 0.0);
            am.w = eben * ruhig;
            // Es gilt der Spiegel von eben, nicht der der Landkarte: Der weicht um Zentimeter
            // ab, bei Hochwasser um mehr. Nur langsam zieht ihn die Karte zu sich.
            let c = textureLoad(quelle, p, 0);
            var steht = c.x + c.w;
            if direkt.vorher > 0.0 && direkt.vorher != direkt.zufluss {
                // Hier gilt der bisher gehaltene Spiegel und nicht das Wasser von eben: Das
                // hinkt nach, und im Flachen liefe ein Hochwasser nie wieder ab.
                let bisher = textureLoad(dazu, p, 0).y;
                if bisher > -900.0 { steht = bisher; }
                steht += lage - kartenlage_bei(xz, direkt.vorher);
            }
            am.y = steht + eben * clamp(am.z - steht, -ZUG, ZUG);
            // Im Gefaelle ist auf neues Land kein Verlass, dort gilt nur die Menge.
            let z = vec2i(round(direkt.ecke / ZELLE)) + p;
            let gerechnet = textureLoad(feld_bachgemerkt, z & vec2i(1023), 0).w == bachgebiet(z);
            // Hat sich der Zufluss geaendert, ist der neue Spiegel nur geschaetzt. Herein kommt es
            // dann allein nach Menge, sonst fuellte der Rand bis zur Schaetzung auf.
            let geschaetzt = direkt.vorher > 0.0 && direkt.vorher != direkt.zufluss;
            if (gerechnet || direkt.vorher > 0.0) && !(geschaetzt && am.x > 0.0) { am.w = mix(FEST, ruhig, eben); }
            else if geschaetzt { am.w = 0.0; }
        }
    }
    textureStore(ziel, p, am);
}

// So viel fliesst in dieser Zelle wirklich, im Verhaeltnis zur Landkarte: Tiefe hoch 5/3.
fn anteil(q: vec2i, spiegel: f32) -> f32 {
    let c = textureLoad(dazu, q, 0);
    if c.x < 0.005 { return 0.0; }
    return pow(min(c.x / max(spiegel - c.w, 0.01), 4.0), 1.6667);
}

// Die Landkarte trifft den Abfluss an einer einzelnen Stelle nur ungefaehr. Ohne Abgleich fuehrte
// der ganze Bach nach jedem Umzug etwas mehr oder weniger. Verteilt wird nach dem Wasser, das
// da ist: Aus einem trockenen Ufer laesst sich nichts abziehen.
@compute @workgroup_size(8, 8) fn rand_ausgleichen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    var am = textureLoad(quelle, p, 0);
    let k = kante(p);
    if k.z < RAND && am.x != 0.0 {
        let quer = k.yx;
        let hier = am.x * anteil(p, am.z);
        var summe = vec2f(am.x, hier);
        for (var seite = -1; seite <= 1; seite += 2) {
            for (var j = 1; j < N; j++) {
                let q = p + seite * j * quer;
                if any(q < vec2i(k.z)) || any(q >= vec2i(N - k.z)) { break; }
                let a = textureLoad(quelle, q, 0);
                if a.z < -900.0 { break; }
                summe += a.x * vec2f(1.0, anteil(q, a.z));
            }
        }
        let soll = bach_grundabfluss(weltort(p));
        let ist = abs(summe) * f32(RAND) * ZELLE * ZELLE;
        // Laeuft die Kante laengs durch den Bach oder schneidet sie nur sein Ufer, sagt die Summe
        // nichts.
        let trifft = ist.x / max(soll, 1e-6);
        let gilt = smoothstep(0.3, 0.6, trifft) * (1.0 - smoothstep(1.7, 3.0, trifft));
        if ist.y > 0.02 * soll { am.x = mix(am.x, hier * soll / ist.y, gilt); }
    }
    textureStore(ziel, p, am);
}
