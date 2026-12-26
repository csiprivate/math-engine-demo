// Helle und dunkle, feuchte und trockene Flecken im Boden. Setzt `stoff_abruf` aus stoffe
// voraus. Gerechnetes Rauschen kostete im Land je Lage rund 0,1 ms.

// Weite der vier Lagen in m, die ersten beiden gross, die anderen mittel.
const FLECKEN = vec4f(37.0, 9.25, 2.3, 0.575);

// Im Raum gelesen, sonst zoege es sich an Waenden zu Streifen. Ein Abruf liefert je zwei
// Lagen, die zweite viermal so fein.
fn flecken_lagen(p: vec3f, breit: f32) -> vec4f {
    return vec4f(stoff_abruf(p / FLECKEN.x + 8.65, breit / FLECKEN.x).xz, stoff_abruf(p / FLECKEN.z + 43.25, breit / FLECKEN.z).xz);
}
// Eine Lage verschwindet, bevor sie schmaler als zwei Bildpunkte wird.
fn flecken_klar(weite: f32, breit: f32) -> f32 { return 1.0 - smoothstep(0.2 * weite, 0.5 * weite, breit); }
// Eine einzelne Lage.
fn flecken(p: vec3f, weite: f32, saat: f32, breit: f32) -> f32 {
    return flecken_klar(weite, breit) * stoff_wert(p / weite + saat * 17.3, breit / weite);
}
// x gross, y mittel.
fn flecken_aus(lagen: vec4f, breit: f32) -> vec2f {
    let l = lagen * vec4f(flecken_klar(FLECKEN.x, breit), flecken_klar(FLECKEN.y, breit),
        flecken_klar(FLECKEN.z, breit), flecken_klar(FLECKEN.w, breit));
    return vec2f(l.x + 0.6 * l.y, l.z + 0.7 * l.w);
}
