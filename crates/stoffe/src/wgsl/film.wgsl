
// --- Freies Wasser --------------------------------------------------------------

// Boden ohne Eintrag im Katalog, blank und unter Laub. Tiefe und hohe Lage in m.
const STOFF_SPANNE_BODEN = vec2f(-0.0030, 0.0058);
const STOFF_SPANNE_LAUB = vec2f(-0.0064, 0.0043);

// Deckkraft des Wasserfilms an dieser Stelle. `glanz` 0..1 gilt fuer die ganze Flaeche,
// `hoehe` ist die des Musters vor Schlagmarken. Wasser steht zuerst in den Mulden und
// zuletzt noch dort, Grate fallen als erste trocken. Bei 0 und 1 ist alles gleich.
fn stoff_film_in(spanne: vec2f, hoehe: f32, glanz: f32) -> f32 {
    let hub = spanne.y - spanne.x;
    if hub <= 0.00005 || glanz <= 0.0 { return glanz; }
    const WEICH = 0.18;
    let lage = clamp((hoehe - spanne.x) / hub, 0.0, 1.0);
    let steht = smoothstep(-WEICH, WEICH, glanz * (1.0 + 2.0 * WEICH) - WEICH - lage);
    // Rillen unter einem halben Millimeter ueberspannt der Film.
    return mix(glanz, steht, smoothstep(0.00005, 0.0008, hub));
}
fn stoff_film(s: Stoffwerte, hoehe: f32, glanz: f32) -> f32 {
    return stoff_film_in(vec2f(bitcast<f32>(s.muster.z), bitcast<f32>(s.muster.w)), hoehe, glanz);
}
