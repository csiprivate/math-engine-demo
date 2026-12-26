
// --- Rost und Gruenspan -------------------------------------------------------
// Belaege sind kein Metall. Je Bildpunkt entscheidet eine Maske, Zwischenwerte
// entstehen nur am Rand und durch die Filterung.

// Eigene Naesse der Belaege, wie im Katalog.
const STOFF_ROST_NASS = 0.43;
const STOFF_GRUENSPAN_NASS = vec3f(0.4, 0.62, 0.5);

// Rostschicht ueber einer beliebigen Eisenflaeche. `menge` 0..1 ist die Zeit am
// Wetter, `nasszeit` 0..1 sagt, wie frisch der Rost ist.
fn stoff_rost(f: StoffFlaeche, o: StoffOrt, menge: f32, nasszeit: f32) -> StoffFlaeche {
    if menge <= 0.0 { return f; }
    let ort = o.p + o.saat * 17.0;
    let grob = stoff_lagen(ort, vec3f(0.07), 3, o.punkt);
    let narbe = stoff_lagen(ort + 2.0, vec3f(0.013), 4, o.punkt);
    let korn = stoff_rausch(ort + 4.0, vec3f(0.0014), o.punkt);
    // Keime wachsen zu Flaechen zusammen.
    // Der Rand franst aus, mal knapp, mal laeuft er weich ins Metall.
    let fransen = stoff_fransen(ort, o.punkt);
    let keime = StoffRausch(0.7 * grob.wert + 0.6 * narbe.wert + 0.45 * fransen.wert,
        0.5 * grob.fehlt + 0.36 * narbe.fehlt + 0.2 * fransen.fehlt, 0.0);
    let saum = mix(0.05, 0.20, smoothstep(-0.20, 0.20, grob.wert - 0.7 * narbe.wert));
    // Nach einem Drittel der Zeit ist die Flaeche zu. Um jeden Keim laeuft Wasser
    // mit duennem Rost aus.
    let schwelle = mix(0.55, -0.60, smoothstep(0.0, 0.6, menge));
    let da = stoff_deckung(keime, schwelle, saum);
    let hof = stoff_deckung(StoffRausch(grob.wert + 0.8 * narbe.wert, grob.fehlt + 0.6 * narbe.fehlt, 0.0), schwelle - 0.02, 0.20);

    // Lagen: orange Haut, rotbraun, braun, schwarze Innenschicht.
    let alt = smoothstep(0.15, 0.75, menge + 0.9 * grob.wert + 0.5 * narbe.wert);
    var ton = mix(vec3f(0.25, 0.080, 0.025), vec3f(0.13, 0.055, 0.022), alt);
    let frisch = nasszeit * stoff_deckung(grob, 0.08, 0.10) * (1.0 - 0.5 * alt);
    ton = mix(ton, vec3f(0.42, 0.13, 0.025), clamp(frisch, 0.0, 1.0));
    let grube = stoff_deckung(stoff_lagen(ort + 6.0, vec3f(0.0070), 2, o.punkt), 0.30, 0.05);
    ton *= (1.0 + 1.0 * narbe.wert + 0.7 * korn.wert + 0.8 * grob.wert) * (1.0 - 0.5 * grube);
    // Innen ist der Rost alt und dunkel, am Rand jung und gelber.
    let kern = stoff_deckung(keime, schwelle + 0.16, 0.14);
    ton *= mix(vec3f(1.45, 1.75, 1.60), vec3f(0.78, 0.70, 0.75), kern);
    // Blattrost bricht in Schollen aus.
    let blatt = smoothstep(0.55, 0.9, menge);
    var scholle = 0.0;
    if blatt > 0.0 {
        scholle = blatt * stoff_deckung(stoff_lagen(ort + 7.0, vec3f(0.060), 5, o.punkt), 0.24, 0.012);
        ton = mix(ton, vec3f(0.030, 0.025, 0.022), 0.85 * scholle);
    }
    ton = pow(max(ton, vec3f(1e-5)), vec3f(1.0 + STOFF_ROST_NASS * o.nass));
    let dick = 0.0002 + 0.0012 * blatt;
    let h = da * (dick * (1.0 - scholle) + menge * (0.0007 * narbe.glatt - 0.0006 * grube * stoff_formsichtbar(0.0070, o.punkt)) + 0.00025 * korn.glatt);
    var g: StoffFlaeche;
    g.farbe = mix(mix(f.farbe, mix(f.farbe * vec3f(0.62, 0.36, 0.13), vec3f(0.24, 0.115, 0.035) * (1.0 + 1.2 * narbe.wert), 0.6), 0.85 * hof), ton, da);
    g.rauheit = mix(mix(f.rauheit, 0.7, 0.6 * hof), mix(0.90, 0.60, scholle), da);
    g.hoehe = f.hoehe + h;
    g.metall = f.metall * (1.0 - 0.95 * hof) * (1.0 - da);
    g.streu = f.streu + da * stoff_streu(0.0005 * menge, 0.0055, stoff_sichtbar(0.0055, o.punkt));
    return g;
}

