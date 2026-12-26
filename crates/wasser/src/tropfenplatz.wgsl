// Tropfen der Gischt, gemeinsam fuer alle, die welche werfen.
struct Tropfen { ort: vec3f, leben: f32, tempo: vec3f, radius: f32 }
struct Tropfenkopf {
    // Alle je geworfenen, der Rest durch die Zahl der Plaetze ist der naechste Platz.
    geworfen: atomic<u32>,
    // Wie viele davon einen ersetzten, der noch flog. Steht im Protokoll.
    verdraengt: atomic<u32>,
}
// Sind alle Plaetze belegt, weicht der aelteste.
fn tropfen_ablegen(t: Tropfen) {
    let platz = atomicAdd(&kopf.geworfen, 1u) % arrayLength(&tropfen);
    if tropfen[platz].leben > 0.0 { atomicAdd(&kopf.verdraengt, 1u); }
    tropfen[platz] = t;
}
