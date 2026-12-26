// Fels, wie ihn das Land und das gerechnete Gebiet zeigen.

// Gefaelle eines Rings, glatt ueber 4 x 4 Zellen, dazu die Woelbung in 1/m, in Mulden
// ueber 0.
fn ring_form(i: u32, xz: vec2f) -> vec3f {
    let r = ringlage.ringe[i];
    let q = (xz - r.null_ort) / r.weite - 0.5;
    // Am Rand des Blatts bleibt das Fenster von vier Zellen darin.
    let erste = vec2i(round((r.ecke - r.null_ort) / r.weite));
    let c = clamp(vec2i(floor(q)), erste + 1, erste + ringlage.zellen - 3);
    let f = clamp(q - vec2f(c), vec2f(0.0), vec2f(1.0));
    let g = 1.0 - f;
    // Gewichte der vier Spalten und Zeilen, dazu ihre erste und zweite Ableitung.
    let ux = vec4f(g.x * g.x * g.x, 4.0 - 6.0 * f.x * f.x + 3.0 * f.x * f.x * f.x, 4.0 - 6.0 * g.x * g.x + 3.0 * g.x * g.x * g.x, f.x * f.x * f.x) / 6.0;
    let uy = vec4f(g.y * g.y * g.y, 4.0 - 6.0 * f.y * f.y + 3.0 * f.y * f.y * f.y, 4.0 - 6.0 * g.y * g.y + 3.0 * g.y * g.y * g.y, f.y * f.y * f.y) / 6.0;
    let dx = vec4f(-0.5 * g.x * g.x, (1.5 * f.x - 2.0) * f.x, (2.0 - 1.5 * g.x) * g.x, 0.5 * f.x * f.x);
    let dy = vec4f(-0.5 * g.y * g.y, (1.5 * f.y - 2.0) * f.y, (2.0 - 1.5 * g.y) * g.y, 0.5 * f.y * f.y);
    let ddx = vec4f(g.x, 3.0 * f.x - 2.0, 3.0 * g.x - 2.0, f.x);
    let ddy = vec4f(g.y, 3.0 * f.y - 2.0, 3.0 * g.y - 2.0, f.y);
    // Vier Abrufe zu je vier Zellen, auf der Ecke zwischen ihnen. Der Ring laeuft in seiner
    // Textur um.
    let n = f32(ringlage.zellen);
    let ecke = vec2f(((c % ringlage.zellen) + ringlage.zellen) % ringlage.zellen);
    let lo = textureGather(0, ring_hoehen, feld_ring, ecke / n, i);
    let ro = textureGather(0, ring_hoehen, feld_ring, (ecke + vec2f(2.0, 0.0)) / n, i);
    let lu = textureGather(0, ring_hoehen, feld_ring, (ecke + vec2f(0.0, 2.0)) / n, i);
    let ru = textureGather(0, ring_hoehen, feld_ring, (ecke + vec2f(2.0, 2.0)) / n, i);
    // Gegen eine Hoehe in der Mitte, sonst gingen hoch oben Stellen verloren.
    let h0 = lo.y;
    let zeilen = mat4x4f(vec4f(lo.wz, ro.wz) - h0, vec4f(lo.xy, ro.xy) - h0, vec4f(lu.wz, ru.wz) - h0, vec4f(lu.xy, ru.xy) - h0);
    let mitte = vec4f(dot(zeilen[0], ux), dot(zeilen[1], ux), dot(zeilen[2], ux), dot(zeilen[3], ux));
    let quer = vec4f(dot(zeilen[0], dx), dot(zeilen[1], dx), dot(zeilen[2], dx), dot(zeilen[3], dx));
    let biegt = vec4f(dot(zeilen[0], ddx), dot(zeilen[1], ddx), dot(zeilen[2], ddx), dot(zeilen[3], ddx));
    return vec3f(dot(quer, uy), dot(mitte, dy), dot(biegt, uy) + dot(mitte, ddy)) / vec3f(r.weite, r.weite, r.weite * r.weite);
}
fn ring_gefaelle(i: u32, xz: vec2f) -> vec2f { return ring_form(i, xz).xy; }