// Rostige Laeufer auf Holz, Kalk oder Tuch unter einer Eisenstelle.
fn stoff_rostfahne(farbe: vec3f, deckung: f32) -> vec3f {
    return farbe * mix(vec3f(1.0), vec3f(0.80, 0.50, 0.28), clamp(deckung, 0.0, 1.0));
}

// Eisen aus der Schmiede: Hammerschlaege, blauschwarzer Zunder in Schollen,
// Schlackenfaeden laengs x, Rost nach Alter. Auf blankem Eisen haelt sich Zunder
// nur in den Dellen. `geschmiedet` 0 ist Guss: koernige Sandhaut ohne Schlaege.
fn stoff_eisen(o: StoffOrt, farbe: vec3f, rauheit: f32, metall: f32, geschmiedet: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 17.0;
    let faden = stoff_rausch(ort, vec3f(0.06, 0.0009, 0.0009), o.punkt).wert;
    let fleck = stoff_lagen(ort + 5.0, vec3f(0.045), 4, o.punkt).wert;
    var f: StoffFlaeche;
    if geschmiedet > 0.5 {
        let delle = stoff_dellen(ort, 0.026, 6.0, o.punkt, 81);
        let beule = stoff_wert(ort / vec3f(0.09, 0.05, 0.05), o.punkt / 0.05);
        let schollen = stoff_lagen(ort + 8.0, vec3f(0.018), 6, o.punkt);
        let zunderrand = mix(0.05, 0.22, smoothstep(-0.12, 0.15, fleck));
        let zunder = stoff_deckung(StoffRausch(schollen.wert + 0.8 * (0.17 - delle) + 0.4 * fleck, schollen.fehlt, 0.0),
            mix(-0.52, 0.27, metall), zunderrand);
        // Duenner Zunder zeigt sich zuerst als dunkler Schleier.
        let schleier = stoff_deckung(StoffRausch(fleck + 0.6 * schollen.wert + 0.8 * (0.17 - delle), 0.4 * schollen.fehlt, 0.0), 0.06, 0.28);
        // Feilen und Schleifen laesst Riefen.
        let riefe = stoff_rausch(ort + 3.0, vec3f(0.030, 0.0009, 0.0009), o.punkt).wert * metall
            * smoothstep(-0.05, 0.25, stoff_wert(ort / 0.07 + 13.0, o.punkt / 0.07)) * (1.0 - smoothstep(0.05, 0.3, o.alter));
        let blank = mix(vec3f(0.22, 0.21, 0.20), farbe, metall) * (1.0 + 0.25 * riefe + 0.5 * fleck) * mix(1.0, 0.45, schleier)
            // An der Luft verliert Eisen den Glanz in Tagen.
            * mix(vec3f(1.0), vec3f(0.34, 0.31, 0.28), smoothstep(0.02, 0.12, o.alter));
        let haut = mix(vec3f(0.030, 0.032, 0.038), vec3f(0.048, 0.043, 0.041), smoothstep(-0.1, 0.25, fleck))
            * (1.0 + 0.7 * schollen.wert);
        let r_blank = mix(0.42, rauheit + 0.15 * schleier + 0.18 * smoothstep(0.02, 0.12, o.alter), metall) * (1.0 + 0.5 * riefe + 0.35 * fleck);
        f = StoffFlaeche(mix(blank, haut, zunder), mix(r_blank, 0.52 + 0.25 * schollen.wert, zunder),
            0.0010 * delle + 0.0014 * beule + zunder * (0.00012 + 0.00015 * schollen.wert) + 0.000025 * riefe,
            1.0 - zunder, stoff_streu(0.0003, 0.026, stoff_sichtbar(0.026, o.punkt)));
    } else {
        let sand = stoff_lagen(ort + 8.0, vec3f(0.0045), 3, o.punkt);
        f = StoffFlaeche(farbe * (1.0 + 0.5 * fleck + 0.6 * sand.wert), rauheit * (1.0 + 0.2 * fleck),
            0.00045 * sand.wert + 0.0008 * fleck, metall, stoff_streu(0.0003, 0.0045, stoff_sichtbar(0.0045, o.punkt)));
    }
    var g = stoff_rost(f, o, o.alter, 0.5);
    // Altes Eisen furcht sich entlang der Schlacke wie verwittertes Holz.
    let furche = geschmiedet * smoothstep(0.4, 1.0, o.alter);
    g.hoehe += 0.0008 * furche * faden;
    g.farbe *= 1.0 + 0.4 * furche * faden;
    return g;
}

