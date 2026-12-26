// Dasselbe Rauschen wie in wuerfel.wgsl, aus der Textur statt aus acht
// Streuwerten. Der Bildteil braucht davon rund 25 je Punkt.
@group(3) @binding(23) var wuerfel_feld: texture_3d<f32>;

fn wuerfel_rauschen(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    return textureSampleLevel(wuerfel_feld, wellen_filter, (i + f * f * (3.0 - 2.0 * f) + 0.5) / 64.0, 0.0).x;
}
