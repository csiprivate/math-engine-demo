// Land ausserhalb des gerechneten Gebiets. Setzt gemeinsam und felder voraus.

// `ab` und `bis`: eigene Gruppen im Kennungspuffer.
struct Direkt { stufe: u32, ab: u32, bis: u32 }
var<immediate> direkt: Direkt;

// Woraus eine Bodenart besteht. `erde`: Humus, Eisen, Kruemel in m, Laub, wie in
// `StoffBoden`. `teile`: Anteil Erde, Fels, Sand und darin dunkler Sand.
struct Zutat { erde: vec4f, teile: vec4f }
struct Zutaten { arten: array<Zutat, 16>, fels: Stoffwerte, sand: vec4f }

// xy Ecke, z Quadgroesse in m, w 1 bei gleitender Detailstufe.
@group(2) @binding(0) var<storage, read> stuecke: array<vec4f>;
@group(2) @binding(1) var<uniform> ansicht: vec4f;
@group(2) @binding(2) var<uniform> zutaten: Zutaten;

// Unter dem Rand des Gebiets sinkt das Land weg, dort zeichnet der Sand. Es beginnt damit
// erst zwei Quadrate weiter innen, und der Sand taucht an der Kante unter das Land. Beide
// Flaechen kreuzen sich so, ihre Netze passen dort nicht aufeinander.
fn unter_sand(xz: vec2f, k: u32) -> f32 {
    return (bis_rand(xz, bild.bereich.xy) - 2.0 * stuecke[k].z) / UNTERLAGE;
}
// Wo gegraben wurde, geht das Land mit hinunter, sonst verdeckte es die Grube oder liesse einen
// Spalt. Weiter innen liegt es so tief, dass keine Grube darauf stoesst.
fn hoehe_am_rand(xz: vec2f, k: u32) -> f32 {
    let innen = unter_sand(xz, k);
    var h = land_hoehe(xz);
    if im_gebiet(xz) { h = min(h, boden_hoehe(xz)); }
    return h - 0.4 * clamp(innen, 0.0, 1.0) - 4.0 * clamp(innen - 1.0, 0.0, 1.0);
}

struct LandAus {
    // Zwei Zuege zeichnen dasselbe Netz und vergleichen die Tiefe.
    @builtin(position) @invariant pos: vec4f,
    @location(0) xz: vec2f,
    @location(1) @interpolate(flat) stueck: u32,
}

@vertex fn land_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> LandAus {
    let xz = netz_ort(i, k);
    let p = vec3f(xz.x, hoehe_am_rand(xz, k), xz.y);
    return LandAus(bild.proj_sicht * vec4f(p, 1.0), xz, k);
}
@vertex fn land_schatten(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> @builtin(position) vec4f {
    let xz = netz_ort(i, k);
    return bild.schatten[direkt.stufe] * vec4f(xz.x, hoehe_am_rand(xz, k), xz.y, 1.0);
}

// Zutaten und die Lage zu Bach oder Lagune aus den vier Zellen ringsum.
struct Ringboden { zutat: Zutat, wasserlage: f32 }
fn ring_zutat(i: u32, xz: vec2f) -> Ringboden {
    let r = ringlage.ringe[i];
    let q = (xz - r.null_ort) / r.weite - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    var summe = Zutat(vec4f(0.0), vec4f(0.0));
    var lage = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let z = textureLoad(ring_boden, ring_zelle(r, c + o), i, 0);
        let arten = u32(z.x * 255.0 + 0.5);
        let a = zutaten.arten[arten & 15u];
        let b = zutaten.arten[arten >> 4u];
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        summe.erde += w * mix(a.erde, b.erde, z.y);
        summe.teile += w * mix(a.teile, b.teile, z.y);
        lage += w * wasserlage_lesen(z.zw);
    }
    // Das ganze Blatt fuehrt dort Pflanzendecke und Feuchte.
    return Ringboden(summe, select(lage, -UFERHOCH, i + 1u == ringlage.zahl));
}

// Sand wie im gerechneten Gebiet, sonst gaebe es dort eine Kante. So viel vom Ton
// schlucken dort Rippeln und Koerner im Bild.
const SANDANTEIL = vec3f(0.885, 0.876, 0.870);

// Ein Stueck hat vier Gruppen zu 128 Dreiecken, die Folge der Ecken steht in netz.rs.
@fragment fn land_kennung(e: LandAus, @builtin(primitive_index) nr: u32) -> @location(0) u32 {
    if unter_sand(e.xz, e.stueck) > 1.0 { discard; }
    return kennung_packen(direkt.ab + e.stueck * 4u + (nr >> 7u), nr & 127u);
}

