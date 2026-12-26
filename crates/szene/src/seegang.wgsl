// Duenung als Summe einzelner Wellen. Der Aufrufer bindet `seegang_wellen`.

struct Welle { k: vec2f, amplitude: f32, phase: f32, umlaeufe: u32, tempo: f32, schub: f32, frei: f32 }

const WELLEN = 40u;
const UMLAUF = 262144u;

// Fuer die langen Wellen starker Winde, siehe `lange.rs`.
struct LangeWelle { k: vec2f, phase: f32, umlaeufe: u32 }
const LANGE = 160u;

// So viel einer kennzeichnenden Hoehe bleibt, wo das Wasser `tiefe` m tief ist.
fn tiefengrenze(hoehe: f32, tiefe: f32) -> f32 {
    let r = hoehe / (0.7 * max(tiefe, 0.01));
    return pow(1.0 + r * r * r, -1.0 / 3.0) * clamp(tiefe / 0.5, 0.0, 1.0);
}

// Wasserstand im Sturm, siehe `Stau` in lange.rs.
struct Stau { wellen: f32, wind: f32, ab_tiefe: f32, grenze: f32 }
fn stau_hoehe(s: Stau, da: f32, tiefe: f32) -> f32 {
    if s.grenze <= 0.0 { return 0.0; }
    let h = s.wellen * (1.0 - da) + s.wind * log(max(s.ab_tiefe / max(tiefe, 0.5), 1.0));
    let r = h / s.grenze;
    return h * pow(1.0 + r * r * r * r, -0.25);
}

fn stau_mischen(a: Stau, b: Stau, t: f32) -> Stau {
    return Stau(mix(a.wellen, b.wellen, t), mix(a.wind, b.wind, t), max(a.ab_tiefe, b.ab_tiefe), max(a.grenze, b.grenze));
}

// Zwischen welchen Plaetzen der langen Wellen gerade geblendet wird. Das Wort kommt aus
// `Lange::wort`. Wer es selbst zerlegt, liest leicht Bits mit, die ihn nichts angehen.
struct Langstand { da: bool, alt: u32, neu: u32, t: f32 }
fn langstand(wort: u32) -> Langstand {
    let platz = wort >> 1u & 3u;
    return Langstand((wort & 1u) == 1u, platz, (platz + 1u) & 3u, f32(wort >> 3u & 255u) / 240.0);
}

struct Duenung { hoehe: f32, neigung: vec2f, tempo: vec2f, schub: vec2f, rauheit: vec2f }

// `fuss` ist die Breite eines Bildpunkts auf dem Wasser in m. Wellen, die darin
// verschwinden, gehen als Neigungsstreuung in `rauheit` ueber.
fn duenung(p: vec2f, takt: u32, fuss: f32) -> Duenung {
    var d: Duenung;
    for (var i = 0u; i < WELLEN; i++) {
        let w = seegang_wellen[i];
        // Ganzzahlig gezaehlt, sonst geht die Phase nach Minuten verloren.
        let lauf = f32((w.umlaeufe * takt) % UMLAUF) / f32(UMLAUF);
        let a = dot(w.k, p) + 6.2831853 * (w.phase - lauf);
        let kb = length(w.k);
        let rest = exp(-0.5 * kb * kb * fuss * fuss);
        let c = w.amplitude * cos(a) * rest;
        let s = w.amplitude * sin(a) * rest;
        let richtung = w.k / max(kb, 1e-6);
        d.hoehe += c;
        d.neigung -= w.k * s;
        d.tempo += richtung * c * w.tempo;
        d.schub -= richtung * s * w.schub;
        d.rauheit += 0.5 * w.k * w.k * w.amplitude * w.amplitude * (1.0 - rest * rest);
    }
    return d;
}