// Kupfer und Bronze. Erst wird das Metall matt, dann braun, danach waechst
// Gruenspan. Er sammelt sich in Dellen und unter Laeufern, dazwischen bleibt
// dunkles Oxid stehen. `getrieben` 1 mit Hammerdellen, 0 gegossen.
fn stoff_kupfer(o: StoffOrt, farbe: vec3f, braun: vec3f, rauheit: f32, metall: f32, getrieben: f32) -> StoffFlaeche {
    let ort = o.p + o.saat * 17.0;
    let grob = stoff_lagen(ort, vec3f(0.30), 6, o.punkt);
    let punkte = stoff_lagen(ort + 2.0, vec3f(0.010), 4, o.punkt);
    let lauf = stoff_laeufer(ort, o, 0.017, 1.1);
    var delle = 0.17;
    if getrieben > 0.0 { delle = stoff_dellen(ort, 0.017, 11.0, o.punkt, 82); }
    let mulde = 0.17 - delle;

    // Gedaempfter Glanz mit Flecken, dann Oxid ohne Metallwirkung.
    let matt = smoothstep(0.02, 0.30, o.alter + 0.30 * grob.wert + 0.25 * punkte.wert + 0.4 * mulde);
    let anlauf = StoffRausch(grob.wert + 0.5 * lauf.wert + 0.3 * punkte.wert, grob.fehlt + 0.25 * lauf.fehlt + 0.09 * punkte.fehlt, 0.0);
    let oxid = stoff_deckung(anlauf, mix(0.60, -0.75, smoothstep(0.08, 0.50, o.alter)), 0.14);
    let schwarz = stoff_deckung(StoffRausch(0.4 * punkte.wert - 0.9 * lauf.wert + 0.5 * grob.wert, 0.16 * punkte.fehlt + 0.81 * lauf.fehlt, 0.0), -0.02, 0.30);
    let dunkel = mix(braun * 1.35, vec3f(0.030, 0.021, 0.016), 0.75 * schwarz) * (1.0 + 0.7 * punkte.wert);
    var c = mix(farbe * mix(vec3f(1.0), vec3f(0.42, 0.26, 0.19), matt), dunkel, oxid);

    // Vier Toene nach Dicke: oliv am Rand, dunkelgruen, dichte Kruste und
    // ausgewaschene helle Bahnen.
    let feld = StoffRausch(0.55 * grob.wert + 0.85 * lauf.wert + 0.30 * punkte.wert + 0.6 * mulde,
        0.30 * grob.fehlt + 0.72 * lauf.fehlt + 0.09 * punkte.fehlt, 0.0);
    let grenze = mix(0.62, -0.32, smoothstep(0.3, 0.95, o.alter));
    // Der Rand ist mal scharf, mal laeuft er als Schleier ins Oxid aus.
    let fransen = stoff_lagen(ort + 12.0, vec3f(0.0042), 3, o.punkt);
    let rand = StoffRausch(feld.wert + 0.35 * fransen.wert, feld.fehlt + 0.12 * fransen.fehlt, 0.0);
    let weit = 0.05 + 0.22 * smoothstep(-0.2, 0.3, grob.wert - 0.6 * punkte.wert);
    let oliv = max(0.65 * stoff_deckung(rand, grenze - weit, weit), stoff_deckung(rand, grenze - 0.03, 0.05));
    let gruen = stoff_deckung(rand, grenze + 0.02, 0.07);
    let dicht = stoff_deckung(feld, grenze + 0.20, 0.07);
    let bahn = gruen * stoff_deckung(lauf, 0.17, 0.05);
    var ton = mix(vec3f(0.085, 0.100, 0.055), vec3f(0.050, 0.200, 0.150), gruen);
    ton = mix(ton, vec3f(0.110, 0.370, 0.300), dicht);
    ton = mix(ton, vec3f(0.360, 0.600, 0.520), 0.75 * bahn);
    // Gegossene Bronze traegt eine dunklere Schicht.
    ton *= mix(vec3f(0.72, 0.66, 0.66), vec3f(1.0), getrieben) * (1.0 + 0.9 * punkte.wert);
    c = mix(c, ton * mix(vec3f(1.0), STOFF_GRUENSPAN_NASS, o.nass), oliv);
    let r = mix(mix(rauheit * (1.0 + 0.4 * grob.wert), 0.48, max(0.7 * matt, oxid)), 0.88, oliv);
    let h = getrieben * 0.00045 * delle + 0.00006 * punkte.wert + gruen * (0.00012 + 0.00035 * punkte.wert) + 0.00015 * dicht;
    return StoffFlaeche(c, r, h, metall * (1.0 - 0.75 * oxid) * (1.0 - oliv),
        getrieben * stoff_streu(0.0002, 0.017, stoff_sichtbar(0.017, o.punkt)));
}
