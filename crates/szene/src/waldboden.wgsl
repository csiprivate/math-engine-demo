// Laub, Feuchte und Zersetzung auf dem Waldboden. Gefuellt von gelaende::waldboden, dort
// stehen die Regeln. Pflanzen lesen dasselbe Feld ueber `Waldboden::bei`.

@group(1) @binding(28) var waldboden_karte: texture_2d_array<f32>;

// Laubdicke (0 blank, 0,5 gewoehnlich, 1 dicke Lage), Dauerfeuchte, halb zersetztes Laub
// und Zweigreste, je 0 bis 1.
const WALDBODEN_FERN = vec4f(0.55, 0.40, 0.40, 0.25);

// Ohne Feld liegt ueberall dieselbe Streu, dann hat die Karte nur eine Lage. Die Mitte
// steht bei den Ringen, denn mehr eigene Uniforms fasst der Wassershader nicht.
fn hat_waldboden() -> bool { return textureNumLayers(waldboden_karte) > 1u; }

fn waldboden_bei(xz: vec2f) -> vec4f {
    var summe = vec4f(0.0);
    var rest = 1.0;
    var halb = 64.0;
    let stufen = select(0u, textureNumLayers(waldboden_karte), hat_waldboden());
    for (var i = 0u; i < stufen; i++) {
        let q = (xz - ringlage.waldmitte) / halb;
        let t = rest * (1.0 - smoothstep(0.75, 0.97, max(abs(q.x), abs(q.y))));
        if t > 0.0 {
            summe += t * textureSampleLevel(waldboden_karte, feld_filter, 0.5 * q + 0.5, i, 0.0);
            rest -= t;
        }
        if rest < 1e-3 { return summe; }
        halb = select(2048.0, 512.0, i == 0u);
    }
    return summe + rest * WALDBODEN_FERN;
}
