// --- Halb zersetztes Laub und Zweige -------------------------------------------------
// Liegt zwischen Erde und frischem Laub: Bruchstuecke, Blattgerippe und Krumen, dunkel und
// feucht. `menge` und `zweige` je 0 bis 1, `nass` wie bei Laub. Farben geschaetzt nach
// gestein-boden.md 2.15.

const STOFF_MODERMITTEL = vec3f(0.067, 0.0425, 0.0235);

// Wie weit Moder den Grund deckt. Bei `da` 1 ist vom Grund nichts mehr zu sehen, wer das
// vorher weiss, braucht ihn nicht zu rechnen.
struct StoffModerlage { menge: f32, zweige: f32, da: f32, krume: StoffRausch, fleck: f32 }
fn stoff_moderlage(o: StoffOrt, menge: f32, zweige: f32) -> StoffModerlage {
    var m = StoffModerlage(menge, zweige, 0.0, StoffRausch(0.0, 0.0, 0.0), 0.0);
    if menge <= 0.0 { return m; }
    let ort = o.p + o.saat * 23.0;
    // Die Lage laeuft in Krumen aus, nicht entlang einer Linie.
    m.krume = stoff_lagen(ort + 111.0, vec3f(0.021), 3, o.punkt);
    let fleck = stoff_lagen(ort + 113.0, vec3f(0.24), 3, o.punkt);
    m.fleck = fleck.wert;
    let feld = StoffRausch(fleck.wert + 0.55 * m.krume.wert, fleck.fehlt + 0.30 * m.krume.fehlt, 0.0);
    m.da = smoothstep(0.0, 0.05, menge) * stoff_deckung(feld, mix(0.62, -0.62, menge), 0.08);
    return m;
}

fn stoff_moder_auf(f: StoffFlaeche, o: StoffOrt, lage: StoffModerlage, nass: f32) -> StoffFlaeche {
    var g = f;
    let ort = o.p + o.saat * 23.0;
    let w = ort * stoff_bodenachsen(o);
    let lang = o.punkt * stoff_flach;
    let dunkler = mix(vec3f(1.0), vec3f(0.52, 0.49, 0.47), smoothstep(0.0, 0.8, nass));
    let zweige = lage.zweige;
    let da = lage.da;
    if da > 0.0 {
        let krume = lage.krume;
        var ton = STOFF_MODERMITTEL * (1.0 + 1.3 * krume.wert + 0.7 * lage.fleck);
        var h = 0.0045 * krume.glatt;
        for (var k = 0; k < 2; k++) {
            let zelle = select(0.024, 0.047, k == 1);
            let an = stoff_sichtbar(0.4 * zelle, o.punkt);
            if an <= 0.0 { continue; }
            let z = stoff_fund_nah(stoff_dreh(0.5 + 1.3 * f32(k)) * w / zelle, 190 + k);
            if z.wahl.x > 0.75 { continue; }
            let q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
            let l = zelle * (0.55 + 0.40 * z.wahl.y);
            let breit = l * (0.36 + 0.25 * fract(5.3 * z.wahl.z));
            // Fast alle sind zerbrochen.
            let riss = normalize(z.wahl.xy - 0.5 + 1e-4);
            let zahn = 0.22 * breit * stoff_wert(vec3f(q / (0.35 * breit), 7.0 * z.wahl.y), 2.9 * o.punkt / breit);
            let d = min(stoff_blattrand(q, l, breit), dot(q, riss) + l * (0.04 + 0.45 * fract(3.7 * z.wahl.y))) + zahn;
            let liegt = an * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
            let rippen = max(stoff_linie(abs(q.y), 0.0004, o.punkt), 0.6 * stoff_sichtbar(0.10 * l, o.punkt) * pow(0.5 + 0.5 * cos(6.283185 * (q.x - 0.7 * abs(q.y)) / (0.09 * l)), 6.0));
            // Vom Gerippe sind nur die Adern uebrig, sonst ist das Stueck noch ganz.
            let gerippe = step(0.72, fract(11.3 * z.wahl.z));
            let stueck = STOFF_MODERMITTEL * mix(0.75, 2.60, fract(7.9 * z.wahl.y) * fract(7.9 * z.wahl.y)) * (1.0 + 0.25 * rippen);
            let netz = mix(ton, vec3f(0.17, 0.125, 0.080), 0.75 * rippen);
            ton = mix(ton * (1.0 - 0.35 * an * exp(-max(-d, 0.0) / 0.0016) * (1.0 - liegt)), mix(stueck, netz, gerippe), liegt);
            h += liegt * (1.0 - gerippe) * stoff_formsichtbar(breit, lang) * (0.0010 + 0.0016 * z.wahl.y);
        }
        g.farbe = mix(g.farbe, ton * dunkler, da);
        g.rauheit = mix(g.rauheit, mix(0.92, 0.80, smoothstep(0.35, 0.9, nass)), da);
        // Vom Grund bleibt unter der Lage auch in der Form nichts.
        g.hoehe = f.hoehe * (1.0 - da) + da * h;
        stoff_dunkel *= 1.0 - da;
        g.metall *= 1.0 - da;
        g.streu *= 1.0 - da;
    }
    // Zweige von 2 bis 8 mm, krumm und zur Spitze duenner.
    for (var k = 0; k < 2; k++) {
        let zelle = select(0.15, 0.36, k == 1);
        let an = stoff_sichtbar(select(0.007, 0.012, k == 1), o.punkt);
        if an <= 0.0 || zweige <= 0.0 { continue; }
        let z = stoff_fund_nah(stoff_dreh(0.9 + 1.1 * f32(k)) * w / zelle, 195 + k);
        if z.wahl.x > 1.15 * zweige { continue; }
        let q = stoff_dreh(6.283185 * z.wahl.z) * (z.weg * zelle);
        let halb = select(0.0010 + 0.0014 * z.wahl.y, 0.0017 + 0.0028 * z.wahl.y, k == 1);
        let weit = zelle * (0.22 + 0.25 * fract(7.7 * z.wahl.y));
        let quer = q.y + 0.06 * zelle * sin(q.x * 5.0 / zelle + 6.0 * z.wahl.z) + 0.25 * halb * stoff_wert(vec3f(q.x / 0.02, 3.0, 9.0 * z.wahl.y), o.punkt / 0.02);
        let dick = halb * (0.70 - 0.30 * q.x / weit);
        let d = min(dick - abs(quer), weit - abs(q.x));
        let da = an * smoothstep(-0.5 * o.punkt, 0.5 * o.punkt, d);
        let rund = sqrt(clamp(1.0 - quer * quer / (dick * dick), 0.0, 1.0));
        g.farbe *= 1.0 - 0.45 * an * (1.0 - da) * exp(-max(-d, 0.0) / 0.0025);
        g.farbe = mix(g.farbe, mix(vec3f(0.105, 0.075, 0.052), vec3f(0.235, 0.185, 0.135), z.wahl.z) * (0.55 + 0.55 * rund) * dunkler, da);
        g.hoehe += da * dick * rund * stoff_formsichtbar(2.0 * halb, lang);
    }
    return g;
}
