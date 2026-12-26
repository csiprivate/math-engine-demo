// Bach und Lagune: klares Wasser ueber dem trocken gezeichneten Grund. Setzt gemeinsam,
// felder, licht, wasserlicht und netz voraus. Gleiche Optik wie das Meer in `wasser`,
// damit beide an der Muendung ohne Kante ineinanderlaufen.

@group(3) @binding(0) var<storage, read> stuecke: array<vec4f>;
@group(3) @binding(1) var<uniform> ansicht: vec4f;
@group(3) @binding(2) var szene_hell: texture_2d<f32>;
@group(3) @binding(3) var szene_tiefe: texture_depth_2d;
// Wasserspuren der Bloecke aus `schaum.wgsl`
@group(3) @binding(4) var schaumkarte: texture_2d<f32>;
// xy Mitte, z Kante der Karte in m
@group(3) @binding(5) var<uniform> schaumort: vec4f;
// Kacheln des gerechneten Bachs, siehe `kacheln.wgsl` im Wasser
@group(3) @binding(6) var<storage, read> bachkacheln: array<u32>;
// Rauschen des Lands und das Schaumnetz des Meers, beide kachelbar
@group(3) @binding(7) var stoff_gefaelle: texture_3d<f32>;
@group(3) @binding(8) var stoff_filter: sampler;
@group(3) @binding(9) var schaum_netz: texture_2d<f32>;

struct SuessAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    // xy Stroemung in m/s, z Tiefe in m, am Ufer unter 0, w Hoehenverlust in m/s
    @location(1) strom: vec4f,
    // 1, wo der Loeser den Bach rechnet
    @location(2) @interpolate(flat) gerechnet: f32,
}
struct SuessFarbe {
    @location(0) hell: vec4f,
    @location(1) bewegung: vec2f,
}

@vertex fn suess_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> SuessAus {
    let xz = netz_ort(i, k);
    // Im gerechneten Stueck zeichnet dieses Netz nichts. Seine Dreiecke reichen aber hinein, mit
    // dem Stand des Loesers dort haetten sie am Rand eine andere Hoehe als `bach_ecken`.
    let lage = kartenlage_bei(xz, bach_zufluss());
    // Neben dem Bett laeuft der Spiegel unter dem Land weiter. Die Uferlinie entsteht dort,
    // wo es hindurchtritt.
    let p = vec3f(xz.x, land_hoehe(xz) + lage, xz.y);
    var strom = vec3f(0.0);
    if lage > 0.0 { strom = kartenstrom_bei(xz, lage, bach_zufluss()); }
    return SuessAus(bild.proj_sicht * vec4f(p, 1.0), p, vec4f(strom.xy, lage, strom.z), 0.0);
}

