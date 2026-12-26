// Land ausserhalb des gerechneten Gebiets: das ganze Blatt grob, darauf Ringe um
// die Kamera, je feiner desto kleiner. Gefuellt von szene::ringe.

// `ecke` und `kante` nennen das gueltige Quadrat in m. Eine Zelle liegt in der
// Textur an ihrem Rest zur Kantenlaenge, so wandert der Ring ohne Kopie.
struct Ring { ecke: vec2f, null_ort: vec2f, weite: f32, kante: f32, frei: vec2f }
struct Ringlage { ringe: array<Ring, 8>, zahl: u32, zellen: i32, waldmitte: vec2f }

@group(1) @binding(19) var ring_hoehen: texture_2d_array<f32>;
// Zwei Bodenarten in einem Byte, dann der Anteil der zweiten. Im groebsten Ring,
// dem ganzen Blatt, folgen Pflanzendecke und Feuchte, in den feineren die Tiefe
// von Bach oder Lagune in zwei Bytes.
@group(1) @binding(20) var ring_boden: texture_2d_array<f32>;
@group(1) @binding(21) var<uniform> ringlage: Ringlage;
// Dicke des losen Bodens, 1 sind `LOSES` m. Auf blankem Fels genau 0.
@group(1) @binding(38) var ring_loses: texture_2d_array<f32>;
const LOSES = 4.0;

// Wahr, wenn die Szene ein Blatt mit Ringen hat statt der alten Bucht.
fn hat_blatt() -> bool { return ringlage.zahl > 0u; }

fn ring_zelle(r: Ring, c: vec2i) -> vec2i {
    let n = ringlage.zellen;
    // Am Rand des Blatts gilt der letzte Wert weiter.
    let erste = vec2i(round((r.ecke - r.null_ort) / r.weite));
    let k = clamp(c, erste, erste + n - 1);
    return ((k % n) + n) % n;
}

// Anteil dieses Rings am Ort, zum Rand hin 0.
fn ring_anteil(i: u32, xz: vec2f) -> f32 {
    let r = ringlage.ringe[i];
    if r.kante <= 0.0 { return 0.0; }
    let d = min(xz - r.ecke, r.ecke + r.kante - xz);
    return smoothstep(r.weite * 2.0, r.kante * 0.08, min(d.x, d.y));
}

fn ring_lesen(i: u32, xz: vec2f) -> f32 {
    let r = ringlage.ringe[i];
    let q = (xz - r.null_ort) / r.weite - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    let a = textureLoad(ring_hoehen, ring_zelle(r, c), i, 0).x;
    let b = textureLoad(ring_hoehen, ring_zelle(r, c + vec2i(1, 0)), i, 0).x;
    let d = textureLoad(ring_hoehen, ring_zelle(r, c + vec2i(0, 1)), i, 0).x;
    let e = textureLoad(ring_hoehen, ring_zelle(r, c + vec2i(1, 1)), i, 0).x;
    return mix(mix(a, b, f.x), mix(d, e, f.x), f.y);
}

// Wie `UFERHOCH` in ringe.rs.
const UFERHOCH = 0.5;
fn wasserlage_lesen(z: vec2f) -> f32 { return (z.x * 256.0 + z.y) * 255.0 / 4096.0 - UFERHOCH; }

