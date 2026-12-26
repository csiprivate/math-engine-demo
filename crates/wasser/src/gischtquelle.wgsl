// Wo Tropfen entstehen: an der Lippe, beim Aufschlag, auf der Walze und wo
// Wasser gegen Stein prallt. Setzt brecher_lesen.wgsl voraus.


@group(0) @binding(0) var wasser: texture_2d<f32>;
@group(0) @binding(1) var fronten: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> tropfen: array<Tropfen>;
@group(0) @binding(3) var<storage, read_write> kopf: Tropfenkopf;
var<immediate> saat: vec4u;

// Wirft dieser Durchlauf fuer das Wasser ausserhalb des Gebiets, steht in
// `saat.y` das x der Kamera. Das Feld fuer draussen gilt an vielen Orten, Gischt
// bekommt nur die Strecke, in deren Naehe jemand zusieht.
fn hinaus(o: vec3f) -> vec3f {
    if !FERN { return o; }
    let nah = strecke();
    let x = GEBIET * f32(nah) + select(o.x, -o.x, (nah & 1) != 0);
    return vec3f(x, o.y, o.z - ufer(o.x) + ufer(x));
}
fn strecke() -> i32 {
    let x = bitcast<f32>(saat.y);
    let k = i32(floor(x / GEBIET + 0.5));
    return select(k, select(-1, 1, x >= 0.0), k == 0);
}

const N = 1024;
const DX = WASSER_ZELLE;

fn front_mitte() -> f32 { return meermitte().x; }
fn front_lesen(spalte: i32, zeile: i32) -> vec4f {
    return textureLoad(fronten, vec2i(spalte, zeile), 0);
}

fn wuerfeln(v: vec3u) -> vec4f {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return vec4f(vec4u(x, x.x ^ (x.y >> 5u)) >> vec4u(8u)) / 16777216.0;
}
// Wirft im Mittel `zahl` Tropfen vom Ort `o` mit dem Tempo `v` und Streuung.
// `wolke` ist der Anteil, der fuer eine Wolke feinen Nebels steht.
fn werfen(o: vec3f, v: vec3f, streuung: f32, zahl: f32, p: vec2u, wolke: f32) {
    let w = wuerfeln(vec3u(p, saat.x));
    let n = u32(zahl + w.w);
    for (var i = 0u; i < min(n, 16u); i++) {
        let a = wuerfeln(vec3u(p, saat.x * 16u + i + 77u));
        let b = wuerfeln(vec3u(p + 4096u, saat.x * 16u + i));
        let nebel = a.w < wolke;
        var t: Tropfen;
        t.ort = hinaus(o + (b.xyz - 0.5) * vec3f(DX * 1.5, 0.05, 0.08));
        let zufall = vec3f(a.x - 0.5, a.y * 0.9, a.z - 0.5) * 2.0;
        t.tempo = v + zufall * streuung * (0.3 + 1.2 * b.w * b.w);
        if FERN && (strecke() & 1) != 0 { t.tempo.x = -t.tempo.x; }
        t.radius = select(0.0010 + 0.0050 * b.w * b.w * b.w, 0.03 + 0.09 * b.w, nebel);
        t.leben = select(2.0, 0.7, nebel);
        tropfen_ablegen(t);
    }
}

@compute @workgroup_size(64) fn von_fronten(@builtin(global_invocation_id) i: vec3u) {
    let quer_ab = (f32(i.x) + 0.5) * DX - 0.5 * GEBIET;
    let x = quer_ab + meermitte().x;
    // Am Rand des Gebiets loest das eine Feld das andere ab.
    if !FERN && abs(quer_ab) > 0.5 * GEBIET - 2.0 { return; }
    var f = front_bei(x, i32(i.y));
    // Jedes Paket spritzt, wenn es selbst aufschlaegt.
    f.phase = max(f.phase - paket_verzug(x, f, f32(saat.x) / 120.0), 0.0);
    if f.staerke < 0.05 { return; }
    let h = f.hoehe;
    let quer = 1.0 / sqrt(1.0 + f.steigung * f.steigung);
    let vor = vec3f(-f.steigung * quer, 0.0, quer);
    let basis = vec3f(x, f.fuss, f.z);
    let schnelle = sqrt(9.81 * h);
    let ort = i.xy * vec2u(1u, 3u);
    // Gischt loest sich buendelweise, nicht entlang des ganzen Kamms gleich.
    let stoss = pow(0.5 + 0.5 * wuerfel_rauschen(vec3f(x * 1.6, f32(i.y) * 5.0, f32(saat.x) / 40.0)), 2.0) * 2.5;
    let spitze = strahl(clamp(f.phase, 0.0, 1.0) * mix(0.42, 1.0, f.wurf)) * h;
    let fall = smoothstep(0.35, 0.8, f.phase) * (1.0 - smoothstep(0.95, 1.1, f.phase));
    werfen(basis + vor * spitze.x + vec3f(0.0, spitze.y + 0.02, 0.0), vor * 1.25 * schnelle + vec3f(0.0, 0.35, 0.0),
        0.30 * schnelle, 1.4 * fall * f.staerke * stoss, ort, 0.25);
    // Der Aufschlag wirft eine Wand hoch, etwa so hoch wie die Welle selbst.
    let schlag = smoothstep(0.9, 1.05, f.phase) * (1.0 - smoothstep(1.2, 1.9, f.phase));
    werfen(basis + vor * 0.75 * h + vec3f(0.0, 0.05, 0.0), vor * 0.8 * schnelle + vec3f(0.0, 1.15 * schnelle, 0.0),
        0.62 * schnelle, 24.0 * f.wurf * schlag * f.staerke * smoothstep(0.15, 0.4, h) * stoss, ort + vec2u(0u, 1u), 0.45);
    let rollen = smoothstep(1.6, 2.2, f.phase) * (1.0 - smoothstep(5.0, 9.0, f.phase));
    werfen(basis + vec3f(0.0, h * 0.95, 0.0), vor * 1.1 * schnelle + vec3f(0.0, 0.3 * schnelle, 0.0),
        0.55 * schnelle, 2.4 * rollen * f.staerke * smoothstep(0.12, 0.35, h) * stoss * stoss, ort + vec2u(0u, 2u), 0.18);
}

@compute @workgroup_size(8, 8) fn von_steinen(@builtin(global_invocation_id) i: vec3u) {
    let p = vec2i(i.xy);
    let hier = textureLoad(wasser, p, 0);
    if hier.x < 0.05 { return; }
    let v = hier.yz / hier.x;
    if dot(v, v) < 0.8 { return; }
    let n = vec2i(N - 1);
    let flanke = vec2f(
        textureLoad(wasser, clamp(p + vec2i(3, 0), vec2i(0), n), 0).w - textureLoad(wasser, clamp(p - vec2i(3, 0), vec2i(0), n), 0).w,
        textureLoad(wasser, clamp(p + vec2i(0, 3), vec2i(0), n), 0).w - textureLoad(wasser, clamp(p - vec2i(0, 3), vec2i(0), n), 0).w);
    if abs(flanke.x) + abs(flanke.y) < 0.18 { return; }
    let prall = dot(v, normalize(flanke));
    if prall < 0.9 { return; }
    let xz = (vec2f(p) + 0.5) * DX - 0.5 * GEBIET + meermitte();
    let o = vec3f(xz.x, hier.x + hier.w, xz.y);
    werfen(o, vec3f(v.x * 0.15, 1.9 * prall, v.y * 0.15), 0.55 * prall, 4.5 * (prall - 0.9), i.xy + vec2u(0u, 100u), 0.02);
}