// Darunter ist eine Zelle im gerechneten Bach trocken.
const NASS = 0.004;
fn bachzelle(p: vec2i) -> vec4f {
    let n = vec2i(textureDimensions(feld_bach));
    return textureLoad(feld_bach, clamp(p, vec2i(0), n - 1), 0);
}
// Spiegel einer Zelle. y ist 1, wenn dort Wasser steht. Neben dem Wasser gilt noch dessen
// Spiegel, die Uferlinie entsteht am Boden. Weitab -1000.
fn pegel(p: vec2i) -> vec2f {
    let w = bachzelle(p);
    if w.x >= NASS { return vec2f(w.x + w.w, 1.0); }
    let n = textureLoad(feld_bachneigung, clamp(p, vec2i(0), vec2i(textureDimensions(feld_bach)) - 1), 0);
    // Unter einem Block, der weit ueberhaengt, sieht man schraeg hinein. Dort laeuft das Becken
    // weiter, sonst endete es als Treppe aus Zellen.
    let stein = textureLoad(feld_bachsohle, clamp(2 * p + 1, vec2i(0), vec2i(textureDimensions(feld_bachsohle)) - 1), 0).x;
    return vec2f(select(-1000.0, n.w, n.z < 3.5 || stein > n.w), 0.0);
}
// Hoehere Spruenge von Zelle zu Zelle trennen zwei Flaechen, wie in `bachschaum.wgsl`.
const SPRUNG = 0.10;
// Mittel an einer Ecke ueber alles, was ohne Sprung mit der Hoehe `ab` zusammenhaengt. So kommen
// alle Zellen einer Flaeche auf dieselbe Hoehe, und zwischen ihnen klafft nichts.
struct Ecke { hoehe: f32, strom: vec4f }
const KEINE = Ecke(-1000.0, vec4f(0.0));
fn ecke(c: vec2i, ab: f32) -> Ecke {
    let n = vec2i(textureDimensions(feld_bach));
    var rund: array<vec4f, 4>;
    for (var j = 0; j < 4; j++) { rund[j] = bachzelle(c - vec2i(j & 1, j >> 1)); }
    var lo = ab;
    var hi = ab;
    for (var mal = 0; mal < 3; mal++) {
        for (var j = 0; j < 4; j++) {
            let h = rund[j].x + rund[j].w;
            if rund[j].x < NASS || h < lo - SPRUNG || h > hi + SPRUNG { continue; }
            lo = min(lo, h);
            hi = max(hi, h);
        }
    }
    var s = vec2f(0.0);
    var strom = vec4f(0.0);
    for (var j = 0; j < 4; j++) {
        let w = rund[j];
        let h = w.x + w.w;
        if w.x < NASS || h < lo || h > hi { continue; }
        s += vec2f(h, 1.0);
        let q = clamp(c - vec2i(j & 1, j >> 1), vec2i(0), n - 1);
        strom += vec4f(w.yz / w.x, w.x, textureLoad(feld_bachschaum, q, 0).y);
    }
    return Ecke(select(ab, s.x / max(s.y, 1.0), s.y > 0.0), strom / max(s.y, 1.0));
}
// x hoechster Spiegel, y tiefstes Bett rings um eine Ecke. Ohne Wasser ist der Spiegel -1000.
fn um_ecke(c: vec2i) -> vec2f {
    var a = vec2f(-1000.0, 1000.0);
    for (var j = 0; j < 4; j++) {
        let w = bachzelle(c - vec2i(j & 1, j >> 1));
        a = vec2f(select(a.x, max(a.x, w.x + w.w), w.x >= NASS), min(a.y, w.w));
    }
    return a;
}
// Auslauf: Wo hoeheres Wasser an dieser Zelle endet, laeuft es ueber sie hinweg weiter, auf einem
// Stein bis unter dessen Flaeche, sonst bis ins Becken. Ohne ihn hoerte der Film in voller Dicke
// an der Zellgrenze auf, und schraeg gesehen klaffte darunter eine Reihe dunkler Dreiecke.
fn auslauf(zelle: vec2i, c: vec2i, eigen: f32) -> Ecke {
    var da = false;
    for (var j = 0; j < 4; j++) { da = da || um_ecke(zelle + vec2i(j & 1, j >> 1)).x > eigen + SPRUNG; }
    if !da { return KEINE; }
    let u = um_ecke(c);
    if u.x > eigen + SPRUNG { return ecke(c, u.x); }
    // Knapp unter der anderen Flaeche, sonst stritten beide um dieselben Bildpunkte.
    if bachzelle(zelle).x >= NASS {
        let e = ecke(c, eigen);
        return Ecke(e.hoehe - 0.004, e.strom);
    }
    return Ecke(max(u.y - 0.02, eigen - 0.004), vec4f(0.0));
}
// Wie weit Wellen, Schaum und Stroemung des Loesers im Bild gelten. Das Stueck selbst rueckt um
// Meter auf einmal nach. Hinge das Aussehen an seinem Rand, spraenge es mit. So wandert der
// Uebergang stetig mit dem Auge, und was eben erst hereinkam, liegt noch ausserhalb.
fn bach_sicht(xz: vec2f) -> f32 {
    return bach_gilt(xz) * (1.0 - smoothstep(7.0, 13.0, distance(xz, bild.auge_zeit.xz)));
}
// Je Zelle ein Viereck, dessen Ecken zwischen den Zellmitten liegen. Es bleibt bei seiner
// Flaeche, zwischen zwei Flaechen schliesst der Auslauf.
@vertex fn bach_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) nr: u32) -> SuessAus {
    const KACHEL = 16u;
    let n = textureDimensions(feld_bach).x;
    let o = array(vec2u(0u, 0u), vec2u(0u, 1u), vec2u(1u, 0u), vec2u(1u, 0u), vec2u(0u, 1u), vec2u(1u, 1u))[i % 6u];
    let z = (i / 6u) % 256u;
    let k = bachkacheln[(n / KACHEL) * (n / KACHEL) + nr];
    let zelle = vec2i(vec2u(k % (n / KACHEL), k / (n / KACHEL)) * KACHEL + vec2u(z % KACHEL, z / KACHEL));
    let c = zelle + vec2i(o);
    var eigen = pegel(zelle).x;
    let ort = bachlage().xy + vec2f(c) / f32(n) * bachlage().z;
    let gilt = bach_gilt(ort);
    let sicht = bach_sicht(ort);
    var karte = -1000.0;
    if sicht < 1.0 && i < 1536u {
        let lage = kartenlage_bei(ort, bach_zufluss());
        karte = land_hoehe(ort) + lage;
        if gilt < 1.0 && eigen < -900.0 {
            // Am Rand und beim Erscheinen zeichnet das Netz auch, wo nur die Landkarte Wasser
            // kennt. Je mehr der Loeser gilt, desto tiefer sinkt es dort in den Boden.
            let hier = bachlage().xy + (vec2f(zelle) + 0.5) / f32(n) * bachlage().z;
            let da = kartenlage_bei(hier, bach_zufluss());
            if da > 0.0 { eigen = land_hoehe(hier) - 0.10; }
        }
    }
    if i >= 3072u {
        // Dritte Lage. Zum Rand des Stuecks hin gilt die Landkarte, die kennt keine Stufen.
        var e = KEINE;
        if gilt >= 1.0 { e = auslauf(zelle, c, eigen); }
        if e.hoehe < -900.0 { return SuessAus(vec4f(bitcast<f32>(0x7fc00000u + i)), vec3f(0.0), vec4f(0.0), 1.0); }
        let p = vec3f(ort.x, e.hoehe, ort.y);
        return SuessAus(bild.proj_sicht * vec4f(p, 1.0), p, e.strom, 1.0);
    }
    if i >= 1536u {
        // Zweite Lage: das Becken unter einem Block, auf dem oben Wasser liegt.
        let n = textureLoad(feld_bachneigung, zelle, 0);
        let film = bachzelle(zelle).x >= NASS && n.z > 0.5 && n.w < eigen - SPRUNG;
        eigen = select(-1000.0, n.w, film);
    }
    // Ein Dreieck mit einer solchen Ecke faellt weg.
    if eigen < -900.0 { return SuessAus(vec4f(bitcast<f32>(0x7fc00000u + i)), vec3f(0.0), vec4f(0.0), 1.0); }
    let e = ecke(c, eigen);
    var hoehe = e.hoehe;
    var strom = e.strom;
    if karte > -900.0 {
        hoehe = mix(karte, hoehe, gilt);
        let tief = max(karte - land_hoehe(ort), 0.0);
        let fern = kartenstrom_bei(ort, tief, bach_zufluss());
        strom = vec4f(mix(fern.xy, strom.xy, sicht), mix(tief, strom.z, gilt), mix(fern.z, strom.w, sicht));
    }
    let p = vec3f(ort.x, hoehe, ort.y);
    return SuessAus(bild.proj_sicht * vec4f(p, 1.0), p, strom, 1.0);
}

