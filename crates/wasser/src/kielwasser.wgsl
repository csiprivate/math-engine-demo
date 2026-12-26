// Kielwasser: Bugwelle, Schiffswellen und Schaum hinter einem fahrenden Schiff.
//
// Alles folgt allein aus der Bahn der letzten Sekunden. Jede Zelle sucht die
// Stelle, an der das Schiff ihr am naechsten war, und liest dort Alter und Tempo.
// So biegt sich das Kielwasser mit dem Kurs, und die Wellen laufen weiter, wenn
// das Schiff haelt.

struct Bahnpunkt { ort: vec2f, voraus: vec2f, alter: f32, tempo: f32, frei: vec2f }
// Laenge, Breite, Tiefgang, Zahl der Punkte. `umriss` haelt die halbe Breite der
// Wasserlinie an acht Stellen vom Bug zum Heck.
// `bug`: Hoehe des Wassers am Steven und wie schnell er eintaucht.
struct Schiff { mass: vec4f, umriss: array<vec4f, 2>, bug: vec4f, punkte: array<Bahnpunkt, PUNKTE> }
struct Fenster { mitte: vec2f, kante: f32, schiffe: u32, orte: array<vec4f, 4> }

@group(0) @binding(0) var<uniform> fenster: Fenster;
@group(0) @binding(1) var<storage, read> schiffe: array<Schiff>;
// Hoehe in m, Gefaelle in x und z. w: bis 0,25 geglaettetes Wasser, darueber Schaum.
@group(0) @binding(2) var ziel: texture_storage_2d<rgba16float, write>;

// Truebung durch Luftblasen, brechende Welle am Bug.
@group(0) @binding(3) var luft_ziel: texture_storage_2d<rg16float, write>;

const G = 9.81;

fn wuerfeln(p: vec2i) -> f32 {
    var h = bitcast<u32>(p.x) * 0x8da6b343u ^ bitcast<u32>(p.y) * 0xd8163841u;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h ^= h >> 13u;
    return f32(h & 0xffffu) / 65535.0;
}
fn bordwand(s: u32, form: f32) -> f32 {
    let q = clamp(form, 0.0, 1.0) * 7.0;
    let i = min(u32(q), 6u);
    let a = schiffe[s].umriss[i / 4u][i % 4u];
    let b = schiffe[s].umriss[(i + 1u) / 4u][(i + 1u) % 4u];
    return mix(a, b, q - f32(i));
}
// Hoeher als u^2 / 2g steigt das Wasser am Steven nie. Wie nah es herankommt, haengt
// am halben Winkel der Wasserlinie und am Tiefgang (Noblesse und andere 2008, nur ein
// Suchauszug geprueft). Ein stumpfer Bug erreicht die Grenze und bricht.
fn bugwelle(s: u32) -> f32 {
    let mass = schiffe[s].mass;
    let u = schiffe[s].punkte[0].tempo;
    let steil = max(schiffe[s].umriss[0][1] - schiffe[s].umriss[0][0], 0.0) * 7.0 / mass.x;
    let froude = u / sqrt(G * max(mass.z, 0.1));
    return u * u / (2.0 * G) * min(4.4 * steil * sqrt(1.0 + steil * steil) / (1.0 + froude), 1.0);
}
fn rauschen(p: vec2f) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(wuerfeln(i), wuerfeln(i + vec2i(1, 0)), w.x),
        mix(wuerfeln(i + vec2i(0, 1)), wuerfeln(i + vec2i(1, 1)), w.x), w.y);
}

