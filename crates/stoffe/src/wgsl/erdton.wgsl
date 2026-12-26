// Ton der Erde fuer sich. Braucht nichts davor, siehe `ERDTON_WGSL`.

struct StoffBoden {
    // 0 trocken, 1 gesaettigt. Ein Wasserfilm darueber gehoert in `StoffOrt.nass`.
    feuchte: f32,
    // Anteil zersetzter Pflanzen, 1 ist schwarzer Humus.
    humus: f32,
    // Eisen im mineralischen Teil: 0 graubraun, 0,5 orange, 1 rot.
    eisen: f32,
    // Haeufigste Groesse der Kruemel in m. Ab 4 mm liegen Steine dicht an dicht.
    korn: f32,
    // Anteil der Flaeche unter ganzen Blaettern.
    streu: f32,
    // 1, wo Blaetter als Koerper obenauf liegen. Dann fehlt hier die oberste Lage.
    koerper: f32,
}

// Mittlerer Ton des Bodens, `wolke` ist das grosse Feld.
fn stoff_erdton(b: StoffBoden, wolke: f32) -> vec4f {
    let humus = 1.0 - exp(-3.2 * clamp(b.humus + 0.35 * b.humus * wolke, 0.0, 1.0));
    let eisen = clamp(b.eisen + 0.30 * wolke, 0.0, 1.0);
    let c = mix(mix(vec3f(0.25, 0.19, 0.125), vec3f(0.330, 0.190, 0.080), smoothstep(0.0, 0.5, eisen)), vec3f(0.250, 0.115, 0.050), smoothstep(0.5, 1.0, eisen));
    return vec4f(mix(c, vec3f(0.040, 0.0225, 0.0105), humus) * (1.0 + 0.30 * wolke), humus);
}
fn stoff_erdnaesse(b: StoffBoden, wolke: f32, nass: f32) -> vec4f {
    // Kruemel sind Poren, Wasser darin macht dunkler und satter, nass rund halb so hell wie
    // trocken. Blank wird Erde davon kaum, das Wasser steckt in ihr. Glanz bringt erst der
    // Film, sonst spiegelten nasse Mulden den Himmel und waeren heller als trockene Kuppen.
    let feucht = clamp(b.feuchte + 0.5 * wolke * b.feuchte * (1.0 - b.feuchte), 0.0, 1.0);
    return vec4f(mix(vec3f(1.12), vec3f(0.50, 0.45, 0.42), smoothstep(0.10, 0.90, max(feucht, nass))), smoothstep(0.6, 1.0, feucht));
}
