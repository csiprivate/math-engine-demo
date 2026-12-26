
// --- Anschluss fuer Bauteile --------------------------------------------------
// Ein Teil kennt nur den Ort `im_teil`: entlang, quer in Breite und Hoehe, in m
// ab seiner Mitte. Hier wird daraus der Ort im Stamm. Zuerst `stoff_teilraum`
// ausserhalb jeder Verzweigung rufen, darin stehen die Ableitungen.

struct StoffTeilraum {
    // Normale und Schwerkraft in den Achsen des Teils.
    normale: vec3f,
    unten: vec3f,
    // Breite eines Bildpunkts auf der Flaeche in m.
    punkt: f32,
}

// Richtung `v` aus der Welt in die Achsen des Teils. Ausserhalb jeder Verzweigung
// rufen: Die Richtung wird in Schritten im Bild ausgedrueckt und mit denselben
// Schritten im Teil nachgegangen. So braucht es keine Lage je Teil.
fn stoff_ins_teil(ort: vec3f, n: vec3f, im_teil: vec3f, v: vec3f) -> vec3f {
    let px = dpdx(ort);
    let py = dpdy(ort);
    let qx = dpdx(im_teil);
    let qy = dpdy(im_teil);
    let quer = cross(qx, qy) * sign(dot(cross(px, py), n));
    let flach = dot(quer, quer);
    let im_n = select(vec3f(0.0, 0.0, 1.0), quer / sqrt(max(flach, 1e-30)), flach > 1e-30);
    let rx = cross(py, n);
    let ry = cross(n, px);
    let det = dot(px, rx);
    let schritt = vec2f(dot(v, rx), dot(v, ry)) / select(det, 1e-12, abs(det) < 1e-12);
    let r = qx * schritt.x + qy * schritt.y + im_n * dot(v, n);
    let lang = length(r);
    return select(im_n, r / max(lang, 1e-6), lang > 1e-6);
}

// `ort` und `normale` in Weltkoordinaten, y nach oben. Fuer den Schatten danach
// `stoff_licht_beginnen(stoff_ins_teil(ort, n, im_teil, sonne), raum.normale)`.
fn stoff_teilraum(ort: vec3f, normale: vec3f, im_teil: vec3f) -> StoffTeilraum {
    let n = normalize(normale);
    return StoffTeilraum(stoff_ins_teil(ort, n, im_teil, n), stoff_ins_teil(ort, n, im_teil, vec3f(0.0, -1.0, 0.0)),
        max(length(dpdx(ort)), length(dpdy(ort))));
}

// Lage eines Teils im Stamm.
struct StoffStamm {
    // Mark in den Querachsen des Teils bei dessen Mitte, in m.
    mark: vec2f,
    // Abweichung des Marks je m Laenge. Bretter laufen nie genau mit dem Stamm.
    neigung: vec2f,
    // Hoehe der Teilmitte im Stamm in m.
    hoehe: f32,
    // Stamm, aus dem das Teil kommt, 0..1.
    saat: f32,
}

// Uebliche Lage aus der Form. Bretter kommen meist neben dem Mark aus dem Stamm,
// jedes fuenfte steht mit den Ringen. Balken und Rundhoelzer haben das Mark innen.
fn stoff_stamm(halb: vec2f, teil: u32) -> StoffStamm {
    let a = zufall3(vec3i(i32(teil), 73, 19));
    let b = zufall3(vec3i(i32(teil), 73, 20));
    var mark = 0.3 * halb * (2.0 * a.xy - 1.0);
    let flach = min(halb.x, halb.y) / max(halb.x, halb.y);
    if flach < 0.6 {
        let gross = max(halb.x, halb.y);
        let weg = mix(0.02, max(1.1 * gross, 0.10), a.x) + min(halb.x, halb.y);
        let seite = select(-1.0, 1.0, a.y > 0.5);
        var quer = vec2f((2.0 * b.x - 1.0) * 0.45 * gross, seite * weg);
        // Stehende Ringe: Das Mark liegt neben der Schmalseite.
        if b.y < 0.2 { quer = vec2f(seite * (gross + 0.03 + 0.10 * a.x), (2.0 * b.x - 1.0) * 0.3 * gross); }
        mark = select(quer.yx, quer, halb.x >= halb.y);
    }
    return StoffStamm(mark, (vec2f(b.z, a.z) - 0.5) * 0.024, 6.0 * a.z, fract(b.z * 7.13));
}

// Flaeche eines Teils. `halb` sind halbe Breite und Hoehe, `teil` seine Nummer.
fn stoff_bauteil(s: Stoffwerte, r: StoffTeilraum, im_teil: vec3f, halb: vec2f, teil: u32, alter: f32, nass: f32) -> StoffFlaeche {
    let o = stoff_bauteil_ort(s, r, im_teil, halb, teil, alter, nass);
    return stoff_bauteil_fertig(stoff_muster(s, o), o);
}

// Dasselbe mit Bearbeitung und Verfall. Ein leerer Zustand kostet im Bild nur den
// Vergleich, beim Uebersetzen aber den ganzen Verfall.
fn stoff_bauteil_im(s: Stoffwerte, r: StoffTeilraum, im_teil: vec3f, halb: vec2f, teil: u32, alter: f32, nass: f32, zustand: StoffZustand) -> StoffFlaeche {
    let o = stoff_bauteil_ort(s, r, im_teil, halb, teil, alter, nass);
    var f = stoff_muster(s, o);
    if !stoff_zustand_leer(zustand) { f = stoff_zustand(f, o, zustand); }
    return stoff_bauteil_fertig(f, o);
}

fn stoff_bauteil_ort(s: Stoffwerte, r: StoffTeilraum, im_teil: vec3f, halb: vec2f, teil: u32, alter: f32, nass: f32) -> StoffOrt {
    let l = stoff_stamm(halb, teil);
    // Auch andere Stoffe beginnen je Teil an einer eigenen Stelle.
    // Runde Teile sind Vielecke. Ihr Muster folgt dem Rund, sonst zeigt jede Seite
    // eigene Flammen. An eckigen Teilen ist `rund` nie unter 1.
    let auf = im_teil.yz / max(halb, vec2f(1e-5));
    let rund = dot(auf, auf);
    let quer = im_teil.yz * select(1.0, inverseSqrt(max(rund, 0.1)), rund < 1.0 && rund > 0.45 && abs(r.normale.x) < 0.5);
    // Nur Holz und Rinde haben ein Mark, Tauwerk liegt um seine eigene Achse.
    let nr = s.muster.x;
    let holz = (nr >= 1u && nr <= 4u) || nr == 15u || nr == 16u;
    let p = vec3f(im_teil.x + l.hoehe, quer - select(vec2f(0.0), l.mark + l.neigung * im_teil.x, holz));
    return StoffOrt(p, r.normale, r.punkt, l.saat, alter, nass, r.unten);
}

fn stoff_bauteil_fertig(flaeche: StoffFlaeche, o: StoffOrt) -> StoffFlaeche {
    var f = flaeche;
    // Kein Stueck gleicht dem Nachbarn, bei Holz streut die Helligkeit um 15 %.
    f.farbe *= mix(mix(0.85, 1.15, fract(o.saat * 5.31)), 1.0, f.metall);
    return stoff_fertig(f);
}