// Schiffswellen nach Kelvin in tiefem Wasser, `x` hinter und `y` neben der
// Quelle in m. Je Ort treffen sich eine Welle quer zur Fahrt und eine, die nach
// aussen laeuft. Liefert Hoehe und Gefaelle in denselben Achsen fuer Hoehe 1.
fn schiffswelle(x: f32, y: f32, k0: f32, grenze: f32) -> vec3f {
    if x <= 0.0 { return vec3f(0.0); }
    let t = clamp(abs(y) / x, 1e-3, 0.35355);
    // Ausserhalb des Keils von 19,5 Grad klingen sie rasch ab.
    let aussen = max(abs(y) - 0.35355 * x, 0.0) * sqrt(k0 / max(x, 0.1));
    let da = exp(-aussen * aussen) * smoothstep(0.0, 1.5, k0 * x);
    if da < 0.004 { return vec3f(0.0); }
    let d = sqrt(max(1.0 - 8.0 * t * t, 0.0));
    let nah = inverseSqrt(max(k0 * length(vec2f(x, y)), 1.0) * max(d, 0.35));
    var summe = vec3f(0.0);
    for (var i = 0; i < 2; i++) {
        let neigt = (1.0 + select(-d, d, i == 1)) / (4.0 * t);
        let sek = sqrt(1.0 + neigt * neigt);
        // Kurze Wellen regt der Rumpf kaum an, und das Raster fasste sie nicht.
        let k = k0 * sek * sek;
        let a = select(0.7, 1.0, i == 1) * nah * exp(-k * grenze);
        if a < 0.002 { continue; }
        // Beide Wellen sind am Rand des Keils um eine Viertelwelle versetzt.
        let phase = k0 * sek * (x - abs(y) * neigt) + select(0.785, -0.785, i == 1);
        summe += a * vec3f(cos(phase), -sin(phase) * k0 * sek * vec2f(1.0, -neigt * sign(y)));
    }
    return summe * da;
}

