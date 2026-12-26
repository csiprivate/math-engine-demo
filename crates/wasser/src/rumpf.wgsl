// In einem Schiff steht kein Meer. Setzt `trocken.wgsl` aus schwimmkoerper voraus, der
// Aufrufer bindet dessen beide Felder.

// Der erste ungueltige Platz beendet die Liste, ohne Schiff ist es gleich der erste.
fn im_rumpf(p: vec3f) -> bool {
    for (var i = 0u; i < arrayLength(&trocken_lagen); i++) {
        if trocken_lagen[i].zahl_ab.w == 0u { return false; }
        if trocken_in(trocken_lagen[i], p) { return true; }
    }
    return false;
}
