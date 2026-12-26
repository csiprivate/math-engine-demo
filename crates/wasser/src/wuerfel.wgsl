// Rauschen auf Wuerfeln der Kante 1, wiederholt sich nach 64. Dieselben Werte
// liegen fuer den Bildteil als Textur bereit, siehe wuerfel.rs.
fn wuerfel_rauschen(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    var w: array<f32, 8>;
    for (var k = 0u; k < 8u; k++) {
        var x = (bitcast<vec3u>(vec3i(i)) + vec3u(k & 1u, (k >> 1u) & 1u, k >> 2u)) & vec3u(63u);
        x = x * 1664525u + 1013904223u;
        x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
        x ^= x >> vec3u(16u);
        x.x += x.y * x.z;
        w[k] = f32(x.x >> 8u) / 16777216.0;
    }
    return mix(mix(mix(w[0], w[1], u.x), mix(w[2], w[3], u.x), u.y),
        mix(mix(w[4], w[5], u.x), mix(w[6], w[7], u.x), u.y), u.z) * 2.0 - 1.0;
}
