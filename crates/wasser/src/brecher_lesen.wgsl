// Querschnitt der brechenden Wellen. Der Aufrufer liefert
// `front_lesen(spalte, zeile)`: Zeile 0 bis 7 Lage z, Staerke, Phase und Hoehe je
// Wellenfront, Zeile 8 bis 15 Fusshoehe, Steigung dz/dx, Wurf und Tempo.
// `front_mitte()` nennt das x, um das die Spalten liegen. Lagen und Orte zaehlen in der Welt.
//
// Alle Kennwerte sind entlang des Kamms stetig, und der Querschnitt ist eine
// durchgehende Kurve. Die Flaeche kann deshalb weder reissen noch umklappen.

const FRONTEN = 8;
// Reichweite des Querschnitts hinter und vor der Front in Wellenhoehen.
const HINTEN = 1.9;
const VORN = 1.7;

struct Front {
    z: f32,
    staerke: f32,
    phase: f32,
    hoehe: f32,
    fuss: f32,
    steigung: f32,
    wurf: f32,
    tempo: f32,
}
// Plaetze mit einer Front an diesem x, je einer ein Bit.
fn fronten_bei(x: f32) -> u32 {
    return u32(front_lesen(i32(clamp((x - front_mitte() + 0.5 * GEBIET) * WASSER_JE_M, 0.0, 1023.0)), 2 * FRONTEN).x);
}
// Zwischen zwei Spalten wird nur gemittelt, wenn beide dieselbe Welle fuehren.
// Sonst gilt bis zur Mitte die naehere, denn auf der anderen Seite fuehrt ein
// anderer Platz dieselbe Welle weiter.
fn front_bei(x: f32, k: i32) -> Front {
    let p = clamp((x - front_mitte() + 0.5 * GEBIET) * WASSER_JE_M - 0.5, 0.0, 1022.999);
    let i = i32(p);
    let t = p - f32(i);
    var a0 = front_lesen(i, k);
    var a1 = front_lesen(i + 1, k);
    if max(a0.y, a1.y) < 0.002 { return Front(a0.x, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0); }
    var b0 = front_lesen(i, k + FRONTEN);
    var b1 = front_lesen(i + 1, k + FRONTEN);
    var f = t;
    if b0.w <= 0.0 || b1.w <= 0.0 || abs(a0.x - a1.x) > 0.15 {
        f = step(0.5, t);
        a0.x += b0.y * t * WASSER_ZELLE;
        a1.x -= b1.y * (1.0 - t) * WASSER_ZELLE;
    }
    let a = mix(a0, a1, f);
    let b = mix(b0, b1, f);
    return Front(a.x, a.y, a.z, max(a.w, 0.02), b.x, b.y, b.z, b.w);
}

// Ort in Wellenhoehen relativ zu Front und Fuss, Dicke der Schicht, freie Sicht
// zum Himmel, Schaumanteil.
struct Punkt { ort: vec2f, dicke: f32, frei: f32, weiss: f32 }

const WURZEL = 0.24;

// Strahl des Kamms zur Flugzeit t, 1 beim Aufschlag.
fn strahl(t: f32) -> vec2f { return vec2f(-0.15 + 1.05 * t, 1.0 + 0.14 * t - 1.10 * t * t); }
// Der Ansatz an der Welle ist dick, die Spitze duenn.
fn strahl_unten(t: f32, dick: f32) -> vec2f {
    let r = normalize(vec2f(1.05, 0.14 - 2.2 * t));
    return strahl(t) + vec2f(r.y, -r.x) * dick;
}

