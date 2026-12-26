// Netz des Lands, auch fuer das Wasser darauf. Der Aufrufer bindet `stuecke` und `ansicht`.

const REICHWEITE = 190.0;
// Auf dieser Strecke sinkt das Land unter dem Rand des Sands weg.
const UNTERLAGE = 0.6;

fn netz_ort(ecke: u32, k: u32) -> vec2f {
    let s = stuecke[k];
    var v = vec2f(f32(ecke % 17u), f32(ecke / 17u));
    if s.w > 0.5 {
        let p = s.xy + v * s.z;
        let d = length(vec3f(p.x - ansicht.x, ansicht.w, p.y - ansicht.z));
        // Kurz vor der naechsten Stufe gleiten ungerade Ecken auf die geraden.
        let m = clamp((d / (s.z * REICHWEITE) - 0.72) / 0.26, 0.0, 1.0);
        v -= fract(v * 0.5) * 2.0 * m;
    }
    return s.xy + v * s.z;
}
