// Wasserfilm auf nassen Flaechen mit Spiegelung im Bild, danach Dunst und Himmel.

@group(3) @binding(7) var t_fern: texture_3d<f32>;
@group(3) @binding(8) var e_roh: texture_2d<f32>;
@group(3) @binding(9) var e_offen: texture_2d<f32>;
@group(3) @binding(10) var p_normale: texture_2d<f32>;
@group(3) @binding(11) var p_stoff: texture_2d<f32>;
@group(3) @binding(12) var p_tiefe: texture_depth_2d;
@group(3) @binding(13) var h_tiefe: texture_2d<f32>;
@group(3) @binding(14) var t_glanz: texture_2d<f32>;
@group(3) @binding(15) var aus_hell: texture_storage_2d<rgba16float, write>;
@group(3) @binding(23) var h_luftschein: texture_2d<f32>;

// Vollmond gegen Sonne, wie in luft.rs.
const MOND = 2.5e-6;
// Randverdunkelung, im Mittel ueber die Scheibe 1.
fn sonnenrand(x: f32) -> f32 { return (1.0 - 0.6 * (1.0 - sqrt(max(1.0 - x * x, 0.0)))) / 0.8; }
fn mondmeere(p: vec3f) -> f32 {
    let gross = rauschen3(p * 1.3 + 4.0).w;
    let fein = rauschen3(p * 4.1 + 9.0).w;
    return 1.12 - 0.5 * smoothstep(-0.05, 0.3, gross) + 0.2 * fein;
}

// Je Wuerfelseite SEITE x SEITE Felder, in jedem zweiten steht ein Stern. Das ergibt rund
// 4600 am ganzen Himmel, so viele sieht ein gutes Auge. Leuchtdichte in cd/m2.
const SEITE = 39.0;
fn sterne(blick: vec3f, winkel: f32) -> vec3f {
    if blick.y < 0.0 { return vec3f(0.0); }
    // Die Felder haengen am Sternhimmel und drehen sich mit ihm.
    let r = vec3f(dot(blick, eigen.sterne[0].xyz), dot(blick, eigen.sterne[1].xyz), dot(blick, eigen.sterne[2].xyz));
    let b = abs(r);
    let achse = select(select(2, 1, b.y > b.x && b.y >= b.z), 0, b.x >= b.y && b.x >= b.z);
    let m = r[achse];
    let q = vec2f(r[(achse + 1) % 3], r[(achse + 2) % 3]) / abs(m);
    let feld = floor((q * 0.5 + 0.5) * SEITE);
    let seite = achse * 2 + select(0, 1, m < 0.0);
    let z = zufall3(vec3i(vec2i(feld), 700 + seite));
    if z.z > 0.5 { return vec3f(0.0); }
    let y = zufall3(vec3i(vec2i(feld), 720 + seite));
    // Weg vom Rand des Felds, sonst schnitte es den Lichtpunkt an.
    let ort = ((feld + 0.12 + 0.76 * z.xy) / SEITE * 2.0 - 1.0);
    var hin = vec3f(0.0);
    hin[achse] = sign(m);
    hin[(achse + 1) % 3] = ort.x;
    hin[(achse + 2) % 3] = ort.y;
    let weit = distance(r, normalize(hin)) / (0.75 * winkel);
    if weit > 4.0 { return vec3f(0.0); }
    // Je Groessenklasse heller sind es dreimal weniger. Klasse 6 gibt 1e-8 lx.
    let lux = 1.0e-8 * pow(max(y.x, 2e-4), -0.8);
    // Tief am Horizont flackert die Luft.
    let flimmern = 1.0 + 0.35 * (1.0 - blick.y) * sin(bild.auge_zeit.w * (9.0 + 8.0 * y.z) + 40.0 * y.y);
    let farbe = mix(vec3f(1.25, 0.95, 0.70), vec3f(0.80, 0.98, 1.35), smoothstep(0.1, 0.7, y.y));
    return farbe * flimmern * lux * exp(-0.5 * weit * weit) / (2.0 * PI * 0.5625 * winkel * winkel);
}

