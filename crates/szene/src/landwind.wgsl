// Wie das Land den Wind veraendert. Gefuellt von szene::landwind.

// Faktor und Drehung je Windrichtung, eine Schicht je Richtung.
@group(1) @binding(26) var landwind_karte: texture_2d_array<f32>;

// Der Wind `w` ueber der offenen See, wie er am Ort weht. `mittel` ist der mittlere
// Wind, seine Richtung waehlt die Schichten. Ohne Blatt bleibt `w` auf das Bit.
fn landwind(mittel: vec2f, xz: vec2f, w: vec2f) -> vec2f {
    if !hat_blatt() { return w; }
    let n = i32(textureNumLayers(landwind_karte));
    let lage = atan2(mittel.y, mittel.x) / 6.2831853 * f32(n);
    let i = i32(floor(lage));
    let uv = ufer_uv(xz);
    let a = textureSampleLevel(landwind_karte, feld_filter, uv, ((i % n) + n) % n, 0.0).xy;
    let b = textureSampleLevel(landwind_karte, feld_filter, uv, (((i + 1) % n) + n) % n, 0.0).xy;
    // Dieselbe Packung wie `packen` in landwind.rs.
    let m = mix(a, b, lage - floor(lage)) * 255.0;
    let faktor = m.x / 125.0;
    let dreh = (m.y - 128.0) / 200.0;
    let s = sin(dreh);
    let c = cos(dreh);
    return faktor * vec2f(c * w.x - s * w.y, s * w.x + c * w.y);
}
