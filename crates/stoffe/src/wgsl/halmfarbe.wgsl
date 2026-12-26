// Halm nach Alter `stroh` 0..1. Pflanzen und Muster lesen dieselbe Farbe.
fn stoff_halmfarbe(stroh: f32, zufall: f32) -> vec3f {
    let gruen = mix(vec3f(0.110, 0.172, 0.022), vec3f(0.235, 0.265, 0.048), zufall);
    let gelb = mix(vec3f(0.660, 0.490, 0.320), vec3f(0.470, 0.330, 0.195), zufall);
    return mix(gruen, gelb, smoothstep(0.35, 0.65, stroh));
}