fn hintergrund(r: vec3f) -> vec3f {
    let winkel = pixelmass();
    // Haufenwolken als Koerper kommen erst danach davor, siehe passat.wgsl.
    var oben = oben_mit_schleier(r, winkel);
    if eigen.passat.x <= 0.0 { oben = haufen_davor(oben, r, winkel); }
    let sonne = bild.sonne_dt.xyz;
    let x = length(r - sonne) / SONNE_WINKEL;
    let nachts = eigen.neben.w > 0.0;
    if nachts { oben.licht += sterne(r, winkel) * oben.durch * eigen.sonne.w; }
    if x > 1.5 || r.y < -0.001 { return oben.licht; }
    // Der Mond hat keine, dafuer dunkle Meere.
    var dunkel = sonnenrand(x);
    if nachts {
        let p = (r - sonne) / SONNE_WINKEL;
        // Von der Seite beschienen zeigt er seine Phase.
        let kugel = p - sonne * sqrt(max(1.0 - x * x, 0.0));
        dunkel = mondmeere(p) * smoothstep(-0.02, 0.12, dot(kugel, eigen.neben.xyz));
    }
    let scheibe = dunkel / 6.795e-5 * clamp((1.0 - x) * SONNE_WINKEL / winkel + 0.5, 0.0, 1.0);
    // Eine Sichel ist so hell wie derselbe Fleck bei Vollmond, nur kleiner.
    let lux = select(eigen.sonne.rgb, vec3f(eigen.neben.w * MOND), nachts);
    return oben.licht + scheibe * oben.durch * lux * eigen.sonne.w;
}

// Strahl im Tiefenbild. rgb Treffer, a Vertrauen, negativ beim Verlassen des Bilds.
// `zahl` Schritte, `zufall` 0 bis 1 verschiebt sie um bis zu 0,7 Schritte.
fn bildspiegelung(p: vec3f, r: vec3f, z: f32, zufall: f32, zahl: i32) -> vec4f {
    let weit = 14.0;
    let a = bild.proj_sicht * vec4f(p, 1.0);
    var b = bild.proj_sicht * vec4f(p + r * weit, 1.0);
    if b.w < 0.05 {
        // Zum Betrachter hin vor der Bildebene enden.
        b = mix(a, b, (a.w - 0.05) / (a.w - b.w));
    }
    let ua = a.xy / a.w * vec2f(0.5, -0.5) + 0.5;
    let ub = b.xy / b.w * vec2f(0.5, -0.5) + 0.5;
    var vorher = 0.0;
    for (var k = 0; k < zahl; k++) {
        // Gleichmaessig im Bild statt im Lichtraum, Tiefe bleibt mit 1/w linear.
        let x = pow((f32(k) + 0.3 + 0.7 * zufall) / f32(zahl), 1.6);
        let uv = mix(ua, ub, x);
        if any(uv <= vec2f(0.0)) || any(uv >= vec2f(1.0)) { return vec4f(0.0, 0.0, 0.0, -1.0); }
        let ws = 1.0 / mix(1.0 / a.w, 1.0 / b.w, x);
        let zs = textureLoad(h_tiefe, vec2u(uv * bild.aufloesung.xy * 0.5), 0).r;
        if ws - zs > 0.003 * z {
            var lo = vorher;
            var hi = x;
            for (var m = 0; m < 6; m++) {
                let mitte = 0.5 * (lo + hi);
                let q = vec2u(mix(ua, ub, mitte) * bild.aufloesung.xy);
                let wm = 1.0 / mix(1.0 / a.w, 1.0 / b.w, mitte);
                if wm > achsentiefe(textureLoad(p_tiefe, q, 0)) { hi = mitte; } else { lo = mitte; }
            }
            let uh = mix(ua, ub, hi);
            let q = vec2u(uh * bild.aufloesung.xy);
            let zh = achsentiefe(textureLoad(p_tiefe, q, 0));
            let wh = 1.0 / mix(1.0 / a.w, 1.0 / b.w, hi);
            let schritt = abs(1.0 / mix(1.0 / a.w, 1.0 / b.w, x) - 1.0 / mix(1.0 / a.w, 1.0 / b.w, vorher));
            // Knapp daneben zaehlt nur zum Teil, sonst reissen Spiegelbilder von Laub hart ab.
            let daneben = abs(wh - zh) / (0.02 * zh + 0.25 * schritt);
            if daneben < 1.0 {
                let rand = min(uh, 1.0 - uh);
                let traut = smoothstep(0.0, 0.06, min(rand.x, rand.y)) * (1.0 - smoothstep(0.75, 1.0, hi))
                    * (1.0 - smoothstep(0.6, 1.0, daneben));
                return vec4f(textureLoad(e_roh, q, 0).rgb, traut);
            }
        }
        vorher = x;
    }
    return vec4f(0.0);
}

