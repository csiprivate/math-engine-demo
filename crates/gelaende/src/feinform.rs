//! Feinform des Bodens unter der Rasterweite der Karte: Rinnen, Absätze,
//! Blöcke und Körnung, dazu die Wahl der Bodenart an Rändern.
//!
//! Dieselbe Rechnung wie in `feinform.wgsl`, Zeile für Zeile. Die Prüfung
//! `tests/feinform` führt den Shader auf dem Prozessor aus und vergleicht.
//! Wer hier etwas ändert, ändert es dort ebenso. Nur den Abstand zum nächsten Block kennt
//! der Shader nicht.

use glam::{DVec2, IVec2, UVec2, Vec2, Vec4, ivec2, vec2};

/// Zum Einbinden in Shader. Belegt keine Bindungen, alle Namen beginnen mit
/// `fein` oder `Fein`.
pub const FEINFORM_WGSL: &str = include_str!("feinform.wgsl");

/// Kante einer Zelle in m, aus der alle Gitter der Feinform bestehen.
pub const EINHEIT: f64 = 0.25;

/// So viele Bodenarten unterscheidet [`bodenwahl`]. Der Shader zählt ihre
/// Anteile in einem Feld auf dem Stapel, dessen Grösse WGSL fest verlangt.
pub const ARTEN: usize = 16;

const TAU: f32 = std::f32::consts::TAU;
const A: f32 = std::f32::consts::FRAC_1_SQRT_2;
const B: f32 = 0.923_879_5;
const C: f32 = 0.382_683_43;
const RICHTUNG: [Vec2; 16] = [
    vec2(1.0, 0.0),
    vec2(B, C),
    vec2(A, A),
    vec2(C, B),
    vec2(0.0, 1.0),
    vec2(-C, B),
    vec2(-A, A),
    vec2(-B, C),
    vec2(-1.0, 0.0),
    vec2(-B, -C),
    vec2(-A, -A),
    vec2(-C, -B),
    vec2(0.0, -1.0),
    vec2(C, -B),
    vec2(A, -A),
    vec2(B, -C),
];

/// Zerlegt einen Ort in ganze Zellen zu [`EINHEIT`] und den Rest von 0 bis 1.
#[must_use]
pub fn zerlegen(p: DVec2) -> (IVec2, Vec2) {
    let q = p / EINHEIT;
    let g = q.floor();
    (g.as_ivec2(), (q - g).as_vec2())
}

#[derive(Clone, Copy)]
struct Platz {
    masche: IVec2,
    lage: Vec2,
}

struct Rinne {
    hoehe: f32,
    gefaelle: Vec2,
}

