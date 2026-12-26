//! Rohform aus runden Kuppen, Talböden und Hochflächen mit mildem Abtrag.

use crate::gitter::{Gitter, zeilenweise};
use crate::klima::{self, Klimaquelle};
use crate::kueste::Uferlinie;
use crate::rezept::{Huegelland, Kuppe, Rezept};
use crate::zufall::{lagen, weich};
use glam::{DVec2, Vec2, Vec3Swizzles, vec2};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

fn gedreht(v: Vec2, w: f32) -> Vec2 {
    let (s, c) = w.sin_cos();
    vec2(c * v.x + s * v.y, c * v.y - s * v.x)
}

/// Höhe einer Kuppe am verbogenen Ort `q`.
fn kuppenhoehe(k: &Kuppe, q: Vec2) -> f32 {
    let mut r = gedreht(q - k.ort, k.drehung) / k.halb;
    let mut hoehe = k.hoehe;
    if k.ruecken > 0.0 {
        // Ein leicht gebogener Rücken, zum einen Ende hin tiefer, mit Sattel.
        let t = (r.x / k.ruecken).clamp(-1.0, 1.0);
        r.x -= t * k.ruecken;
        r.y -= 0.35 * (t * t - 0.4) * k.ruecken;
        hoehe *= 1.0 - 0.13 * (t + 1.0) - k.sattel * (-((t - 0.1) / 0.33).powi(2)).exp();
    }
    let e = r.length_squared();
    // Oben rund, unten hohl und weit auslaufend.
    let mut h = hoehe * (0.91 * (-e).exp() + 0.09 / (1.0 + 1.2 * e));
    let tiefe = k.rutschung.length();
    if tiefe > 0.0 {
        // Abriss in halber Höhe, darunter eine Mulde, am Fuss ein Wulst.
        let v = (q - k.ort) / (0.5 * (k.halb.x + k.halb.y));
        let w = k.rutschung / tiefe;
        let (s, quer) = (v.dot(w), v.dot(w.perp()));
        let breit = (-(quer / 0.52).powi(4)).exp();
        let bogen = s + 0.35 * quer * quer;
        let mulde = weich(0.26, 0.40, bogen) * weich(1.15, 0.55, bogen);
        let wulst = (-((bogen - 1.28) / 0.24).powi(2)).exp();
        h += k.hoehe * tiefe * breit * (0.30 * wulst - mulde);
    }
    h.max(0.0)
}

/// Küste an einem Ort: Anteile von Strand, Klippe und Halde.
struct Kueste {
    strand: f32,
    klippe: f32,
    halde: f32,
}

/// Höhe aus Küstenebene und Kuppen, noch ohne Wasserlauf.
fn rohhoehe(r: &Rezept, v: &Huegelland, p: DVec2, d: f32, kueste: &Kueste) -> f32 {
    if d <= 0.0 {
        return 0.0;
    }
    let Kueste {
        strand,
        klippe,
        halde,
    } = *kueste;
    let s = r.saat;
    // Die Kante wechselt entlang der Küste, sonst stünde rundum dieselbe Mauer.
    let wechsel = weich(-0.45, 0.45, lagen(p, 420.0, 3, s ^ 0xb1));
    let kante = v.klippen.x + (v.klippen.y - v.klippen.x) * wechsel;
    let platte = 1.6 + 5.0 * weich(-0.3, 0.5, lagen(p, 260.0, 2, s ^ 0xb2));
    let rand = |hoch: f32, weit: f32| hoch * (1.0 - (-d / weit).exp());
    let rand = strand * rand(2.6, 28.0)
        + (1.0 - strand - klippe - halde).max(0.0) * rand(platte, 26.0)
        + klippe * rand(kante, 13.0)
        + halde * rand(0.4 * kante + 6.0, 24.0);
    let ebene = rand + 0.016 * d + 1.6 * lagen(p, 260.0, 3, s ^ 5) * weich(40.0, 160.0, d);

    // Verbogene Achsen, sonst wären es Kegel.
    let krumm =
        |weite: f64, nr: u64| vec2(lagen(p, weite, 3, s ^ nr), lagen(p, weite, 3, s ^ (nr + 1)));
    let q = p.as_vec2() + krumm(620.0, 11) * 120.0 + krumm(210.0, 13) * 34.0;
    let berge = v
        .kuppen
        .iter()
        .map(|k| kuppenhoehe(k, q).powf(2.2))
        .sum::<f32>()
        .powf(1.0 / 2.2);
    let hinten = weich(
        0.0,
        1.0,
        d / (strand * v.ebene + (1.0 - strand) * (130.0 - 90.0 * klippe)),
    );
    // Unruhe wächst mit der Höhe, daran setzen Bäche und Sporne an.
    let unruhe = lagen(p, 340.0, 5, s ^ 15) * 0.62 * weich(6.0, 60.0, berge);
    let mut h = ebene + (berge - 9.0).max(0.0) * (1.0 + unruhe) * hinten;

    for f in &v.flaechen {
        let lage = gedreht(q - f.ort, f.drehung) / f.halb;
        let innen = weich(1.25, 0.72, lage.length());
        let oben = f.hoehe + 5.0 * lagen(p, 300.0, 3, s ^ 21) + 0.03 * (h - f.hoehe);
        h += (oben - h) * innen * hinten;
    }
    for t in &v.taeler {
        let (mut nah, mut weg, mut lauf, mut breit) = (f32::MAX, 0.0, 0.0, 0.0);
        for paar in t.punkte.windows(2) {
            let (a, b) = (paar[0].xz(), paar[1].xz());
            let ab = b - a;
            let u = ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let e = (a + ab * u).distance(q);
            if e < nah {
                (nah, weg) = (e, lauf + u * ab.length());
                breit = paar[0].y + u * (paar[1].y - paar[0].y);
            }
            lauf += ab.length();
        }
        // Flacher Boden, die Seiten werden allmählich steiler.
        let rand = 1.0 + 0.55 * lagen(p, 430.0, 3, s ^ 51);
        let e = (nah - breit).max(0.0) * rand.max(0.3);
        let sohle = 2.5 + t.gefaelle * weg + 0.02 * nah.min(breit);
        let decke = sohle + e * e / (e + 260.0) * 0.62;
        let ende = weich(0.0, 260.0, lauf - weg);
        let k = 14.0;
        let unten = -k * ((-h / k).exp() + (-decke / k).exp()).ln();
        h += (unten.max(1.5) - h) * ende.max(0.35 * f32::from(nah < breit));
    }
    h
}

