// Weisses auf offener See: Schaumkoepfe, Streifen im Wind, im Orkan die ganze Flaeche.
// Setzt `ort.wgsl`, `wellen_lesen.wgsl` und `schaum_lesen.wgsl` voraus.

// Wie stark die Flaeche an den Kaemmen zusammengeschoben wird, x von den kurzen und
// y von den langen Wellen. Wo es zu viel wird, brechen sie.
fn stauchung(xz: vec2f, fuss: f32, da: f32) -> vec2f {
    var kurz = 0.0;
    for (var k = 0; k < 2; k++) {
        let stufe = log2(max(fuss * 256.0 / KACHEL[k], 1.0));
        kurz -= textureSampleLevel(wellen_hoehe, wellen_filter, kachel_uv(xz, k), k, stufe).w;
    }
    if da <= 0.0 { return vec2f(kurz, 0.0); }
    let stufe = log2(max(fuss * 256.0 / LANGE_KACHEL, 1.0));
    return vec2f(kurz, -da * textureSampleLevel(wellen_hoehe, wellen_filter, xz / LANGE_KACHEL, KACHELN, stufe).w);
}

// Staerke des Winds am Ort gegenueber der offenen See. Hinter Bergen, Klippen und
// Schiffen legen sich die kurzen Wellen, die langen laufen durch. x vom Land, y von
// den Schiffen.
fn lee_bei(xz: vec2f) -> vec2f {
    let wind = netz.see.zw;
    return vec2f(min(length(landwind(wind, xz, wind)), 1.3), schiff_lee(xz, wind));
}

// Anteil der Flaeche unter Schaumkoepfen nach Monahan und O'Muircheartaigh (1980). In
// der Natur zeigen sich die ersten schon bei Staerke 3, also unter 5 m/s. Hier beginnen
// sie knapp darueber, damit die See bei der Vorgabe bleibt, wie sie ist.
fn kopfanteil(u: f32) -> f32 {
    return min(3.84e-6 * pow(u, 3.41), 0.35) * smoothstep(5.0, 7.5, u);
}