// `rauschen3` ohne Felder und Schleife, gleiche Werte. Auf nassem Sand halbiert
// das den ganzen Durchlauf. Im Wasserfilm auf Stein, wo die meisten Bildpunkte vorher ausscheiden,
// ist die Fassung mit Schleife schneller.
fn rauschen_gerade(p: vec3f) -> vec4f {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    let e = vec3i(i);
    let g = f - 1.0;
    let r0 = zufall3(e) * 2.0 - 1.0;
    let r1 = zufall3(e + vec3i(1, 0, 0)) * 2.0 - 1.0;
    let r2 = zufall3(e + vec3i(0, 1, 0)) * 2.0 - 1.0;
    let r3 = zufall3(e + vec3i(1, 1, 0)) * 2.0 - 1.0;
    let r4 = zufall3(e + vec3i(0, 0, 1)) * 2.0 - 1.0;
    let r5 = zufall3(e + vec3i(1, 0, 1)) * 2.0 - 1.0;
    let r6 = zufall3(e + vec3i(0, 1, 1)) * 2.0 - 1.0;
    let r7 = zufall3(e + vec3i(1, 1, 1)) * 2.0 - 1.0;
    let w0 = dot(r0, f);
    let w1 = dot(r1, vec3f(g.x, f.y, f.z));
    let w2 = dot(r2, vec3f(f.x, g.y, f.z));
    let w3 = dot(r3, vec3f(g.x, g.y, f.z));
    let w4 = dot(r4, vec3f(f.x, f.y, g.z));
    let w5 = dot(r5, vec3f(g.x, f.y, g.z));
    let w6 = dot(r6, vec3f(f.x, g.y, g.z));
    let w7 = dot(r7, g);
    let x00 = mix(w0, w1, u.x); let x10 = mix(w2, w3, u.x);
    let x01 = mix(w4, w5, u.x); let x11 = mix(w6, w7, u.x);
    let y0 = mix(x00, x10, u.y); let y1 = mix(x01, x11, u.y);
    let a = mix(mix(mix(r0, r1, u.x), mix(r2, r3, u.x), u.y),
                mix(mix(r4, r5, u.x), mix(r6, r7, u.x), u.y), u.z);
    let d = vec3f(
        mix(mix(w1 - w0, w3 - w2, u.y), mix(w5 - w4, w7 - w6, u.y), u.z),
        mix(x10 - x00, x11 - x01, u.z),
        y1 - y0);
    return vec4f(a + du * d, mix(y0, y1, u.z));
}

