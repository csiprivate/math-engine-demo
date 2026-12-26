// Freie Sicht zur Sonne: Schattenstufen mit entfernungsabhaengigem Halbschatten.
// Setzt luft.wgsl und die Gruppen 0 bis 2 voraus.

const SONNE_WINKEL = 0.004651;
const SCHATTEN_TIEFE = 800.0;
const SCHATTEN_PIXEL = 2048.0;
const GOLD = 2.39996323;

// Um den Goldenen Winkel weiterdrehen. Das ersetzt Sinus und Kosinus je Probe.
const GOLD_1 = vec2f(-0.73736888, 0.67549029);
fn gedreht(a: vec2f, um: vec2f) -> vec2f { return vec2f(a.x * um.x - a.y * um.y, a.x * um.y + a.y * um.x); }

fn bildrauschen(p: vec2u, nr: f32) -> f32 {
    let q = vec2f(p) + 5.588238 * (nr % 64.0);
    return fract(52.9829189 * fract(dot(q, vec2f(0.06711056, 0.00583715))));
}

// Weltort eines Bildpunkts aus der Tiefe entlang der Blickachse.
fn blick_strahl(uv: vec2f) -> vec3f {
    let m = bild.proj_sicht_invers;
    return m[0].xyz * (uv.x * 2.0 - 1.0) + m[1].xyz * (1.0 - uv.y * 2.0) + m[3].xyz;
}
// Hoehe des Strahls durch den halben Bildpunkt q ueber der Ebene n, bei Achsentiefe 1. Sie
// waechst gleichmaessig mit q: dot(xyz, vec3(q, 1)). Das spart je Nachbar den ganzen Ort.
fn halbe_ebene(n: vec3f) -> vec3f {
    let null_ = dot(blick_strahl(0.5 * bild.aufloesung.zw), n);
    let quer = 4.0 * bild.aufloesung.z * dot(bild.proj_sicht_invers[0].xyz, n);
    let hinab = -4.0 * bild.aufloesung.w * dot(bild.proj_sicht_invers[1].xyz, n);
    return vec3f(quer, hinab, null_);
}
fn achsentiefe(t: f32) -> f32 { return 1.0 / max(t * bild.proj_sicht_invers[2].w, 1e-9); }
// Kantenlaenge eines Bildpunkts in m bei Achsentiefe 1.
fn pixelmass() -> f32 { return length(bild.proj_sicht_invers[1].xyz) * 2.0 * bild.aufloesung.w; }

// Grund unter mehr als 2,5 m Wasser. Von oben kommen dort hoechstens 30 % des Lichts
// wieder heraus, gebrochen an bewegten Wellen und ueberdeckt von der Spiegelung.
// Feine Schatten und Verdeckung sind dann nicht mehr zu erkennen.
fn tief_unter_wasser(ort: vec3f) -> bool { return ort.y < -2.5 && bild.auge_zeit.y > 0.3; }

