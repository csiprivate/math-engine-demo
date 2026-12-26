// Das Wasser, das wirklich im Schiff steht: eine Flaeche im Spiegel des Flutraums, die der
// Hohlraum beschneidet. Unter Deck ist es dunkel und trueb.

@group(3) @binding(33) var<storage, read> trocken_lagen: array<Trockenlage>;
@group(3) @binding(34) var<storage, read> trocken_grenzen: array<vec2f>;

// `ebene` in den Achsen des Schiffs. `schwapp` sind die Ausschlaege laengs und quer in m
// und ihre Wellenzahlen, siehe `Spiegelstand` in rumpf.rs. `ebene.w` unter -1e8 ist trocken.
struct Rumpfspiegel { ebene: vec4f, schwapp: vec4f }
@group(3) @binding(35) var<storage, read> rumpf_spiegel: array<Rumpfspiegel>;

// Bilgenwasser je m: Rost, Teer und Dreck schlucken vor allem Blau.
const BILGE = vec3f(2.0, 2.5, 3.6);
// Was davon zurueckkommt, Schwebstoffe von Holz und Rost.
const BILGE_HELL = vec3f(0.060, 0.047, 0.028);
// Nasses Holz ist dunkler, Wasser fuellt seine Poren.
const NASSES_HOLZ = 0.55;
// Rueckstrahlung von dunklem, altem Holz, um vom Bild auf das Licht darin zu schliessen.
const HOLZ_HELL = 0.12;

fn auge_im_schiff() -> bool { return auge_stand.w > 1e5; }

struct RumpfAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    @location(1) @interpolate(flat) nr: u32,
    @location(2) uv: vec2f,
}

const FELDER_JE_SEITE = 24u;

@vertex fn rumpf_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) nr: u32) -> RumpfAus {
    var aus: RumpfAus;
    let l = trocken_lagen[nr];
    let s = rumpf_spiegel[nr];
    if l.zahl_ab.w == 0u || s.ebene.w < -1e8 {
        aus.pos = vec4f(0.0, 0.0, -1.0, -1.0);
        return aus;
    }
    let feld = i / 6u;
    let ecken = array(vec2u(0, 0), vec2u(1, 0), vec2u(0, 1), vec2u(0, 1), vec2u(1, 0), vec2u(1, 1));
    let c = vec2f(vec2u(feld % FELDER_JE_SEITE, feld / FELDER_JE_SEITE) + ecken[i % 6u]) / f32(FELDER_JE_SEITE) - 0.5;
    let gross = vec2f(l.zahl_ab.xy - 1u) / l.ecke_je.zw;
    let n = s.ebene.xyz;
    let mitte = vec3f(l.ecke_je.x + 0.5 * gross.x, 0.0, l.ecke_je.y + 0.5 * gross.y);
    // Auch auf der Seite liegend reicht die Flaeche bis in jede Ecke.
    let uv = c * (gross + 4.0);
    let a = normalize(vec3f(1.0, 0.0, 0.0) - n * n.x + vec3f(0.0, 1e-5, 0.0));
    let b = cross(a, n);
    let q = mitte + n * (s.ebene.w - dot(n, mitte)) + a * uv.x + b * uv.y + n * rumpf_schwapp(s, uv);
    let r = q - vec3f(l.zeilen[0].w, l.zeilen[1].w, l.zeilen[2].w);
    aus.ort = l.zeilen[0].xyz * r.x + l.zeilen[1].xyz * r.y + l.zeilen[2].xyz * r.z;
    aus.pos = bild.proj_sicht * vec4f(aus.ort, 1.0);
    aus.nr = nr;
    aus.uv = uv;
    return aus;
}

fn rumpf_schwapp(s: Rumpfspiegel, uv: vec2f) -> f32 {
    return dot(s.schwapp.xy, sin(s.schwapp.zw * uv));
}

// Licht im Raum aus dem, was das Bild ringsum vom Holz zeigt. So gilt unter Deck dasselbe
// Dunkel wie an den Planken, und eine offene Luke oder ein Loch hellt beides auf.
fn licht_im_raum(uv: vec2f) -> vec3f {
    var summe = vec3f(0.0);
    for (var k = 0; k < 6; k++) {
        let w = f32(k) * 2.39996323;
        summe += hell_bei(clamp(uv + vec2f(cos(w), sin(w)) * 0.03 * f32(k + 1), vec2f(0.002), vec2f(0.998)));
    }
    let himmel = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0));
    return min(summe / 6.0 * PI / HOLZ_HELL, 0.5 * himmel + 0.02 * sonne_einstrahlung());
}

// Feine Kraeuselung, staerker, wenn das Wasser schwappt.
fn rumpf_kraus(p: vec2f, stark: f32) -> vec2f {
    let zeit = bild.auge_zeit.w;
    let q = vec3f(p * 2.3, 0.7 * zeit);
    let f = vec3f(p * 7.1 + 5.0, 1.3 * zeit);
    return stark * (vec2f(wuerfel_rauschen(q), wuerfel_rauschen(q + 17.0)) + 0.6 * vec2f(wuerfel_rauschen(f), wuerfel_rauschen(f + 17.0)));
}