// Neigung des Wasserfilms auf Sand. Er ist nie ganz glatt: Reste der Rippeln,
// Abflussrinnen und einzelne Koerner woelben ihn. xy Neigung, z Streuung dessen,
// was kleiner als ein Bildpunkt ist.
fn film_neigung(xz: vec2f, punkt: f32, film: f32) -> vec3f {
    // Wellenlaenge in m und Streuung der Neigung.
    var lagen = array<vec2f, 4>(vec2f(0.55, 0.012), vec2f(0.16, 0.020), vec2f(0.045, 0.024), vec2f(0.013, 0.030));
    var g = vec2f(0.0);
    var rest = 0.0;
    // Ein geschlossener Film ist fast eben, nur noch wenige Grad verziehen das Spiegelbild.
    // Laeuft er ab, treten Koerner und Rinnen hervor.
    let ruhig = mix(1.0, 0.2, smoothstep(0.5, 1.0, film));
    for (var k = 0; k < 4; k++) {
        let weite = lagen[k].x;
        let sigma = lagen[k].y * ruhig;
        let sichtbar = 1.0 - smoothstep(0.12, 0.5, punkt / weite);
        // Nur feuchter Sand schimmert matt, dort sieht man die Woelbung nicht.
        if sichtbar > 0.0 && film > 0.02 {
            // Die Ableitung des Rauschens streut je Achse um rund 0,85.
            g += rauschen_gerade(vec3f(xz.x / weite, f32(k) * 7.3 + 0.4, xz.y / weite)).xz * (sigma / 0.85 * sichtbar);
        }
        rest += sigma * sigma * (1.0 - sichtbar * sichtbar);
    }
    return vec3f(g, rest);
}

// Glitzern nasser Koerner, Mittel 1. Im Kleinen sind die meisten matt, wenige spiegeln
// die Sonne gerade zum Auge und jedes verschieden stark. Je mehr Koerner ein Bildpunkt fasst, desto naeher rueckt der Wert
// ans Mittel. `punkt` ist die Kante eines Bildpunkts auf dem Boden in m.
fn glitzern(xz: vec2f, punkt: f32) -> f32 {
    let stufe = max(log2(punkt / 0.0025), 0.0);
    var wert = 0.0;
    for (var k = 0; k < 2; k++) {
        let s = floor(stufe) + f32(k);
        let zelle = 0.0025 * exp2(s);
        let u = zufall3(vec3i(vec2i(floor(xz / zelle)), 900 + i32(s))).x;
        // Zahl der Koerner in der Zelle waechst mit ihrer Flaeche.
        let einzeln = 0.7 / (1.0 + 0.5 * (exp2(2.0 * s) - 1.0));
        wert += mix(1.0, min(pow(-log(max(u, 1e-5)), 2.2) / 2.42, 9.0), einzeln) * select(1.0 - fract(stufe), fract(stufe), k == 1);
    }
    return wert;
}