// Wassertiefe von Bach oder Lagune in m. Am Ufer unter 0: So hoch liegt der Boden ueber
// dem Wasser, weitab -UFERHOCH. In der Ferne, wo nur noch das ganze Blatt gilt, fehlt
// das Wasser.
fn land_wasserlage(xz: vec2f) -> f32 {
    if im_bach(xz) { return textureSampleLevel(feld_bachschaum, feld_filter, bach_uv(xz), 0.0).z; }
    return kartenlage_bei(xz, bach_zufluss());
}
// Dasselbe ohne das gerechnete Bachstueck. Wo es einmal war und jemand das Wasser gestaut hat,
// gilt der verlassene Spiegel, sonst verschwaende ein Teich, sobald man weggeht.
fn kartenlage(xz: vec2f) -> f32 { return kartenlage_bei(xz, 1.0); }
// Bei `zufluss`-mal so viel Wasser wie gewoehnlich
fn kartenlage_bei(xz: vec2f, zufluss: f32) -> f32 {
    let lage = hochwasserlage(xz, zufluss);
    let stueck = bachlage();
    let weg = abs(xz - stueck.xy - 0.5 * stueck.z);
    // Weiter weg ueberschreibt ein neuer Umzug, was hier steht.
    if stueck.w < 0.5 || lage < -0.45 || max(weg.x, weg.y) > 48.0 { return lage; }
    let q = xz / WASSER_ZELLE - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    let land = land_hoehe(xz);
    var s = vec3f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let platz = (c + o) & vec2i(1023);
        let w = textureLoad(feld_bachgemerkt, platz, 0);
        let mit = textureLoad(feld_bachgemerkt_bett, platz, 0).xy;
        let bett = mit.x;
        // Der Film oben auf einem Block ist kein Spiegel.
        if w.w != bachgebiet(c + o) || w.x < 0.004 || bett > land + 0.15 { continue; }
        let g = 1e-4 + select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        s += g * vec3f(w.x + bett, 1.0, mit.y);
    }
    if s.y == 0.0 { return lage; }
    // Zwischen Bloecken steht das Wasser ohnehin ein paar Zentimeter anders als auf der Karte.
    var mehr = s.x / s.y - land - lage;
    // Seither ist der Bach gestiegen oder gefallen, der Teich mit ihm.
    let damals = s.z / s.y;
    if abs(damals - zufluss) > 0.02 * zufluss { mehr = s.x / s.y - land - hochwasserlage(xz, damals); }
    return lage + mehr * smoothstep(0.05, 0.12, mehr);
}
// Lage zum Wasser laut Karte, ohne dass jemand gestaut hat. Steigt der Bach, tritt er ueber
// das Bett hinaus, je hoeher, desto weiter. Hinter der Boeschung faellt das Land oft wieder,
// dort steht trotzdem nichts, solange der Bach nicht so weit reicht.
fn hochwasserlage(xz: vec2f, zufluss: f32) -> f32 {
    let ring = ringlage_wasser(xz);
    let lage = ring.x;
    if ring.y <= 0.0 { return lage; }
    let s = bachstelle(xz);
    let hoch = bach_stand(s, zufluss);
    if hoch <= 0.0 { return max(lage + hoch, -UFERHOCH); }
    // Weiter reicht das Suchgitter der Stroemung nicht ueberall.
    let weg = s.abstand - s.breite - 8.0 * min(hoch, 1.0);
    var voll = s.spiegel + hoch - land_hoehe(xz);
    // Wie `neben_wasser` in gelaende::karte
    if weg > 0.0 { voll = min(voll, 0.25 - 0.35 * weg); }
    // Eine Lagune steigt als Ganzes, auch weit neben dem Bach.
    let flaeche = lage + hoch * smoothstep(-0.45, -0.20, lage);
    return max(flaeche, mix(-UFERHOCH, voll, ring.y));
}
// x Lage zum Wasser, y Anteil der Ringe, die Wasser kennen
fn ringlage_wasser(xz: vec2f) -> vec2f {
    var summe = 0.0;
    var rest = 1.0;
    for (var i = 0u; i + 1u < ringlage.zahl; i++) {
        let t = ring_anteil(i, xz) * rest;
        if t <= 0.0 { continue; }
        let r = ringlage.ringe[i];
        let q = (xz - r.null_ort) / r.weite - 0.5;
        let c = vec2i(floor(q));
        let f = q - floor(q);
        for (var k = 0; k < 4; k++) {
            let o = vec2i(k & 1, k >> 1);
            let z = textureLoad(ring_boden, ring_zelle(r, c + o), i, 0).zw;
            let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
            summe += t * w * wasserlage_lesen(z);
        }
        rest -= t;
        if rest < 1e-4 { break; }
    }
    let fehlt = max(rest, 0.0);
    return vec2f(summe - fehlt * UFERHOCH, 1.0 - fehlt);
}
// Hoehe des naechsten Bachspiegels in m, auch mitten unter einem Block. Weitab -1000.
fn bachspiegel(xz: vec2f) -> f32 {
    if !im_bach(xz) {
        let lage = land_wasserlage(xz);
        return select(-1000.0, land_hoehe(xz) + lage, lage > -0.95 * UFERHOCH);
    }
    let n = vec2i(textureDimensions(feld_bachschaum));
    let q = bach_uv(xz) * vec2f(n) - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    var s = vec2f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1);
        let h = textureLoad(feld_bachschaum, clamp(c + o, vec2i(0), n - 1), 0).w;
        if h < -900.0 { continue; }
        let w = 1e-4 + select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        s += w * vec2f(h, 1.0);
    }
    if s.y == 0.0 { return -1000.0; }
    return s.x / s.y;
}
fn land_wasser(xz: vec2f) -> f32 { return max(land_wasserlage(xz), 0.0); }