// Wie `rauschen3`, aus der Textur gelesen. Es wiederholt sich nach acht Zellen.
fn kachelrauschen(p: vec3f) -> vec4f { return textureSampleLevel(stoff_gefaelle, stoff_filter, p * 0.125, 0.0); }

// Betrag der Schwere in m/s^2. Nie ganz 0, denn hier wird durch sie geteilt.
fn fallkraft() -> f32 { return max(length(bild.schwere_luft.xyz), 0.001); }

// Kleine Wellen, die mit der Stroemung treiben. xy Neigung, z Streuung der Neigung, die
// feiner ist als ein Bildpunkt.
fn kraeuselung(xz: vec2f, strom: vec2f, tiefe: f32, verlust: f32, breit: f32) -> vec4f {
    // Zwei Bilder des Musters wandern und blenden ineinander, sonst zoege die ungleiche
    // Stroemung es mit der Zeit zu Schlieren.
    const TAKT = 0.75;
    let tempo = length(strom);
    // Ruhig fliessendes Wasser ist fast glatt. Wo es Hoehe verliert, tanzt es. Der Grund
    // rauht die Flaeche nur auf, wo es fuer seine Tiefe schnell ist. Vor einem Damm liegt sie still.
    let wild = mix(0.06, 1.0, smoothstep(0.20, 0.65, tempo / sqrt(fallkraft() * max(tiefe, 0.01))));
    let stark = 0.004 + 0.012 * smoothstep(0.01, 0.05, tempo) + 0.50 * wild * smoothstep(0.03, 0.45, tempo) * (1.0 - 0.7 * smoothstep(0.12, 0.5, tiefe))
        + 0.45 * smoothstep(0.012, 0.16, verlust);
    var aus = vec4f(0.0);
    // Schiessendes Wasser wirft hinter Steinen und Stufen stehende Wellen auf, so lang, dass
    // sie gegen die Stroemung gerade auf der Stelle bleiben. Den flachen Gleichungen des
    // Loesers fehlen sie.
    let schiesst = smoothstep(0.55, 1.1, tempo / sqrt(fallkraft() * max(tiefe, 0.01))) * smoothstep(0.2, 0.45, tempo);
    if schiesst > 0.02 {
        let lang = clamp(0.64 * tempo * tempo, 0.10, 0.60);
        // Zwei feste Laengen, dazwischen ueberblendet. Eine gleitende verzoege das Muster.
        for (var o = 0; o < 2; o++) {
            let l = array(0.18, 0.45)[o];
            let da = select(1.0 - smoothstep(0.18, 0.45, lang), smoothstep(0.18, 0.45, lang), o == 1);
            let sicht = 1.0 - smoothstep(0.25 * l, 0.7 * l, breit);
            if da * sicht < 0.02 { continue; }
            let r = kachelrauschen(vec3f(xz.x / l, 0.7 * bild.auge_zeit.w % 512.0 + 9.0 * f32(o), xz.y / l));
            aus += vec4f(r.xz * (0.55 * schiesst * da * sicht), 0.0, 0.0);
        }
    }
    // Stehendes Wasser hat keine, dort zaehlt nur der Wind.
    if stark < 0.0055 { return aus; }
    for (var k = 0; k < 2; k++) {
        let lauf = bild.auge_zeit.w / TAKT + 0.5 * f32(k);
        let t = fract(lauf);
        let w = 1.0 - abs(2.0 * t - 1.0);
        // Halb stehen die Wellen ueber dem Grund, halb treiben sie mit.
        let q = xz - strom * (0.6 * TAKT * (t - 0.5));
        let saat = 3.7 * f32(k) + 1.31 * (floor(lauf) % 64.0) + 0.9 * t;
        for (var o = 0; o < 4; o++) {
            let lang = array(0.34, 0.135, 0.052, 0.022)[o];
            let sicht = 1.0 - smoothstep(0.25 * lang, 0.7 * lang, breit);
            let a = stark * array(0.9, 0.9, 0.75, 0.5)[o];
            aus.z += w * a * a * 0.12 * (1.0 - sicht * sicht);
            if sicht <= 0.0 { continue; }
            let r = kachelrauschen(vec3f(q.x / lang, saat + 2.3 * f32(o), q.y / lang));
            aus += vec4f(r.xz * (w * a * sicht), 0.0, 0.0);
        }
    }
    // Kaemme stehen quer zur Stroemung: Das Gefaelle laengs zaehlt mehr als das quer dazu. Das
    // Muster selbst bleibt ungedreht, sonst kringelte es, wo die Stroemung die Richtung wechselt.
    let hin = strom / max(tempo, 1e-3);
    let laengs = dot(aus.xy, hin);
    let gerichtet = 1.5 * laengs * hin + 0.6 * (aus.xy - laengs * hin);
    aus = vec4f(mix(aus.xy, gerichtet, smoothstep(0.05, 0.25, tempo)), aus.zw);
    return aus;
}