// Sturzbrecher: u laeuft von hinten ueber Kamm, Lippe und Roehre vor die Welle.
fn sturz(u: f32, flug: f32) -> Punkt {
    if u < 0.24 {
        let a = u / 0.24;
        return Punkt(vec2f(mix(-HINTEN, -0.15, a), 1.0 - 0.12 * (1.0 - a) * (1.0 - a)), 1.0, 1.0, 0.0);
    }
    if u < 0.50 {
        let a = (u - 0.24) / 0.26;
        let spitze = smoothstep(0.8, 1.0, a);
        return Punkt(strahl(a * flug) + vec2f(0.015, -0.025) * spitze, mix(WURZEL, 0.04, a), 1.0,
            smoothstep(0.55, 1.0, a) * smoothstep(0.35, 0.9, flug));
    }
    if u < 0.68 {
        let a = (u - 0.50) / 0.18;
        let dick = mix(0.05, WURZEL, a);
        return Punkt(strahl_unten(flug * (1.0 - a), dick), dick, mix(0.60, 0.25, a),
            (1.0 - smoothstep(0.0, 0.35, a)) * smoothstep(0.35, 0.9, flug));
    }
    let ende = vec2f(0.24 + 0.10 * flug, 0.02);
    if u < 0.88 {
        let a = (u - 0.68) / 0.20;
        let griff = vec2f(-0.14 - 0.30 * flug, 0.20);
        return Punkt(mix(mix(strahl_unten(0.0, WURZEL), griff, a), mix(griff, ende, a), a),
            0.6, mix(0.25, 0.55, a), 0.0);
    }
    let a = (u - 0.88) / 0.12;
    return Punkt(vec2f(mix(ende.x, VORN, a), 0.02 * (1.0 - a)), 1.0, mix(0.55, 1.0, a), 0.0);
}

// Schaumwalze nach dem Aufschlag. Sie reicht erst bis zum Aufschlagpunkt und
// zieht sich dann zu einer steilen Stirn zusammen.
// `flach` 0 steht als Wulst da, 1 laeuft in eine flache Zunge aus.
fn walze(u: f32, phase: f32, flach: f32) -> Punkt {
    let alt = smoothstep(1.2, 3.5, phase);
    let weit = mix(0.95, 0.42, alt) + 0.62 * flach * alt;
    let nach = 1.0 - smoothstep(2.5, 7.0, phase);
    if u < 0.24 {
        let a = u / 0.24;
        return Punkt(vec2f(mix(-HINTEN, -0.30, a), 1.0 - 0.12 * (1.0 - a) * (1.0 - a)), 1.0, 1.0, a * a);
    }
    if u < 0.88 {
        let a = (u - 0.24) / 0.64;
        // Gleichmaessige Schritte entlang der Kurve, sonst streckt sich der
        // Schaum am Fuss zu Zapfen.
        let w = 1.5708 * (1.0 - pow(1.0 - a, 1.6));
        let zeh = 0.10 * smoothstep(0.78, 1.0, a);
        let o = vec2f(-0.30 + (weit + 0.30) * pow(sin(w), 0.85), pow(max(cos(w), 0.0), mix(0.62, 1.55, flach * alt))) - vec2f(zeh, 0.0);
        return Punkt(o, 1.0, mix(1.0, 0.6, a * a * nach), 1.0);
    }
    let a = (u - 0.88) / 0.12;
    return Punkt(vec2f(mix(weit - 0.10, VORN, a), 0.0), 1.0, mix(0.6, 1.0, a), 1.0 - smoothstep(0.55, 1.0, a));
}

struct Brecher {
    // Verschiebung in x und z, neue Hoehe und deren Gewicht.
    versatz: vec2f,
    hoehe: f32,
    gewicht: f32,
    dicke: f32,
    frei: f32,
    weiss: f32,
    // Weg entlang des Querschnitts gegenueber der Ruhelage in m.
    bogen: f32,
    // 1, wo zwischen zwei Paketen die glatte Welle zu sehen ist.
    glatt: f32,
    // Luftblasen im Wasser, wo der Schaum in die glatte Welle uebergeht, 0 bis 1.
    milch: f32,
}