@fragment fn rumpf_farbe(e: RumpfAus) -> WasserAus {
    let l = trocken_lagen[e.nr];
    if !trocken_in(l, e.ort) { discard; }
    let s = rumpf_spiegel[e.nr];
    let auge = bild.auge_zeit.xyz;
    let weg = distance(auge, e.ort);
    let v = (auge - e.ort) / weg;

    // Neigung in den Achsen des Schiffs, dann in der Szene.
    let ausschlag = abs(s.schwapp.x) + abs(s.schwapp.y);
    let steil = s.schwapp.xy * s.schwapp.zw * cos(s.schwapp.zw * e.uv) + rumpf_kraus(e.uv, 0.012 + min(0.5 * ausschlag, 0.06));
    let ns = s.ebene.xyz;
    let a = normalize(vec3f(1.0, 0.0, 0.0) - ns * ns.x + vec3f(0.0, 1e-5, 0.0));
    let m = normalize(ns - a * steil.x - cross(a, ns) * steil.y);
    var n = normalize(l.zeilen[0].xyz * m.x + l.zeilen[1].xyz * m.y + l.zeilen[2].xyz * m.z);
    // Die Seite entscheidet das Auge, nicht die gekraeuselte Neigung. Flach gesehen kippte
    // die, und mitten im Trueben standen helle Streifen.
    let von_unten = auge_im_schiff() && linse_ueber(-v) < 0.0;
    if von_unten { n = -n; }
    if dot(n, v) < 0.02 { n = normalize(n + v * (0.02 - dot(n, v))); }
    let nv = max(dot(n, v), 0.02);

    // --- Durch das Wasser auf die Planken
    let uv = e.pos.xy * bild.aufloesung.zw;
    let gerade = welt_aus_tiefe(uv, max(tiefe_bei(uv), 1e-7));
    let t = refract(-v, n, 1.0 / BRECHZAHL);
    var hin = clamp(bild_uv(e.ort + t * min(distance(gerade, e.ort), 1.0)).xy, vec2f(0.0), vec2f(0.9999));
    var grund = welt_aus_tiefe(hin, max(tiefe_bei(hin), 1e-7));
    // Was vor der Flaeche steht, liegt nicht im Wasser.
    if distance(grund, auge) < weg { hin = uv; grund = gerade; }
    let dick = min(distance(grund, e.ort), 6.0);
    let durch = exp(-BILGE * dick);

    let raum = licht_im_raum(uv);
    let sonne = sonne_einstrahlung() * max(bild.sonne_dt.y, 0.0) * sonne_sicht(e.ort, vec3f(0.0, 1.0, 0.0));
    let s2 = vec2f(0.0012);
    let feuer = feuer_auf_wasser(e.ort, n, s2, v, nv, streumuster(e.pos.xy + 5.0));
    let nass = mix(1.0, NASSES_HOLZ, smoothstep(0.0, 0.03, dick));
    let trueb = (raum + sonne + feuer.schein) * BILGE_HELL / PI;
    if von_unten {
        // Ab rund 48 Grad spiegelt die Flaeche von unten ganz, und zwar wieder trueben
        // Grund. Beides liegt hinter dem Wasser bis zum Auge.
        let fenster = 1.0 - smoothstep(0.85, 1.05, BRECHZAHL * BRECHZAHL * (1.0 - nv * nv));
        let klar = exp(-BILGE * weg);
        return WasserAus(vec4f(mix(trueb, hell_bei(uv), fenster) * klar + trueb * (1.0 - klar), 1.0), vec2f(0.0));
    }
    let innen = hell_bei(hin) * nass * durch + trueb * (1.0 - durch);

    // --- Spiegelbild von Balken, Planken und Luke
    let fr = 0.02 + 0.98 * pow(1.0 - nv, 5.0);
    var r = reflect(-v, n);
    let treffer = spiegelung(e.ort + 0.01 * n, r, 0.03 + 0.012 * weg, true);
    let oben = mix(raum * HOLZ_HELL / PI, treffer.rgb, treffer.a);
    let glanz = sonne_einstrahlung() * min(sonnenglanz(n, s2, v, nv), 60.0) * sonne_sicht(e.ort, vec3f(0.0, 1.0, 0.0));
    return WasserAus(vec4f(innen * (1.0 - fr) + oben * fr + glanz + feuer.glanz, 1.0), vec2f(0.0));
}

// Blick unter Wasser im Schiff, wie `unterwasser_farbe` fuer das Meer.
fn unter_deck_getaucht(uv: vec2f, t: f32) -> vec3f {
    let raum = licht_im_raum(uv);
    var lang = 6.0;
    var hell = vec3f(0.0);
    if t > 0.0 {
        lang = min(distance(welt_aus_tiefe(uv, t), bild.auge_zeit.xyz), 6.0);
        hell = hell_bei(uv) * NASSES_HOLZ;
    }
    let durch = exp(-BILGE * lang);
    return hell * durch + raum * BILGE_HELL / PI * (1.0 - durch);
}
