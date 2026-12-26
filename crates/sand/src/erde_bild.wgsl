// Aussehen von Erde im gerechneten Gebiet, dieselben Muster wie im Land ringsum.
// Setzt aussehen.wgsl, stoffe und erde.wgsl aus landbild voraus.

@group(2) @binding(18) var<uniform> gestein: Stoffwerte;

// Ob dieser Shader umgegrabene Erde zeichnet oder den Rest, siehe `bild_aushub`. Auf
// Steinen zeichnet er beides.
override AUSHUB: bool = true;
// Welchen Boden er zeichnet, als Summe: 1 Erde, 2 Sand, 4 den Rand zwischen beiden, 8 alles
// nahe am Meer, 64 blanker Fels. Die Muster der einen kosten auch auf der anderen, nur weil sie im Shader
// stehen.
override BODENART: u32 = 15u;
// Flecken je Lage, gerechnet in flecken.wgsl.
@group(2) @binding(23) var flecken_karte: texture_2d<f32>;
// Anteil dunkler Koerner, Kruemel in 2 cm, Wasserlage und Naehe zum Meer, siehe grob.rs.
@group(2) @binding(24) var f_sandart: texture_2d<f32>;
// Anteil Fels im festen Grund, auch unter Losem.
@group(2) @binding(25) var f_fels: texture_2d<f32>;
const FELSZUG = 64u;
// Dicke des Losen, geglaettet wie die Hoehe. Am Fuss eines Blocks springt sie von einer Zelle
// zur naechsten, gerade dazwischen gemischt stuende dort jede Zelle als Zacke im Bild.
fn loses_weich(xz: vec2f) -> f32 {
    let mitte = vec2f(bild.bereich.xy - MITTIG) * UMZUG;
    let weit = vec2f(0.5 * GEBIET - 2.0 * BODEN_ZELLE);
    let q = feld_uv(clamp(xz, mitte - weit, mitte + weit)) * 2048.0 - 0.5;
    let i = floor(q);
    let u = b_spline(q.x - i.x);
    let v = b_spline(q.y - i.y);
    // Je zwei Zellen in einem Abruf.
    let a = vec2f(u.x + u.y, v.x + v.y);
    let vor = (i - 0.5 + vec2f(u.y, v.y) / a) / 2048.0;
    let nach = (i + 1.5 + vec2f(u.w, v.w) / (1.0 - a)) / 2048.0;
    return mix(mix(textureSampleLevel(feld_sand, feld_ring, nach, 0.0).x, textureSampleLevel(feld_sand, feld_ring, vec2f(vor.x, nach.y), 0.0).x, a.x),
        mix(textureSampleLevel(feld_sand, feld_ring, vec2f(nach.x, vor.y), 0.0).x, textureSampleLevel(feld_sand, feld_ring, vor, 0.0).x, a.x), a.y);
}
// Ob hier blanker Fels zu sehen ist. Das Lose darauf endet in Flecken.
fn fels_liegt_frei(ort: vec3f, dx: vec2f, dy: vec2f) -> bool {
    let fels = textureSampleLevel(f_fels, feld_ring, feld_uv_fest(ort.xz, 256.0, bild.bereich.xy), 0.0).x;
    if fels <= 0.02 { return false; }
    let dick = loses_weich(ort.xz);
    if dick > 0.03 { return false; }
    let punkt = max(sqrt(length(dx) * length(dy)), 0.25 * max(length(dx), length(dy)));
    let form = stoff_lagen(ort + 87.0, vec3f(0.35), 4, punkt).wert;
    return dick < 0.010 + 0.020 * form && fels + 0.5 * form > 0.35;
}
// Anteil dunkler Koerner im Sand und Kruemelgroesse des Bodens in m.
fn sandart_bei(xz: vec2f) -> vec2f {
    let a = textureSampleLevel(f_sandart, feld_ring, feld_uv_fest(xz, 256.0, bild.bereich.xy), 0.0);
    sand_meer = a.w;
    return vec2f(a.x, 0.02 * a.y);
}
// Fuer den Sand und die Erde an einem Bildpunkt zusammen, gefuellt in `boden_bild`.
var<private> umfeld: ErdUmfeld;
fn umfeld_bei(ort: vec3f, dx: vec2f, dy: vec2f) -> ErdUmfeld {
    let xz = ort.xz;
    let breit = max(length(dx), length(dy));
    let punkt = max(sqrt(length(dx) * length(dy)), 0.25 * breit);
    let fleck = flecken_aus(textureSampleLevel(flecken_karte, feld_ring, feld_uv(xz), 0.0), breit);
    let lagen = vec3f(fleck, flecken(ort, 0.19, 4.5, breit));
    if !hat_blatt() { return ErdUmfeld(lagen, vec2f(0.0), 0.0, -UFERHOCH, vec4f(0.0), 0.0, 0.0, vec2f(0.0)); }
    return erd_umfeld(ort, punkt, lagen, decke_bei_ort(xz), kronen_bei(xz), textureSampleLevel(f_sandart, feld_ring, feld_uv_fest(xz, 256.0, bild.bereich.xy), 0.0).z - UFERHOCH);
}