// Bodenarten, die lose an Steinen haften, als Bits ihrer Nummer in gelaende::boden.
const SANDIG = 0x003u;
const ERDIG = 0x138u;

const DUNKELSANDIG = 0x002u;

// Anteil von Sand und von Erde am Boden, dazu der dunkle Sand darunter, je 0 bis 1. Der Rest ist Kies,
// Blockwerk und Fels.
fn land_lose(xz: vec2f) -> vec3f {
    var summe = vec3f(0.0);
    var rest = 1.0;
    for (var i = 0u; i < ringlage.zahl; i++) {
        let t = select(ring_anteil(i, xz) * rest, rest, i + 1u == ringlage.zahl);
        if t <= 0.0 { continue; }
        let r = ringlage.ringe[i];
        let q = (xz - r.null_ort) / r.weite - 0.5;
        let c = vec2i(floor(q));
        let f = q - floor(q);
        for (var k = 0; k < 4; k++) {
            let o = vec2i(k & 1, k >> 1);
            let z = textureLoad(ring_boden, ring_zelle(r, c + o), i, 0).xy;
            let arten = u32(z.x * 255.0 + 0.5);
            let bits = vec2u(1u << (arten & 15u), 1u << (arten >> 4u));
            let sand = vec2f((bits & vec2u(SANDIG)) != vec2u(0u));
            let erde = vec2f((bits & vec2u(ERDIG)) != vec2u(0u));
            let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
            let dunkel = vec2f((bits & vec2u(DUNKELSANDIG)) != vec2u(0u));
            summe += t * w * vec3f(mix(sand.x, sand.y, z.y), mix(erde.x, erde.y, z.y), mix(dunkel.x, dunkel.y, z.y));
        }
        rest -= t;
        if rest < 1e-4 { break; }
    }
    return summe;
}

// Hoehe aus dem feinsten Ring, der hier gilt. Raender gehen weich ueber.
fn land_hoehe(xz: vec2f) -> f32 {
    var summe = 0.0;
    var rest = 1.0;
    let letzter = ringlage.zahl - 1u;
    for (var i = 0u; i < letzter; i++) {
        let t = ring_anteil(i, xz) * rest;
        if t > 0.0 {
            summe += t * ring_lesen(i, xz);
            rest -= t;
            if rest < 1e-4 { return summe; }
        }
    }
    return summe + rest * ring_lesen(letzter, xz);
}

// Loses in einem Ring. Grenzt eine Zelle an blanken Fels, liegt dort nichts.
fn loses_lesen(i: u32, xz: vec2f) -> f32 {
    let r = ringlage.ringe[i];
    let q = (xz - r.null_ort) / r.weite - 0.5;
    let c = vec2i(floor(q));
    let f = q - floor(q);
    let a = textureLoad(ring_loses, ring_zelle(r, c), i, 0).x;
    let b = textureLoad(ring_loses, ring_zelle(r, c + vec2i(1, 0)), i, 0).x;
    let d = textureLoad(ring_loses, ring_zelle(r, c + vec2i(0, 1)), i, 0).x;
    let e = textureLoad(ring_loses, ring_zelle(r, c + vec2i(1, 1)), i, 0).x;
    if min(min(a, b), min(d, e)) <= 0.0 { return 0.0; }
    return LOSES * mix(mix(a, b, f.x), mix(d, e, f.x), f.y);
}
// Fester Grund ausserhalb des Bereichs in m: `land_hoehe` ohne das Lose darueber, aus
// denselben Ringen mit denselben Anteilen.
fn land_fest(xz: vec2f) -> f32 {
    var summe = 0.0;
    var rest = 1.0;
    let letzter = ringlage.zahl - 1u;
    for (var i = 0u; i < letzter; i++) {
        let t = ring_anteil(i, xz) * rest;
        if t > 0.0 {
            summe += t * loses_lesen(i, xz);
            rest -= t;
            if rest < 1e-4 { return land_hoehe(xz) - summe; }
        }
    }
    return land_hoehe(xz) - summe - rest * loses_lesen(letzter, xz);
}