// Was nur entlang des Kamms wechselt. Neigungen brauchen drei Orte, zwei davon
// auf derselben Hoehe des Ufers, deshalb bleibt der letzte Kamm gemerkt.
struct Kamm {
    f: Front,
    // Flugphase samt Zacken und wie weit die Welle Walze ist.
    phase: f32,
    um: f32,
    klump: f32,
    // Hoehe gegenueber der Welle im Loeser, einmal vor dem Bruch und einmal als
    // Walze.
    hoch: vec2f,
    schub: f32,
    buckel: f32,
    // Wo ein Paket in sich zusammenfaellt, wird es negativ. `reif` 1 heisst, der
    // Aufschlag ist vorbei.
    takt: f32,
    reif: f32,
}
// Ein Kamm bricht in Paketen von anderthalb bis fuenf Metern. Jedes stuerzt fuer
// sich, bis zu 0,5 s nach dem Augenblick, in dem der Bruch dort vorbeikommt.
// Laeuft der Kamm schraeg, schoebe der Versatz Nachbarn aneinander vorbei, und die
// Flaeche klappte um. Dort ist er kleiner.
fn paket_verzug(x: f32, f: Front, zeit: f32) -> f32 {
    let n = wuerfel_rauschen(vec3f(x * 0.24, f.z * 0.04 + 11.0, zeit * 0.13));
    return 1.35 * smoothstep(-0.5, 0.9, n) / (1.0 + f.steigung * f.steigung);
}
var<private> kamm_x: f32 = 1e9;
var<private> kamm_k: i32 = -1;
var<private> kamm_wert: Kamm;
fn kamm_bei(x: f32, k: i32, zeit: f32) -> Kamm {
    if x == kamm_x && k == kamm_k { return kamm_wert; }
    var a = Kamm(front_bei(x, k), 0.0, 0.0, 0.0, vec2f(1.0), 0.0, 0.0, 0.0, 0.0);
    let f = a.f;
    if f.staerke >= 0.002 {
        a.phase = f.phase - paket_verzug(x, f, zeit);
        // Kaemme sind ueber 6 bis 12 m verschieden hoch, jede Welle anders.
        let gross = 0.85 * wuerfel_rauschen(vec3f(x * 0.18, zeit * 0.10, f.z * 0.05 + 3.0));
        a.hoch = vec2f(1.0 + clamp(0.13 * gross, -0.10, 0.07), clamp(0.80 + 0.52 * gross, 0.50, 1.10));
        // Schwaelle von ein bis zwei Metern geben der Oberkante eine Silhouette.
        let wulst = wuerfel_rauschen(vec3f(x * 0.80, zeit * 0.36, f.z * 0.10 + 21.0));
        // Der Betrag allein knickte, und der Knick liefe als Naht vom Kamm bis zum Fuss.
        a.buckel = 0.70 * (2.2 * sqrt(wulst * wulst + 0.02) - 0.72);
        // Nach dem Aufschlag faellt jedes Paket zusammen und stuerzt erneut.
        a.takt = 1.1 * wuerfel_rauschen(vec3f(x * 0.17, zeit * 0.40, f.z * 0.05 + 23.0));
        a.hoch.y = clamp(a.hoch.y * mix(1.0, 0.82 + 0.40 * a.takt, smoothstep(1.2, 2.2, a.phase)), 0.50, 1.10);
        a.reif = smoothstep(1.6, 2.8, a.phase);
        a.um = smoothstep(mix(0.45, 0.92, f.wurf), mix(1.1, 1.55, f.wurf), a.phase);
        if a.um > 0.0 {
            // Entlang des Kamms ist die Walze ungleich hoch und verschieden steil,
            // ueber einige Schritte Laenge und noch einmal ueber viele Meter. Die
            // Klumpen wandern langsam und zerfallen in rund zwei Sekunden. Sie
            // haengen an der Lage der Front, denn die Platznummer wechselt entlang
            // desselben Kamms, und dort risse die Flaeche.
            a.klump = 0.9 * a.takt + 1.2 * (a.hoch.y - 0.8);
            // Mal schiebt sich die Walze vor, mal faellt sie zurueck und in sich
            // zusammen.
            a.schub = 0.6 * a.buckel;
        }
    }
    kamm_x = x;
    kamm_k = k;
    kamm_wert = a;
    return a;
}

