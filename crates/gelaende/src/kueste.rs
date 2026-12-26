//! Uferlinie, Uferkarte und Profile von Strand, Fels und Klippe.

use crate::Ufer;
use crate::gitter::{Gitter, Raster, zeilenweise};
use crate::rezept::{Kueste, Meeresfels, Naturkai, Umriss};
use crate::zufall::{lagen, rauschen, weich};
use glam::{DVec2, Vec2, Vec3};

/// Anteile der Küstenarten an einer Stelle, der Rest ist Strand.
#[derive(Clone, Debug)]
pub struct Kuestenart {
    pub fels: Gitter<f32>,
    pub klippe: Gitter<f32>,
    /// Teil von `fels`, der als Blockhalde liegt.
    pub halde: Gitter<f32>,
}

/// Kurve durch die Stützpunkte (Catmull-Rom), mit den Anteilen von Fels und
/// Klippe je Punkt.
fn kurve(umriss: &Umriss) -> Vec<(Vec2, Vec3)> {
    let p = &umriss.punkte;
    let n = p.len();
    let art = |k: Kueste| match k {
        Kueste::Strand => Vec3::ZERO,
        Kueste::Fels => Vec3::X,
        Kueste::Klippe => Vec3::Y,
        Kueste::Halde => Vec3::new(1.0, 0.0, 1.0),
    };
    let mut aus = Vec::with_capacity(n * 12);
    for i in 0..n {
        let q = [(i + n - 1) % n, i, (i + 1) % n, (i + 2) % n].map(|k| p[k].ort);
        let (a, b) = (art(p[i].art), art(p[(i + 1) % n].art));
        for s in 0..12_u8 {
            let t = f32::from(s) / 12.0;
            let ort = 0.5
                * (2.0 * q[1]
                    + (q[2] - q[0]) * t
                    + (2.0 * q[0] - 5.0 * q[1] + 4.0 * q[2] - q[3]) * t * t
                    + (3.0 * q[1] - q[0] - 3.0 * q[2] + q[3]) * t * t * t);
            aus.push((ort, a.lerp(b, t)));
        }
    }
    aus
}

/// Nächste Stelle auf der Strecke von `a` nach `b` als Anteil.
fn fusspunkt(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0)
}

/// Kacheln zu 16 Zellen mit den Strecken, die für sie in Frage kommen.
fn naechste_strecke<T: Copy + Send + Sync + Default>(
    raster: Raster,
    linie: &[Vec2],
    f: impl Fn(Vec2, usize, f32, f32) -> T + Sync,
) -> Gitter<T> {
    const KACHEL: usize = 16;
    /// Kacheln darin, in denen noch einmal ausgesiebt wird.
    const KLEIN: usize = 4;
    let n = raster.n;
    let laengste = (0..linie.len())
        .map(|i| linie[i].distance(linie[(i + 1) % linie.len()]))
        .fold(0.0, f32::max);
    // Aus `aus` alle Strecken, die irgendwo in einer Kachel dieser Seite am nächsten
    // liegen können. Die Reihenfolge bleibt.
    let sieben = |mitte: Vec2, seite: usize, aus: &[usize], in_frage: &mut Vec<usize>| {
        let umkreis = seite as f32 * raster.weite as f32 * 0.5 * std::f32::consts::SQRT_2;
        let naechste = (aus.iter())
            .map(|i| linie[*i].distance_squared(mitte))
            .fold(f32::MAX, f32::min)
            .sqrt();
        let grenze = naechste + 2.0 * umkreis + laengste;
        in_frage.clear();
        in_frage.extend(
            (aus.iter().copied()).filter(|i| linie[*i].distance_squared(mitte) <= grenze * grenze),
        );
    };
    let alle: Vec<usize> = (0..linie.len()).collect();
    let mut werte = vec![T::default(); n * n];
    zeilenweise(&mut werte, n * KACHEL, |kj, block| {
        let (mut grobe, mut kandidaten) = (Vec::new(), Vec::new());
        for ki in 0..n / KACHEL {
            let mitte = (raster.ecke
                + (DVec2::new(ki as f64, kj as f64) + 0.5) * KACHEL as f64 * raster.weite)
                .as_vec2();
            sieben(mitte, KACHEL, &alle, &mut grobe);
            for teil in 0..(KACHEL / KLEIN).pow(2) {
                let (u, v) = (
                    teil % (KACHEL / KLEIN) * KLEIN,
                    teil / (KACHEL / KLEIN) * KLEIN,
                );
                let ecke = DVec2::new((ki * KACHEL + u) as f64, (kj * KACHEL + v) as f64);
                let mitte = raster.ecke + (ecke + 0.5 * KLEIN as f64) * raster.weite;
                sieben(mitte.as_vec2(), KLEIN, &grobe, &mut kandidaten);
                for zelle in 0..KLEIN * KLEIN {
                    let (i, j) = (ki * KACHEL + u + zelle % KLEIN, v + zelle / KLEIN);
                    let p = raster.ort(i, kj * KACHEL + j).as_vec2();
                    let (mut best, mut nr, mut anteil) = (f32::MAX, 0, 0.0);
                    for s in &kandidaten {
                        let (a, b) = (linie[*s], linie[(*s + 1) % linie.len()]);
                        let t = fusspunkt(p, a, b);
                        let d = p.distance_squared(a.lerp(b, t));
                        if d < best {
                            (best, nr, anteil) = (d, *s, t);
                        }
                    }
                    block[j * n + i] = f(p, nr, anteil, best.sqrt());
                }
            }
        }
    });
    Gitter { raster, werte }
}