// Rechnet jeden sichtbaren Bildpunkt genau einmal, verdeckte Haenge kosten nichts.
@fragment fn land_farbe(@builtin(position) pos: vec4f) -> BildAus {
    let e = sichtpunkt(vec2i(pos.xy), Eigene(direkt.ab, direkt.bis));
    if !e.noetig { discard; }
    let xz = e.ort.xz;
    // Gerechnete Wellen gibt es nur in der Ankerbucht, sie wandert nicht mit.
    let innen = bis_rand(xz, bild.bereich.xy);
    let dx = e.rechts;
    let dy = e.unten;
    let breit = max(length(dx), length(dy));
    // Schraeg gesehen zaehlt die Mitte aus beiden Richtungen.
    let punkt = max(sqrt(breit * min(length(dx), length(dy))), 0.25 * breit);
    stoff_flach = breit / punkt;

    let fleck = flecken_aus(flecken_lagen(e.ort, breit), breit);
    let gross = fleck.x;
    let mittel = fleck.y;
    let klein = flecken(e.ort, 0.19, 4.5, breit);

    // Gefaelle und Zutaten aus denselben Ringen wie die Hoehe.
    var g = vec2f(0.0);
    var mulde = 0.0;
    var wasserlage = 0.0;
    var zutat = Zutat(vec4f(0.0), vec4f(0.0));
    var rest = 1.0;
    let letzter = ringlage.zahl - 1u;
    for (var i = 0u; i <= letzter; i++) {
        // Zu feine Ringe flimmerten in der Ferne.
        let grob = 1.0 - smoothstep(1.0, 2.0, breit / ringlage.ringe[i].weite);
        let t = select(ring_anteil(i, xz) * grob * rest, rest, i == letzter);
        if t <= 0.0 { continue; }
        let form = ring_form(i, xz);
        g += t * form.xy;
        // In m gegen das Mittel ringsum, damit jeder Ring gleich viel zaehlt.
        mulde += t * form.z * ringlage.ringe[i].weite;
        let z = ring_zutat(i, xz);
        zutat.erde += t * z.zutat.erde;
        zutat.teile += t * z.zutat.teile;
        wasserlage += t * z.wasserlage;
        rest -= t;
        if rest < 1e-3 { break; }
    }
    let steil = length(g);
    let flach_n = normalize(vec3f(-g.x, 1.0, -g.y));
    let decke = decke_bei_ort(xz);
    let krone = kronen_bei(xz);
    let feuchte = erd_feuchte(decke.y, krone);
    // So hoch laufen die Wellen auf, wo das Meer gerechnet wird, daneben laeuft der nasse
    // Streifen aus, so weit wie `auflaufsaum` im Paket `sand`. Sonst gibt es keine Brandung, und der Strand ist so weit feucht wie der
    // Sand in Ruhe, siehe `ruhefeuchte` im Paket `sand`.
    // Er laeuft ungleichmaessig aus, sonst stuende dort ein Strich.
    let brandung = meer_genetzt() * (1.0 - smoothstep(0.0, 16.0, -meerrand(xz).x + 5.0 * gross + 2.0 * mittel));
    let auflauf = 0.52 * brandung;
    // Neben Bach und Lagune zieht das Wasser eine Handbreit in den Boden hoch.
    let ufernass = erd_ufernass(wasserlage, mittel, klein);
    let seenass = 1.0 - smoothstep(auflauf, auflauf + mix(0.38, 0.20, brandung), e.ort.y + 0.05 * mittel);
    let nass = max(seenass, ufernass);

    // An steilen Stellen kommt der Fels durch, fleckweise und nicht entlang einer Linie.
    // Wurzeln halten den Boden laenger.
    let durch = zutat.teile.x * smoothstep(0.75, 1.45, steil - 0.45 * krone + 0.45 * gross + 0.35 * mittel);
    zutat.teile.x -= durch;
    zutat.teile.y += durch;
    zutat.erde *= 1.0 - durch;
    // Wo Sand und Fels sich mischen, liegt der Sand in den Mulden, Kuppen weht es frei.
    let misch = min(zutat.teile.y, zutat.teile.z);
    let weht = misch * clamp(1.2 * mulde + 0.5 * mittel + 0.35 * klein, -0.9, 0.9);
    zutat.teile.y -= weht;
    zutat.teile.z += weht;

    let unter = unter_kronen(krone, gross, mittel, steil);
    zutat.erde = mix(zutat.erde, WALDERDE * (zutat.teile.x + zutat.teile.y + zutat.teile.z), unter * (1.0 - durch));

    let o = StoffOrt(e.ort, flach_n, punkt, 0.37, 0.6, 0.6 * nass, vec3f(0.0, -1.0, 0.0));
    // Loser Boden liest seine Muster von oben. Mit der Flaechennormale drehten sich
    // ihre Achsen nach der Falllinie um den Nullpunkt der Welt, und weit draussen
    // verzoege das Laub zu Wirbeln.
    let oben = StoffOrt(o.p, vec3f(0.0, 1.0, 0.0), o.punkt, o.saat, o.alter, o.nass, o.unten);
    var w = stoff_grenze(o, zutat.teile.xyz);
    w = mix(w, zutat.teile.xyz / max(zutat.teile.x + zutat.teile.y + zutat.teile.z, 1e-6), 0.85 * erd_weich(punkt));
    var f = StoffFlaeche(vec3f(0.0), 0.0, 0.0, 0.0, 0.0);
    let b = zutat.erde / max(zutat.teile.x + zutat.teile.y + zutat.teile.z, 1e-3);
    let lage = waldboden_bei(xz);
    let regen = erd_regen(e.ort, flach_n, breit, krone);
    let pfuetze = erd_pfuetze(xz, 0.0, steil) * (1.0 - w.z);
    let boden = erd_am_wasser(erd_beregnet(erd_boden(b, feuchte, gross, mittel, steil, lage, krone), regen), pfuetze);
    if w.y > 0.0 {
        f = land_fels(o, zutaten.fels, g, feuchte, gross, mittel, breit);
    }
    let umfeld = erd_umfeld(e.ort, punkt, vec3f(gross, mittel, klein), decke, krone, wasserlage);
    if w.x > 0.0 {
        var erde: StoffFlaeche;
        if erd_verdeckt(umfeld, 1.0) { erde = stoff_erde_fern(oben, boden, gross); } else { erde = stoff_boden(oben, boden); }
        f = stoff_schicht(f, erde, w.x / max(w.x + w.y, 1e-6), o);
    }
    var sandnass = 0.0;
    if w.z > 0.0 {
        let dunkel = clamp(zutat.teile.w / max(zutat.teile.z, 1e-3), 0.0, 1.0);
        // Nass rechnet sich der Ton wie im Paket `sand` (`nassfarbe`), sonst stuende
        // am Rand des Gebiets eine Kante.
        let sandton = zutaten.sand.xyz * SANDANTEIL;
        let h = stoff_sand(StoffOrt(o.p, oben.n, o.punkt, o.saat, o.alter, 0.0, o.unten), StoffSand(dunkel, mix(0.35, 0.10, dunkel), 0.0006, sandton));
        // Schwach verwehter Sand, Tritte gibt es hier keine. Im gerechneten Gebiet formt ihn das Paket `sand`,
        // dorthin laeuft das aus.
        let dellen = 0.15 * smoothstep(2.0, 25.0, -innen) * (1.0 - nass) * (1.0 - smoothstep(0.03, 0.10, breit));
        let form = stoff_sandform(oben, dellen);
        let trocken = h.farbe * (1.0 + 0.07 * gross + 0.05 * mittel);
        // Regen naesst wie im Paket `sand`.
        if bild.nass[NASS_SAND].x + bild.nass[NASS_SAND].y > 0.0 {
            let r = regen_nass_fein(NASS_SAND, flach_n, e.ort, breit, regen_frei(e.ort, flach_n, 0.0, 0.2));
            sandnass = (0.58 + 0.85 * r.y) * r.x;
        }
        let satt = smoothstep(0.72, 0.98, sandnass);
        let grad = max(0.70 * nass, 0.18 * smoothstep(0.05, 0.16, sandnass) + 0.25 * smoothstep(0.12, 0.58, sandnass) + 0.22 * satt);
        let ton = trocken * (1.0 - 0.02 * nass) * (1.0 - grad) / (1.0 - grad * stoff_sandmittel(dunkel, sandton));
        f = stoff_schicht(f, StoffFlaeche(ton, mix(h.rauheit, 0.45, max(nass, satt)), h.hoehe + form, h.metall, h.streu), w.z, o);
    }
    f.farbe *= mix(vec3f(1.0), erd_grundton(wasserlage), w.z);
    // Nur der Kiesboden am Bach hat so grobe Kruemel. Die groesseren Steine sind Koerper.
    let kies = erd_kiesanteil(b.z, wasserlage + 0.10 * mittel) * w.z;
    if kies > 0.02 {
        let auf = erd_kies(f, xz, breit, kies, wasserlage, mittel, klein, nass);
        f = auf.f;
        g += auf.g;
    }
    // Laub liegt auf allem und laeuft in den Sand aus.
    let laubig = b.w * laub_bei(krone);
    if laubig > 0.0 {
        f = erd_moder(f, oben, erd_moderlage(oben, laubig, lage), boden.feuchte);
        f = erd_laub_auf(f, oben, erd_laub(boden, laubig, mittel, punkt, lage, regen));
    }

    // Trockener Sand traegt Windrippeln, dazu flache Mulden und Tritte des Regens.
    let sandig = w.z * (1.0 - nass) * (1.0 - smoothstep(0.35, 0.7, steil));
    if sandig > 0.0 {
        let klar = 1.0 - smoothstep(vec3f(0.02, 0.07, 0.25), vec3f(0.05, 0.21, 0.80), vec3f(breit));
        if klar.x > 0.0 {
            // Lagen von 0,9 und 0,225 m aus einem Abruf.
            let wellig = stoff_abruf(vec3f(xz / 0.9, 13.5), breit / 0.9);
            let lauf = dot(xz, WIND_RICHTUNG) + 0.16 * wellig.x + 0.05 * wellig.z;
            let flur = smoothstep(-0.25, 0.35, stoff_wert(vec3f(xz / 6.3, 15.5), breit / 6.3) + 0.3 * mittel);
            let phase = 6.283185 * lauf / 0.105;
            // Flach im Luv, steil im Lee.
            let form = cos(phase) + 0.35 * cos(2.0 * phase + 0.6);
            // Nasser Sand weht nicht, und die Tropfen schlagen die Kaemme flach.
            let weht = 1.0 - smoothstep(0.12, 0.58, sandnass);
            g += sandig * weht * flur * 0.16 * form * klar.x * WIND_RICHTUNG;
        }
        if klar.y > 0.0 { g += sandig * 0.06 * klar.y * stoff_schub(vec3f(xz / 0.42, 17.5), breit / 0.42).xy; }
        if klar.z > 0.0 { g += sandig * 0.09 * klar.z * stoff_schub(vec3f(xz / 1.6, 16.5), breit / 1.6).xy; }
        f.farbe *= 1.0 + sandig * (0.10 * klein + 0.08 * mittel);
    }

    let wiese = erd_wiese_auf(f, o, breit, umfeld, w.z, 1.0);
    f = wiese.f;
    g += wiese.g;
    f = stoff_fertig(f);
    var n = sichtpunkt_normale(e, normalize(vec3f(-g.x, 1.0, -g.y)), f.hoehe);
    if !e.eigen { discard; }

    // Am Wasser ist der Boden dunkel, Bach und Lagune zeichnet suesswasser.wgsl darueber.
    // Nassen Sand dunkelt schon der Stoff selbst ab.
    f.farbe *= mix(vec3f(1.0), UFERDUNKEL, nass * (1.0 - w.z));
    // Regen auf Fels und Wiese. Erde, Laub und Sand dunkelt er schon oben.
    let uebrig = 1.0 - (w.x + w.z) * (1.0 - wiese.deckt);
    f.farbe *= mix(vec3f(1.0), vec3f(0.60, 0.57, 0.54), uebrig * regen.x * (1.0 - 0.6 * nass));
    f.farbe = erd_unter_wasser(f.farbe, pfuetze);
    n = erd_wasserflaeche(n, e.ort, pfuetze, krone, dx.xz, dy.xz);
    return BildAus(vec4f(clamp(f.farbe, vec3f(0.0), vec3f(1.0)), clamp(mix(wiese.offen, 1.0, pfuetze.z), 0.2, 1.0)), okta_packen(n),
        vec4f(f.rauheit, max(0.35 * max(nass, w.z * smoothstep(0.35, 0.95, sandnass)), max(erd_glanz(regen, n), max(erd_spiegel(pfuetze), erd_schlammglanz(w.x * (1.0 - wiese.deckt) * (1.0 - umfeld.alt), wasserlage)))), 0.0, erd_kennung(pfuetze)), bewegung_von(e.ort, e.ort));
}
