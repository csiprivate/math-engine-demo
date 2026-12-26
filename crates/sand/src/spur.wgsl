// Gespeicherte Spuren auf 2 mm: Abweichung der Oberflaeche von Makroform und
// Relief in m, getrennt nach freiem Sand und Sand auf Steinen. Eine Seite hat 128 x 128
// Punkte, 256 x 256 Seiten decken den Bereich. Setzt `spur_ersatz` fuer Seiten voraus,
// die nicht auf der Karte liegen.
//
// Seiten und Punkte zaehlen nach Weltort ab -32,768 m, ohne Umlauf. Der Platz einer Seite in
// der Tafel und im groben Bild ist ihre Nummer modulo 256. Was ausserhalb des Bereichs liegt,
// hat dort keinen, sonst laese der Rand die Spuren von der anderen Seite.
struct Spur { offen: f32, decke: f32, auf: f32 }
const SPUR_PUNKT = GEBIET / 32768.0;
// Hinter Seiten, Zahl und Liste der freien Plaetze steht die erste Seite des Bereichs.
const SPUR_BEREICH = 65779u;
fn spur_bereich() -> vec2i {
    return vec2i(bitcast<i32>(spur_tafel[SPUR_BEREICH]), bitcast<i32>(spur_tafel[SPUR_BEREICH + 1u]));
}
fn spur_im_bereich(seite: vec2i) -> bool {
    let s = seite - spur_bereich();
    return all(s >= vec2i(0)) && all(s < vec2i(256));
}
fn spur_stelle(seite: vec2i) -> u32 { let s = seite & vec2i(255); return u32(s.y * 256 + s.x); }
// Die Seite, die an dieser Stelle der Tafel liegt.
fn spur_seite(stelle: u32) -> vec2i {
    let ab = spur_bereich();
    return ab + ((vec2i(vec2u(stelle & 255u, stelle >> 8u)) - ab) & vec2i(255));
}
fn spur_ecke(platz: u32) -> vec2u { return vec2u(platz % 64u, platz / 64u) * 128u; }

// Form und Dicke auf Steinen am Punkt `t`.
fn spur_lesen(t: vec2i) -> vec2f {
    let seite = t >> vec2u(7u);
    if !spur_im_bereich(seite) { return vec2f(0.0); }
    // Je 16 Bit der Platz der Form und der Dicke auf Steinen, 0 heisst keiner.
    let wort = spur_tafel[spur_stelle(seite)];
    if wort == 0u { return vec2f(spur_ersatz(t), 0.0); }
    let innen = vec2u(t & vec2i(127));
    let form = textureLoad(spur_bild, spur_ecke((wort & 0xffffu) - 1u) + innen, 0).x;
    if wort < 0x10000u { return vec2f(form, 0.0); }
    return vec2f(form, textureLoad(spur_bild, spur_ecke((wort >> 16u) - 1u) + innen, 0).x);
}
// Zwischen vier Punkten, die auf verschiedenen Seiten liegen duerfen. Freier Sand und
// Sand auf Steinen liegen dicht nebeneinander, aber weit uebereinander und mischen sich
// darum nicht.
fn spur_genau(t: vec2i, f: vec2f) -> Spur {
    var offen = vec2f(0.0);
    var decke = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let o = vec2i(i & 1, i >> 1);
        let v = spur_lesen(t + o);
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        if v.y > 0.0 { decke += vec3f(v.x, v.y, 1.0) * w; } else { offen += vec2f(v.x, 1.0) * w; }
    }
    return Spur(offen.x / max(offen.y, 1e-3), decke.x / max(decke.z, 1e-3), select(0.0, decke.y, decke.z > 0.5));
}
