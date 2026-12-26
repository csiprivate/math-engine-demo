// Sichtbar fallender und spritzender Boden. Rein optisch: Die Menge bucht allein das
// Nahfeld (`schwall` und `leib_druck`), hier geht nichts in die Bilanz ein. Setzt
// gemeinsam.wgsl, felder.wgsl, zone.wgsl, erdton.wgsl aus stoffe und erdboden.wgsl aus
// landbild voraus.
//
// Jedes Korn traegt den Stoff, den das Nahfeld an seinem Ort bucht: Sand rieselt, Erde
// faellt in Kruemeln. Wo beides liegt, entscheidet der Anteil Korn um Korn.

// Anfang von `Zustand` in nah_bindung.wgsl.
struct Zustand {
    anzahl: u32,
    art: u32,
    alter: u32,
    seite: u32,
    ort: vec4f,
    richtung: vec4f,
    ebene: vec4f,
    neben: vec4f,
    tritt: vec4f,
    gang: vec4f,
    prall_ort: vec4f,
    prall_tempo: vec4f,
    aushub: vec4f,
}
// w ist die Restzeit in s, 0 heisst leer.
// `stoff`: Ton, bei Sand trocken und bei Erde schon feucht, w 1 bei Erde.
struct Korn { ort: vec4f, tempo: vec3f, feucht: f32, stoff: vec4f }

@group(2) @binding(0) var<storage, read_write> koerner: array<Korn>;
@group(2) @binding(1) var<storage, read> zustand: Zustand;
@group(2) @binding(0) var<storage, read> zeigen: array<Korn>;
@group(2) @binding(2) var<uniform> sandton: vec4f;
@group(2) @binding(3) var f_erde: texture_2d<f32>;

// Vorn die Plaetze des Schwalls, je Bild werden `GUSS` davon reihum neu vergeben.
// Dahinter vier Bloecke fuer Spritzer, jeder Aufprall fuellt den naechsten.
const SCHWALL = 4608u;
const GUSS = 162u;
const SPRITZER = 1024u;
const SCHUETTEN = 2u;
const FALL = 0.34;
// Was das Nahfeld je Sekunde an Erde bucht, in m3, siehe `brockenfall`. Gemessen 3,6 kg/s.
// Dazu der mittlere Rauminhalt eines Kruemels aus `krumenradius`.
const SCHUETTMENGE = 2.3e-3;
const KRUMENINHALT = 3.7e-6;
// Dem Rauminhalt nach fallen vor allem Klumpen, der Zahl nach vor allem Kruemel.
fn krumenradius(los: f32) -> f32 { return 0.0012 + 0.019 * los * los * los; }

fn unten(xz: vec2f) -> f32 {
    let h = boden_hoehe(xz);
    // Ueber einem Stein endet der Fall auf dessen Oberseite.
    if distance(xz, zustand.ort.xz) < zustand.ort.w && zustand.art == SCHUETTEN { return max(h, zustand.ort.y - 0.02); }
    return h;
}

// Woraus der Boden bei `xz` besteht, in denselben Toenen wie in erde_bild.wgsl.
// `humus` unter 0 nimmt den gewachsenen, sonst den der Schuettung.
fn stoff_am(xz: vec2f, humus: f32, feucht: f32, los: vec3f) -> vec4f {
    let e = textureSampleLevel(f_erde, feld_ring, feld_uv_fest(xz, 256.0, bild.bereich.xy), 0.0);
    if los.x >= e.x { return vec4f(sandton.xyz, 0.0); }
    let krone = kronen_bei(xz);
    let lage = waldboden_bei(xz);
    let erde = mix(vec4f(e.yz / e.x, 0.003, e.w / e.x), WALDERDE, unter_kronen(krone, 0.0, 0.0, 0.0));
    var b = erd_boden(erde, erd_feuchte(decke_bei_ort(xz).y, krone), 0.0, 0.0, 0.0, lage, krone);
    // Humus und helle Erde liegen in Brocken nebeneinander, wie in `stoff_schuettung`.
    if humus >= 0.0 { b.humus = clamp(humus + (los.y - 0.5) * (0.08 + humus * (1.0 - humus)), 0.0, 1.0); }
    b.feuchte = clamp(b.feuchte + feucht - select(ERDFEUCHTE, erdfeuchte(lage.y), hat_waldboden()), 0.0, 1.0);
    return vec4f(stoff_erdton(b, 0.5 * (los.z - 0.5)).rgb * stoff_erdnaesse(b, 0.0, 0.0).rgb, 1.0);
}