@compute @workgroup_size(8, 8) fn kielwasser_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let n = f32(textureDimensions(ziel).x);
    let mitte = (vec2f(i.xy) + 0.5) / n - 0.5;
    let p = fenster.mitte + mitte * fenster.kante;
    var hoch = vec3f(0.0);
    var glatt = 0.0;
    var schaum = 0.0;
    var trueb = 0.0;
    var brandet = 0.0;
    for (var s = 0u; s < fenster.schiffe; s++) {
        let mass = schiffe[s].mass;
        let zahl = u32(mass.w);
        let jetzt = schiffe[s].punkte[0];
        // Abstand hinter der Schiffsmitte und daneben, dazu Alter, Tempo, Kurs.
        let q = p - jetzt.ort;
        var x = -dot(q, jetzt.voraus);
        var y = q.x * -jetzt.voraus.y + q.y * jetzt.voraus.x;
        var alter = 0.0;
        var u = jetzt.tempo;
        var voraus = jetzt.voraus;
        if x > 0.0 {
            var naechster = 1e9;
            for (var k = 1u; k < zahl; k++) {
                let a = schiffe[s].punkte[k - 1u];
                let b = schiffe[s].punkte[k];
                let weg = b.ort - a.ort;
                let t = clamp(dot(p - a.ort, weg) / max(dot(weg, weg), 1e-6), 0.0, 1.0);
                let ab = p - a.ort - weg * t;
                let d = dot(ab, ab);
                if d >= naechster { continue; }
                naechster = d;
                alter = mix(a.alter, b.alter, t);
                u = mix(a.tempo, b.tempo, t);
                voraus = normalize(mix(a.voraus, b.voraus, t) + vec2f(1e-6, 0.0));
                y = ab.x * -voraus.y + ab.y * voraus.x;
            }
            x = u * alter;
            // Hinter dem Ende der Bahn weiss niemand mehr etwas.
            if naechster >= 1e9 { continue; }
        }
        let halb = 0.5 * mass.x;
        var hub = vec3f(0.0);
        let ende = 1.0 - smoothstep(0.6, 1.0, alter / DAUER);
        if u > 0.35 {
            let k0 = G / (u * u);
            // Stau vor dem Bug: u^2 / 2g, ein schlanker Rumpf erreicht nur einen Teil.
            let stau = min(u * u / (2.0 * G), 0.12 * mass.x);
            let grenze = 0.10 * mass.z;
            let w = (schiffswelle(x + halb, y, k0, grenze) - 0.7 * schiffswelle(x - halb, y, k0, grenze))
                * stau * 2.2 * mass.y / mass.x * ende;
            hub.x += w.x;
            hub += vec3f(0.0, -voraus * w.y + vec2f(-voraus.y, voraus.x) * w.z);
        }
        let grenzhub = jetzt.tempo * jetzt.tempo / (2.0 * G);
        let bugwelle = bugwelle(s);
        // Das Schiff schiebt die Buckel am Bug vor sich her.
        let bug = p - jetzt.ort - jetzt.voraus * (halb - 0.3);
        let rund = 0.22 * mass.y;
        let wulst = 0.55 * bugwelle * exp(-dot(bug, bug) / (rund * rund));
        hub += wulst * vec3f(1.0, -2.0 * bug / (rund * rund));

        // Wirbel hinter dem Heck. Der Streifen waechst mit der dritten Wurzel des
        // Wegs, glaettet die Windwellen lange und ist nur anfangs weiss.
        let hinten = x - halb + 0.6;
        let laut = smoothstep(0.6, 2.4, u);
        let flecken = 0.65 * rauschen(p * 1.1) + 0.35 * rauschen(p * 3.1 + 7.0);
        if hinten > 0.0 {
            let breit = 0.27 * mass.y * (1.0 + 0.45 * pow(hinten / mass.y, 0.3333));
            let quer = abs(y) / breit;
            glatt = max(glatt, (1.0 - smoothstep(0.35, 1.5, quer))
                * (0.45 + 0.55 * rauschen(p * 0.45 + 3.0)) * smoothstep(0.4, 1.8, u) * ende);
            // Am Rand rollen die Wirbel, dort haelt der Schaum laenger.
            let saum = mix(0.75, 1.0, smoothstep(0.3, 0.85, quer));
            let zeit = hinten / max(u, 0.3);
            // Nach aussen und nach hinten wird das Netz duenner, statt zu enden.
            let da = laut * saum * (1.0 - smoothstep(0.55, 1.55, quer + 0.7 * (flecken - 0.5)))
                * (0.55 * exp(-zeit / 1.8) + 0.46 * exp(-zeit / 12.0));
            // Kleine Blasen steigen langsam: Das Wasser bleibt breiter und laenger
            // hell als der Schaum darauf.
            // Die Wirbel rollen auf: Schlieren statt eines glatten Schleiers.
            let gerollt = p + 1.5 * vec2f(rauschen(p * 0.45 + 13.0) - 0.5, rauschen(p * 0.45 + 29.0) - 0.5)
                + 0.5 * vec2f(rauschen(p * 1.5 + 17.0) - 0.5, rauschen(p * 1.5 + 37.0) - 0.5);
            let grat = 1.0 - abs(2.0 * rauschen(gerollt * 0.9 + 31.0) - 1.0);
            let wolken = 0.10 + 0.95 * grat * grat + 0.55 * rauschen(gerollt * 2.3 + 43.0);
            let weit = y / (1.25 * breit);
            trueb = max(trueb, laut * exp(-weit * weit) * wolken * smoothstep(0.0, 1.5, hinten)
                * (0.55 * exp(-zeit / 2.5) + 0.35 * exp(-zeit / 13.0)) * ende);
            // Wirbel raffen den Schaum zu dichten Stellen und lassen andere fast frei.
            // In der Mitte bleibt anfangs ein geschlossenes, brodelndes Band.
            let kern = exp(-quer * quer * 2.5) * exp(-zeit / 4.5);
            let gerafft = mix(mix(0.45, 0.95, kern), 1.15, smoothstep(0.30, 0.68, 0.7 * rauschen(p * 0.75 + 57.0) + 0.3 * rauschen(p * 2.0 + 71.0)));
            schaum = max(schaum, da * mix(gerafft, 1.0, 0.5 * exp(-zeit / 0.8)) * smoothstep(-0.1, 0.5, flecken + 0.9 * exp(-zeit / 4.0)) * ende);
        }
        // Vom Bug laeuft eine brechende Kante schraeg nach aussen, an der
        // Bordwand streicht ein schmaler Saum entlang.
        let ab_bug = x + halb;
        if ab_bug > -0.4 && ab_bug < mass.x + 6.0 {
            let form = clamp(ab_bug / mass.x, 0.0, 1.0);
            let wand = bordwand(s, form);
            // Die Welle loest sich vom Bug und laeuft flacher als der Rumpf breit wird.
            let kante = max(wand + 0.12 + 0.12 * max(ab_bug, 0.0), 0.10 + 0.42 * max(ab_bug, 0.0));
            let dick = 0.20 + 0.13 * max(ab_bug, 0.0);
            // Der Kamm bricht nach aussen, sein Schaum rollt die Vorderseite hinab.
            let neben = abs(y) - kante;
            let bricht = exp(-pow(neben / select(dick, 2.2 * dick, neben > 0.0), 2.0)) * exp(-max(ab_bug, 0.0) / (2.8 * max(u, 0.2)))
                * smoothstep(0.5, 1.6, u) * smoothstep(0.0, 1.0, ab_bug);
            // Laengs der Bordwand schwappt immer etwas, auch in den ruhigen Stellen.
            // Die mitgerissene Schicht wird nach hinten breiter.
            let rand = exp(-max(abs(y) - wand - 0.08, 0.0) / (0.20 + 0.05 * max(ab_bug, 0.0))) * smoothstep(0.4, 1.7, u) * 0.85
                * (0.35 + 0.65 * smoothstep(0.2, 0.7, flecken)) * (1.0 - smoothstep(0.95, 1.05, form));
            glatt = max(glatt, 0.6 * exp(-max(abs(y) - wand, 0.0) / 0.5) * smoothstep(0.4, 1.7, u));
            schaum = max(schaum, rand);
            // Was der Kamm zurueck wirft, treibt zwischen ihm und der Bordwand nach
            // achtern und reisst dabei auf.
            let schuerze = smoothstep(wand - 0.1, wand + 0.15, abs(y)) * (1.0 - smoothstep(kante - 0.1, kante + 0.5 * dick + 0.2, abs(y)))
                * exp(-max(ab_bug, 0.0) / (3.6 * max(u, 0.2))) * smoothstep(0.6, 1.7, u) * smoothstep(0.3, 1.2, ab_bug);
            schaum = max(schaum, 0.75 * schuerze * (0.4 + 0.8 * flecken));
            // Der Kamm ist aufgeworfen und ungleich hoch, sein Schaum liegt in Ballen.
            let ballen = 0.45 + 0.75 * rauschen(p * 1.5 + 3.0) + 0.35 * rauschen(p * 4.0 + 9.0);
            brandet = max(brandet, 0.95 * bricht * ballen);
            let breite = max(1.3 * dick, 0.38);
            let ab = (abs(y) - kante) / breite;
            let kamm = bugwelle * exp(-ab * ab) * exp(-max(ab_bug, 0.0) / (0.5 + 2.5 * u * u / G))
                * smoothstep(0.8, 1.8, u) * smoothstep(-0.2, 0.9, ab_bug) * clamp(ballen, 0.6, 1.0);
            hub += kamm * vec3f(1.0, vec2f(-voraus.y, voraus.x) * (sign(y) * -2.0 * ab / breite));
        }
        // Zusammen bleiben die Wellen dieses Schiffs unter der Grenze.
        if hub.x > 0.0 && grenzhub > 1e-4 {
            let t = tanh(hub.x / grenzhub);
            hub = vec3f(grenzhub * t, hub.yz * (1.0 - t * t));
        }
        hoch += hub;
    }
    // Zum Rand des Fensters laeuft alles aus.
    let innen = 1.0 - smoothstep(0.42, 0.495, max(abs(mitte.x), abs(mitte.y)));
    schaum = clamp(schaum, 0.0, 1.0);
    let w = 0.25 * max(glatt, min(4.0 * schaum, 1.0)) + 0.75 * schaum;
    textureStore(ziel, i.xy, vec4f(hoch, w) * innen);
    textureStore(luft_ziel, i.xy, vec4f(clamp(vec2f(trueb, brandet), vec2f(0.0), vec2f(1.0)) * innen, 0.0, 0.0));
}