// Gefaelle des Lands aus denselben Ringen wie seine Hoehe.
fn land_gefaelle(xz: vec2f, breit: f32) -> vec2f {
    var g = vec2f(0.0);
    var rest = 1.0;
    let letzter = ringlage.zahl - 1u;
    for (var i = 0u; i <= letzter; i++) {
        let grob = 1.0 - smoothstep(1.0, 2.0, breit / ringlage.ringe[i].weite);
        let t = select(ring_anteil(i, xz) * grob * rest, rest, i == letzter);
        if t <= 0.0 { continue; }
        g += t * ring_gefaelle(i, xz);
        rest -= t;
        if rest < 1e-3 { break; }
    }
    return g;
}

// `g` ist das Gefaelle des Lands, `o.n` die Normale dazu.
fn land_fels(o: StoffOrt, fels: Stoffwerte, g: vec2f, feuchte: f32, gross: f32, mittel: f32, breit: f32) -> StoffFlaeche {
    let steil = length(g);
    let salz = 0.6 * exp(-max(o.p.y, 0.0) / 9.0);
    // Wie `stoff_bewachsen`, nur steht hier fest, dass es Basalt ist. Die Auswahl aus
    // dem ganzen Katalog machte diesen Shader fuenfmal so gross.
    var bewuchs = stoff_moosfeld(o, StoffStandort(o.n.y, clamp(0.55 * feuchte, 0.0, 1.0), 0.75, salz, 0.8));
    let hoch = o.p.y - bild.meer.x;
    let rand = meeresrand(o.p.xz, hoch);
    bewuchs.eignung = stoff_kuesteneignung(bewuchs.eignung, hoch, rand);
    var h = StoffFlaeche(vec3f(0.05), 0.9, 0.0, 0.0, 0.0);
    if bewuchs.mulden > 0.0 {
        h = stoff_basalt(o, fels.farbe_rauheit.rgb, fels.zweit_tiefe.rgb, fels.farbe_rauheit.a);
        h.farbe = stoff_nass(fels, h.farbe, o.nass);
    }
    h = stoff_bewuchs_mit(h, o, bewuchs);
    // Waende zeigen die Lagen alter Lavastroeme.
    let lage = o.p.y + 2.2 * gross + 0.35 * mittel;
    // Baenke wechseln entlang der Wand und reissen ab, sonst wirken sie wie
    // aufgezogene Streifen.
    let entlang = o.p.xz / 26.0;
    let schicht = rauschen3(vec3f(lage / 6.5 + entlang.x, lage / 2.4 + entlang.y, 31.5)).w;
    let offen_liegt = smoothstep(-0.15, 0.25, flecken(o.p, 17.0, 6.5, breit) + 0.3 * mittel);
    if steil > 1.1 {
        // Wo Regen abrinnt, haelt sich dunkler Belag, von oben bis unten. In
        // Klueften laeuft das Wasser zusammen, dort ist er am dunkelsten.
        let quer = vec2f(-g.y, g.x) / steil;
        let links = normalize(ring_gefaelle(ringlage.zahl - 1u, o.p.xz + 7.0 * quer) + 1e-5);
        let rechts = normalize(ring_gefaelle(ringlage.zahl - 1u, o.p.xz - 7.0 * quer) + 1e-5);
        let kluft = smoothstep(0.10, 0.75, dot(links - rechts, quer));
        let schief = 0.9 * rauschen3(vec3f(o.p.y / 31.0, o.p.xz / 60.0)).w;
        let bahn = rauschen3(vec3f(o.p.xz.x / 4.5 + schief, 5.5, o.p.xz.y / 4.5)).w
            + 0.7 * rauschen3(vec3f(o.p.xz.x / 19.0 + 0.3 * schief, 9.5, o.p.xz.y / 19.0)).w;
        let rinnt = max(0.42 * smoothstep(0.05, 0.60, bahn), 0.62 * kluft * (0.8 + 0.4 * bahn));
        h.farbe *= 1.0 - clamp(rinnt, 0.0, 0.7) * smoothstep(1.1, 2.0, steil) * (1.0 - smoothstep(1.5, 4.5, breit));
    }
    h.farbe *= 1.0 + smoothstep(1.0, 2.2, steil) * (0.50 * schicht * offen_liegt + 0.30 * mittel) + 0.35 * gross;
    return stoff_kueste(h, o, hoch, rand).f;
}