/// Liegt `p` im geschlossenen Zug?
fn innen(p: Vec2, linie: &[Vec2]) -> bool {
    let mut drin = false;
    let mut b = linie[linie.len() - 1];
    for a in linie {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            drin = !drin;
        }
        b = *a;
    }
    drin
}

/// Abstand zu einem gedrehten Rechteck, innen positiv.
fn rechteck(p: Vec2, mitte: Vec2, laengs: Vec2, halb: Vec2) -> f32 {
    let q = p - mitte;
    let d = Vec2::new(q.dot(laengs).abs(), q.dot(laengs.perp()).abs()) - halb;
    -(d.max(Vec2::ZERO).length() + d.max_element().min(0.0))
}

/// Die Bank des Kais, ragt 25 m ins Land.
fn kaibank(p: Vec2, kai: &Naturkai) -> f32 {
    let see = kai.see.normalize();
    let tiefe = kai.breite + 25.0;
    rechteck(
        p,
        kai.ort - see * tiefe * 0.5,
        see.perp(),
        Vec2::new(kai.laenge, tiefe) * 0.5,
    )
}

/// Fertige Uferlinie mit allem, was sich daraus ergibt.
pub struct Uferlinie {
    /// Geschlossener Zug, das Land liegt rechts.
    pub linie: Vec<Vec2>,
    /// Gestreckter Umfang in m.
    pub umfang: f32,
    /// Strecke und Abstand je Zelle.
    pub karte: Gitter<[f32; 2]>,
    pub art: Kuestenart,
}

impl Uferlinie {
    pub fn neu(umriss: &Umriss, kai: Option<&Naturkai>, raster: Raster, saat: u64) -> Self {
        let kurve = kurve(umriss);
        let (orte, arten): (Vec<_>, Vec<_>) = kurve.into_iter().unzip();
        let grob = raster.groeber(4);
        let roh = naechste_strecke(grob, &orte, |p, nr, t, d| {
            let d = if innen(p, &orte) { d } else { -d };
            let a = arten[nr].lerp(arten[(nr + 1) % arten.len()], t);
            [d, a.x, a.y, a.z]
        });
        let teil = |nr: usize| Gitter {
            raster: grob,
            werte: roh.werte.iter().map(|w| w[nr]).collect(),
        };
        let abstand = teil(0);
        let (mut fels, mut klippe, mut halde) = (teil(1), teil(2), teil(3));
        fels.glaetten(16.0);
        klippe.glaetten(16.0);
        halde.glaetten(16.0);
        // Zacken in Fels und Klippe, ein ruhiger Bogen am Strand.
        let form = Gitter::aus(raster, |i, j| {
            let p = raster.ort(i, j);
            let mut d = abstand.kubisch(p) as f32;
            if d.abs() < 60.0 {
                let hart = (fels.linear(p) + klippe.linear(p)).min(1.0);
                let grobe = lagen(p, 55.0, 2, saat ^ 0x11) * 2.2;
                let feine = lagen(p, 16.0, 3, saat ^ 0x12);
                d += hart * umriss.rauheit * (grobe + 0.8 * feine);
                d += (1.0 - hart) * 1.5 * rauschen(p, 70.0, saat ^ 0x13);
            }
            if let Some(kai) = kai {
                let q = p.as_vec2();
                d = d.max(kaibank(q, kai));
                // Vor der Kante und seitlich davon bleibt das Wasser frei.
                let see = kai.see.normalize();
                let vor = (q - kai.ort).dot(see);
                let quer = (q - kai.ort).dot(see.perp()).abs();
                if vor > 0.0 && vor < kai.vorfeld * 1.6 && quer < kai.laenge {
                    d = d.min(-vor);
                }
            }
            d
        });
        let linie = hauptlinie(&form);
        let (weg, umfang) = strecken(&linie, umriss.wiederholung);
        let karte = naechste_strecke(raster, &linie, |p, nr, t, d| {
            let ende = if nr + 1 == linie.len() {
                umfang
            } else {
                weg[nr + 1]
            };
            let strecke = weg[nr] + (ende - weg[nr]) * t;
            [strecke, if innen_nah(p, &linie, nr, t) { d } else { -d }]
        });
        Self {
            linie,
            umfang,
            karte,
            art: Kuestenart {
                fels,
                klippe,
                halde,
            },
        }
    }
}