fn fallendes(platz: u32, bildnr: i32) -> Korn {
    let z = zufall3(vec3i(i32(platz), bildnr, 5));
    let y = zufall3(vec3i(i32(platz), bildnr, 6)) - 0.5;
    var k = Korn(vec4f(0.0), vec3f(0.0), 0.0, vec4f(0.0));
    if zustand.art != SCHUETTEN || zustand.alter < 1u { return k; }
    // Der Strahl steht ueber dem Ort, an dem das Nahfeld den Sand ablegt.
    let mitte = zustand.richtung.zw;
    let quer = (z.xy + zufall3(vec3i(i32(platz), bildnr, 7)).xy - 1.0) * 0.72 * zustand.ort.w;
    k.tempo = vec3f(y.x * 0.35, -0.5 - 0.5 * z.z, y.z * 0.35);
    k.ort = vec4f(mitte.x + quer.x, zustand.ort.y + FALL * (0.75 + 0.35 * z.z), mitte.y + quer.y, 0.5);
    k.feucht = zustand.aushub.y;
    k.stoff = stoff_am(k.ort.xz, zustand.aushub.w, k.feucht, zufall3(vec3i(i32(platz), bildnr, 10)));
    // Feuchtes faellt in wenigen Brocken statt als Strahl.
    var teil = mix(1.0, 0.14, smoothstep(0.10, 0.32, k.feucht));
    if k.stoff.w > 0.5 {
        // Erde faellt auch trocken in Kruemeln, zusammen so viel, wie unten ankommt.
        teil = SCHUETTMENGE * min(bild.sonne_dt.w, 0.05) / (KRUMENINHALT * f32(GUSS));
    }
    if zufall3(vec3i(i32(platz), bildnr, 11)).x > teil { k.ort.w = 0.0; }
    return k;
}

// Koerner fliegen am Rand des Koerpers weg, am meisten nach vorn.
fn spritzer(platz: u32, bildnr: i32) -> Korn {
    let z = zufall3(vec3i(i32(platz), bildnr, 5));
    let y = zufall3(vec3i(i32(platz), bildnr, 6)) - 0.5;
    var k = Korn(vec4f(0.0), vec3f(0.0), 0.0, vec4f(0.0));
    let l = zustand.prall_ort;
    let v0 = zustand.prall_tempo.xyz;
    let tempo = length(v0);
    if z.z > clamp((tempo - 0.7) / 4.0, 0.0, 1.0) * clamp(l.w / 0.12, 0.2, 1.0) { return k; }
    let w = z.x * 2.0 * PI;
    let aus = vec2f(cos(w), sin(w));
    let p = l.xz + aus * l.w * (0.7 + 0.35 * z.y);
    let feucht = textureSampleLevel(feld_nah_feuchte, feld_filter, nah_uv(p), 0.0).x;
    // Nasser Sand klebt, es loesen sich wenige Klumpen.
    if z.y > mix(1.0, 0.30, smoothstep(0.1, 0.6, feucht)) { return k; }
    let q = zufall3(vec3i(i32(platz), bildnr, 9));
    // Viele langsame Koerner, wenige weite.
    let kraft = tempo * (0.05 + 0.35 * q.x * q.x);
    let v = (aus * 0.8 + v0.xz / tempo * 0.7) * kraft;
    k.tempo = vec3f(v.x + y.x * 0.15, kraft * (0.6 + 0.9 * q.y), v.y + y.z * 0.15);
    k.ort = vec4f(p.x, boden_hoehe(p) + 0.004, p.y, 1.0);
    k.feucht = feucht;
    k.stoff = stoff_am(p, -1.0, feucht, zufall3(vec3i(i32(platz), bildnr, 10)));
    return k;
}