@compute @workgroup_size(8, 8) fn glanz_rechnen(@builtin(global_invocation_id) i: vec3u) {
    let p = i.xy;
    if any(vec2f(p) >= bild.aufloesung.xy) { return; }
    let t = textureLoad(p_tiefe, p, 0);
    let strahl = blick_strahl((vec2f(p) + 0.5) * bild.aufloesung.zw);
    let r = normalize(strahl);
    let luft = feuer_in_der_luft(h_luftschein, p);
    if t <= 0.0 {
        textureStore(aus_hell, p, vec4f(min(hintergrund(r) + luft, vec3f(60000.0)), 1.0));
        return;
    }
    let z = achsentiefe(t);
    let ort = bild.auge_zeit.xyz + strahl * z;
    var l = textureLoad(e_roh, p, 0).rgb;
    let stoff = textureLoad(p_stoff, p, 0);
    // Unter Wasser spiegelt die Wasserflaeche, dort gibt es keinen eigenen Film.
    var film = smoothstep(0.55, 0.95, stoff.g) * smoothstep(-0.05, 0.0, ort.y);
    // Satter Sand ohne stehenden Film: Das Wasser fuellt die Poren, zwischen den
    // Koernern liegen kleine glatte Flaechen. Das schimmert gegen das Licht, spiegelt
    // aber nichts Erkennbares.
    // Eine Pfuetze glaenzt am Rand wie nasser Sand, ihre Flaeche ist aber eben. Was im
    // Bildpuffer steht, sind schon die Ringe des Regens.
    let pfuetze = u32(stoff.a * 255.0 + 0.5) == 7u;
    let sand = pfuetze || u32(stoff.a * 255.0 + 0.5) == 1u;
    var schimmer = 0.0;
    // Die Wurzel laesst ihn zum trockenen Sand hin lange auslaufen. Sonst liest sich
    // die Feuchtegrenze als Rand des Wassers.
    if sand { schimmer = 0.45 * sqrt(clamp(stoff.g / 0.35, 0.0, 1.0)) * smoothstep(-0.05, 0.0, ort.y); }
    if max(film, schimmer) > 0.0 && im_gebiet(ort.xz) {
        let wasser = textureSampleLevel(feld_wasser, feld_ring, feld_uv(ort.xz), 0.0).x;
        // Steht Wasser darueber, spiegelt allein dessen Flaeche. Beide zusammen
        // legten den Himmel doppelt auf und faerbten ihn violett.
        let ohne_wasser = 1.0 - smoothstep(0.002, 0.01, wasser);
        film *= ohne_wasser;
        schimmer *= ohne_wasser;
    }
    var deckung = max(film, schimmer);
    var funkeln = 1.0;
    if deckung > 0.0 {
        var n = okta_lesen(textureLoad(p_normale, p, 0).xy);
        var rauheit = mix(select(0.34, 0.40, sand), 0.06, film);
        if sand {
            // Der Film gleicht Koerner aus und folgt nur der groben Form des Sands.
            let d = 0.12;
            let hoehen = vec4f(boden_hoehe(ort.xz - vec2f(d, 0.0)), boden_hoehe(ort.xz + vec2f(d, 0.0)),
                boden_hoehe(ort.xz - vec2f(0.0, d)), boden_hoehe(ort.xz + vec2f(0.0, d)));
            let grob = normalize(vec3f(hoehen.x - hoehen.y, 2.0 * d, hoehen.z - hoehen.w));
            // Flach gesehen deckt ein Bildpunkt laengs mehr Boden ab als quer.
            let punkt = pixelmass() * z / sqrt(max(dot(grob, -r), 0.02));
            var welle = vec3f(0.0);
            if !pfuetze { welle = film_neigung(ort.xz, punkt, film); }
            n = normalize(mix(n, normalize(grob - vec3f(welle.x, 0.0, welle.y)), select(max(film * 0.92, 0.25 * schimmer), 0.0, pfuetze)));
            if schimmer > film {
                // Ruecken laufen zuerst leer und bleiben stumpf, in Mulden und
                // feinerem Sand haelt sich das Wasser.
                let ruecken = boden_hoehe(ort.xz) - 0.25 * dot(hoehen, vec4f(1.0));
                let fleck = 0.55 * rauschen_gerade(vec3f(ort.x / 0.43, 61.0, ort.z / 0.43)).w
                    + 0.45 * rauschen_gerade(vec3f(ort.x / 0.11, 67.0, ort.z / 0.11)).w * (1.0 - smoothstep(0.02, 0.06, punkt));
                let nasser = clamp(0.5 + 1.3 * fleck - 260.0 * ruecken, 0.0, 1.0);
                let anders = 1.0 - film / schimmer;
                deckung *= mix(1.0, mix(0.3, 1.35, nasser), anders);
                rauheit *= mix(1.0, mix(1.25, 0.85, nasser), anders);
                funkeln = mix(1.0, glitzern(ort.xz, punkt), anders);
            }
            rauheit = sqrt(sqrt(pow(rauheit, 4.0) + 2.0 * welle.z));
        }
        let nv = max(dot(n, -r), 1e-3);
        let ab = textureSampleLevel(t_glanz, licht_filter, vec2f(nv, rauheit) * 0.984375 + 0.0078125, 0.0).rg;
        let anteil = (0.02 * ab.x + ab.y) * deckung;
        let offen = textureLoad(e_offen, p, 0).rg;
        let weg = reflect(r, n);
        let hinauf = normalize(vec3f(weg.x, max(weg.y, 0.002), weg.z));
        var himmel = umgebung_strahl(hinauf, rauheit);
        // Ein glatter Film zeigt einzelne Wolken. Der Wuerfel ist dafuer zu grob, das
        // Rundbild nicht.
        let glatt = 1.0 - smoothstep(0.10, 0.28, rauheit);
        if glatt > 0.0 && film > 0.02 { himmel = mix(himmel, oben_mit_wolken(hinauf, max(rauheit * rauheit, 0.004)).licht, glatt); }
        // Unter Baeumen steht vor dem Himmel ihr Laub, auch vor den Wolken.
        let krone = kronenlicht_bei(ort);
        var gespiegelt = (himmel * kronen_blick(krone, weg, rauheit) + kronen_laub(krone, weg) / PI) * mix(offen.r, 1.0, 0.5);
        let raum = lichtraum_bei(ort, n);
        if raum.drin > 0.0 { gespiegelt = mix(gespiegelt, lichtraum_strahl(raum, weg, rauheit), raum.drin); }
        // Der rauhe Schimmer zeigt kein Spiegelbild, dort genuegt der Himmel. In Tropfen auf
        // Blaettern, Kennung 6, erkennt man auch keines.
        if film > 0.02 && anteil > 0.01 && u32(stoff.a * 255.0 + 0.5) != 6u {
            // Regenstriche geben dem neuen Bild viel Gewicht. In einer Pfuetze bliebe das
            // Gewuerfelte darum stehen. Dort sind die Schritte dafuer so fein, dass duennes Laub
            // nicht dazwischenfaellt.
            let wurf = bildrauschen(p, bild.versatz_nr_schnitt.z);
            let zufall = select(wurf, 0.4 + 0.2 * wurf, pfuetze);
            let treffer = bildspiegelung(ort + n * 0.002 * z, weg, z, zufall, select(28, 96, pfuetze));
            if treffer.a != 0.0 && treffer.a < 1.0 && im_gebiet(ort.xz) {
                // Ausserhalb des Bilds springt das Relief ein, sonst reissen
                // Spiegelbilder am Bildrand ab. Im Bild waeren seine Kacheln sichtbar.
                let start = ort + vec3f(0.0, 0.05, 0.0);
                let fern = relief_strahl(start, weg);
                if fern > 0.0 { gespiegelt = mix(gespiegelt, treffer_licht(start + weg * fern), film / deckung); }
            }
            gespiegelt = mix(gespiegelt, treffer.rgb, max(treffer.a, 0.0) * film / deckung);
        }
        let s = bild.sonne_dt.xyz;
        let nl = max(dot(n, s), 0.0);
        let h = normalize(s - r);
        let breit = sqrt(rauheit * rauheit + 0.0023);
        let sonne = sonne_einstrahlung() * offen.g * lichtraum_sonne(raum) * nl * ggx_verteilung(max(dot(n, h), 0.0), breit)
            * ggx_sicht(nv, nl, breit) * fresnel(dot(-r, h), vec3f(0.02)) * deckung * funkeln;
        l = l * (1.0 - anteil) + gespiegelt * anteil + sonne;
    }
    var mit_dunst = dunst_auftragen(l, ort);
    if LICHTRAEUME {
        // Unter Deck streut die Luft kein Himmelslicht. Im Dunkeln laege es sonst als blauer
        // Schleier im Raum. Von weitem steht davor die Luft draussen.
        let drin = lichtraum_bei(ort, -r).drin * (1.0 - smoothstep(15.0, 40.0, z));
        mit_dunst = mix(mit_dunst, l, drin);
    }
    textureStore(aus_hell, p, vec4f(min(mit_dunst + luft, vec3f(60000.0)), 1.0));
}