// Freie Strecke gegen den Wind bis zum Ufer in m, hoechstens 20. Zwischen der letzten nassen
// und der ersten trockenen Stelle zaehlt die Tiefe, sonst spraengen die Wellen dort, wo eine
// der Stellen das Ufer kreuzt, und zeichneten es als Linie ins Wasser.
fn anlaufstrecke(xz: vec2f, nach: vec2f) -> f32 {
    const WEGE = array(0.6, 1.8, 4.5, 10.0, 20.0);
    var weg = 0.0;
    let lage = land_wasserlage(xz);
    var tiefe = max(lage, 0.0);
    // Auf der ganzen Strecke steht der Spiegel gleich viel anders als auf der Landkarte. Den
    // Bachpunkt an jeder Stelle neu zu suchen waere zu teuer.
    let mehr = lage - ringlage_wasser(xz).x;
    for (var k = 0; k < 5; k++) {
        let dort = xz - nach * WEGE[k];
        var t = 0.0;
        if im_bach(dort) {
            t = land_wasserlage(dort);
        } else {
            let karte = ringlage_wasser(dort).x;
            t = select(karte + mehr, karte, karte < -0.45);
        }
        if t <= 0.0 { return weg + (WEGE[k] - weg) * tiefe / max(tiefe - t, 1e-4); }
        weg = WEGE[k];
        tiefe = t;
    }
    return weg;
}

// Wellen vom Wind auf offenem Suesswasser. xy Neigung, z Streuung der Neigung unter einem
// Bildpunkt. Hoehe und Laenge folgen aus Windstaerke und Anlaufstrecke nach JONSWAP: 15 m bei
// 8 m/s geben anderthalb Zentimeter Hoehe bei 16 cm Laenge. Boeen rauen auf, im Schutz des
// Ufers bleibt es glatt.
fn windwellen(xz: vec2f, breit: f32) -> vec3f {
    let stark = length(landwind(bild.wind.xy, xz, wind_bei(xz, 10.0)));
    let weht = smoothstep(0.6, 1.6, stark);
    if weht <= 0.0 { return vec3f(0.0); }
    // Die Richtung ist ueberall dieselbe. Drehte sie sich von Ort zu Ort, zoege es das Muster
    // zu Kreisen.
    let nach = bild.wind.xy / max(length(bild.wind.xy), 1e-3);
    let anlauf = max(anlaufstrecke(xz, nach), 0.02);
    let g = fallkraft();
    let x = g * anlauf / (stark * stark);
    let hoch = 0.0016 * sqrt(x) * stark * stark / g;
    let takt = 0.286 * pow(x, 0.3333) * stark / g;
    let lang = max(1.56 * takt * takt, 0.02);
    // Mittlere Neigung einer Welle dieser Hoehe
    let neigung = weht * min(2.2 * hoch / lang, 0.28);
    // Wellen, die auch aus der Naehe niemand einzeln sieht, streuen das Licht. Ohne sie waere
    // jeder Sonnenpunkt ein harter Funke. Sie brauchen Anlauf, auf dem schmalen Bach gibt es keine.
    var aus = vec3f(0.0, 0.0, 0.0025 * smoothstep(1.0, 6.0, stark) * smoothstep(1.0, 12.0, anlauf));
    let zeit = bild.auge_zeit.w % 1024.0;
    for (var o = 0; o < 5; o++) {
        // Feste Laengen, nur ihr Anteil folgt dem Wind. Wechselte die Laenge von Ort zu Ort,
        // verzoege es das Muster zu Schlieren. Verdreht, sonst stuende ein Raster da.
        let l = array(0.38, 0.22, 0.125, 0.07, 0.04)[o];
        let v = log(l / lang);
        let a = 0.75 * neigung * select(exp(0.36 * v), exp(-3.0 * v * v), v > 0.0);
        if a < 0.004 { continue; }
        let dreh = array(0.10, -0.30, 0.42, -0.12, 0.60)[o];
        let r = vec2f(nach.x * cos(dreh) - nach.y * sin(dreh), nach.x * sin(dreh) + nach.y * cos(dreh));
        let sicht = 1.0 - smoothstep(0.25 * l, 0.7 * l, breit);
        aus.z += 0.5 * a * a * (1.0 - sicht * sicht);
        if sicht <= 0.0 { continue; }
        // Kaemme sind quer zum Wind laenger. Kurze Wellen laufen langsamer.
        let p = vec2f(dot(xz, r) - 1.25 * sqrt(l) * zeit, dot(xz, vec2f(-r.y, r.x)) * 0.45) / (0.55 * l);
        let n = kachelrauschen(vec3f(p.x, 0.35 * zeit + 17.0 * f32(o), p.y));
        aus += vec3f(r * n.x + vec2f(-r.y, r.x) * 0.45 * n.z, 0.0) * (a * sicht * 0.8);
    }
    return aus;
}