/// Formt das Land auf dem ganzen Blatt, noch ohne Strand, Klippen und Bäche.
pub(crate) fn formen(
    r: &Rezept,
    v: &Huegelland,
    ufer: &Uferlinie,
    k: &dyn Klimaquelle,
) -> Gitter<f32> {
    let raster = r.blatt.raster();
    let grob = raster.groeber(4);
    let land = Gitter::aus(grob, |i, j| ufer.karte.naechster(grob.ort(i, j))[1]);
    let art = |a: &Gitter<f32>| {
        let mut a = a.umgerastert(grob);
        a.glaetten(40.0);
        a
    };
    let [fels, klippe, halde] = [&ufer.art.fels, &ufer.art.klippe, &ufer.art.halde].map(art);
    let mut h = Gitter::aus(grob, |i, j| {
        let [f, k, b] = [&fels, &klippe, &halde].map(|a| a.bei(i, j).clamp(0.0, 1.0));
        let kueste = Kueste {
            strand: (1.0 - f - k).clamp(0.0, 1.0),
            klippe: k,
            halde: b,
        };
        rohhoehe(r, v, grob.ort(i, j), land.bei(i, j), &kueste)
    });
    let mut ruhig = h.clone();
    ruhig.glaetten(60.0);
    let regen = klima::wetter(&ruhig, raster.groeber(16), &r.klima, k)
        .regen
        .umgerastert(grob);
    abtragen(&mut h, &land, &regen, 26);
    Gitter::aus(raster, |i, j| {
        let p = raster.ort(i, j);
        let hoch = h.kubisch(p) as f32;
        let d = ufer.karte.bei(i, j)[1];
        if d <= 0.0 {
            return hoch;
        }
        // Buckel und Mulden, die das grobe Raster nicht kennt.
        let hang = h.gefaelle_bei(p).length();
        let mass = (0.5 + 3.2 * weich(0.08, 0.5, hang)) * weich(20.0, 90.0, d);
        hoch + mass * lagen(p, 52.0, 4, r.saat ^ 0xb3)
    })
}

/// Einzugsgebiet in m² bei 1500 mm Regen, ab dem Wasser eine Rinne gräbt.
const BACH_AB: f32 = 9000.0;