fn am_meer() -> bool { return (BODENART & 8u) != 0u; }
// Ob ueberhaupt Wasser in der Naehe ist, das einen Saum macht.
fn am_wasser() -> bool { return sand_meer > 0.0 || umfeld.wasserlage > -0.40; }

// Kies und Gras auf dem Sand, wie im Land ringsum. `ganz` ist 0, wo jemand gegraben hat,
// `frei` dazu unter Wasser. Kies liegt auch dort.
fn sand_obenauf(grund: StoffFlaeche, ort: vec3f, n: vec3f, breit: f32, punkt: f32, korn: f32, nass: f32, ganz: f32, frei: f32) -> Obenauf {
    var aus = Obenauf(grund, vec2f(0.0), 1.0);
    if !hat_blatt() || ganz <= 0.0 { return aus; }
    aus.f.farbe *= erd_grundton(umfeld.wasserlage);
    let kies = erd_kiesanteil(korn, umfeld.wasserlage + 0.10 * umfeld.lagen.y) * ganz;
    if kies > 0.02 {
        let k = erd_kies(aus.f, ort.xz, breit, kies, umfeld.wasserlage, umfeld.lagen.y, umfeld.lagen.z, nass);
        aus.f = k.f;
        aus.g = k.g;
    }
    let w = erd_wiese_auf(aus.f, StoffOrt(ort, n, punkt, 0.37, 0.6, 0.0, vec3f(0.0, -1.0, 0.0)), breit, umfeld, 1.0, frei);
    return Obenauf(w.f, aus.g + w.g, w.offen);
}

// Anteil Erde im Bild. Wo Sand und Erde aneinander stossen, laeuft die Grenze in Flecken,
// wie im Land.
fn erdanteil(ort: vec3f, dx: vec2f, dy: vec2f) -> f32 {
    let t = erde_bei(ort.xz).x;
    if t <= 0.0 || t >= 1.0 { return t; }
    let punkt = max(sqrt(length(dx) * length(dy)), 0.25 * max(length(dx), length(dy)));
    return stoff_grenze(StoffOrt(ort, vec3f(0.0, 1.0, 0.0), punkt, 0.37, 0.6, 0.0, vec3f(0.0, -1.0, 0.0)), vec3f(t, 0.0, 1.0 - t)).x;
}
// Der Boden an diesem Ort wie in `BODENART`.
fn zug_bei(ort: vec3f, dx: vec2f, dy: vec2f) -> u32 {
    if fels_liegt_frei(ort, dx, dy) { return FELSZUG; }
    if textureSampleLevel(f_sandart, feld_ring, feld_uv_fest(ort.xz, 256.0, bild.bereich.xy), 0.0).w > 0.0 { return 8u; }
    let t = erdanteil(ort, dx, dy);
    if t >= 1.0 { return 1u; }
    return select(4u, 2u, t <= 0.0);
}
fn umgegraben_bei(ort: vec3f) -> bool {
    if erde_bei(ort.xz).x <= 0.0 { return false; }
    let u = umgegraben(ort.xz, ort.y);
    return max(u.lose, u.brocken) > 0.0 || u.tiefe > 0.003 && u.gestochen > 0.0;
}

