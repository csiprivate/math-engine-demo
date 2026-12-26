
// --- Bewuchs am Meer ----------------------------------------------------------
// Baender auf Fels an der Wasserlinie: unten Algenrasen, darueber Seepocken, im Spritzwasser
// eine schwarze Kruste. Braucht `Meeresrand` und die Werte aus `kueste_wgsl`.

// Flechten vertragen kein staendiges Spritzwasser und wachsen nicht im Meer.
fn stoff_kuesteneignung(e: StoffEignung, hoch: f32, rand: Meeresrand) -> StoffEignung {
    var g = e;
    let frei = mix(1.0, smoothstep(0.8, 1.5, hoch / rand.spritzt), rand.nah);
    g.grau *= frei;
    g.orange *= frei;
    return g;
}

struct StoffKueste {
    f: StoffFlaeche,
    // Anteil, auf dem kein glatter Wasserfilm steht.
    matt: f32,
}

// Stufe von `von` nach `bis`. Ist ein Bildpunkt hoeher als das Band, wird sie breiter.
fn kueste_stufe(von: f32, bis: f32, x: f32, punkt: f32) -> f32 { return smoothstep(von - 0.5 * punkt, bis + 0.5 * punkt, x); }

// `hoch` ueber dem ruhenden Meer in m. Wo nichts waechst, kostet es nur den Vergleich.
fn stoff_kueste(f: StoffFlaeche, o: StoffOrt, hoch: f32, rand: Meeresrand) -> StoffKueste {
    var aus = StoffKueste(f, 0.0);
    if rand.nah <= 0.0 || hoch > 1.8 * rand.spritzt { return aus; }
    let gross = stoff_lagen(o.p + 47.0, vec3f(0.9), 3, stoff_fernpunkt(o.punkt));
    let fein = stoff_lagen(o.p + 19.0, vec3f(0.07), 3, o.punkt);
    // Die Grenzen folgen dem Relief und zacken aus. In Mulden steht das Wasser laenger.
    let mulde = clamp(-f.hoehe / 0.008, -0.6, 0.8);
    let fleck = StoffRausch(gross.wert + 0.5 * fein.wert + 0.12 * mulde, gross.fehlt + 0.25 * fein.fehlt, 0.0);
    let h = hoch + 0.35 * rand.steigt * gross.wert - 0.05 * rand.steigt * mulde;
    // 0 am ruhenden Meer, 1 so hoch wie Flut und Wellen kommen, `s` so hoch wie das Spritzwasser.
    let z = h / rand.steigt;
    let s = h / rand.spritzt;
    let pz = o.punkt / rand.steigt;
    let ps = o.punkt / rand.spritzt;

    // Blaualgen, wo es oft spritzt und wieder trocknet. Der Grund schimmert durch.
    let kruste_da = kueste_stufe(0.25, 0.75, z, pz) * (1.0 - kueste_stufe(0.65, 1.30, s, ps)) * rand.nah;
    let kruste = stoff_deckung(fleck, mix(0.55, -0.42, kruste_da), 0.10) * smoothstep(0.0, 0.2, kruste_da);
    aus.f.farbe = mix(aus.f.farbe, aus.f.farbe * 0.15 + stoff_nass(KUESTE_KRUSTE, mix(KUESTE_KRUSTE.farbe_rauheit.rgb, KUESTE_KRUSTE.zweit_tiefe.rgb, 0.85), o.nass), 0.92 * kruste);
    aus.f.rauheit = mix(aus.f.rauheit, KUESTE_KRUSTE.farbe_rauheit.a, kruste);

    // Algenrasen, unter Wasser lueckig. Alter ist braun, junger oliv.
    let alge_da = (1.0 - kueste_stufe(0.15, 0.85, z, pz)) * mix(0.62, 1.0, smoothstep(-2.5, -0.8, z)) * rand.nah;
    let alge = stoff_deckung(fleck, mix(0.60, -0.30, alge_da), 0.12) * smoothstep(0.0, 0.2, alge_da);
    if alge > 0.0 {
        // Jede Welle macht ihn wieder nass, auch wo der Fels daneben schon trocken ist.
        let nass = max(o.nass, 0.85 * (1.0 - kueste_stufe(0.4, 1.1, z, pz)));
        let faden = stoff_naepfe(o.p, 0.007, o.punkt);
        let braun = smoothstep(-0.22, 0.28, fein.wert - 0.6 * gross.wert);
        let ton = mix(KUESTE_ALGE.farbe_rauheit.rgb, KUESTE_ALGE.zweit_tiefe.rgb, braun) * (0.50 + faden);
        aus.f.farbe = mix(aus.f.farbe, stoff_nass(KUESTE_ALGE, ton, nass), 0.92 * alge);
        aus.f.rauheit = mix(aus.f.rauheit, mix(KUESTE_ALGE.farbe_rauheit.a, 0.35, nass), alge);
        aus.f.hoehe += alge * (0.0015 + 0.0020 * faden * stoff_formsichtbar(0.007, o.punkt));
        aus.f.streu += alge * stoff_streu(0.0010, 0.007, stoff_sichtbar(0.007, o.punkt));
    }

    // Seepocken in Gruppen zwischen beiden, innen dicht, am Rand einzeln.
    let pocke_da = kueste_stufe(-0.25, 0.20, z, pz) * (1.0 - kueste_stufe(0.55, 0.95, z, pz)) * rand.nah;
    let dicht = stoff_deckung(StoffRausch(0.5 * fein.wert - gross.wert + 0.10 * mulde, fleck.fehlt, 0.0), mix(0.60, 0.13, pocke_da), 0.10) * smoothstep(0.0, 0.2, pocke_da);
    if dicht > 0.0 {
        let weite = 0.013;
        let an = stoff_sichtbar(weite, o.punkt) * stoff_nah(o.punkt);
        // Mittel ueber die Kugeln der Zellen, so viel bleibt in der Ferne.
        let r_mittel = 0.425 * mix(0.6, 1.0, dicht);
        var da = min(4.4 * r_mittel * r_mittel * r_mittel * (0.15 + 0.85 * dicht), 1.0);
        var hell = 0.72;
        if an > 0.0 {
            let c = stoff_zellen(o.p / weite, 57);
            let r = (0.30 + 0.25 * c.wahl.y) * mix(0.6, 1.0, dicht);
            let b = max(0.6 * o.punkt / weite, 0.04);
            let sitzt = step(c.wahl.x, 0.15 + 0.85 * dicht) * (1.0 - smoothstep(r - b, r + b, c.mitte));
            // Kegel mit dunkler Oeffnung.
            let oben = clamp(1.0 - c.mitte / r, 0.0, 1.0);
            let rund = max(b / r, 0.06);
            let loch = smoothstep(0.62 - rund, 0.62 + rund, oben) * stoff_sichtbar(0.006, o.punkt);
            da = mix(da, sitzt, an);
            hell = mix(hell, (0.70 + 0.45 * oben) * (1.0 - 0.8 * loch) * (0.85 + 0.3 * c.wahl.z), an);
            aus.f.hoehe += sitzt * weite * 0.35 * (oben - 0.5 * oben * oben * oben) * stoff_formsichtbar(weite, o.punkt);
        }
        // Alte sind von Algen gefaerbt, nur junge fast weiss.
        let ton = mix(KUESTE_POCKE.farbe_rauheit.rgb, KUESTE_POCKE.zweit_tiefe.rgb, mix(0.50, 0.85, alge)) * hell;
        aus.f.farbe = mix(aus.f.farbe, stoff_nass(KUESTE_POCKE, ton, o.nass), da);
        aus.f.rauheit = mix(aus.f.rauheit, KUESTE_POCKE.farbe_rauheit.a, da);
        aus.f.streu += da * stoff_streu(0.0045, weite, stoff_formsichtbar(weite, o.punkt));
        aus.matt = 0.9 * da;
    }
    return aus;
}
