// Zugriff auf die Windwellen. Der Aufrufer bindet `wellen_hoehe`,
// `wellen_neigung` und `wellen_filter`.

const KACHEL = vec3f(97.0, 23.0, 5.3);
const KACHELN = 3;

// Jede Kachel liegt etwas gedreht im Raum, damit sich keine Raster ueberlagern.
fn kachel_uv(xz: vec2f, i: i32) -> vec2f {
    let a = f32(i) * 0.35 - 0.2;
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * xz.x + s * xz.y, -s * xz.x + c * xz.y) / KACHEL[i];
}
fn kachel_zurueck(v: vec2f, i: i32) -> vec2f {
    let a = f32(i) * 0.35 - 0.2;
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x - s * v.y, s * v.x + c * v.y);
}
// Kurze Wellen brauchen weniger Tiefe als lange.
fn wellen_anteil(tiefe: f32) -> vec3f {
    return smoothstep(vec3f(0.15, 0.10, 0.04), vec3f(1.7, 0.75, 0.40), vec3f(tiefe));
}

struct Windwellen { neigung: vec2f, streuung: vec2f }

// Neigung und die Streuung der Wellen, die kleiner sind als ein Bildpunkt.
fn windwellen(xz: vec2f, dx: vec2f, dy: vec2f, anteil: vec3f) -> Windwellen {
    var w = Windwellen(vec2f(0.0), vec2f(0.0));
    for (var i = 0; i < KACHELN; i++) {
        if anteil[i] < 0.004 { continue; }
        let n = textureSampleGrad(wellen_neigung, wellen_filter, kachel_uv(xz, i), i,
            kachel_uv(dx, i), kachel_uv(dy, i));
        w.neigung += kachel_zurueck(n.xy, i) * anteil[i];
        w.streuung += max(n.zw - n.xy * n.xy, vec2f(0.0)) * anteil[i] * anteil[i];
    }
    return w;
}