// Deckung des Schaums an diesem Ort und wie dick er liegt, beides 0 bis 1. `fuss` ist
// die Breite eines Bildpunkts in m, `see` der Anteil der offenen See. Im Gebiet macht
// der Loeser die Schaumkoepfe selbst, Streifen und Decke des Winds gelten auch dort.
// `lee` ist der Wind am Ort gegenueber der offenen See, beide Teile von `lee_bei`.
fn seeschaum(xz: vec2f, dx: vec2f, dy: vec2f, fuss: f32, see: f32, lee: f32) -> vec2f {
    let u = netz.see.y * lee;
    let koepfe = kopfanteil(u);
    if koepfe <= 0.0 { return vec2f(0.0); }
    let wind = netz.see.zw;
    let teile = lange_teile(xz);
    let da = teile.x * teile.y;
    // Was die Tiefe von den langen Wellen nimmt, bricht dort.
    let bruch = smoothstep(0.10, 0.65, 1.0 - teile.y) * step(0.01, netz.see.x) * smoothstep(0.3, 2.0, netz.see.x);
    let anteil = max(koepfe, 0.10 * bruch);
    // Aus der Ferne traegt nur noch die lange Welle das Muster.
    // Flach gesehen ist ein Bildpunkt lang und schmal. Nach seiner Laenge allein verwischte
    // die See schon in wenigen hundert Metern.
    let breit = sqrt(max(length(dx), 1e-4) * max(length(dy), 1e-4));
    let weit = 1.0 - smoothstep(5.0, 40.0, breit);
    let kurz_s = 0.5 * min(0.003 + 0.00512 * netz.see.y, 0.06) * mix(1.0, 0.25, bruch);
    let lang_s = 0.0175 * netz.see.x * da;
    // Die kurzen Wellen zaehlen auch dort, wo man sie nicht mehr sieht. Allein nach den
    // langen gerechnet, wurde deren ganzer Kamm weiss, und die See sah von oben aus wie
    // voller Eisschollen.
    let streu = sqrt(kurz_s + lang_s * lang_s + 1e-5);
    // Was in einem Bildpunkt verschwindet, streut weiter um den Mittelwert. Sein Anteil
    // ueber der Schwelle bleibt so als feiner Schleier bis zum Horizont stehen.
    // `kurz_s` ist schon eine Varianz. Wie viel davon bei welcher Breite zu sehen bleibt,
    // folgt aus dem Spektrum: bei 1 m noch 47 %, bei 3 m 14 %. Zu hoch angesetzt, bliebe
    // zwischen nahen Koepfen und fernen Tupfen ein leerer Streifen.
    let sichtbar = exp(-0.75 * pow(breit, 0.9));
    let verborgen = sqrt(max(1.0 - (kurz_s * sichtbar + lang_s * lang_s * weit) / (streu * streu), 0.0));
    // Schwelle, ueber der bei einer Glockenkurve gerade dieser Anteil liegt.
    let schwelle = log((1.0 - anteil) / anteil) / 1.7;
    let mal = vec2f(mix(1.0, 0.5, bruch), 1.0);
    var dicht = 0.0;
    // Der Kamm laeuft weiter, sein Schaum bleibt liegen, reisst auf und verblasst. Wo
    // jetzt ein Kamm `weg` m weiter ist, war er vor `alter` Sekunden hier. Dasselbe
    // Muster am selben Ort altert so, ohne dass jemand den Schaum mitfuehrt.
    var frisch = 0.0;
    var schleier = 0.0;
    let viele = smoothstep(12.0, 24.0, u);
    if see > 0.0 {
        // Die Wellenkacheln sind zu grob fuer den Rand eines Kopfs, er waere rund und glatt.
        var ort = xz;
        if viele < 1.0 && breit < 0.6 {
            let kraus = vec2f(wuerfel_rauschen(vec3f(xz * 1.7, 71.0)) + 0.5 * wuerfel_rauschen(vec3f(xz * 4.6, 73.0)),
                wuerfel_rauschen(vec3f(xz * 1.7, 83.0)) + 0.5 * wuerfel_rauschen(vec3f(xz * 4.6, 89.0)));
            ort += 0.55 * (1.0 - viele) * (1.0 - smoothstep(0.2, 0.6, breit)) * kraus;
        }
        let tempo = mix(3.5, 8.0, smoothstep(0.0, 3.0, netz.see.x));
        for (var i = 0; i < 6; i++) {
            let alter = 0.32 * f32(i * i);
            let rest = exp(-alter / 3.2);
            let druck = stauchung(ort + wind * tempo * alter, breit, da) * mal / streu;
            // Eine kurze Spitze allein schaeumt nur locker auf. Dicht wird es, wo sie auf
            // dem Kamm einer langen Welle bricht.
            // Wenige Koepfe sind klein, aber dicht. Liefe die Dichte bei ihnen so langsam an
            // wie im Sturm, verschluckte das Lochmuster sie ganz.
            let neu = see * smoothstep(mix(-0.45, -0.15, viele), mix(0.70, 0.9, viele), druck.x + druck.y - schwelle)
                * mix(mix(0.80, 0.42, viele), 1.0, smoothstep(0.2, 1.5, druck.y));
            dicht = max(dicht, neu * rest);
            if i == 0 { schleier = see / (1.0 + exp(-1.7 * (druck.x + druck.y - schwelle) / max(verborgen, 0.2))); }
            frisch = max(frisch, neu * rest * rest);
        }
    }
    // Ab Staerke 7 zieht der Wind den Schaum zu Streifen aus.
    let zug = smoothstep(13.0, 34.0, u);
    if zug > 0.0 {
        let laengs = dot(xz, wind);
        let quer = dot(xz, vec2f(-wind.y, wind.x));
        let krumm = quer + 1.6 * wuerfel_rauschen(vec3f(laengs * 0.03, quer * 0.05, 3.0));
        let fern = 1.0 - smoothstep(1.0, 5.0, fuss);
        let linie = 0.6 * wuerfel_rauschen(vec3f(laengs * 0.035, krumm * 0.30, 11.0))
            + 0.4 * wuerfel_rauschen(vec3f(laengs * 0.11, krumm * 0.95, 23.0)) * fern;
        dicht = max(dicht, zug * smoothstep(mix(0.25, -0.15, zug), 0.55, linie) * mix(0.35, 0.75, zug));
    }
    // Im Orkan schliesst sich die Decke. Ueber 100 m/s bleibt keine dunkle Stelle.
    let decke = smoothstep(38.0, 95.0, u);
    dicht = max(dicht, decke);
    // Grosse Flecken sind ungleich dicht, sonst wirkt alles wie ausgestanzt.
    dicht *= 1.0 + 0.45 * (1.0 - decke) * wuerfel_rauschen(vec3f(xz * 0.13, 31.0));
    // Alter Schaum verdoppelt die Flaeche des frischen etwa, ist aber duenn.
    let fern_da = smoothstep(0.20, 0.70, verborgen);
    // Koepfe stehen in Gruppen. Bis die auch verschwinden, bleiben Tupfen.
    let gruppe = wuerfel_rauschen(vec3f(xz * 0.11, 0.1 * f32(netz.takt) / 240.0)) + 0.8 * wuerfel_rauschen(vec3f(xz * 0.031, 47.0));
    let tupfen = mix(1.0, exp(2.4 * gruppe - 0.5), 1.0 - smoothstep(4.0, 14.0, breit));
    let fein = vec2f(min(1.6 * schleier * tupfen, 1.0), 0.6);
    if dicht <= 0.01 { return fein * fern_da; }
    let netz_hier = netzstelle(xz * 0.7, dx * 0.7, dy * 0.7);
    // Ein zweites, feineres Netz franst die Raender aus. Alter Schaum ist duenn und
    // laeuft weich aus, frischer am Kamm ist dicht und weiss.
    var halt = netz_hier.halt;
    if fuss < 0.12 {
        let q = vec2f(0.6 * xz.x - 0.8 * xz.y, 0.8 * xz.x + 0.6 * xz.y) * 2.9;
        let qx = vec2f(0.6 * dx.x - 0.8 * dx.y, 0.8 * dx.x + 0.6 * dx.y) * 2.9;
        let qy = vec2f(0.6 * dy.x - 0.8 * dy.y, 0.8 * dy.x + 0.6 * dy.y) * 2.9;
        halt = mix(halt, netzstelle(q, qx, qy).halt, 0.38 * (1.0 - smoothstep(0.05, 0.12, fuss)));
    }
    let weich = mix(0.45, 0.30, frisch) + 0.4 * smoothstep(0.02, 0.4, fuss);
    let zerrissen = smoothstep(-weich, weich, halt - mix(1.12, -0.12, dicht));
    let dick = clamp(0.35 * dicht + 0.45 * max(frisch, decke) + 0.8 * (netz_hier.wolke - 0.35), 0.0, 1.0);
    // Einzelne Flocken am Rand eines Flecks sind duenn, sonst staenden sie als weisse
    // Scherben auf dem Wasser.
    var einzeln = vec2f(zerrissen * mix(0.18, 0.95, dick) * smoothstep(0.05, 0.65, dicht), dick);
    if viele < 1.0 {
        // Einzelne Koepfe sind zerfasert und quer zum Wind gestreckt. Das runde Netz alten
        // Schaums schnitte sie zu weissen Schnipseln.
        let q = vec2f(dot(xz, vec2f(-wind.y, wind.x)), 2.4 * dot(xz, wind));
        let da2 = 1.0 - smoothstep(vec3f(0.35, 0.12, 0.04), vec3f(1.0, 0.35, 0.12), vec3f(breit));
        let faser = 0.50 * da2.x * wuerfel_rauschen(vec3f(q * 0.9, 5.0)) + 0.42 * da2.y * wuerfel_rauschen(vec3f(q.yx * 2.9, 19.0))
            + 0.34 * da2.z * wuerfel_rauschen(vec3f(q * 8.7, 61.0));
        let voll = smoothstep(0.05, 1.0, 0.72 * dicht + 1.25 * faser * smoothstep(0.0, 0.3, dicht));
        // Zum Rand hin liegt der Schaum duenner, dort scheint das Wasser durch.
        let kopf = voll * mix(0.45, 1.0, voll) * mix(0.30, 0.88, frisch);
        einzeln = mix(vec2f(kopf, 0.35 + 0.5 * frisch), einzeln, viele);
    }
    // Streifen und Decke des Sturms bleiben auch fern, nur die Koepfe werden zum Schleier.
    let flaeche = max(fein, mix(vec2f(0.0), einzeln, max(zug, decke)));
    return mix(einzeln, flaeche, fern_da);
}