// Schaum im gerechneten Bach. x Deckung, y Dicke 0 bis 1, zw Neigung seiner Ballen. Er haengt
// an einem Netz aus Blasen, das mit dem Wasser treibt: dicht unter dem Absturz, dann reissen
// Loecher auf, zuletzt bleiben Faeden und einzelne Flecken.
fn schaumbild(xz: vec2f, strom: vec2f, dicht: f32, breit: f32) -> vec4f {
    // Laenger zoege die ungleiche Stroemung das Netz zu Schlieren.
    const TAKT = 0.8;
    const KANTE = 1.15;
    var halt = 0.0;
    var wolke = 0.0;
    var ballen = vec2f(0.0);
    var lage = 0.0;
    var perlen = 0.0;
    let nah = 1.0 - smoothstep(0.002, 0.008, breit);
    let stufe = log2(max(breit * 512.0 / KANTE, 1.0));
    for (var k = 0; k < 2; k++) {
        let lauf = bild.auge_zeit.w / TAKT + 0.5 * f32(k);
        let t = fract(lauf);
        // Meist traegt ein Bild allein, sonst verschwoemme das Netz.
        let w = smoothstep(0.32, 0.68, 1.0 - abs(2.0 * t - 1.0));
        if w <= 0.0 { continue; }
        let q = xz - strom * (TAKT * (t - 0.5)) + fract(vec2f(0.37, 0.71) * floor(lauf)) * KANTE;
        let a = textureSampleLevel(schaum_netz, stoff_filter, q / KANTE, stufe);
        let g = vec2f(0.8 * q.x + 0.6 * q.y, -0.6 * q.x + 0.8 * q.y);
        let b = textureSampleLevel(schaum_netz, stoff_filter, 0.37 * g / KANTE + 0.37, max(stufe - 1.4, 0.0));
        let m = min(min(a.w, 1.6 * b.w), 1.0);
        halt += w * (1.0 - (1.0 - m) * (1.0 - m / 1.6));
        wolke += w * (0.6 * a.y + 0.4 * b.y);
        // Einzelne Blasen von einigen Millimetern bis zwei Zentimetern
        if nah > 0.0 {
            let c = textureSampleLevel(schaum_netz, stoff_filter, 2.9 * g / KANTE + 0.11, stufe + 1.5).z;
            perlen += w * nah * (max(a.z, 0.8 * c) - 0.35);
        }
        lage += w;
        let saat = 5.1 * f32(k) + 1.7 * (floor(lauf) % 32.0) + 1.5 * t;
        ballen += w * (kachelrauschen(vec3f(q.x / 0.11, saat, q.y / 0.11)).xz
            + 0.7 * kachelrauschen(vec3f(q.x / 0.04, saat + 3.0, q.y / 0.04)).xz * (1.0 - smoothstep(0.01, 0.03, breit)));
    }
    halt /= lage;
    wolke /= lage;
    perlen /= lage;
    // Ganz zu wird die Decke nie, auch unter dem Absturz bleiben Luecken.
    let ueber = halt - mix(1.06, 0.26, dicht) + 0.24 * perlen;
    let weich = 0.045 + 0.45 * smoothstep(0.01, 0.10, breit);
    let da = smoothstep(-weich, weich, ueber) * smoothstep(0.04, 0.16, dicht);
    let dick = smoothstep(0.0, 0.60, ueber) * mix(0.45, 1.0, smoothstep(0.30, 0.68, wolke));
    return vec4f(da * (1.0 + 0.35 * min(perlen, 0.0)), clamp(dick + 0.25 * perlen, 0.0, 1.0), ballen / lage);
}

// Flocken im Schaum, etwa -1 bis 1. Sie treiben mit der Stroemung.
fn schaumkorn(xz: vec2f, strom: vec2f, breit: f32) -> f32 {
    const TAKT = 0.6;
    var aus = 0.0;
    for (var k = 0; k < 2; k++) {
        let lauf = bild.auge_zeit.w / TAKT + 0.5 * f32(k);
        let t = fract(lauf);
        let q = xz - strom * (TAKT * (t - 0.5));
        let saat = 5.3 * f32(k) + 1.7 * (floor(lauf) % 64.0);
        let grob = kachelrauschen(vec3f(q.x / 0.11, saat, q.y / 0.11)).w * (1.0 - smoothstep(0.03, 0.09, breit));
        let fein = kachelrauschen(vec3f(q.x / 0.03, saat + 7.0, q.y / 0.03)).w * (1.0 - smoothstep(0.008, 0.025, breit));
        // Einzelne Blasen von einem Zentimeter
        let blasen = kachelrauschen(vec3f(q.x / 0.011, saat + 11.0, q.y / 0.011)).w * (1.0 - smoothstep(0.003, 0.009, breit));
        aus += (1.0 - abs(2.0 * t - 1.0)) * (grob + 0.7 * fein + 0.45 * blasen);
    }
    return clamp(1.4 * aus, -1.0, 1.0);
}