/// Wasser gräbt, Boden kriecht. Beides zusammen macht verzweigte Täler mit rundem
/// Rücken und hohlem Fuss. `h` auf dem Land in m, alles unter 0 bleibt See.
fn abtragen(h: &mut Gitter<f32>, land: &Gitter<f32>, regen: &Gitter<f32>, schritte: usize) {
    let n = h.raster.n;
    let weite = h.raster.weite as f32;
    let nachbarn: [(isize, f32); 8] = [
        (1, 1.0),
        (-1, 1.0),
        (n as isize, 1.0),
        (-(n as isize), 1.0),
        (n as isize + 1, std::f32::consts::SQRT_2),
        (n as isize - 1, std::f32::consts::SQRT_2),
        (1 - n as isize, std::f32::consts::SQRT_2),
        (-1 - n as isize, std::f32::consts::SQRT_2),
    ];
    let ganz = |x: f32| (x * 1024.0) as i64;
    let v_kraft = 0.0115;
    // Hier kriecht der Boden. Am Rand des Blatts bleibt er, wie er ist.
    let innen: Vec<usize> = (n..n * (n - 1))
        .filter(|z| (1..n - 1).contains(&(z % n)) && land.werte[*z] > 0.0)
        .collect();
    let mut anteile = vec![[0.0_f32; 8]; n * n];
    let mut neu = vec![0.0_f32; innen.len()];
    for _ in 0..schritte {
        // Senken fluten, dabei entsteht die Reihenfolge vom Meer aufwärts.
        let mut offen = BinaryHeap::new();
        let mut ziel = vec![usize::MAX; n * n];
        let mut folge = Vec::new();
        for (z, ziel) in ziel.iter_mut().enumerate() {
            if land.werte[z] <= 0.0 {
                *ziel = z;
                let ufer = nachbarn.iter().any(|(d, _)| {
                    let m = z.wrapping_add_signed(*d);
                    m < n * n && land.werte[m] > 0.0
                });
                if ufer {
                    offen.push((Reverse(0_i64), z));
                }
            }
        }
        let mut flut = h.werte.clone();
        while let Some((Reverse(_), z)) = offen.pop() {
            // Jede Zelle liegt höher als die vor ihr, die Folge ist also sortiert.
            if land.werte[z] > 0.0 {
                folge.push(z);
            }
            for (d, _) in nachbarn {
                let m = z.wrapping_add_signed(d);
                if m >= n * n || ziel[m] != usize::MAX {
                    continue;
                }
                ziel[m] = z;
                flut[m] = flut[m].max(flut[z] + 0.002);
                offen.push((Reverse(ganz(flut[m])), m));
            }
        }
        // Das Wasser verteilt sich auf alle tieferen Nachbarn, je steiler, desto mehr.
        // Mit nur einem Ziel je Zelle grübe es Rillen entlang des Rasters.
        zeilenweise(&mut anteile, n, |j, zeile| {
            for (i, a) in zeile.iter_mut().enumerate() {
                let z = j * n + i;
                if land.werte[z] > 0.0 {
                    *a = nachbarn.map(|(d, l)| {
                        let tiefer = flut[z] - flut[z.wrapping_add_signed(d)];
                        if tiefer > 0.0 {
                            (tiefer / l).powf(1.4)
                        } else {
                            0.0
                        }
                    });
                }
            }
        });
        let mut menge: Vec<f32> = regen
            .werte
            .iter()
            .map(|r| r / 1500.0 * weite * weite)
            .collect();
        for &z in folge.iter().rev() {
            let summe = anteile[z].iter().fold(0.0, |s, a| s + a);
            if summe <= 0.0 {
                // Auf ebener Flut führt nur der Weg der Flutung hinaus.
                menge[ziel[z]] += menge[z];
                continue;
            }
            let hier = menge[z];
            for (a, (d, _)) in anteile[z].iter_mut().zip(nachbarn) {
                *a /= summe;
                menge[z.wrapping_add_signed(d)] += hier * *a;
            }
        }
        for &z in &folge {
            // Erst ab einem Einzugsgebiet gräbt es, darüber bleibt der Hang glatt.
            let kraft = if menge[z] > BACH_AB {
                v_kraft * (menge[z] - BACH_AB).powf(0.52)
            } else {
                0.0
            };
            let (mut oben, mut unten) = (h.werte[z], 1.0);
            for (a, (d, l)) in anteile[z].iter().zip(nachbarn) {
                let y = h.werte[z.wrapping_add_signed(d)].max(0.0);
                if *a > 0.0 && y < h.werte[z] {
                    let f = kraft * a / (weite * l);
                    oben += f * y;
                    unten += f;
                }
            }
            let neu = oben / unten;
            // Schwemmland füllt Senken.
            h.werte[z] = if flut[z] > h.werte[z] + 0.01 {
                flut[z].min(h.werte[z] + 0.4)
            } else {
                neu
            };
        }
        // Kriechen, an steilen Hängen schneller.
        for _ in 0..2 {
            // Auf einem Faden, weil jeder Durchgang kürzer ist als der Start der anderen.
            let alt = &h.werte;
            for (w, &z) in neu.iter_mut().zip(&innen) {
                let mut fluss = 0.0;
                for d in [1, -1, n as isize, -(n as isize)] {
                    let m = z.wrapping_add_signed(d);
                    if land.werte[m] > 0.0 {
                        let g = alt[m] - alt[z];
                        let s = (g / weite / 0.70).abs().min(0.95);
                        // Über 2,2 schwingt der Schritt an steilen Hängen auf und
                        // hinterlässt Streifen entlang der Höhenlinien.
                        fluss += g * (1.0 / (1.0 - s * s)).min(2.2);
                    }
                }
                *w = alt[z] + 0.042 * fluss;
            }
            for (w, &z) in neu.iter().zip(&innen) {
                h.werte[z] = *w;
            }
        }
    }
}