// Nur wer den Schaum der Front braucht, bezahlt dessen Fetzen.
var<private> brecher_fetzen: bool = false;
// Fernab ist das feinste Korn kleiner als ein Bildpunkt und entfaellt.
var<private> brecher_nah: bool = true;

// Wie viel von den mittleren und den kleinen Ballen an diesem Ort noch zu sehen ist.
// Der Aufrufer setzt es nach Abstand oder Maschenweite, damit nichts umspringt.
var<private> ballen_da: vec2f = vec2f(1.0, 0.0);
// Im Netz heben sie die Flaeche. Der Bildteil rechnet sie selbst am wahren Ort des
// Bildpunkts: Ein Dreieck reicht oft ueber die halbe Stirn, und zwischen seinen Ecken
// stimmt die Ruhelage nicht.
var<private> ballen_formen: bool = true;
// x Lage z der Front, y Hoehe der Welle in m, z Anteil der Ballen an diesem Ort.
var<private> ballen_front: vec3f = vec3f(0.0);

// Ballen einer hohen Walze: Hoehe in m und Tiefe der Furche. `ort` ist der wirkliche Ort in
// m, vom Kamm aus gemessen, er stuerzt mit der Zeit hinab. Der Parameter des Querschnitts
// taugt dafuer nicht, an der steilen Stirn aendert er sich kaum und zoege alles zu Strichen.
// Rund mit engen Kerben dazwischen wird es durch den Betrag. Jede Groesse liegt verdreht
// und verzogen, damit sich das Rauschen nicht erkennbar wiederholt.
//
// `anteil` ist die Staerke aller Ballen. Je hoeher die Welle, desto mehr zaehlen dazu
// Schwaelle von gut einem Meter.
fn walzenballen(ort: vec3f, anteil: f32) -> vec2f {
    let zug = vec3f(wuerfel_rauschen(ort * 0.7 + 51.0), wuerfel_rauschen(ort.yzx * 0.8 + 7.0), 0.0);
    let p = ort + 0.30 * zug;
    let g = min(2.4 * abs(wuerfel_rauschen(vec3f(0.97 * p.x - 0.24 * p.y, 0.97 * p.y + 0.24 * p.x, p.z) * 0.78 + 83.0)), 1.0);
    let a = min(2.4 * abs(wuerfel_rauschen(vec3f(0.80 * p.x + 0.60 * p.y, 0.80 * p.y - 0.60 * p.x, p.z) * 1.6 + 61.0)), 1.0);
    var hoch = 0.15 * (a - 0.45) + 0.24 * anteil * (g - 0.45);
    // Im Mittel gleich dunkel, ob die kleineren Ballen zu sehen sind oder nicht.
    var furche = 0.6 * (1.0 - smoothstep(0.02, 0.40, a)) + 0.4 * 0.38;
    if ballen_da.x > 0.0 {
        let q = p + 0.05 * zug.yxz;
        let b = min(2.4 * abs(wuerfel_rauschen(vec3f(0.94 * q.x - 0.34 * q.z, q.y, 0.94 * q.z + 0.34 * q.x) * 5.1 + 17.0)), 1.0);
        hoch += ballen_da.x * 0.055 * (b - 0.45);
        furche += ballen_da.x * 0.4 * (1.0 - smoothstep(0.02, 0.40, b) - 0.38);
    }
    if ballen_da.y > 0.0 {
        let c = min(2.4 * abs(wuerfel_rauschen(vec3f(0.50 * p.x + 0.87 * p.y, 0.50 * p.y - 0.87 * p.x, p.z) * 15.7 + 33.0)), 1.0);
        hoch += ballen_da.y * 0.016 * (c - 0.45);
        furche += ballen_da.y * 0.2 * (1.0 - smoothstep(0.02, 0.40, c) - 0.38);
    }
    return vec2f(hoch, clamp(furche, 0.0, 1.0));
}