// Sonnenlicht am Grund, von den kleinen Wellen gebuendelt, im Mittel 1. Zwei Netze loeschen
// einander stellenweise, darum brechen die Linien ab und wandern. `breit` ist ein Bildpunkt
// am Grund in m.
fn lichtnetz(xz: vec2f, tiefe: f32, breit: f32) -> f32 {
    // Ganz flach buendelt nichts, in der Tiefe verschwimmt es.
    let stark = smoothstep(0.01, 0.08, tiefe) * exp(-1.6 * tiefe) * (1.0 - smoothstep(0.02, 0.07, breit));
    if stark < 0.02 { return 1.0; }
    let weich = smoothstep(0.05, 0.45, tiefe);
    let zeit = bild.auge_zeit.w % 1024.0;
    let a = kachelrauschen(vec3f(xz.x / 0.17, 0.9 * zeit, xz.y / 0.17)).w;
    let b = kachelrauschen(vec3f(xz.y / 0.115, 1.2 * zeit + 40.0, -xz.x / 0.115)).w;
    let linie = 1.0 - min(abs(vec2f(a, b)) * mix(3.0, 1.3, weich), vec2f(1.0));
    let da = smoothstep(vec2f(-0.05), vec2f(0.40), vec2f(b, a));
    // Mittelwerte des Musters, am Rechner ausgezaehlt.
    return 1.0 + 1.5 * stark * (dot(linie * linie * da, vec2f(1.0, 0.7)) - mix(0.141, 0.241, weich));
}

// Wie `spiegelung`. Verschwindet der Strahl hinter etwas, dessen Rueckseite das Bild nicht
// kennt, gilt dessen sichtbare Seite. Mit Himmel an dieser Stelle laegen zwischen den Bloecken
// blaue Flecken.
fn nahspiegel(p: vec3f, r: vec3f, start: f32) -> vec4f {
    let a = bild.proj_sicht * vec4f(p, 1.0);
    let b = bild.proj_sicht * vec4f(r, 0.0);
    let mass = vec2f(0.5, -0.5);
    var t = start * (0.8 + 0.4 * streumuster((a.xy / a.w * mass + 0.5) * bild.aufloesung.xy));
    var davor = 0.0;
    var ersatz = vec4f(0.0);
    for (var i = 0; i < 11; i++) {
        let q = a + b * t;
        let uv = q.xy / q.w * mass + 0.5;
        if q.w < NAHE_EBENE || any(uv != saturate(uv)) { break; }
        let dort = tiefe_bei(uv);
        if dort <= 0.0 { break; }
        let wand = NAHE_EBENE / dort;
        if q.w > wand {
            let rand = smoothstep(vec2f(0.0), vec2f(0.04), uv) * smoothstep(vec2f(0.0), vec2f(0.04), 1.0 - uv);
            // Weit hinter der Wand ist der Strahl laengst vorbei, etwa an einem Stein vor dem Auge.
            if q.w - wand < (t - davor) * 1.2 + 0.05 { return vec4f(hell_bei(uv), rand.x * rand.y); }
            if ersatz.a == 0.0 && q.w - wand < 1.0 { ersatz = vec4f(hell_bei(uv), 0.8 * rand.x * rand.y); }
        }
        davor = t;
        t *= 1.6;
    }
    return ersatz;
}

