// Was der Loeser im Bach als Naechstes rechnet: welche Kacheln zu 16 x 16 Zellen und in wie
// vielen Teilschritten.
//
// Gerechnet werden nasse Kacheln und ihre Nachbarn, der Rest ist trocken und bliebe es. Die
// Teilschritte folgen dem schnellsten Wasser, das eben noch floss. Beides entscheidet die
// Karte aus dem Stand selbst, damit gleiche Laeufe gleich bleiben.

// Je Kachel ein Zaehler, ueber 0 solange dort eben noch Wasser stand, dann die Liste der
// gerechneten, dann je Kachel das hoechste Tempo, zuletzt die Zahl der Teilschritte.
@group(0) @binding(0) var<storage, read_write> kacheln: array<u32>;
// 0: Zahl der Kacheln, 1: hoechstes Tempo. Ab 4 der Auftrag zum Zeichnen, ab 8 je
// Teilschritt drei Zahlen.
@group(0) @binding(1) var<storage, read_write> auftrag: array<atomic<u32>, 32>;
// x Kacheln je Kante, y 1: alle.
var<immediate> direkt: vec4u;

// Bis zu diesem Tempo in m/s genuegen zwei Teilschritte. Schneller als 3,46 m/s kappte der
// Loeser, der Abstand reicht fuer den Zuwachs bis zum naechsten Mal.
const RUHIG = 2.9;

@compute @workgroup_size(1) fn leeren() {
    atomicStore(&auftrag[0], 0u);
    atomicStore(&auftrag[1], 0u);
}

@compute @workgroup_size(64) fn waehlen(@builtin(global_invocation_id) i: vec3u) {
    let n = i32(direkt.x);
    let k = i32(i.x);
    if k >= n * n { return; }
    let p = vec2i(k % n, k / n);
    var nass = direkt.y == 1u;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = p + vec2i(x, y);
            if any(q < vec2i(0)) || any(q >= vec2i(n)) { continue; }
            nass = nass || kacheln[q.y * n + q.x] > 0u;
        }
    }
    if kacheln[k] > 0u { atomicMax(&auftrag[1], kacheln[2 * n * n + k]); }
    if !nass { return; }
    kacheln[n * n + i32(atomicAdd(&auftrag[0], 1u))] = u32(k);
}

@compute @workgroup_size(1) fn einteilen() {
    let zahl = atomicLoad(&auftrag[0]);
    let tempo = bitcast<f32>(atomicLoad(&auftrag[1]));
    let teile = select(select(8u, 4u, tempo < 2.0 * RUHIG), 2u, tempo < RUHIG);
    kacheln[3u * direkt.x * direkt.x] = teile;
    // Je Kachel 16 x 16 Vierecke, dazu dieselben fuers Becken unter Bloecken und fuer den Auslauf
    atomicStore(&auftrag[4], 4608u);
    atomicStore(&auftrag[5], zahl);
    atomicStore(&auftrag[6], 0u);
    atomicStore(&auftrag[7], 0u);
    for (var t = 0u; t < 8u; t++) {
        atomicStore(&auftrag[8u + 3u * t], select(0u, zahl, t < teile));
        atomicStore(&auftrag[9u + 3u * t], 1u);
        atomicStore(&auftrag[10u + 3u * t], 1u);
    }
}
