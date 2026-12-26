// Regen glaettet Spuren im Nahfeld. Setzt gemeinsam.wgsl, zone.wgsl,
// nah_bindung.wgsl und nah_feld.wgsl voraus.
//
// Jeder Tropfen wirft Koerner ein kleines Stueck, bergab etwas weiter. Im Mittel
// breitet sich die Abweichung von der Grundform dadurch aus wie Waerme. Rippeln
// gehoeren zur Grundform und bleiben. Regel und Herleitung stehen in
// docs/recherche/wetter.md, die Rechnung auf der CPU in wetter::spuren.
//
// Ueber jede Kante fliesst eine ganze Zahl von Nanometern, die beide Seiten aus
// denselben Werten gleich berechnen. Die Menge bleibt darum genau erhalten.

// Rand von einer Zelle um die Kachel.
const VR = 18;
var<workgroup> v_ab: array<i32, 324>;
var<workgroup> v_korn: array<i32, 324>;
var<workgroup> v_neuland: array<u32, 324>;
var<workgroup> v_regt: atomic<u32>;
var<workgroup> v_an: u32;

fn v_beruehrt(k: vec2i) -> bool {
    if any(k < vec2i(0)) || any(k >= vec2i(T)) { return false; }
    return (atomicLoad(&kacheln[BERUEHRT + u32(k.y * T + k.x)]) & 1u) != 0u;
}
// Gerechnet werden beruehrte Kacheln und ihre Nachbarn, dorthin breitet sich die
// Spur aus. Alles andere bleibt unangetastet und wacht nicht auf.
fn v_aktiv(k: vec2i) -> bool {
    if any(k < vec2i(0)) || any(k >= vec2i(T)) { return false; }
    for (var i = 0; i < 9; i++) {
        if v_beruehrt(k + vec2i(i % 3, i / 3) - 1) { return true; }
    }
    return false;
}

// Kornmenge einer Zelle, an der kein Regen etwas bewegt.
const V_SPERRE = -1;
// So viel Hoehenunterschied zweier Zellen in nm braucht es, bis die Spur auf eine
// unberuehrte Kachel uebergreift. Auch dort weicht der Sand um Mikrometer von der
// Grundform ab, ohne Schwelle liefe die Glaettung ueber das ganze Feld.
const V_SCHWELLE = 5000;

// `direkt.versatz.x` ist die Staerke dieses Durchgangs in 1/256, hoechstens 51.
@compute @workgroup_size(16, 16) fn verwittern(
    @builtin(workgroup_id) gruppe: vec3u, @builtin(local_invocation_id) lokal: vec3u,
    @builtin(local_invocation_index) li: u32) {
    let kachel_hier = vec2i(gruppe.xy);
    if li == 0u { v_an = u32(v_aktiv(kachel_hier)); }
    if workgroupUniformLoad(&v_an) == 0u { return; }
    let ecke = kachel_hier * 16;
    for (var k = i32(li); k < VR * VR; k += 256) {
        let p = ecke + vec2i(k % VR, k / VR) - 1;
        v_ab[k] = 0;
        v_korn[k] = V_SPERRE;
        // Ueber den Rand des Felds und in schlafende Kacheln fliesst nichts.
        if any(p < vec2i(0)) || any(p >= vec2i(NK)) || !v_aktiv(p >> vec2u(4u)) { continue; }
        // Sand auf oder unter einem Stein liegt ausser Reichweite der Tropfen.
        if korn[zelle(p) + STEIN] != 0u { continue; }
        let z = zelle(p) + seite_von(kachel(p));
        v_ab[k] = boden_nm(p, z, (stand[z] >> 22u) & 0x7fu) - bitcast<i32>(korn[zelle(p) + BASIS]);
        v_korn[k] = i32(min(korn[z], 0x7fffffffu));
        v_neuland[k] = u32(!v_beruehrt(p >> vec2u(4u)));
    }
    workgroupBarrier();

    let p = ecke + vec2i(lokal.xy);
    let hier = (i32(lokal.y) + 1) * VR + i32(lokal.x) + 1;
    let staerke = clamp(direkt.versatz.x, 0, 51);
    var fluss = 0;
    if v_korn[hier] != V_SPERRE {
        let nachbarn = array<i32, 4>(hier - 1, hier + 1, hier - VR, hier + VR);
        for (var i = 0; i < 4; i++) {
            let n = nachbarn[i];
            if v_korn[n] == V_SPERRE { continue; }
            // Hoehen laufen in Nanometern um, der Unterschied zweier Nachbarn stimmt
            // trotzdem, solange er unter 2,147 m bleibt.
            let d = v_ab[hier] - v_ab[n];
            if (v_neuland[hier] | v_neuland[n]) != 0u && abs(d) < V_SCHWELLE { continue; }
            let q = d / 256 * staerke;
            // Niemand gibt mehr als ein Achtel seines Sands ueber eine Kante.
            fluss += clamp(q, -(v_korn[n] / 8), v_korn[hier] / 8);
        }
    }
    if fluss != 0 { atomicOr(&v_regt, 1u); }
    // Die andere Seite bekommt den ganzen Zustand, danach wechselt die Kachel.
    let von = zelle(p) + seite_von(kachel(p));
    let nach = zelle(p) + (ZELLEN - seite_von(kachel(p)));
    korn[nach] = schicht_plus(korn[von], -fluss);
    korn[nach + AUFLAGE] = korn[von + AUFLAGE];
    stand[nach] = stand[von];
    workgroupBarrier();
    // Bild und grobes Feld veralten nur, wo sich etwas geaendert hat.
    if li == 0u && atomicLoad(&v_regt) != 0u {
        let nr = gruppe.y * u32(T) + gruppe.x;
        atomicOr(&kacheln[BILD + nr], 3u);
        // Was die Spur erreicht hat, gilt selbst als beruehrt, sonst ginge es beim
        // Umzug verloren. Bit 0 darf sich erst aendern, wenn alle umgeschaltet haben.
        atomicOr(&kacheln[BERUEHRT + nr], 2u);
    }
}

// Erst wenn alle Kacheln fertig sind, gilt die neue Seite. Eine Nachbarkachel hat
// bis dahin die alte gelesen.
@compute @workgroup_size(16, 10) fn verwittern_umschalten(@builtin(global_invocation_id) i: vec3u) {
    let k = vec2i(i.xy);
    if any(k >= vec2i(T)) || !v_aktiv(k) { return; }
    atomicXor(&kacheln[SEITE + i.y * u32(T) + i.x], 1u);
}

@compute @workgroup_size(16, 10) fn verwittern_ausbreiten(@builtin(global_invocation_id) i: vec3u) {
    let nr = i.y * u32(T) + i.x;
    if all(i.xy < vec2u(u32(T))) && atomicLoad(&kacheln[BERUEHRT + nr]) > 1u { atomicStore(&kacheln[BERUEHRT + nr], 1u); }
}