fn boden_bild(ort: vec3f, dx: vec2f, dy: vec2f, lage: Lage) -> BildAus {
    let e = erde_bei(ort.xz);
    umfeld = umfeld_bei(ort, dx, dy);
    if BODENART == FELSZUG { return fels_bild(ort, dx, dy, e.yzw / max(e.x, 0.01)); }
    if BODENART == 1u { return erde_bild(ort, dx, dy, lage, e.yzw / max(e.x, 0.01)); }
    if BODENART == 2u { return sand_bild(ort, dx, dy, lage); }
    let t = erdanteil(ort, dx, dy);
    if t <= 0.0 { return sand_bild(ort, dx, dy, lage); }
    let b = erde_bild(ort, dx, dy, lage, e.yzw / e.x);
    if t >= 1.0 { return b; }
    let a = sand_bild(ort, dx, dy, lage);
    return BildAus(mix(a.farbe, b.farbe, t), mix(a.normale, b.normale, t), mix(a.stoff, b.stoff, t), a.bewegung);
}

// `hang` ist das Gefaelle der gewachsenen Oberflaeche. `brocken`: einzelne auf unberuehrtem
// Boden, kleiner als eine Zelle. Sie sind schon Form. Als lose Erde bekaeme jeder an seinem
// Umriss noch deren koernigen Rand und saehe aus wie eine Seepocke. `gestochen`: Anteil, den
// nicht nur Fuesse senkten. `kennt`: wie weit `humus` gilt, ohne Schuettung gar nicht.
struct Umgegraben { tiefe: f32, lose: f32, brocken: f32, gestochen: f32, humus: f32, hang: vec2f, kennt: f32 }
fn umgegraben(xz: vec2f, h: f32) -> Umgegraben {
    let g = feld_uv(xz) * 2048.0 - 0.5;
    let c = vec2i(floor(g));
    let f = g - floor(g);
    var oben = 0.0;
    var hang = vec2f(0.0);
    var dick = 0.0;
    var humus = 0.0;
    var gestochen = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let q = (c + o) & vec2i(2047);
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        let m = misch_lesen(misch[q.y * 2048 + q.x]);
        let r = ruhe[q.y * 2048 + q.x];
        oben += w * r;
        hang += r * (2.0 * vec2f(o) - 1.0) * vec2f(select(1.0 - f.y, f.y, o.y == 1), select(1.0 - f.x, f.x, o.x == 1));
        dick += w * m.dick;
        gestochen += w * f32(m.gestochen);
        humus += w * m.dick * m.humus;
    }
    let tiefe = oben - h;
    // Am Fuss eines Buckels liegt schon das Netz einige mm ueber der Ruhelage. Ein Brocken ist
    // nur, was im feinen Feld aus der Grundform ragt, weiter weg nur, wo wirklich etwas liegt.
    var brocken = smoothstep(0.003, 0.007, -tiefe);
    if brocken > 0.0 {
        if im_nahfeld(xz) {
            brocken *= smoothstep(0.002, 0.005, textureSampleLevel(feld_nah_hoehe, feld_filter, nah_uv(xz), 0.0).x - makro(xz).h);
        } else {
            brocken *= smoothstep(0.0, 0.002, dick);
        }
    }
    return Umgegraben(tiefe, smoothstep(0.004, 0.030, dick), brocken, gestochen, humus / max(dick, 1e-5), hang * 2048.0 / GEBIET, smoothstep(0.0, 0.002, dick));
}