/// Seite der Uferlinie aus der Nachbarschaft des nächsten Punkts. An Ecken
/// entscheidet die Halbierende beider Strecken.
fn innen_nah(p: Vec2, linie: &[Vec2], nr: usize, t: f32) -> bool {
    let n = linie.len();
    let a = linie[nr];
    let b = linie[(nr + 1) % n];
    let mut richtung = (b - a).normalize_or_zero();
    if t <= 0.0 {
        richtung += (a - linie[(nr + n - 1) % n]).normalize_or_zero();
    } else if t >= 1.0 {
        richtung += (linie[(nr + 2) % n] - b).normalize_or_zero();
    }
    // Rechts vom Weg in einer Karte mit x nach rechts und z nach unten.
    richtung.perp_dot(p - a.lerp(b, t)) > 0.0
}

/// Längster geschlossener Zug, an dem das Feld das Vorzeichen wechselt.
fn hauptlinie(form: &Gitter<f32>) -> Vec<Vec2> {
    let n = form.raster.n;
    // Jede Kante zwischen zwei Zellmitten hat eine Nummer: 2k nach rechts, 2k+1
    // nach unten. Je Masche führen ein bis zwei Stücke von Kante zu Kante.
    let mut weiter = std::collections::BTreeMap::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let k = j * n + i;
            let ecken = [k, k + 1, k + n + 1, k + n];
            let land = ecken.map(|e| form.werte[e] > 0.0);
            if land.iter().all(|l| *l) || land.iter().all(|l| !l) {
                continue;
            }
            let kanten = [2 * k, 2 * (k + 1) + 1, 2 * (k + n), 2 * k + 1];
            // Rundgang um die Masche: Wo Land beginnt, tritt die Linie ein.
            for s in 0..4 {
                if !land[s] && land[(s + 1) % 4] {
                    // Eintritt ins Land über Kante s, das Land liegt rechts.
                    // Der Austritt ist die nächste Kante, an der es endet.
                    let mut e = (s + 1) % 4;
                    while land[(e + 1) % 4] {
                        e = (e + 1) % 4;
                    }
                    weiter.insert(kanten[e], kanten[s]);
                }
            }
        }
    }
    let punkt = |kante: usize| {
        let a = kante / 2;
        let b = if kante.is_multiple_of(2) {
            a + 1
        } else {
            a + n
        };
        let (fa, fb) = (form.werte[a], form.werte[b]);
        let t = f64::from(fa / (fa - fb));
        form.raster
            .ort_von(a)
            .lerp(form.raster.ort_von(b), t)
            .as_vec2()
    };
    let mut laengste = Vec::new();
    while let Some((&start, _)) = weiter.first_key_value() {
        let mut zug = Vec::new();
        let mut k = start;
        while let Some(m) = weiter.remove(&k) {
            zug.push(punkt(k));
            k = m;
        }
        if zug.len() > laengste.len() {
            laengste = zug;
        }
    }
    // Sehr kurze Stücke entstehen, wo die Linie eine Zellmitte streift.
    laengste.dedup_by(|a, b| a.distance_squared(*b) < 0.04);
    laengste
}

