// Grobe Form und gespeicherte Spuren. Setzt zone.wgsl sowie grob_flaeche,
// spur_tafel, spur_bild und feld_filter voraus.

struct Makro { g: vec2f, h: f32 }

// Kubischer B-Spline mit Ableitung: keine Zelle zeichnet sich ab.
fn spline_grob(xz: vec2f) -> Makro {
    let q = grob_zelle(xz);
    let i = vec2i(floor(q));
    let f = q - floor(q);
    let u = b_spline(f.x); let v = b_spline(f.y);
    let du = b_spline_ab(f.x); let dv = b_spline_ab(f.y);
    var m = vec3f(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let p = (i + vec2i(x, y) - 1) & vec2i(2047);
            m += textureLoad(grob_flaeche, p, 0).x * vec3f(du[x] * v[y], u[x] * dv[y], u[x] * v[y]);
        }
    }
    return Makro(m.xy * 2048.0 / GEBIET, m.z);
}