// Gefaelle reiner Erde ueber `2 w`, wie es vier Hoehen aus `sand_hoehe` ergeben. Auf ihr
// stehen keine Rippeln, es bleiben das bekannte Gefaelle und die Spuren.
fn glatte_neigung(xz: vec2f, m: Makro, zone: f32, nah: bool, w: f32) -> vec2f {
    let x = vec2f(w, 0.0);
    let y = vec2f(0.0, w);
    if nah {
        // Stufe 3 mittelt ueber 16 mm.
        let uv = nah_uv(xz);
        return vec2f(textureSampleLevel(nah_stufen_h, feld_filter, uv + x / NAH, 3.0).x - textureSampleLevel(nah_stufen_h, feld_filter, uv - x / NAH, 3.0).x,
            textureSampleLevel(nah_stufen_h, feld_filter, uv + y / NAH, 3.0).x - textureSampleLevel(nah_stufen_h, feld_filter, uv - y / NAH, 3.0).x) / (2.0 * w);
    }
    var g = m.g;
    // Wo ein Bildpunkt breiter als die Zellen wird, muss das Gefaelle ihn mitteln. Am Rand
    // des Gebiets mischt `makro` schon das glattere Land hinein.
    let weit = smoothstep(0.016, 0.048, w) * (1.0 - fernanteil(xz));
    if weit > 0.0 {
        let uv = feld_uv(xz);
        g = mix(g, vec2f(textureSampleLevel(grob_flaeche, feld_ring, uv + x / GEBIET, 0.0).x - textureSampleLevel(grob_flaeche, feld_ring, uv - x / GEBIET, 0.0).x,
            textureSampleLevel(grob_flaeche, feld_ring, uv + y / GEBIET, 0.0).x - textureSampleLevel(grob_flaeche, feld_ring, uv - y / GEBIET, 0.0).x) / (2.0 * w), weit);
    }
    if zone > 0.0 {
        g += zone * vec2f(spur_grob(xz + x) - spur_grob(xz - x), spur_grob(xz + y) - spur_grob(xz - y)) / (2.0 * w);
    }
    return g;
}