fn streuen(x: i32, y: i32, saat: u32) -> u32 {
    let mut h = saat ^ x.cast_unsigned().wrapping_mul(0x8da6_b343);
    h ^= y.cast_unsigned().wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

fn teil(h: u32, ab: u32) -> f32 {
    ((h >> ab) & 255) as f32 / 255.0
}

fn weich(von: f32, bis: f32, x: f32) -> f32 {
    let t = ((x - von) / (bis - von)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn gedreht(zelle: IVec2, rest: Vec2, weite: i32) -> Platz {
    let p = 5 * weite;
    let nx = 4 * zelle.x - 3 * zelle.y;
    let ny = 3 * zelle.x + 4 * zelle.y;
    let (kx, ky) = (nx.div_euclid(p), ny.div_euclid(p));
    let tx = ((nx - kx * p) as f32 + (4.0 * rest.x - 3.0 * rest.y)) / p as f32;
    let ty = ((ny - ky * p) as f32 + (3.0 * rest.x + 4.0 * rest.y)) / p as f32;
    let (fx, fy) = (tx.floor(), ty.floor());
    Platz {
        masche: ivec2(kx + fx as i32, ky + fy as i32),
        lage: vec2(tx - fx, ty - fy),
    }
}

fn gerade(zelle: IVec2, rest: Vec2, weite: i32) -> Platz {
    let (kx, ky) = (zelle.x.div_euclid(weite), zelle.y.div_euclid(weite));
    Platz {
        masche: ivec2(kx, ky),
        lage: vec2(
            ((zelle.x - kx * weite) as f32 + rest.x) / weite as f32,
            ((zelle.y - ky * weite) as f32 + rest.y) / weite as f32,
        ),
    }
}

fn rauschen(p: Platz, saat: u32) -> f32 {
    let l = p.lage;
    let ecke = |dx: i32, dy: i32| {
        let r = RICHTUNG[(streuen(p.masche.x + dx, p.masche.y + dy, saat) >> 28) as usize];
        r.x * (l.x - dx as f32) + r.y * (l.y - dy as f32)
    };
    let u = l.x * l.x * l.x * (l.x * (l.x * 6.0 - 15.0) + 10.0);
    let v = l.y * l.y * l.y * (l.y * (l.y * 6.0 - 15.0) + 10.0);
    let oben = ecke(0, 0) * (1.0 - u) + ecke(1, 0) * u;
    let unten = ecke(0, 1) * (1.0 - u) + ecke(1, 1) * u;
    (oben * (1.0 - v) + unten * v) * std::f32::consts::SQRT_2
}

fn rinne(p: Platz, weite: i32, gedreht: bool, hang: Vec2, laenge: f32, saat: u32) -> Rinne {
    let steil = (hang.x * hang.x + hang.y * hang.y).sqrt().max(0.0001);
    let quer = vec2(-hang.y / steil, hang.x / steil);
    let q = if gedreht {
        vec2(0.8 * quer.x - 0.6 * quer.y, 0.6 * quer.x + 0.8 * quer.y)
    } else {
        quer
    };
    let masche = weite as f32 * EINHEIT as f32;
    let zahl = 1.0 / laenge;
    let (mut summe, mut c, mut s) = (0.0, 0.0, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let h = streuen(p.masche.x + i, p.masche.y + j, saat);
            let dx = p.lage.x - i as f32 - (0.25 + 0.5 * teil(h, 0));
            let dy = p.lage.y - j as f32 - (0.25 + 0.5 * teil(h, 8));
            let w = (1.0 - (dx * dx + dy * dy) / 1.5625).max(0.0);
            let g = w * w * w;
            let lauf = (dx * q.x + dy * q.y) * masche * zahl + teil(h, 16);
            let phase = TAU * (lauf - (lauf + 0.5).floor());
            summe += g;
            c += g * phase.cos();
            s += g * phase.sin();
        }
    }
    c /= f32::max(summe, 0.0001);
    s /= f32::max(summe, 0.0001);
    let wurzel = (0.5 * (1.0 + c) + 0.02).sqrt();
    let steigung = -0.25 * s / wurzel * zahl * TAU;
    Rinne {
        hoehe: wurzel - 1.0,
        gefaelle: quer * steigung,
    }
}

/// Ab dieser Höhe in m ist ein Buckel ein Block aus Stein und nicht mehr Boden.
const BLOCK_AB: f32 = 0.12;
/// Abstand, wo weit und breit kein Block steht.
pub(crate) const KEIN_BLOCK: f32 = 10.0;
/// So weit in Maschen reicht die Suche nach dem nächsten Block sicher: Der grösste in der
/// übernächsten Masche ist mindestens so weit weg. Bis dahin läuft der Abstand aus, sonst
/// bräche der Fels unter der Erde an der Grenze einer Masche gerade ab.
const SUCHWEITE: f32 = 0.35;

/// Höhe der Blöcke hier in m und der Abstand zum Umriss des nächsten, der Stein ist. Darin ist
/// er unter 0.
fn bloecke(p: Platz, weite: i32, menge: f32, saat: u32) -> [f32; 2] {
    let masche = weite as f32 * EINHEIT as f32;
    let mut hoch = 0.0_f32;
    let mut weg = KEIN_BLOCK;
    for j in -1..=1 {
        for i in -1..=1 {
            let h = streuen(p.masche.x + i, p.masche.y + j, saat);
            let g = streuen(p.masche.y + j, p.masche.x + i, saat ^ 0x5bd1_e995);
            let da = weich(teil(h, 0) * 0.95, teil(h, 0) * 0.95 + 0.2, menge);
            if da <= 0.0 {
                continue;
            }
            let r = RICHTUNG[(h >> 28) as usize];
            let dx = p.lage.x - i as f32 - (0.2 + 0.6 * teil(h, 8));
            let dy = p.lage.y - j as f32 - (0.2 + 0.6 * teil(h, 16));
            let z = teil(g, 0);
            let gross = 0.16 + 0.40 * z * z;
            let x = (dx * r.x + dy * r.y) / gross;
            let y = (dy * r.x - dx * r.y) / (gross * (0.6 + 0.4 * teil(g, 8)));
            let form = x * x * x * x + y * y * y * y;
            let rand = 1.0 - form;
            let gipfel = gross * masche * (0.45 + 0.5 * teil(g, 4)) * da;
            let stein = weich(0.8 * BLOCK_AB, 1.2 * BLOCK_AB, gipfel);
            if stein > 0.0 {
                let neben = (form.sqrt().sqrt() - 1.0) * 0.8 * gross * masche;
                let bleibt = 1.0 - weich(0.6, 1.0, neben / (SUCHWEITE * masche));
                weg = weg.min(neben / bleibt.max(0.001) + (1.0 - stein));
            }
            if rand > 0.0 {
                let schief = 0.4 * (x * (teil(g, 16) - 0.5) + y * (teil(g, 24) - 0.5));
                let koerper = (rand * 2.2).min(1.0) * (1.0 + schief);
                // In dieser Reihenfolge, sonst weicht das letzte Bit vom Shader ab.
                hoch = hoch.max(koerper * gross * masche * (0.45 + 0.5 * teil(g, 4)) * da);
            }
        }
    }
    [hoch, weg]
}

fn absatz(hoch: f32, stufe: f32) -> f32 {
    let u = hoch / stufe;
    let t = u - u.floor();
    stufe * (weich(0.45, 1.0, t) - t + 0.22)
}

/// Höhe über der Rasterfläche in m.
///
/// `hang` ist das Gefälle der Rasterfläche in `x` und `z`, `hoch` ihre Höhe
/// in m. `mass` nennt Tiefe der Rinnen in m, Anteil der Absätze, Menge der
/// Blöcke und Höhe der Körnung in m, siehe [`crate::Bodenart::fein`].
#[must_use]
pub fn feinform(zelle: IVec2, rest: Vec2, hang: Vec2, hoch: f32, mass: Vec4, saat: u32) -> f32 {
    feinform_und_block(zelle, rest, hang, hoch, mass, saat)[0]
}

/// Dasselbe und der Abstand zum nächsten Block aus Stein in m, in ihm unter 0.
pub(crate) fn feinform_und_block(
    zelle: IVec2,
    rest: Vec2,
    hang: Vec2,
    hoch: f32,
    mass: Vec4,
    saat: u32,
) -> [f32; 2] {
    if mass.x + mass.y + mass.z + mass.w <= 0.0 {
        return [0.0, KEIN_BLOCK];
    }
    let steil = (hang.x * hang.x + hang.y * hang.y).sqrt();
    let gross = gedreht(zelle, rest, 21);
    let mittel = gerade(zelle, rest, 10);
    let klein = gedreht(zelle, rest, 5);
    let welle = rauschen(gross, saat ^ 0x11);
    let unruhe = rauschen(mittel, saat ^ 0x12);
    let mut h = 0.0;

    let rinnen = mass.x * weich(0.18, 0.75, steil) * (0.75 + 0.5 * welle);
    if rinnen > 0.0 {
        let a = rinne(gross, 21, true, hang, 3.1, saat ^ 0x21);
        let hang2 = hang + a.gefaelle * (0.8 * rinnen);
        let b = rinne(mittel, 10, false, hang2, 1.35, saat ^ 0x22);
        let hang3 = hang2 + b.gefaelle * (0.35 * rinnen);
        let c = rinne(klein, 5, true, hang3, 0.6, saat ^ 0x23);
        h += rinnen * (a.hoehe + 0.5 * b.hoehe + 0.24 * c.hoehe);
    }

    let baenke = mass.y
        * weich(0.45, 1.1, steil)
        * weich(2.4, 1.2, steil)
        * weich(-0.35, 0.25, welle + 0.4 * unruhe);
    if baenke > 0.0 {
        let lage = hoch + h + 0.9 * welle + 0.35 * unruhe;
        // Je steiler, desto schmaler werden Absätze. Unter einem halben Meter Breite
        // zeigte jedes Raster statt ihrer nur sich selbst.
        let kleine = 0.55 * weich(1.3, 0.7, steil);
        h += baenke * (absatz(lage, 2.7) + kleine * absatz(lage + 0.4, 0.85));
    }

    let menge = mass.z * (0.7 + 0.6 * welle);
    let mut weg = KEIN_BLOCK;
    if menge > 0.0 {
        for [hoch, neben] in [
            bloecke(gedreht(zelle, rest, 12), 12, menge * 0.8, saat ^ 0x31),
            bloecke(klein, 5, menge, saat ^ 0x32),
            bloecke(gerade(zelle, rest, 2), 2, menge * 1.2, saat ^ 0x33),
        ] {
            h += hoch;
            weg = weg.min(neben);
        }
    }

    if mass.w > 0.0 {
        let fein = rauschen(gerade(zelle, rest, 2), saat ^ 0x41);
        let feiner = rauschen(gedreht(zelle, rest, 1), saat ^ 0x42);
        h += mass.w * (unruhe + 0.55 * rauschen(klein, saat ^ 0x43) + 0.4 * fein + 0.25 * feiner);
    }
    [h, weg]
}

/// Um so viele Meter versetzt wird die Bodenart gelesen. Ränder zwischen zwei
/// Arten bekommen dadurch Zungen und Buchten.
#[must_use]
pub fn versatz(zelle: IVec2, rest: Vec2, saat: u32) -> Vec2 {
    let a = gedreht(zelle, rest, 9);
    let b = gerade(zelle, rest, 4);
    vec2(
        1.5 * rauschen(a, saat ^ 0x51) + 0.7 * rauschen(b, saat ^ 0x52),
        1.5 * rauschen(a, saat ^ 0x53) + 0.7 * rauschen(b, saat ^ 0x54),
    )
}

/// Wählt aus vier Zellen die zwei stärksten Bodenarten und den Anteil der
/// zweiten, höchstens 0,5.
///
/// `arten` trägt je Zelle die erste und zweite Art (unter 16), `mischung` den
/// Anteil der zweiten, `gewicht` das lineare Gewicht der Zelle, zusammen 1.
#[must_use]
pub fn bodenwahl(
    arten: [UVec2; 4],
    mischung: Vec4,
    gewicht: Vec4,
    zelle: IVec2,
    rest: Vec2,
    saat: u32,
) -> (u32, u32, f32) {
    let mut anteil = [0.0_f32; ARTEN];
    for i in 0..4 {
        anteil[(arten[i].x & 15) as usize] += gewicht[i] * (1.0 - mischung[i]);
        anteil[(arten[i].y & 15) as usize] += gewicht[i] * mischung[i];
    }
    let a = gedreht(zelle, rest, 6);
    let b = gerade(zelle, rest, 2);
    let (mut erste, mut zweite, mut stark, mut schwach) = (0, 0, -1.0, -1.0);
    for (i, t) in (0_u32..).zip(anteil) {
        if t <= 0.0 {
            continue;
        }
        let w = t + t.min(0.5)
            * (0.8 * rauschen(a, saat ^ (0x61 + i)) + 0.5 * rauschen(b, saat ^ (0x81 + i)));
        if w > stark {
            (zweite, schwach) = (erste, stark);
            (erste, stark) = (i, w);
        } else if w > schwach {
            (zweite, schwach) = (i, w);
        }
    }
    if schwach < 0.0 {
        return (erste, erste, 0.0);
    }
    // Loser Sand und Kies (Arten 0 bis 2) laufen breit aus, alles andere wechselt knapp.
    let breit = if erste < 3 || zweite < 3 { 0.5 } else { 0.16 };
    (erste, zweite, 0.5 * weich(breit, 0.0, stark - schwach))
}
