// Kronendeckung rund um das ganze Blatt. Gefuellt von szene::kronen.

@group(1) @binding(25) var kronen_karte: texture_2d<f32>;

// Anteil des Himmels, den Baumkronen ueber dem Ort verdecken, 0 bis 1. Ohne Blatt
// oder ohne Wald ueberall 0.
fn kronen_bei(xz: vec2f) -> f32 {
    if !hat_blatt() { return 0.0; }
    return textureSampleLevel(kronen_karte, feld_filter, ufer_uv(xz), 0.0).x;
}

// Weiss die Welt, wo Wald steht? Ein Waldstueck fuer sich weiss es nicht, dort steht er
// ueberall.
fn hat_kronen() -> bool { return textureDimensions(kronen_karte).x > 1u; }

// Anteil des Tageslichts, der durch das Dach auf den Boden kommt, wie
// `gelaende::kronen::bodenlicht`.
fn kronen_bodenlicht(deckung: f32) -> f32 { return 1.0 - deckung + deckung * 0.015; }

// Wo gegen den Wind nach Nachbarn gefragt wird, in m, und mit welchem Gewicht. Diese Werte stehen
// auch in waldschutz.rs, eine Pruefung vergleicht sie.
const WALD_NACHBARN = array<vec2f, 4>(vec2f(8.0, 0.35), vec2f(16.0, 0.3), vec2f(28.0, 0.2), vec2f(45.0, 0.15));
const WALD_DACHTIEFE = 2.2;
const WALD_HOCH = 18.0;

// Was der Wald vom Wind `w` uebrig laesst, `hoehe` m ueber dem Boden, wie `Waldschutz::an_der_krone`.
// Am Rand gegen den Wind und ueber dem Dach ist es alles.
fn waldwind(w: vec2f, xz: vec2f, hoehe: f32) -> f32 {
    let tief = 1.0 - max(hoehe, 0.0) / WALD_HOCH;
    if !hat_blatt() || tief <= 0.0 { return 1.0; }
    let gegen = -w / max(length(w), 1e-3);
    var rest = 0.0;
    for (var k = 0; k < 4; k++) {
        let n = WALD_NACHBARN[k];
        rest += n.y * exp(-WALD_DACHTIEFE * tief * kronen_bei(xz + gegen * n.x));
    }
    return rest;
}
