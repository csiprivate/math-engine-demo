// Setzt gemeinsam.wgsl voraus und eine Bindung `misch: array<u32>`, siehe
// `Sand::umgegrabenes`. Zellen zu 32 mm, gepackt wie in `misch_packen`.
//
// So tief wurde hier je unter der unberuehrten Oberflaeche gegraben, in m. Zuschuetten
// macht den Wert nicht kleiner. 0 ausserhalb des Gebiets.
fn grabtiefe(xz: vec2f) -> f32 {
    if !im_gebiet(xz) { return 0.0; }
    let c = feld_platz(xz, 2048u);
    return unpack2x16float(misch[c.y * 2048 + c.x]).x;
}