// p Ort, g Normale der gezeichneten Flaeche, z Zufall 0..1. `tuch` gilt fuer duenne
// Teile. Gewoelbtes Tuch, das die Sonne streift, beschattet sich an einer Kante, die
// jeden Texel der Karte zu einem langen Zacken zieht. Dort mittelt ein breiterer Kreis.
// `spiel` begrenzt in m, wie viel Abstand ein Verdecker haben muss, siehe `maske_rechnen`.
// Dahinter steht, wie weit der Halbschatten an dieser Stelle reicht, in m.
fn sonne_sicht_weich(p: vec3f, g: vec3f, z: f32, tuch: bool, spiel: f32) -> vec2f {
    for (var i = 0u; i < SCHATTEN_STUFEN; i++) {
        let m = bild.schatten[i];
        let q = m * vec4f(p, 1.0);
        // Der Zufall verteilt den Wechsel der Stufe auf einen Saum.
        if any(abs(q.xy) > vec2f(0.985 - 0.09 * z)) || q.z <= 0.0 || q.z >= 1.0 { continue; }
        // Halbe Kante der Stufe in m.
        let halb = 1.0 / length(vec3f(m[0].x, m[1].x, m[2].x));
        let texel = 2.0 * halb / SCHATTEN_PIXEL;
        // Neigung der Flaeche im Licht, sonst beschattet sie sich bei tiefer Sonne selbst.
        let ng = vec3f(dot(vec3f(m[0].x, m[1].x, m[2].x), g) * halb,
            dot(vec3f(m[0].y, m[1].y, m[2].y), g) * halb, max(dot(bild.sonne_dt.xyz, g), 0.06));
        let schief = -ng.xy / ng.z;
        let voll = texel * (1.0 + 0.9 * (abs(schief.x) + abs(schief.y))) + 0.0006;
        let abstand = min(voll, spiel);
        let neigung = schief * (abstand / voll);
        let tiefe = q.z * SCHATTEN_TIEFE;
        let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
        let je_m = vec2f(0.5, -0.5) / halb;

        // Verdecker suchen. Einer zaehlt nur, wenn er die Sonnenscheibe streift. Nahe
        // Verdecker liegen dabei in einem Kegel von wenigen Texeln, ferne weit
        // aussen. Die Abstaende wachsen deshalb im gleichen Verhaeltnis.
        let suche = clamp(0.16, 3.0 * texel, 0.12 * halb);
        let kern = 0.7 * texel;
        var summe = 0.0;
        var treffer = 0.0;
        let wuchs = pow(suche / kern, 1.0 / 11.0);
        var r = kern * pow(wuchs, z);
        var zeiger = vec2f(cos(z * 7.0 * GOLD), sin(z * 7.0 * GOLD));
        for (var k = 0; k < 11; k++) {
            let o = zeiger * r;
            let c = clamp(uv + o * je_m, vec2f(0.0), vec2f(0.99999));
            let d = textureLoad(licht_schatten, vec2u(c * SCHATTEN_PIXEL), i, 0) * SCHATTEN_TIEFE - tiefe;
            if d - dot(neigung, o) > abstand && r <= d * SONNE_WINKEL + 1.5 * texel {
                summe += d;
                treffer += 1.0;
            }
            r *= wuchs;
            zeiger = gedreht(zeiger, GOLD_1);
        }
        if treffer < 0.5 { return vec2f(1.0, 0.0); }
        let fern = summe / treffer;
        // Taue und Mast stehen weiter weg und behalten ihren scharfen Schatten.
        let selbst = (1.0 - smoothstep(0.2, 0.6, dot(bild.sonne_dt.xyz, g))) * (1.0 - smoothstep(0.4, 1.2, fern));
        let weite = max(fern * SONNE_WINKEL, select(1.3, mix(1.3, 4.0, selbst), tuch) * texel);
        // Kein Abbruch, wenn die ersten Proben im Schatten liegen: Unter Laub ist jeder
        // Sonnenfleck das Bild der Sonne durch ein Loch. Der Rand der Scheibe ist dort verdeckt
        // und die Mitte offen, sechs Proben am Rand gaben schwarze Punkte.
        var frei = 0.0;
        zeiger = vec2f(cos(z * 11.0 * GOLD), sin(z * 11.0 * GOLD));
        let innen = fract(z * 13.0);
        for (var k = 0; k < 16; k++) {
            let o = zeiger * (weite * sqrt((f32(k) + innen) / 16.0));
            zeiger = gedreht(zeiger, GOLD_1);
            frei += textureSampleCompareLevel(licht_schatten, licht_vergleich, uv + o * je_m, i,
                (tiefe + dot(neigung, o) + abstand) / SCHATTEN_TIEFE);
        }
        return vec2f(frei / 16.0, weite);
    }
    return vec2f(1.0, 0.0);
}

