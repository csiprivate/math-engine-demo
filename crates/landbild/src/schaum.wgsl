// Wasserspuren hinter den Bloecken im Bach, von oben in eine Karte gezeichnet. Setzt
// gemeinsam und felder voraus. Neben jedem Stein schiesst das Wasser vorbei, dahinter bremst
// es. An den beiden Grenzen wird es weiss, und wo sie zusammenlaufen, am meisten.

struct Ausschnitt { mitte: vec2f, kante: f32, frei: f32 }

// xyz Ort, w Halbmesser in m
@group(2) @binding(0) var<storage, read> bloecke: array<vec4f>;
@group(2) @binding(1) var<uniform> ausschnitt: Ausschnitt;

struct SpurAus {
    @builtin(position) pos: vec4f,
    // Laengs und quer zur Stroemung, in Halbmessern des Steins
    @location(0) stelle: vec2f,
    @location(1) @interpolate(flat) lang: f32,
    @location(2) @interpolate(flat) stark: f32,
}

@vertex fn spur_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> SpurAus {
    let b = bloecke[k];
    let r = b.w;
    let lage = land_wasserlage(b.xz);
    let fluss = land_strom_sturz(b.xz, max(lage, 0.0));
    let strom = fluss.xy;
    let tempo = length(strom);
    // Was ganz unter Wasser liegt, laesst die Flaeche glatt.
    let ragt = b.y + 0.7 * r - land_hoehe(b.xz) - lage;
    let stark = 0.85 * smoothstep(0.003, 0.024, fluss.z) * smoothstep(-0.05, 0.04, ragt) * step(0.0, lage);
    if stark < 0.02 { return SpurAus(vec4f(2.0, 2.0, 0.0, 1.0), vec2f(0.0), 1.0, 0.0); }
    let lang = 2.4 + 3.0 * min(tempo, 1.2);
    let ecke = vec2f(f32(i & 1u), f32(i >> 1u));
    let stelle = vec2f(ecke.x * lang, 3.6 * (ecke.y - 0.5));
    let nach = strom / tempo;
    let xz = b.xz + r * (nach * stelle.x + vec2f(-nach.y, nach.x) * stelle.y);
    let p = 2.0 * (xz - ausschnitt.mitte) / ausschnitt.kante;
    // Die Zeilen der Karte laufen mit z.
    return SpurAus(vec4f(p.x, -p.y, 0.0, 1.0), stelle, lang, stark);
}

@fragment fn spur_farbe(e: SpurAus) -> @location(0) vec4f {
    let t = saturate((e.stelle.x - 0.4) / (e.lang - 0.4));
    let quer = abs(e.stelle.y);
    let grenze = mix(1.0, 0.0, smoothstep(0.0, 0.7, t));
    let d = (quer - grenze) / mix(0.20, 0.55, t);
    // Im Kehrwasser dicht am Stein sprudelt es schwaecher.
    let kehr = 0.45 * smoothstep(1.0, 0.5, quer) * smoothstep(0.45, 0.1, t);
    let da = smoothstep(0.3, 0.9, e.stelle.x) * pow(1.0 - t, 0.8);
    return vec4f(e.stark * da * max(exp(-d * d), kehr), 0.0, 0.0, 0.0);
}