/// Weg bis zu jedem Punkt und der gestreckte Umfang. Gemessen wird an einer
/// geglätteten Linie, sonst zählte jede Treppe des Rasters mit.
fn strecken(linie: &[Vec2], wiederholung: f32) -> (Vec<f32>, f32) {
    let n = linie.len();
    let mut glatt = linie.to_vec();
    for _ in 0..8 {
        glatt = (0..n)
            .map(|i| glatt[i] * 0.5 + (glatt[(i + n - 1) % n] + glatt[(i + 1) % n]) * 0.25)
            .collect();
    }
    let mut weg = Vec::with_capacity(n);
    let mut summe = 0.0_f64;
    for i in 0..n {
        weg.push(summe);
        summe += f64::from(glatt[i].distance(glatt[(i + 1) % n]));
    }
    let runden = (summe / f64::from(wiederholung)).round().max(1.0);
    let umfang = runden * f64::from(wiederholung);
    let mass = umfang / summe;
    (
        weg.into_iter().map(|w| (w * mass) as f32).collect(),
        umfang as f32,
    )
}

/// Seegang vor der Küste, 0 bis 1: offene Strecke zum Rand des Blatts über
/// viele Richtungen, die Dünung gegen den Wind zählt am meisten.
pub fn seegang(land: &Gitter<f32>, wind: Vec2, ziel: Raster) -> Gitter<f32> {
    let gegen = -wind.normalize_or(Vec2::Y);
    let richtungen: Vec<_> = (0..32_u8)
        .map(|i| {
            let r = Vec2::from_angle((f32::from(i) + 0.5) / 32.0 * std::f32::consts::TAU);
            let c = r.dot(gegen).max(0.0);
            (r.as_dvec2(), 0.12 + c * c)
        })
        .collect();
    let alle: f32 = richtungen.iter().map(|r| r.1).sum();
    let weit = land.raster.weite * land.raster.n as f64 * 0.6;
    let mut kraft = Gitter::aus(ziel, |i, j| {
        let p = ziel.ort(i, j);
        if land.linear(p) > 20.0 {
            return 0.0;
        }
        let mut summe = 0.0;
        for (r, g) in &richtungen {
            let mut s = 40.0;
            while s < weit && land.linear(p + *r * s) < 0.0 {
                s += 30.0;
            }
            summe += g * weich(150.0, 1100.0, s as f32);
        }
        (summe / alle).sqrt()
    });
    kraft.glaetten(24.0);
    kraft
}

/// Meeresboden `s` Meter vor dem Ufer.
pub fn meeresboden(s: f32, fels: f32, klippe: f32, unruhe: f32) -> f32 {
    // Dasselbe Profil wie in der heutigen Bucht, mit einer Sandbank.
    let bank = 0.38 * (-((s - 17.0) / 4.5).powi(2)).exp();
    let sand = -2.1 * (1.0 - (-s / 26.0).exp()) - s * 0.012 + bank;
    let platte = -1.6 * (1.0 - (-s / 9.0).exp()) - 0.035 * s.min(140.0) - 0.004 * s;
    let wand = -5.0 * (1.0 - (-s / 7.0).exp()) - 0.03 * s.min(140.0) - 0.004 * s;
    let hart = (fels + klippe).min(1.0);
    let anteil = klippe / (fels + klippe).max(1e-3);
    let hang = -((s - 380.0).max(0.0) / 300.0).powf(1.5) * 16.0;
    let form = sand + (platte + (wand - platte) * anteil - sand) * hart;
    form + hang + unruhe * (hart * 0.9 + 0.12) * weich(2.0, 25.0, s) * (1.0 + s / 120.0)
}

/// Strand `d` Meter hinter dem Ufer: Spülsaum, Berme, Strandkrone mit einer Kante
/// bei `kante` und dahinter, je nach `senke` von 0 bis 1, einer flachen Mulde.
pub fn strandprofil(d: f32, krone: f32, kante: f32, senke: f32) -> f32 {
    let stufe = 0.45 * weich(12.0, 36.0, d) + 0.55 * weich(kante - 1.6, kante + 1.6, d);
    let mulde = 0.55 * senke * weich(kante + 2.0, kante + 8.0, d);
    1.75 * (1.0 - (-d / 19.0).exp()) + krone * stufe - mulde
}

/// Höchste Höhe `d` Meter hinter der Kante einer Felsküste. Bänke und Stufen
/// entstehen, weil sich der Abstand mit der Höhe leicht verschiebt.
pub fn felskante(d: f32, klippe: f32, halde: f32, stufe: f32) -> f32 {
    let flach = 0.5 + 0.16 * d + 0.012 * d * d;
    let steil = 0.8 + 2.6 * (d - 1.5).max(0.0);
    let hoch = flach + (steil - flach).max(0.0) * weich(0.35, 0.75, klippe);
    // Blöcke liegen im Böschungswinkel, unten ragen sie aus dem Wasser.
    let schuett = 0.9 + 0.62 * d;
    let hoch = hoch + (schuett - hoch) * halde;
    (hoch + stufe).max(0.3 + 0.1 * d.min(6.0))
}