// Anteil der Ballen je Hoehe der Welle in m: 6 % bei 0,5 m, die Haelfte bei 1 m.
fn ballen_anteil(hoehe: f32) -> f32 {
    let h = hoehe * hoehe;
    return h * h / (h * h + 1.0);
}

// Schraege Straehnen, die ueber die glatte Stirn hinabrinnen.
fn schaumfaden(x: f32, tief: f32, z: f32, zeit: f32) -> f32 {
    return wuerfel_rauschen(vec3f(x * 2.6 + 1.5 * tief, tief * 2.4 - zeit * 0.6, z * 0.12 + 37.0));
}

// Alle Fronten zusammen am ruhenden Ort `xz` mit Wasserspiegel `ohne`.
fn brecher_bei(xz: vec2f, ohne: f32, zeit: f32) -> Brecher {
    ballen_front = vec3f(0.0);
    var b = Brecher(vec2f(0.0), ohne, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    var dy = 0.0;
    for (var bits = fronten_bei(xz.x); bits != 0u; bits &= bits - 1u) {
        let k = i32(firstTrailingBit(bits));
        let a = kamm_bei(xz.x, k, zeit);
        let f = a.f;
        if f.staerke < 0.002 { continue; }
        let quer = 1.0 / sqrt(1.0 + f.steigung * f.steigung);
        let d = (xz.y - f.z) * quer;
        let u = (d / f.hoehe + HINTEN) / (HINTEN + VORN);
        if u <= 0.0 || u >= 1.0 { continue; }
        let phase = a.phase;
        let flug = clamp(phase, 0.02, 1.0) * mix(0.42, 1.0, f.wurf);
        let um = a.um;
        let s = sturz(u, flug);
        let w = walze(u, phase, smoothstep(-0.7, 0.8, -a.klump));
        var o = mix(s.ort, w.ort, um);
        let hoch = mix(a.hoch.x, min(a.hoch.y * (1.0 + 0.05 * a.schub + 0.08 * (a.klump - 1.2 * (a.hoch.y - 0.8))), 1.12), um);
        o.y *= mix(1.0, hoch, smoothstep(0.05, 0.3, u));
        o.y *= 1.0 + 0.26 * a.buckel * um * smoothstep(0.05, 0.22, u);
        o.x += (0.07 * a.schub + 0.16 * a.buckel) * um * smoothstep(0.24, 0.5, u) * (1.0 - smoothstep(0.88, 1.0, u));
        var kerbe = 1.0;
        let innen = smoothstep(0.04, 0.24, u) * (1.0 - smoothstep(0.86, 1.0, u));
        // Unter einem Hundertstel der Wellenhoehe traegt kein Ballen mehr auf.
        if innen * um * f.staerke > 0.05 {
            // Ballen in der Walze rollen nach vorn und unten.
            let q = vec3f(xz.x, u * 3.2 * f.hoehe - 0.7 * ohne - zeit * 1.1, zeit * 0.9 + f.z * 0.12 + 3.1);
            // Einzelne Schwaelle von einem halben bis zwei Metern ragen heraus,
            // dazwischen faellt die Walze zurueck. Sie wandern mit ihr.
            let schwall = 2.2 * abs(wuerfel_rauschen(vec3f(xz.x * 0.85, u * 1.7 * f.hoehe - zeit * 0.5, zeit * 0.45 + f.z * 0.12 + 31.0))) - 0.62;
            // Der Betrag gibt runde Ballen mit engen Kerben dazwischen.
            let fein = 2.4 * abs(wuerfel_rauschen(q * vec3f(4.3, 5.2, 2.0) + 11.0)) - 0.8;
            var n = 0.0;
            if brecher_nah { n = 2.4 * abs(wuerfel_rauschen(q * vec3f(10.0, 11.0, 3.0) + 23.0)) - 0.8; }
            // Alt gewordene Walzen haben ausgekocht, ihre Ballen fallen zusammen.
            let stark = innen * um * (1.0 - 0.7 * a.reif * smoothstep(0.1, 0.5, -a.takt)) * f.staerke * mix(1.0, 0.15, smoothstep(2.0, 5.5, f.phase));
            // In den Kerben zwischen den Schwaellen kommt weniger Himmel an.
            kerbe = 1.0 - 0.45 * innen * um * (1.0 - smoothstep(-0.62, -0.10, schwall));
            o += vec2f(0.26, 0.20) * schwall * innen * um * f.staerke * mix(1.0, 0.55, smoothstep(2.0, 6.0, f.phase));
            o += (vec2f(0.065, 0.055) * fein + vec2f(0.030, 0.030) * n) * stark;
            // Hohe Walzen sind zerrissen. Die Ballen wachsen stetig mit der Hoehe, bei der
            // gewohnten Brandung sind sie fast null.
            let gross = ballen_anteil(f.hoehe) * innen * um * smoothstep(0.0, 0.5, f.staerke);
            if gross > 0.004 {
                // Die Walze dreht sich, ihre Vorderseite stuerzt hinab.
                if gross > ballen_front.z { ballen_front = vec3f(f.z, f.hoehe, gross); }
                if ballen_formen {
                    let s = walzenballen(vec3f(xz.x, f.fuss + o.y * f.hoehe + 1.6 * zeit, o.x * f.hoehe + f.z * 0.12), ballen_anteil(f.hoehe));
                    o += vec2f(0.80, 0.60) * s.x * gross / f.hoehe;
                }
            }
        }
        // Schwaelle, Pakete und Ballen zusammen heben den Schaum hoechstens ein
        // Fuenftel ueber die Welle und druecken ihn kaum unter ihren Fuss.
        if um > 0.0 {
            let ueber = max(o.y - 1.0, 0.0);
            o.y = max(min(o.y, 1.0) + 0.20 * (1.0 - exp(-ueber / 0.20)), -0.08);
        }
        // Tiefe unter dem Kamm, 0 bis 1. `u` taugt dafuer nicht: Fast die ganze steile
        // Stirn liegt bei demselben u, und jede Schraege darin staende senkrecht.
        let tief = select(0.0, clamp(1.0 - o.y / max(hoch, 0.4), 0.0, 1.0), u > 0.24);
        // Fuer die Muster zaehlen Meter, seitlich wie hinab. Sonst zoegen hohe
        // Sturmwellen sie zu Streifen, und Luecken staenden als Fenster darin.
        let hinab = tief * max(f.hoehe / 1.2, 1.0);
        // Der Schaum greift in Fetzen auf die glatte Nachbarwelle ueber, nicht mit
        // einer senkrechten Kante.
        var fetzen = 0.0;
        let weiss_ab = mix(0.45, 0.92, f.wurf);
        let weiss_bis = mix(1.1, 1.55, f.wurf);
        let reife = phase + 0.45 - 1.10 * tief;
        // Weiter weg von der Schwelle aendern die Fetzen am Ergebnis nichts mehr.
        if brecher_fetzen && reife > weiss_ab - 0.7 && reife < weiss_bis + 0.7 {
            fetzen = 0.55 * wuerfel_rauschen(vec3f(xz.x * 1.1, hinab * 1.6 - zeit * 0.6, f.z * 0.12 + 6.4))
                + 0.30 * wuerfel_rauschen(vec3f(xz.x * 3.1, hinab * 3.2 - zeit * 1.5, f.z * 0.12 + 2.9));
            if brecher_nah { fetzen += 0.22 * wuerfel_rauschen(vec3f(xz.x * 9.0, hinab * 7.0 - zeit * 2.0, f.z * 0.12 + 5.9)); }
        }
        // Weiss wird zuerst der Kamm und dann erst der Fuss. Auf ganzer Hoehe
        // zugleich staende am Ende jeder Walze eine senkrechte Schnittkante.
        let um_weiss = smoothstep(weiss_ab, weiss_bis, reife + 0.8 * fetzen);
        // Zwischen den Paketen liegt die glatte Welle frei. Ein Paket kippt entlang des
        // Kamms weg, darum steht die Kante schraeg. Oben ist die Luecke breit, nach
        // unten laeuft sie in Schlieren aus.
        var schleier = 0.0;
        // Davor und dahinter ist das Wasser schon milchig von Blasen.
        var milch = smoothstep(weiss_ab - 0.30, weiss_bis, reife + 0.5 * fetzen) * smoothstep(0.35, 0.75, phase);
        let steht = smoothstep(0.7, 1.2, f.phase) * (1.0 - um_weiss);
        if brecher_fetzen && (a.reif > 0.0 || steht > 0.0) {
            if a.reif > 0.0 {
                // Je weiter offen, desto tiefer reicht die freie Welle vom Kamm herab. So
                // laeuft jede Oeffnung an beiden Enden als Keil aus. Kurze Luecken
                // saehen aus wie Fenster.
                let offen = -1.25 * wuerfel_rauschen(vec3f((xz.x + 1.6 * hinab) * 0.17, zeit * 0.40, f.z * 0.05 + 23.0));
                // Hohe Sturmwellen brechen auf ganzer Breite durch, Oeffnungen darin
                // saehen aus wie Fenster.
                let frei = offen - 0.75 * tief - 1.2 * smoothstep(0.9, 1.5, f.hoehe);
                // So weit reichen die Zungen unten hoechstens ueber den Rand hinaus.
                if frei > -0.45 {
                    let faden = schaumfaden(xz.x, hinab, f.z, zeit);
                    // Feinere Zungen zerfransen den Rand, sonst steht dort eine Schnittkante.
                    var rand = 0.16 * faden + 0.16 * wuerfel_rauschen(vec3f(xz.x * 5.5 + 2.0 * hinab, hinab * 3.5 - zeit * 1.2, f.z * 0.12 + 41.0));
                    if brecher_nah { rand += 0.12 * wuerfel_rauschen(vec3f(xz.x * 15.0, hinab * 9.0 - zeit * 2.0, f.z * 0.12 + 43.0)); }
                    schleier = a.reif * smoothstep(0.0, 0.50, frei + rand);
                    milch *= 1.0 - a.reif * smoothstep(0.0, 0.60, frei + 0.30 * faden);
                }
            }
            // Auch ueber ein Paket, das noch steht, rinnen Schaumfaeden. Der Bruch im
            // Loeser ist dort schon vorbei, sein Schaumfeld zaehlt aber noch nicht.
            if steht > 0.0 {
                schleier = max(schleier, steht * (1.0 - 0.35 * smoothstep(0.10, 0.70, schaumfaden(xz.x, hinab, f.z, zeit))));
            }
            b.glatt = max(b.glatt, schleier * smoothstep(0.1, 0.4, f.staerke) * smoothstep(0.08, 0.2, u) * (1.0 - smoothstep(0.88, 1.0, u)));
        }
        // Vorn laeuft der Schaum in Lappen aus, nicht an einer geraden Kante.
        var saum = 1.0;
        if brecher_fetzen && u > 0.72 && um > 0.0 {
            var lappen = 0.6 * wuerfel_rauschen(vec3f(xz.x * 2.3, zeit * 0.9, f.z * 0.12 + 4.1));
            if brecher_nah { lappen += 0.5 * wuerfel_rauschen(vec3f(xz.x * 7.0, u * 9.0 - zeit, f.z * 0.12 + 8.3)); }
            saum = 1.0 - um * smoothstep(-0.05, 0.05, u - 0.90 - mix(0.09, 0.16, smoothstep(0.7, 1.4, f.hoehe)) * lappen);
        }
        let staerke = smoothstep(0.0, 0.5, f.staerke) * mix(1.0, 0.0, smoothstep(3.0, 8.0, f.phase))
            * smoothstep(0.03, 0.10, f.hoehe);
        // Beim Auslaufen geht die Walze in die duenne Zunge des Loesers ueber. Was
        // von ihr bleibt, sind Schaum und Saum aus schaum.wgsl.
        let rand = smoothstep(0.0, 0.22, u) * (1.0 - smoothstep(0.90, 1.0, u));
        let gewicht = rand * staerke;
        // Weiss bleibt sie laenger, als ihre Form traegt. Naehme das Weiss mit ihr
        // ab, risse am Kamm das Schaumnetz zu einer Reihe dunkler Punkte auf.
        // Wer schon gebrochen ist, bleibt auch mit wenig Staerke weiss.
        // Seine Breite waechst mit der Hoehe der Welle. Unter einer Handbreit bliebe
        // nur ein Faden auf dem Schaumteppich.
        let genug = mix(0.5, 0.28, smoothstep(1.0, 1.6, f.phase));
        // Am Ende eines Kamms loest sich das Weiss in Lappen auf, am Fuss zuerst.
        // Mit der Staerke allein hoerte es auf ganzer Hoehe an einer Kante auf.
        var haelt = f.staerke;
        if brecher_fetzen && haelt < 0.7 {
            // Mehrere Groessen zugleich, eine allein ergaebe ein rund ausgeschnittenes Ende.
            var lappen = 0.9 * wuerfel_rauschen(vec3f(xz.x * 1.3, hinab * 1.8 - zeit * 0.5, f.z * 0.12 + 13.7))
                + 0.6 * wuerfel_rauschen(vec3f(xz.x * 4.3, hinab * 5.0 - zeit * 1.1, f.z * 0.12 + 17.1));
            if brecher_nah { lappen += 0.45 * wuerfel_rauschen(vec3f(xz.x * 12.0, hinab * 13.0 - zeit * 1.8, f.z * 0.12 + 19.3)); }
            haelt = max(haelt - (1.0 - smoothstep(0.15, 0.45, haelt)) * (0.16 + 0.35 * lappen + 0.30 * tief), 0.0);
        }
        let weiss_traegt = smoothstep(0.0, 0.08, u) * (1.0 - smoothstep(0.90, 1.0, u)) * smoothstep(0.0, genug, haelt) * mix(1.0, 0.55, smoothstep(4.0, 11.0, f.phase))
            * smoothstep(0.05, 0.15, f.hoehe);
        b.milch = max(b.milch, milch * smoothstep(0.0, 0.5, weiss_traegt));
        let vor = (o.x * f.hoehe - d) * staerke * smoothstep(0.0, 0.06, u) * (1.0 - smoothstep(0.95, 1.0, u));
        b.versatz += vec2f(-f.steigung, 1.0) * quer * vor;
        dy += (f.fuss + o.y * f.hoehe - ohne) * gewicht;
        if gewicht >= b.gewicht {
            b.dicke = mix(s.dicke, w.dicke, um) * f.hoehe;
            b.frei = mix(1.0, mix(s.frei, w.frei, um) * kerbe, gewicht);
            // Gleichmaessige Laenge je Abschnitt, damit das Schaummuster nicht
            // gestreckt wird.
            let lang = mix(1.2 + 2.0 * flug, 0.3 + mix(1.75, 1.35, smoothstep(1.2, 3.5, phase)), um);
            var weg = -HINTEN + min(u, 0.24) / 0.24 * (HINTEN - 0.2);
            weg += clamp((u - 0.24) / 0.64, 0.0, 1.0) * lang + max(u - 0.88, 0.0) / 0.12 * (VORN - 0.35);
            b.bogen = (weg * f.hoehe - d) * smoothstep(0.0, 0.1, u) * staerke;
        }
        // Eine gebrochene Front bleibt weiss, auch wenn ihre Form schon ausgelaufen ist.
        b.weiss = max(b.weiss, smoothstep(0.03, 0.40, weiss_traegt) * mix(s.weiss, w.weiss, um_weiss) * saum * (1.0 - 0.9 * schleier));
        b.gewicht = max(b.gewicht, gewicht);
    }
    b.hoehe = ohne + dy;
    return b;
}
