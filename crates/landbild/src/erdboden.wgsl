// Woraus die Erde an einem Ort besteht. Setzt gemeinsam, felder und `StoffBoden` voraus.

// Humus, Eisen, Kruemel in m, Laub wie in `StoffBoden`, unter dichten Kronen.
const WALDERDE = vec4f(0.92, 0.20, 0.003, 0.80);

// Decke und Feuchte aus dem ganzen Blatt.
fn decke_bei_ort(xz: vec2f) -> vec2f {
    let i = ringlage.zahl - 1u;
    let r = ringlage.ringe[i];
    // Am Rand des Blatts liegt ringsum Meer, dort stoert das Umlaufen nicht.
    return textureSampleLevel(ring_boden, feld_ring, (xz - r.null_ort) / (r.weite * f32(ringlage.zellen)), i, 0.0).zw;
}
// Unter Kronen verdunstet weniger.
fn erd_feuchte(decke: f32, krone: f32) -> f32 { return clamp(decke * 2.0 + 0.30 * krone, 0.0, 1.6); }

// Unter dem Dach liegt Laub auf dunklem Humus. Am Rand laeuft es fleckig aus, an
// Steilhaengen rutscht es ab.
fn unter_kronen(krone: f32, gross: f32, mittel: f32, steil: f32) -> f32 {
    return smoothstep(0.25, 0.65, krone + 0.10 * gross + 0.12 * mittel) * (1.0 - smoothstep(0.95, 1.7, steil));
}

// Wie sehr ein Ort zum Wald gehoert, mit ein paar Metern daneben.
fn waldanteil(krone: f32) -> f32 { return smoothstep(0.02, 0.22, krone); }

// Ohne Laub, das legt `erd_laub` zuletzt auf alles.
// `lage` ist `waldboden_bei`: Wo der Boden dauernd feucht ist, ist er auch schwaerzer.
fn erd_boden(b: vec4f, feuchte: f32, gross: f32, mittel: f32, steil: f32, lage: vec4f, krone: f32) -> StoffBoden {
    var nass = 0.12 + 0.30 * feuchte + 0.15 * mittel;
    var humus = b.x + 0.12 * gross;
    if hat_waldboden() {
        // Auf der offenen Insel gilt weiter, was das Land nennt.
        let wald = select(1.0, waldanteil(krone), hat_kronen());
        nass = mix(nass, 0.05 + 1.05 * lage.y + 0.10 * mittel, wald);
        humus = mix(humus, b.x * (0.62 + 0.50 * lage.z) + 0.06 * gross, wald);
    }
    return StoffBoden(clamp(nass, 0.0, 1.0), clamp(humus, 0.0, 1.0),
        clamp((b.y + 0.15 * gross) * (1.0 - 0.30 * smoothstep(0.4, 1.0, steil)), 0.0, 1.0), b.z, 0.0, 0.0);
}