// `b`: Humus, Eisen und Laub der obersten Lage.
fn erde_bild(ort: vec3f, dx: vec2f, dy: vec2f, lage: Lage, b: vec3f) -> BildAus {
    let xz = ort.xz;
    let nah = im_nahfeld(xz);
    let m = makro(xz);
    let schmal = min(length(dx), length(dy));

    // Form: fein fuers Licht, geglaettet fuer die Wahl der Musterachsen.
    var g = m.g;
    var streuung = 0.0;
    var spur = 0.0;
    // Wie viel von den Spuren noch da ist
    var zone = 0.0;
    let quer = max(length(dx), length(dy));
    let mitte = sqrt(quer * max(schmal, 1e-6));
    if nah {
        let n = nah_neigung(xz, dx, dy, quer);
        g = mix(g + n.ab, n.ganz, n.fein);
        streuung = n.streuung;
    } else {
        zone = zone_bei(xz, m.h).z;
        spur = zone * (1.0 - smoothstep(0.010, 0.025, mitte));
        if spur > 0.0 { g += spur_neigung(xz, mitte) * spur; }
    }
    g = mix(g, lage.g, lage.an);
    let w = max(0.012, quer);
    var glatt: vec2f;
    if !AUSHUB {
        glatt = glatte_neigung(xz, m, zone, nah, w);
    } else {
        glatt = vec2f(sand_hoehe(xz + vec2f(w, 0.0), 0.016) - sand_hoehe(xz - vec2f(w, 0.0), 0.016),
            sand_hoehe(xz + vec2f(0.0, w), 0.016) - sand_hoehe(xz - vec2f(0.0, w), 0.016)) / (2.0 * w);
    }

    // Wege zum naechsten Bildpunkt auf der Flaeche, wie sie auch das Land misst.
    let rechts = vec3f(dx.x, dot(glatt, dx), dx.y);
    let unten = vec3f(dy.x, dot(glatt, dy), dy.y);
    let breit = max(length(rechts), length(unten));
    let punkt = max(sqrt(breit * min(length(rechts), length(unten))), 0.25 * breit);
    stoff_flach = breit / punkt;

    var fleck: vec2f;
    if !AUSHUB {
        fleck = umfeld.lagen.xy;
    } else {
        // An Grubenwaenden zoegen sich Flecken aus der Karte zu Streifen.
        fleck = flecken_aus(flecken_lagen(ort, breit), breit);
    }
    let gross = fleck.x;
    let mittel = fleck.y;
    let krone = umfeld.krone;
    let erde = mix(vec4f(b.x, b.y, sandart_bei(xz).y, b.z), WALDERDE, unter_kronen(krone, gross, mittel, length(m.g)));
    let decke = umfeld.decke;
    let wald = waldboden_bei(xz);
    var boden = erd_boden(erde, erd_feuchte(decke.y, krone), gross, mittel, length(m.g), wald, krone);

    // Das Land zeigt die gewohnte Feuchte, das Feld nur, was davon abweicht.
    var nass = textureSampleLevel(feld_feuchte, feld_ring, feld_uv(xz), 0.0);
    if nah {
        nass.x = textureSampleLevel(feld_nah_feuchte, feld_filter, nah_uv(xz), 0.0).x;
        nass.y = max(nass.y + textureSampleLevel(nah_zusatz, feld_filter, nah_uv(xz), 0.0).x, 0.0);
    }
    boden.feuchte = clamp(boden.feuchte + nass.x - select(ERDFEUCHTE, erdfeuchte(wald.y), hat_waldboden()), 0.0, 1.0);
    // Matschig ist erst, was auch in der Rechnung aufgeweicht ist.
    let weich = boden.feuchte;
    let regen = erd_regen(ort, normale_aus(glatt), breit, krone);
    let u = umgegraben(xz, ort.y);
    let pfuetze = erd_pfuetze(xz, u.tiefe, length(m.g));
    boden = erd_am_wasser(erd_beregnet(boden, regen), pfuetze);
    let film = max(smoothstep(0.0002, 0.0015, nass.y), pfuetze.z);

    let fels_in = ort.y - textureSampleLevel(feld_grund, feld_ring, feld_uv(xz), 0.0).x;
    let n_glatt = normale_aus(glatt);
    let klein_fleck = umfeld.lagen.z;
    let wasserlage = umfeld.wasserlage;
    let ufernass = erd_ufernass(wasserlage, mittel, klein_fleck);
    let o = StoffOrt(ort, n_glatt, punkt, 0.37, 0.6, 0.6 * ufernass, vec3f(0.0, -1.0, 0.0));
    // Laub liegt nur, wo niemand gegraben oder geschuettet hat.
    var laub = erd_laub(boden, erde.w * laub_bei(krone), mittel, punkt, wald, regen);
    // In der Mulde eines Tritts liegt es plattgedrueckt und dichter. An einer Grubenwand
    // haelt keines, und das Muster zoege sich dort in die Laenge.
    let getreten = (1.0 - u.gestochen) * (1.0 - u.lose);
    let mulde_laub = getreten * smoothstep(0.003, 0.012, u.tiefe);
    laub.streu = min(laub.streu * (1.0 + 0.35 * mulde_laub), 1.0);
    var liegt = 1.0;
    if AUSHUB {
        let grube = 1.0 - (1.0 - 0.8 * smoothstep(0.003, 0.007, u.tiefe)) * (1.0 - smoothstep(0.010, 0.022, u.tiefe));
        liegt = (1.0 - max(u.lose, u.brocken)) * (1.0 - u.gestochen * grube)
            * (1.0 - smoothstep(0.47, 0.70, length(glatt - u.hang)));
    }
    laub.streu *= liegt;
    let oben = StoffOrt(ort, vec3f(0.0, 1.0, 0.0), punkt, 0.37, 0.6, 0.0, o.unten);
    let laubig = erde.w * laub_bei(krone) * liegt;
    let moder = erd_moderlage(oben, laubig, wald);
    // Unter geschlossenem Moder ist der Grund nicht zu sehen und bleibt ungerechnet. Im Wald
    // schaut nur wenig Erde hervor, dort genuegt die einfache. Beide Zuege blenden sie mit dem
    // Laub aus: Wo gegraben ist, liegt die volle, ohne Sprung am Rand.
    var f = StoffFlaeche(vec3f(0.0), 0.9, 0.0, 0.0, 0.0);
    let im_wald = select(0.0, smoothstep(0.3, 0.8, laubig), hat_waldboden());
    let grund = StoffOrt(ort, vec3f(0.0, 1.0, 0.0), punkt, 0.37, 0.6, o.nass, o.unten);
    if moder.da < 1.0 {
        if im_wald >= 1.0 {
            f = erd_waldgrund(grund, boden, moder);
        } else if AUSHUB {
            f = stoff_aushub(o, boden, StoffTiefe(u.tiefe, humus_dick(erde.x), fels_in, u.lose, u.humus));
            let fels = stoff_felsanteil(o, fels_in);
            if fels > 0.0 {
                // Am Grund ist der Fels immer nass.
                let s = stoff_muster(gestein, StoffOrt(ort, n_glatt, punkt, 0.37, 0.6, 0.75, o.unten));
                f = stoff_mischen(f, s, fels);
            }
            // Einzelne Kruemel neben dem Haufen sind Aushub, nicht der Boden darunter. An steilen
            // Haengen rutscht der Boden von selbst einige mm nach und behaelt seinen Ton.
            let einzeln = u.brocken * (1.0 - u.lose) * (1.0 - smoothstep(0.30, 0.50, length(u.hang)));
            if einzeln > 0.0 {
                var k = boden;
                // Ohne Schuettung kennt die Zelle keinen Humus. Als 0 gelesen waere er heller Sand.
                k.humus = mix(boden.humus, u.humus, u.kennt);
                let ton = stoff_erdton(k, 0.5 * klein_fleck).rgb * stoff_erdnaesse(k, 0.0, o.nass).rgb;
                f.farbe = mix(f.farbe, ton * (1.0 + 0.45 * stoff_lagen(ort + 12.0, vec3f(0.0040), 2, punkt).wert), einzeln);
            }
        } else if erd_verdeckt(umfeld, 1.0 - u.gestochen) {
            // Hier hat niemand gegraben, Tritte deckt das Altgras noch mit zu.
            f = stoff_erde_fern(grund, boden, gross);
        } else {
            f = stoff_boden(grund, boden);
        }
        if im_wald > 0.0 && im_wald < 1.0 { f = stoff_mischen(f, erd_waldgrund(grund, boden, moder), im_wald); }
    }
    if laubig > 0.0 {
        f = erd_moder(f, oben, moder, boden.feuchte);
        f = erd_laub_auf(f, oben, laub);
    }
    f.farbe *= mix(vec3f(1.0), UFERDUNKEL, ufernass);
    let wiese = erd_wiese_auf(f, StoffOrt(ort, n_glatt, punkt, 0.37, 0.6, 0.0, o.unten), breit, umfeld, 0.0, getreten);
    f = wiese.f;
    f.farbe *= mix(vec3f(1.0), vec3f(0.60, 0.57, 0.54), wiese.deckt * regen.x);
    g += wiese.g;
    // Auf blankem Boden zerreibt der Fuss trockene Krumen zu hellem Staub. Nass drueckt er
    // Wasser heraus, und der Abdruck glaenzt dunkel.
    let blank = (1.0 - min(laub.streu, 1.0)) * getreten * smoothstep(0.0008, 0.0030, u.tiefe);
    let staub = blank * (1.0 - smoothstep(0.30, 0.55, boden.feuchte));
    let matsch = blank * smoothstep(0.60, 0.85, weich);
    f.farbe *= (1.0 - 0.28 * mulde_laub * min(laub.streu, 1.0)) * (1.0 + 0.16 * staub) * (1.0 - 0.22 * matsch);
    f.rauheit = mix(f.rauheit, 0.42, 0.7 * matsch);
    f.streu += streuung * (1.0 - film);
    f = stoff_fertig(f);

    let form_n = normale_aus(g);
    var n = erd_normale(ort, rechts, unten, form_n, f.hoehe * (1.0 - 0.8 * film));

    // Eigenschatten und Verdeckung wie beim Sand, solange die Form aufgeloest ist.
    let klein = 1.0 - smoothstep(0.008, 0.022, quer);
    var hell = 1.0;
    if klein > 0.0 && dot(form_n, bild.sonne_dt.xyz) > 0.0 && (nah && nah_gestoert(xz) || spur > 0.0) {
        var h0 = spur_form(xz, spur_ferne(xz, mitte)) * spur;
        if nah { h0 = sand_hoehe(xz, max(quer, 0.001)); }
        hell = mix(1.0, relief_sicht(xz, h0, max(quer, 0.001), nah, m.g, vec3f(0.0), spur, spur_ferne(xz, mitte)), klein * (1.0 - min(lage.an * 6.0, 1.0)));
    }
    var offen = wiese.offen;
    if nah {
        let uv = nah_uv(xz);
        let h = textureSampleLevel(nah_stufen_h, feld_filter, uv, 0.0).x;
        var mulde = 1.0;
        for (var i = 3; i < 6; i++) {
            let rund = textureSampleLevel(nah_stufen_h, feld_filter, uv, f32(i)).x;
            mulde -= clamp((rund - h) / (0.002 * exp2(f32(i))), 0.0, 1.0) * 0.30;
        }
        offen = mix(offen, mulde, smoothstep(0.0004, 0.004, nah_abweichung(xz, 4.0)));
    }
    // Die Flanke eines Kruemels schaut zum Horizont, den ihr Laub und Nachbarn verstellen.
    // Mit vollem Licht von dort leuchtete sie als heller Ring um eine dunkle Kuppe.
    let ueber = max(max(u.lose, u.brocken), smoothstep(0.0, 0.002, -u.tiefe));
    // Im Schatten kommt fast alles Licht von oben: Nimmt man der Flanke mehr als rund ein
    // Drittel, steht jeder Kruemel als schwarzer Ring da.
    offen *= 1.0 - 0.35 * ueber * smoothstep(0.03, 0.60, 1.0 - dot(form_n, normale_aus(m.g)));
    // Auf der Wasserflaeche zaehlen weder Relief noch Schatten des Bodens darunter.
    n = erd_wasserflaeche(n, ort, pfuetze, krone, dx, dy);
    n = beschatten(n, mix(hell, 1.0, pfuetze.z));
    offen = mix(offen, 1.0, pfuetze.z);
    let farbe = erd_unter_wasser(f.farbe, pfuetze);
    return BildAus(vec4f(farbe, clamp(offen, 0.2, 1.0)), okta_packen(n),
        vec4f(mix(f.rauheit, 0.5, film), max(max(spiegelstufe(film), erd_glanz(regen, n)), max(erd_spiegel(pfuetze), erd_schlammglanz((1.0 - wiese.deckt) * (1.0 - umfeld.alt), wasserlage))), 0.0, erd_kennung(pfuetze)), bewegung_von(ort, ort));
}

