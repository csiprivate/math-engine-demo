
// --- Tiefe --------------------------------------------------------------------
// Kurzer Schlagschatten und Verdeckung aus der Form des Musters. Die Muster
// kennen ihre Kanten, darum braucht es keine Schritte durch ein Hoehenfeld.
// `stoff_licht_beginnen` vor dem Muster rufen, `stoff_beschattet` danach. Ohne
// den ersten Aufruf bleibt alles ohne Schatten.

// Strecke auf der Flaeche zur Sonne hin je Meter Hoehe, 0 ohne Sonne.
var<private> stoff_weg: vec3f = vec3f(0.0);
// Anteil der verdeckten Sonne und des verdeckten Himmels.
var<private> stoff_dunkel: f32 = 0.0;
var<private> stoff_verdeckt: f32 = 0.0;

// `sonne` zeigt zur Sonne, im selben Raum wie `normale` und das Muster.
fn stoff_licht_beginnen(sonne: vec3f, normale: vec3f) {
    let hoch = dot(sonne, normale);
    // Bei streifender Sonne liegt die Flaeche schon selbst im Dunkeln.
    stoff_weg = smoothstep(0.02, 0.30, hoch) * (sonne - normale * hoch) / max(hoch, 0.18);
    stoff_dunkel = 0.0;
    stoff_verdeckt = 0.0;
}

// Kippt die Normale so weit von der Sonne weg, wie sie im Schatten liegt. So
// kommt der Schatten ohne eigenen Platz im Bildpuffer beim Licht an.
fn stoff_beschattet(normale: vec3f, sonne: vec3f) -> vec3f {
    let hoch = max(dot(normale, sonne), 0.0);
    return normalize(normale - 0.98 * stoff_dunkel * hoch * sonne);
}

// Rille mit zwei Waenden: `a` Abstand zur Mitte, `halb` halbe Breite, `tief`
// Tiefe in m, `weg` Anteil von `stoff_weg` von der Mitte zu dieser Seite hin.
// `rund` 0 hat senkrechte Waende, 1 laeuft als Mulde aus.
fn stoff_rille(a: f32, halb: f32, tief: f32, rund: f32, weg: f32, punkt: f32) {
    let an = stoff_sichtbar(5.0 * halb, punkt);
    if an <= 0.0 || tief <= 0.0 { return; }
    let innen = an * (1.0 - smoothstep(halb - 0.7 * punkt, halb + 0.7 * punkt, a));
    // Abstand zur Wand auf der Sonnenseite.
    let wand = halb - a * sign(weg);
    let flach = min(a / halb, 1.0);
    let hier = tief * (1.0 - rund * flach * flach);
    let weit = abs(weg) * hier;
    let weich = max(0.20 * weit, 0.7 * punkt);
    // Eine runde Wand auf der Sonnenseite dreht sich allmaehlich ins Licht.
    let kante = 1.0 - rund * smoothstep(0.15, 1.0, flach) * step(0.0, weg);
    stoff_dunkel = max(stoff_dunkel, innen * kante * (1.0 - smoothstep(-weich, weich, wand - weit)));
    // Himmel: Am Grund bleibt der Winkel zwischen beiden Waenden offen.
    stoff_verdeckt = max(stoff_verdeckt, innen * hier / (hier + 1.2 * halb));
}

// Mittlerer Schatten, wo die Form schon zu klein fuer das Bild ist, sonst wird
// die Flaeche in der Ferne heller. `teil` ist der Anteil im Schatten, wenn die
// Sonne auf 45 Grad steht, `an` die Sichtbarkeit der Form.
fn stoff_fernschatten(teil: f32, an: f32) {
    stoff_dunkel = min(stoff_dunkel + (1.0 - an) * min(teil * length(stoff_weg), 0.5), 1.0);
}