// Freie Sicht auf den Lichthof der Sonne: wenige Strahlen in einem Kegel von rund
// 25 Grad durch eine Schattenstufe. z Zufall 0..1.
fn hof_sicht(p: vec3f, n: vec3f, z: f32) -> f32 {
    let s = bild.sonne_dt.xyz;
    for (var i = 0u; i < SCHATTEN_STUFEN; i++) {
        let m = bild.schatten[i];
        let q = m * vec4f(p, 1.0);
        // Die Strahlen laufen bis 0,28 weiter. Wer die Stufe verliesse, saehe dort keinen
        // Verdecker mehr, und am Rand jeder Stufe fiele der Hof als heller Saum durchs Laub.
        let innen = select(0.7, 0.9, i + 1u == SCHATTEN_STUFEN);
        if any(abs(q.xy) > vec2f(innen)) || q.z <= 0.0 || q.z >= 1.0 { continue; }
        let halb = 1.0 / length(vec3f(m[0].x, m[1].x, m[2].x));
        let texel = 2.0 * halb / SCHATTEN_PIXEL;
        let ng = vec3f(dot(vec3f(m[0].x, m[1].x, m[2].x), n) * halb,
            dot(vec3f(m[0].y, m[1].y, m[2].y), n) * halb, max(dot(s, n), 0.06));
        let abstand = texel * (1.5 + (abs(ng.x) + abs(ng.y)) / ng.z) + 0.001;
        let uv = q.xy * vec2f(0.5, -0.5) + 0.5;
        let tiefe = q.z * SCHATTEN_TIEFE;
        var frei = 0.0;
        for (var k = 0; k < 2; k++) {
            let x = (f32(k) + fract(z * 5.0 + 0.3)) / 2.0;
            // Gleich viel Licht je Strahl, gerechnet fuer 9 bis 40 Grad Sonnenhoehe.
            let weit = tan(0.03 + 0.36 * pow(x, 1.2));
            let a = (f32(k) + z * 7.0) * GOLD;
            let o = vec2f(cos(a), sin(a)) * weit * vec2f(0.5, -0.5) / halb;
            // Strahlen unter die Flaeche tragen nichts bei und nichts ab.
            var sicht = 1.0;
            var t = max(3.0 * texel, 0.006) * (1.0 + z);
            for (var j = 0; j < 9; j++) {
                let c = uv + o * t;
                if any(c <= vec2f(0.0)) || any(c >= vec2f(1.0)) { break; }
                let d = textureLoad(licht_schatten, vec2u(c * SCHATTEN_PIXEL), i, 0) * SCHATTEN_TIEFE - tiefe;
                // Weit entfernte Verdecker trifft erst ein spaeterer Schritt. Dicht am
                // Punkt gilt das weniger: Ein Stein, der aufliegt, ist dort schon dick.
                let dick = mix(12.0, 2.4, smoothstep(0.03, 0.15, t));
                if d > t + abstand && (d < dick * t || j == 8) { sicht = 0.0; break; }
                t *= 1.9;
            }
            frei += sicht / 2.0;
        }
        return frei;
    }
    return 1.0;
}

// Eigener Strahl durch das feine Hoehenfeld. Die Schattenstufe streckt ihr Texel
// bei tiefer Sonne auf rund einen Zentimeter und verliert Koerner und Kanten.
fn nahfeld_sicht(p: vec3f, z: f32) -> f32 {
    if !im_nahfeld(p.xz) { return 1.0; }
    let s = bild.sonne_dt.xyz;
    let start = max(p.y, textureSampleLevel(feld_nah_hoehe, feld_filter, nah_uv(p.xz), 0.0).x) + 0.0002;
    var frei = 1.0;
    var t = 0.0012 * (1.0 + 0.2 * z);
    for (var k = 0; k < 30; k++) {
        let xz = p.xz + s.xz * t;
        if !im_nahfeld(xz) { break; }
        let ueber = start + s.y * t - textureSampleLevel(feld_nah_hoehe, feld_filter, nah_uv(xz), 0.0).x;
        frei = min(frei, 0.5 + 0.5 * ueber / (t * SONNE_WINKEL + 0.00015));
        if frei <= 0.0 { return 0.0; }
        t *= 1.2;
    }
    return clamp(frei, 0.0, 1.0);
}