// Streuung der Neigung, die auch glattes Wasser hat
const BLANK = 2.5e-4;
@fragment fn suess_farbe(e: SuessAus) -> SuessFarbe {
    let im_loeser = e.gerechnet > 0.5;
    if im_loeser != im_bach(e.ort.xz) { discard; }
    let auge = bild.auge_zeit.xyz;
    let v = normalize(auge - e.ort);
    let dx = dpdx(e.ort.xz);
    let dy = dpdy(e.ort.xz);
    let uv = e.pos.xy * bild.aufloesung.zw;
    let hinten = welt_aus_tiefe(uv, max(textureLoad(szene_tiefe, vec2i(e.pos.xy), 0), 1e-7));
    let dicke = e.ort.y - hinten.y;
    // Schmaler als ein paar Bildpunkte blitzte ein Bach nur noch. Es zaehlt die schmale Seite
    // des Bildpunkts, sonst verschwaende jede flach gesehene Lagune.
    let schmal = min(length(dx), length(dy));
    let deckung = smoothstep(0.0, 0.012, dicke) * (1.0 - smoothstep(0.3, 1.2, schmal));
    if deckung <= 0.01 { discard; }

    let tempo = length(e.strom.xy);
    let punkt = sqrt(max(length(dx), length(dy)) * schmal);
    var welle = kraeuselung(e.ort.xz, e.strom.xy, e.strom.z, e.strom.w, punkt);
    welle += vec4f(windwellen(e.ort.xz, punkt), 0.0);
    var regen = regen_ringe(e.ort.xz + 0.05 * welle.xy, dx, dy);
    if bild.regen.x > 0.02 { regen *= regen_frei(e.ort, vec3f(0.0, 1.0, 0.0), 0.0, 0.0); }
    // Duenn laeuft es glatt aus, sonst zitterte die Kante.
    let voll = smoothstep(0.0, 0.05, dicke);
    // Am Rand zieht sich das Wasser hoch. Der schmale Saum glaenzt und zeichnet das Ufer.
    let flaeche = dx.x * dy.y - dx.y * dy.x;
    let gd = vec2f(dpdx(dicke), dpdy(dicke));
    let anstieg = vec2f(gd.x * dy.y - gd.y * dx.y, gd.y * dx.x - gd.x * dy.x) / select(flaeche, 1e-9, abs(flaeche) < 1e-9);
    let am_ufer = exp(-dicke / 0.004) * (1.0 - smoothstep(0.004, 0.02, punkt)) * smoothstep(0.02, 0.08, length(anstieg));
    let saum = -0.55 * am_ufer * anstieg / max(length(anstieg), 1e-4);
    var neigung = welle.xy * voll + regen.xy + saum;
    var stufe = 0.0;
    let gilt = select(0.0, bach_sicht(e.ort.xz), im_loeser);
    if im_loeser {
        let g = clamp(textureSampleLevel(feld_bachneigung, feld_filter, bach_uv(e.ort.xz), 0.0).xy, vec2f(-1.2), vec2f(1.2)) * voll * gilt;
        neigung += g;
        stufe = smoothstep(0.12, 0.5, length(g));
    }
    let blank = vec2f(max(welle.z * voll + regen.z, 0.0) + BLANK);
    // Bewegtes Wasser ist auch zwischen den gezeichneten Wellen kraus. Himmel und Steine
    // spiegeln darin weich. Die Sonne ist so hell, dass ihre Punkte trotzdem scharf bleiben.
    let kraus = (0.012 * smoothstep(0.05, 0.4, tempo) + 0.020 * smoothstep(0.02, 0.20, e.strom.w)) * voll;
    let s2 = blank + kraus;
    var n = normalize(vec3f(-neigung.x, 1.0, -neigung.y));
    var nv = dot(n, v);
    // Eine Flaeche, die vom Auge weg kippt, sieht man kaum. Zurueckgebogen soll sie nicht auch
    // noch spiegeln, sonst steht dort ein Fleck aus reinem Himmel.
    let zugewandt = smoothstep(-0.15, 0.30, nv);
    let mindest = mix(0.02, 0.22, stufe);
    if nv < mindest { n = normalize(n + v * (mindest - nv)); nv = max(dot(n, v), 0.02); }

    // --- Brechung zum Grund
    let t = refract(-v, normalize(n + vec3f(0.0, 0.1, 0.0)), 1.0 / BRECHZAHL);
    let lot = max(dicke, 0.002);
    let strahl = min(lot / max(-t.y, 0.2), 20.0);
    // Am Bildrand fehlt, was der gebrochene Strahl traefe. Je naeher er ihm kaeme, desto mehr
    // geht er in den geraden ueber. Der Faktor 0,6 haelt benachbarte Strahlen auseinander:
    // Liefen sie am Rand auf dieselbe Zeile zu, stuende der Grund dort in Streifen.
    let versatz = bild_uv(e.ort + t * strahl).xy - uv;
    let platz = select(uv, 1.0 - uv, versatz > vec2f(0.0));
    let frei = 1.0 - exp(-0.6 * platz / max(abs(versatz), vec2f(1e-5)));
    var ziel = uv + versatz * min(frei.x, frei.y);
    var grund = welt_aus_tiefe(ziel, max(tiefe_bei(ziel), 1e-7));
    // Was davor aus dem Wasser ragt oder ausserhalb des Bilds liegt, trifft der Strahl nicht.
    if any(ziel != saturate(ziel)) || grund.y > e.ort.y - 0.001 || distance(grund, auge) < distance(e.ort, auge) {
        ziel = uv;
        grund = hinten;
    }
    let s = min(distance(grund, e.ort), 1.25 * strahl);
    let grundtiefe = min(max(e.ort.y - grund.y, 0.0), 1.25 * lot);

    // --- Licht am Grund, wie im Meer
    let l = bild.sonne_dt.xyz;
    let ls = -refract(-l, vec3f(0.0, 1.0, 0.0), 1.0 / BRECHZAHL);
    let sonne = sonne_einstrahlung() * max(l.y, 0.0) * sonne_sicht(e.ort + vec3f(0.0, 0.03, 0.0), vec3f(0.0, 1.0, 0.0));
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    let ein_sonne = sonne * (1.0 - 0.02 - 0.98 * pow(1.0 - l.y, 5.0));
    var schweb = bild.boden.w;
    if im_gebiet(e.ort.xz) { 
        // Zum Rand des Bereichs hin klar, draussen kennt niemand die Truebung.
        schweb += textureSampleLevel(feld_schwebstoff, feld_filter, feld_uv(e.ort.xz), 0.0).x * smoothstep(0.0, 8.0, bis_rand(e.ort.xz, bild.bereich.xy));
    }
    var luft = 0.0;
    if im_loeser { luft = textureSampleLevel(feld_bachschaum, feld_filter, bach_uv(e.ort.xz), 0.0).x * gilt; }
    // Unter dem Schaum ist das Wasser voller Blasen und milchig, ohne den Grund zu verdecken.
    let bb = RUECKSTREUUNG + schweb_streut(schweb) + vec3f(1.5) * luft * luft;
    let k = ABSORPTION + schweb_schluckt(schweb) + bb * 4.0;
    let anteil_sonne = sonne / max(sonne + himmel, vec3f(1e-6));
    let netz = lichtnetz(grund.xz + 0.4 * grundtiefe * neigung, grundtiefe, punkt);
    let unten_licht = anteil_sonne * (ein_sonne / max(sonne, vec3f(1e-6))) * exp(-k * grundtiefe / ls.y) * netz
        + (1.0 - anteil_sonne) * 0.94 * exp(-k * grundtiefe * 1.2);
    var grund_hell = hell_bei(ziel);
    // Im Bild ohne Wasser glaenzt der nasse Grund, unter Wasser nicht.
    let matt = 0.42 / PI * dot(sonne + himmel, vec3f(0.33));
    let zu_hell = dot(grund_hell, vec3f(0.33)) / max(matt, 1e-6);
    grund_hell *= mix(1.0, min(1.0, 1.0 / max(zu_hell, 1e-3)), smoothstep(0.01, 0.06, grundtiefe));
    let ks = k * (1.0 + max(-t.y, 0.1) / ls.y);
    let streu = (ein_sonne + 0.94 * himmel) * bb / (k + bb) * 0.33 / PI * 1.4 * (1.0 - exp(-ks * s));
    let innen = grund_hell * unten_licht * exp(-k * s) + streu;

    // --- Spiegelung
    let sigma = sqrt(0.5 * (s2.x + s2.y));
    let fr = wasser_spiegelt(nv, sigma) * mix(0.15, 1.0, zugewandt);
    let r0 = reflect(-v, n);
    let r = normalize(vec3f(r0.x, abs(r0.y) + 0.002, r0.z));
    var oben = himmel_strahl_rau(r, sigma);
    let weg = distance(auge, e.ort);
    let nah = 1.0 - smoothstep(18.0, 28.0, weg);
    if fr * nah > 0.08 {
        let treffer = nahspiegel(e.ort + vec3f(0.0, 0.01, 0.0), r, 0.03 + 0.012 * weg);
        oben = mix(oben, treffer.rgb, treffer.a * nah);
    }
    // Die Sonne ist kleiner als die Rauheit, mit der sich der Himmel spiegelt. Was die Neigung
    // von Punkt zu Punkt springt, zaehlt wie im Meer zur Streuung, sonst flimmerte es.
    let glatt = neigung - regen.xy;
    let sprung_x = dpdx(glatt);
    let sprung_y = dpdy(glatt);
    let streut = max(blank - BLANK, vec2f(0.0)) + 0.15 * min(sprung_x * sprung_x + sprung_y * sprung_y, vec2f(0.1));
    let glanz = sonnenglanz(n, streut + 1.2e-5, v, nv) * step(0.0, dot(n, l));
    var farbe = innen * (1.0 - fr) + oben * fr + sonne * min(glanz, 400.0) / max(l.y, 0.05);

    // Weiss wird es in den Spuren hinter den Bloecken. Dazwischen laeuft es glatt.
    let spur_uv = (e.ort.xz - schaumort.xy) / schaumort.z + 0.5;
    let rand = max(abs(spur_uv.x - 0.5), abs(spur_uv.y - 0.5));
    let spur = textureSampleLevel(schaumkarte, feld_filter, spur_uv, 0.0).x * (1.0 - smoothstep(0.44, 0.49, rand));
    var weiss = spur * smoothstep(0.05, 0.2, tempo) * (1.0 - gilt);
    var schaum_da = 0.0;
    if im_loeser && luft > 0.02 {
        let s = schaumbild(e.ort.xz, e.strom.xy, luft, punkt);
        // Ballen werfen Schatten aufeinander, in dichtem Schaum am staerksten.
        let nf = normalize(vec3f(-neigung.x - 1.9 * s.z * s.y, 1.0, -neigung.y - 1.9 * s.w * s.y));
        let licht_drauf = sonne * clamp(dot(nf, l) / max(l.y, 0.2), 0.25, 1.5) + himmel * mix(0.35, 1.0, nf.y * nf.y);
        // In den Mulden zwischen den Ballen liegt Schatten, duenne Stellen sind graues Wasser.
        let hell = mix(0.30, 0.74, smoothstep(0.05, 0.85, s.y));
        schaum_da = s.x * mix(0.30, 0.80, s.y) * smoothstep(0.0, 0.02, dicke);
        farbe = mix(farbe, hell / PI * licht_drauf, schaum_da);
    }
    if weiss > 0.02 {
        let korn = schaumkorn(e.ort.xz, e.strom.xy, punkt);
        // Dicht am Stein, stromab reisst er in Fetzen mit harten Raendern auf. Duenne und alte
        // sind grau und lassen das Wasser durch.
        let schwelle = 1.12 - 1.05 * weiss;
        let weich = 0.05 + 6.0 * punkt;
        let dicht = smoothstep(schwelle - weich, schwelle + weich, 0.5 + 0.5 * korn);
        let dick = smoothstep(0.0, 0.45, 0.5 + 0.5 * korn - schwelle);
        let hell = mix(0.42, 0.78, dick) * clamp(0.88 + 0.30 * korn, 0.5, 1.05);
        let deckt = mix(0.45, 0.92, dick);
        farbe = mix(farbe, hell / PI * (sonne + himmel), deckt * dicht * smoothstep(0.0, 0.03, dicke));
    }

    farbe = mix(hell_bei(uv), farbe, deckung);
    let ringe_da = 0.45 * smoothstep(0.015, 0.10, length(regen.xy));
    let vorher = e.ort - vec3f(e.strom.x, 0.0, e.strom.y) * bild.sonne_dt.w;
    // Man sieht vor allem den Grund, und der steht. Erst flach gesehen zaehlt die Flaeche, und
    // Schaum treibt immer. Als stehend gemeldet verwischte ihn die Glaettung zu Pinselstrichen.
    return SuessFarbe(vec4f(farbe, 1.0 + ringe_da), bewegung_von(e.ort, mix(e.ort, vorher, max(fr, smoothstep(0.1, 0.4, schaum_da)))));
}