/// Höhe eines Felsens im Meer, `None` ausserhalb seines Sockels.
pub fn meeresfels(p: DVec2, f: &Meeresfels, saat: u64) -> Option<f32> {
    let q = Vec2::from_angle(-f.drehung).rotate(p.as_vec2() - f.ort);
    // `lagen` bleibt unter 1, der Rand schwankt also um höchstens 0,75.
    if (q / f.halb).length() > 3.4 {
        return None;
    }
    let mittel = (f.halb.x * f.halb.y).sqrt();
    let rand = lagen(p, f64::from(mittel) * 1.4, 4, saat ^ 0x31) * 0.75;
    let r = (q / f.halb).length() + rand;
    if r > 2.6 {
        return None;
    }
    // Sockel unter Wasser, darüber fast senkrecht mit unruhiger Krone.
    let sockel = -4.5 + 4.6 * weich(2.6, 1.0, r);
    let krone = f.hoehe * (0.75 + 0.5 * lagen(p, f64::from(mittel) * 0.9, 3, saat ^ 0x32));
    let schulter = weich(1.08, 0.72, r) * (0.55 + 0.45 * weich(0.85, 0.2, r));
    Some(sockel + (krone + 0.2).max(0.0) * schulter + (f.hoehe.min(0.0)))
}

/// Höhe von Bank und Vorfeld eines Kais, wenn `p` dort liegt.
pub fn kaihoehe(p: Vec2, kai: &Naturkai, sonst: f32) -> f32 {
    let see = kai.see.normalize();
    let vor = (p - kai.ort).dot(see);
    let quer = (p - kai.ort).dot(see.perp()).abs();
    if vor <= 0.0 {
        let innen = kaibank(p, kai);
        if innen < 0.0 || -vor > kai.breite + 14.0 {
            return sonst;
        }
        // Hinter der Bank steigt der Fels wieder an.
        let anstieg = weich(kai.breite, kai.breite + 14.0, -vor);
        return kai.oberkante + (sonst.max(kai.oberkante) - kai.oberkante) * anstieg;
    }
    let seitlich = weich(kai.laenge * 0.5 + 18.0, kai.laenge * 0.5, quer);
    let vorn = weich(kai.vorfeld * 1.6, kai.vorfeld, vor);
    let tief = sonst.min(-kai.tiefe);
    sonst + (tief - sonst) * seitlich * vorn
}

/// Angaben am Ort aus der Uferkarte.
pub fn ufer_bei(karte: &Gitter<[f32; 2]>, kraft: &Gitter<f32>, umfang: f32, p: DVec2) -> Ufer {
    let r = karte.raster;
    let q = r.lage(p);
    let g = (r.n - 1) as f64;
    let (x, y) = (q.x.clamp(0.0, g), q.y.clamp(0.0, g));
    let (i, j) = ((x as usize).min(r.n - 2), (y as usize).min(r.n - 2));
    let (u, v) = ((x - i as f64) as f32, (y - j as f64) as f32);
    let [a, b, c, d] = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(s, t)| karte.bei(i + s, j + t));
    let misch = |a: f32, b: f32, c: f32, d: f32| {
        (a * (1.0 - u) + b * u) * (1.0 - v) + (c * (1.0 - u) + d * u) * v
    };
    // An der Naht liegen Nachbarn einen Umfang auseinander.
    let nahe = |w: f32| w - ((w - a[0]) / umfang).round() * umfang;
    let strecke = misch(a[0], nahe(b[0]), nahe(c[0]), nahe(d[0])).rem_euclid(umfang);
    let gefaelle = Vec2::new(
        (b[1] - a[1]) * (1.0 - v) + (d[1] - c[1]) * v,
        (c[1] - a[1]) * (1.0 - u) + (d[1] - b[1]) * u,
    );
    let abstand = misch(a[1], b[1], c[1], d[1]);
    // Der Seegang zählt am Wasser, nicht mitten im Land.
    let see = -gefaelle.normalize_or(Vec2::Y);
    let am_ufer = p + see.as_dvec2() * f64::from((abstand + 30.0).max(0.0));
    Ufer {
        strecke: if strecke < umfang { strecke } else { 0.0 },
        abstand,
        see,
        kraft: kraft.linear(am_ufer).clamp(0.0, 1.0),
    }
}