@compute @workgroup_size(64) fn fliegen(@builtin(global_invocation_id) id: vec3u) {
    let dt = min(bild.sonne_dt.w, 0.05);
    let nr = i32(bild.versatz_nr_schnitt.z);
    if id.x < SCHWALL {
        let platz = (id.x + SCHWALL - (u32(nr) * GUSS) % SCHWALL) % SCHWALL;
        if platz < GUSS {
            koerner[id.x] = fallendes(platz, nr);
            return;
        }
    } else if (id.x - SCHWALL) / SPRITZER == (u32(nr) & 3u) && zustand.prall_tempo.w > 0.0 && dt > 0.0 {
        koerner[id.x] = spritzer(id.x, nr);
        return;
    }
    var k = koerner[id.x];
    if k.ort.w <= 0.0 || dt <= 0.0 { return; }
    k.tempo.y -= 9.81 * dt;
    // Die Luft bremst einzelne Koerner merklich.
    k.tempo *= 1.0 - 0.9 * dt;
    k.ort += vec4f(k.tempo * dt, -dt);
    let h = unten(k.ort.xz);
    if k.ort.y < h {
        let z = zufall3(vec3i(i32(id.x), nr, 8));
        // Manches Korn springt noch einmal kurz weg.
        if k.tempo.y < -1.2 && z.x < select(0.30, 0.08, k.stoff.w > 0.5) && k.feucht < 0.2 {
            let w = z.y * 2.0 * PI;
            k.tempo = vec3f(cos(w) * 0.32, 0.45 + 0.5 * z.z, sin(w) * 0.32);
            k.ort = vec4f(k.ort.x, h + 0.001, k.ort.z, 0.22);
        } else {
            k.ort.w = 0.0;
        }
    }
    koerner[id.x] = k;
}

// --- Zeichnen ---------------------------------------------------------------

struct KornAus {
    @builtin(position) pos: vec4f,
    @location(0) ort: vec3f,
    @location(1) vorher: vec3f,
    // Lage auf dem Blaettchen in mm.
    @location(2) mm: vec2f,
    @location(3) @interpolate(flat) halb: vec2f,
    @location(4) @interpolate(flat) nr: u32,
    @location(5) @interpolate(flat) feucht: f32,
    @location(6) @interpolate(flat) stoff: vec4f,
}

@vertex fn korn_ecken(@builtin(vertex_index) i: u32, @builtin(instance_index) nr: u32) -> KornAus {
    let k = zeigen[nr];
    var o: KornAus;
    if k.ort.w <= 0.0 { o.pos = vec4f(0.0, 0.0, -1.0, 1.0); return o; }
    let q = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0))[i];
    let z = zufall3(vec3i(i32(nr), 11, 3));
    let blick = normalize(bild.auge_zeit.xyz - k.ort.xyz);
    let tempo = length(k.tempo);
    var laengs = k.tempo / max(tempo, 1e-3);
    laengs = normalize(laengs - blick * dot(laengs, blick) + vec3f(1e-4, 0.0, 0.0));
    let quer = cross(blick, laengs);
    // Schnelle Koerner ziehen im Auge einen kurzen Strich. Der Schwall faellt in
    // Klumpen, Spritzer sind einzelne Koerner.
    let guss = nr < SCHWALL && k.tempo.y < -0.4;
    let weit = distance(bild.auge_zeit.xyz, k.ort.xyz);
    let punkt = weit * 0.0006;
    var halb = vec2f(0.0006 + 0.0012 * z.x * z.x * z.x + 0.0018 * smoothstep(0.3, 0.8, k.feucht) * z.y, 0.0);
    if guss { halb.x = 0.003 + 0.006 * z.x; }
    halb.x = max(halb.x, 0.5 * punkt);
    let erde = k.stoff.w > 0.5;
    let brocken = guss && k.feucht > 0.2 || erde;
    if brocken { halb.x = 0.003 + 0.015 * z.x * z.x; }
    // Viele kleine Kruemel, wenige Kluempchen. Vom Fuss loesen sich nur kleine.
    if erde { halb.x = max(select(0.0007 + 0.0030 * z.x * z.x * z.x, krumenradius(z.x), nr < SCHWALL), 0.5 * punkt); }
    halb.y = halb.x + min(tempo * 0.0025, 0.012);
    if brocken { halb.y = halb.x * (0.75 + 0.5 * z.y); }
    let p = k.ort.xyz + quer * q.x * halb.x + laengs * q.y * halb.y;
    o.pos = bild.proj_sicht * vec4f(p, 1.0);
    o.ort = p;
    o.vorher = p - k.tempo * bild.sonne_dt.w;
    o.mm = q * halb * 1000.0;
    o.halb = halb * 1000.0;
    o.nr = nr;
    o.feucht = k.feucht;
    o.stoff = k.stoff;
    return o;
}