// Blanker Fels wie im Land ringsum, siehe `land_farbe`. `b`: Humus, Eisen und Laub.
fn fels_bild(ort: vec3f, dx: vec2f, dy: vec2f, b: vec3f) -> BildAus {
    let xz = ort.xz;
    let quer = max(length(dx), length(dy));
    // Die Muster richten sich nach dem Land, sonst drehten sie sich an der Grenze.
    let g = land_gefaelle(xz, quer);
    let n_land = normale_aus(g);
    // Wie fein ein Bildpunkt aufloest, haengt an der wirklichen Flaeche. An den Flanken der
    // Bloecke flimmerte es sonst.
    let form = makro(xz).g;
    let rechts = vec3f(dx.x, dot(form, dx), dx.y);
    let unten = vec3f(dy.x, dot(form, dy), dy.y);
    let breit = max(length(rechts), length(unten));
    let punkt = max(sqrt(breit * min(length(rechts), length(unten))), 0.25 * breit);
    stoff_flach = breit / punkt;
    let gross = umfeld.lagen.x;
    let mittel = umfeld.lagen.y;
    let krone = umfeld.krone;
    let steil = length(g);
    let feuchte = erd_feuchte(umfeld.decke.y, krone);
    let wald = waldboden_bei(xz);
    // Wasser aus der Rechnung, ohne die Feuchte, die die Erde hier ohnehin haette.
    let feld = textureSampleLevel(feld_feuchte, feld_ring, feld_uv(xz), 0.0);
    let film = smoothstep(0.0002, 0.0015, feld.y);
    let nass = max(max(erd_ufernass(umfeld.wasserlage, mittel, umfeld.lagen.z), smoothstep(0.60, 0.95, feld.x)), film);
    let o = StoffOrt(ort, n_land, punkt, 0.37, 0.6, 0.6 * nass, vec3f(0.0, -1.0, 0.0));
    let oben = StoffOrt(ort, vec3f(0.0, 1.0, 0.0), punkt, 0.37, 0.6, o.nass, o.unten);
    let regen = erd_regen(ort, n_land, breit, krone);
    let pfuetze = erd_pfuetze(xz, 0.0, length(form));
    var f = land_fels(o, gestein, g, feuchte, gross, mittel, breit);
    let erde = mix(vec4f(b.x, b.y, sandart_bei(xz).y, b.z), WALDERDE, unter_kronen(krone, gross, mittel, steil));
    let laubig = erde.w * laub_bei(krone);
    if laubig > 0.0 {
        let boden = erd_am_wasser(erd_beregnet(erd_boden(erde, feuchte, gross, mittel, steil, wald, krone), regen), pfuetze);
        f = erd_moder(f, oben, erd_moderlage(oben, laubig, wald), boden.feuchte);
        f = erd_laub_auf(f, oben, erd_laub(boden, laubig, mittel, punkt, wald, regen));
    }
    let wiese = erd_wiese_auf(f, o, breit, umfeld, 0.0, 1.0);
    f = stoff_fertig(wiese.f);
    // Die gerechneten Zellen kennen Absaetze und Bloecke feiner als die Ringe.
    let form_n = normale_aus(form + wiese.g);
    var n = erd_normale(ort, rechts, unten, form_n, f.hoehe * (1.0 - 0.8 * film));
    f.farbe *= mix(vec3f(1.0), UFERDUNKEL, nass);
    f.farbe *= mix(vec3f(1.0), vec3f(0.60, 0.57, 0.54), regen.x * (1.0 - 0.6 * nass));
    n = erd_wasserflaeche(n, ort, pfuetze, krone, dx, dy);
    return BildAus(vec4f(clamp(erd_unter_wasser(f.farbe, pfuetze), vec3f(0.0), vec3f(1.0)), clamp(mix(wiese.offen, 1.0, pfuetze.z), 0.2, 1.0)), okta_packen(n),
        vec4f(mix(f.rauheit, 0.5, film), max(max(spiegelstufe(film), 0.35 * nass), max(erd_glanz(regen, n), erd_spiegel(pfuetze))), 0.0, erd_kennung(pfuetze)), bewegung_von(ort, ort));
}