@fragment fn korn_farbe(e: KornAus) -> BildAus {
    // Ein Klumpen besteht aus einzelnen Koernern mit Luecken, zum Rand hin mehr.
    let punkt = max(fwidth(e.mm.x), fwidth(e.mm.y));
    let zelle = max(0.8, punkt);
    let c = vec2i(floor(e.mm / vec2f(zelle, zelle * 2.0)));
    let z = zufall3(vec3i(c, i32(e.nr)));
    var rand = length(e.mm / e.halb);
    if e.stoff.w > 0.5 {
        // Erde bricht kantig: ein schiefes Vieleck, jedes Stueck anders gedreht und gestreckt.
        let los = zufall3(vec3i(i32(e.nr), 21, 4));
        let c = cos(6.283185 * los.x);
        let s = sin(6.283185 * los.x);
        let p = vec2f(c * e.mm.x - s * e.mm.y, s * e.mm.x + c * e.mm.y) / e.halb.x;
        let q = abs(p) * vec2f(1.0, 1.15 + 0.6 * los.y) + 0.22 * (los.z - 0.5) * p.yx;
        rand = mix(length(q), max(max(q.x, q.y), 0.74 * (q.x + q.y)), 0.75);
    }
    let erde = e.stoff.w > 0.5;
    let brocken = erde || e.halb.x > 2.6 && e.feucht > 0.2;
    let zackig = rand + 0.30 * (zufall3(vec3i(vec2i(floor(e.mm / min(2.5, 0.6 * e.halb.x))), i32(e.nr) + 5)).x - 0.3);
    if brocken && zackig > 1.0 { discard; }
    if !brocken && e.halb.x > 2.6 && z.x > 0.72 * (1.0 - rand * rand) { discard; }
    if rand > 1.0 { discard; }
    let blick = normalize(bild.auge_zeit.xyz - e.ort);
    let ton = 0.72 + 0.62 * z.y + 0.25 * step(0.93, z.z) - 0.5 * step(z.z, 0.05);
    var farbe = e.stoff.xyz * ton * mix(1.0, 0.5, smoothstep(0.06, 0.4, e.feucht));
    // In der Erde stecken keine blanken Quarzkoerner, und feucht ist ihr Ton schon.
    if erde { farbe = e.stoff.xyz * (0.78 + 0.34 * z.y); }
    // Quarz streut auch durch: Locker fliegende Koerner sind hell wie der Strand.
    var kugel = normalize(0.8 * bild.sonne_dt.xyz + 0.5 * blick + (zufall3(vec3i(c, i32(e.nr) + 77)) - 0.5) * 1.2 + vec3f(0.0, 0.4, 0.0));
    if brocken {
        // Ein fester Koerper: vorn gewoelbt, mit rauher Oberflaeche und Schattenseite.
        let rechts = normalize(cross(vec3f(0.0, 1.0, 0.0), blick));
        let q = e.mm / e.halb;
        kugel = normalize(blick * sqrt(max(1.05 - dot(q, q), 0.05)) + rechts * q.x + cross(blick, rechts) * -q.y
            + (zufall3(vec3i(c, i32(e.nr) + 77)) - 0.5) * 0.7);
    }
    return BildAus(vec4f(farbe, 1.0), okta_packen(kugel), vec4f(0.93, 0.0, 0.0, 1.0 / 255.0), bewegung_von(e.ort, e.vorher));
}
