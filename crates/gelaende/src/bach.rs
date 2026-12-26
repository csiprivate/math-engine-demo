//! Bäche: Lauf, Bett und Wasserspiegel.

use crate::abfluss::{Flut, Landmaske};
use crate::erzeugen::{bachbreite, strandbreite};
use crate::geroell::Bachlauf;
use crate::gitter::Gitter;
use crate::klima::Wetterfelder;
use crate::kueste::Uferlinie;
use crate::rezept::Rezept;
use crate::zufall::{rauschen, weich};
use glam::{DVec2, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bachpunkt {
    pub ort: Vec2,
    /// Höhe des Wassers in m.
    pub spiegel: f32,
    /// Höhe der Bettmitte in m.
    pub sohle: f32,
    /// Breite des Betts in m.
    pub breite: f32,
    /// Einzugsgebiet in m², bezogen auf 1500 mm Regen.
    pub abfluss: f32,
}

/// Ein Bach von der Quelle bis zum Meer oder bis zu einem grösseren Bach.
#[derive(Clone, Debug, PartialEq)]
pub struct Bach {
    /// Von oben nach unten, Abstand rund eine Rasterweite.
    pub punkte: Vec<Bachpunkt>,
    /// Nummer des Bachs, in den er mündet. `None` heisst Meer.
    pub muendet_in: Option<u32>,
    /// Führt auch in der Trockenzeit Wasser.
    pub dauernd: bool,
}

/// Lagune hinter der Strandkrone, die sich vor der Mündung aufstaut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teich {
    pub mitte: Vec2,
    /// Richtung der langen Achse, entlang des Ufers.
    pub achse: Vec2,
    /// Halbe Länge und halbe Breite in m.
    pub halb: Vec2,
    pub spiegel: f32,
}

impl Teich {
    /// Lage im Teich: 0 in der Mitte, 1 am mittleren Rand.
    pub fn lage(&self, p: DVec2) -> f32 {
        let q = p.as_vec2() - self.mitte;
        let e = Vec2::new(q.dot(self.achse), q.dot(self.achse.perp())) / self.halb;
        // Eine leicht gekrümmte Mondform mit unruhigem Rand.
        let krumm = Vec2::new(e.x, e.y + 0.35 * e.x * e.x - 0.15);
        krumm.length() + 0.35 * rauschen(p, 17.0, 0x75)
    }
}

/// Lagunen, die das Rezept vorgibt.
fn im_rezept(r: &Rezept) -> Vec<Teich> {
    r.lagunen
        .iter()
        .map(|l| Teich {
            mitte: l.ort,
            achse: l.achse.normalize_or(Vec2::X),
            halb: l.halb,
            spiegel: r.umwelt.meereshoehe as f32 + l.spiegel,
        })
        .collect()
}

/// Gräbt das Becken: In der Mitte gut einen Meter tief, das Ufer steigt flach an.
fn ausheben(h: &mut Gitter<f32>, teich: &Teich) {
    let raster = h.raster;
    let alt = &*h;
    *h = Gitter::aus(raster, |i, j| {
        let hoch = alt.bei(i, j);
        let q = raster.ort(i, j);
        if q.as_vec2().distance(teich.mitte) > 3.5 * teich.halb.x {
            return hoch;
        }
        let lage = teich.lage(q);
        let grund = teich.spiegel - 1.1 + 1.25 * lage * lage;
        hoch.min(grund + 3.0 * (lage - 1.15).max(0.0))
    });
}

/// Gefälle, mit dem ein Bach in eine Lagune hinunterkommt.
const RAUSCHE: f32 = 0.12;

/// Ab dem Punkt `nr` läuft der Bach auf der Höhe des Teichs zum Meer.
fn einstauen(b: &mut Bach, nr: usize, teich: &Teich) {
    for (i, p) in b.punkte.iter_mut().enumerate() {
        if i >= nr || teich.lage(p.ort.as_dvec2()) < 1.0 {
            p.sohle = p.sohle.min(teich.spiegel - 0.35);
            p.spiegel = if i >= nr {
                p.spiegel.min(teich.spiegel)
            } else {
                teich.spiegel
            };
        }
    }
    // Das Becken schnitt den Hang an. Der Bach stürzt aber nicht über dessen Kante, er hat
    // sich oberhalb eine Rinne gegraben und kommt darin als Rausche herunter.
    if let Some(erster) = (b.punkte.iter()).position(|p| teich.lage(p.ort.as_dvec2()) < 1.0) {
        let mut hoechstens = teich.spiegel - 0.10;
        for i in (0..erster).rev() {
            hoechstens += RAUSCHE * b.punkte[i].ort.distance(b.punkte[i + 1].ort);
            let p = &mut b.punkte[i];
            if p.sohle <= hoechstens {
                break;
            }
            p.spiegel -= p.sohle - hoechstens;
            p.sohle = hoechstens;
        }
    }
    // Oberhalb staut sich der Bach mit, sein Spiegel steigt nie bachab.
    let mut unten = f32::MIN;
    for p in b.punkte.iter_mut().rev() {
        p.spiegel = p.spiegel.max(unten);
        unten = p.spiegel;
    }
}

/// Staut die grössten Bäche hinter dem Strand zu Lagunen.
fn lagunen(r: &Rezept, h: &mut Gitter<f32>, ufer: &Uferlinie, baeche: &mut [Bach]) -> Vec<Teich> {
    let breite = strandbreite(ufer, h.raster, r.saat);
    let meer = r.umwelt.meereshoehe as f32;
    let mut teiche = im_rezept(r);
    for b in baeche.iter_mut() {
        for teich in &teiche {
            let drin = |p: &Bachpunkt| teich.lage(p.ort.as_dvec2()) < 1.0;
            if let Some(nr) = b.punkte.iter().rposition(drin) {
                einstauen(b, nr, teich);
            }
        }
    }
    for b in baeche
        .iter_mut()
        .filter(|b| b.dauernd && b.muendet_in.is_none())
    {
        let abstand = |p: &Bachpunkt| ufer.karte.naechster(p.ort.as_dvec2())[1];
        let mass = |p: &Bachpunkt| breite.linear(p.ort.as_dvec2());
        // Gleich hinter der Krone, nur wo ein richtiger Strand liegt.
        let Some(nr) = b.punkte.iter().rposition(|p| abstand(p) > mass(p) + 17.0) else {
            continue;
        };
        let p = b.punkte[nr];
        let ort = p.ort.as_dvec2();
        let sand = 1.0 - ufer.art.fels.linear(ort) - ufer.art.klippe.linear(ort);
        if sand < 0.45 || h.linear(ort) > 6.0 {
            continue;
        }
        let e = 6.0;
        let feld = |x: f32, z: f32| {
            let q = (p.ort + Vec2::new(x, z)).as_dvec2();
            ufer.karte.naechster(q)[1]
        };
        let land = Vec2::new(feld(e, 0.0) - feld(-e, 0.0), feld(0.0, e) - feld(0.0, -e))
            .normalize_or(Vec2::Y);
        let achse = land.perp();
        let gross = weich(1.0, 9.0, p.abfluss / r.abtrag.bach_ab);
        let halb = Vec2::new(24.0 + 26.0 * gross, 8.0 + 5.0 * gross);
        // Zur Mitte des Strands hin gestreckt, weg vom Fels.
        let sandig = |s: f32| {
            let q = (p.ort + achse * s * halb.x * 1.4).as_dvec2();
            ufer.art.fels.linear(q) + ufer.art.klippe.linear(q)
        };
        let seite = if sandig(1.0) < sandig(-1.0) {
            0.55
        } else {
            -0.55
        };
        let teich = Teich {
            mitte: p.ort + achse * seite * halb.x + land * 0.35 * halb.y,
            achse,
            halb,
            spiegel: meer + 0.35,
        };
        let zu_nah = |t: &Teich| t.mitte.distance(teich.mitte) < t.halb.x + halb.x;
        if teiche.iter().any(zu_nah) {
            continue;
        }
        ausheben(h, &teich);
        einstauen(b, nr, &teich);
        teiche.push(teich);
    }
    teiche
}

/// Wo im Raster ein Bach liegt: Nummer des Bachs und des Punkts, je plus eins.
pub type Bachzelle = [u16; 2];

/// Fertige Bäche und der Abfluss je Zelle.
pub struct Abflussfeld {
    pub q: Gitter<f32>,
    pub zellen: Gitter<Bachzelle>,
    /// Abstand zum Rand des nächsten Betts in m, gross ohne Bach.
    pub neben_bach: Gitter<f32>,
    /// 1, wo nur ein Bach in Frage kommt, 0 rund um Zusammenflüsse. Dort gilt
    /// das Bett im Raster, damit die Fläche zwischen zwei Läufen nicht springt.
    pub eindeutig: Gitter<f32>,
    /// Höhe über dem nächsten Gewässer, dem Abfluss entlang gemessen.
    pub ueber_wasser: Gitter<f32>,
}

/// So weit reicht das Bett samt Böschung höchstens in m.
const UFERWEITE: f32 = 9.0;

/// Sucht die Bäche und gräbt ihre Betten in die Form.
pub fn legen(
    r: &Rezept,
    h: &mut Gitter<f32>,
    ufer: &Uferlinie,
    wetter: &Wetterfelder,
) -> (Vec<Bach>, Vec<Teich>, Abflussfeld) {
    for teich in im_rezept(r) {
        ausheben(h, &teich);
    }
    let raster = h.raster;
    let (n, weite) = (raster.n, raster.weite as f32);
    let land: Vec<bool> = ufer.karte.werte.iter().map(|w| w[1] > 0.0).collect();
    // Auf ebenem Talboden pendelt der Bach, statt der Rasterrichtung zu folgen.
    let form = Gitter::aus(raster, |i, j| {
        let k = j * n + i;
        if !land[k] {
            return h.werte[k].min(0.0);
        }
        let p = raster.ort(i, j);
        h.werte[k] + 1.3 * rauschen(p, 58.0, r.saat ^ 0x71) + 0.5 * rauschen(p, 23.0, r.saat ^ 0x72)
    });
    let land = Landmaske::neu(land, n);
    let flut = Flut::neu(&form.werte, &land, n, weite, |_| 2e-4);
    let regen = wetter.regen.umgerastert(raster);
    let flaeche = weite * weite / 1500.0;
    let q = flut.sammeln(0.1 * r.abtrag.bach_ab, |k| regen.werte[k] * flaeche);

    let mut zellen: Vec<Bachzelle> = vec![[0; 2]; n * n];
    let laeufe = laeufe(r, &flut, &q, &land.land, &mut zellen);
    let mut baeche: Vec<Bach> = Vec::new();
    for lauf in &laeufe {
        let bach = ausformen(r, lauf, h, &q, &baeche);
        baeche.push(bach);
    }
    let teiche = lagunen(r, h, ufer, &mut baeche);
    let (zellen, neben_bach) = graben(h, &baeche, &land.land);
    let eindeutig = Gitter::aus(raster, |i, j| {
        let hier = zellen.bei(i, j)[0];
        if hier == 0 {
            return 1.0;
        }
        let andere = (j - 2..=j + 2).any(|b| {
            (i - 2..=i + 2).any(|a| {
                let z = zellen.bei(a, b)[0];
                z != 0 && z != hier
            })
        });
        f32::from(!andere)
    });
    let ueber_wasser = ueber_wasser(&flut, h, &zellen);
    (
        baeche,
        teiche,
        Abflussfeld {
            q: Gitter { raster, werte: q },
            zellen,
            neben_bach,
            eindeutig,
            ueber_wasser,
        },
    )
}

struct Lauf {
    zellen: Vec<usize>,
    /// Bach und Punkt, in den er mündet.
    ziel: Option<(u32, usize)>,
}

/// Folgt dem Wasser von den Quellen abwärts, die grössten Bäche zuerst.
fn laeufe(
    r: &Rezept,
    flut: &Flut,
    q: &[f32],
    land: &[bool],
    belegt: &mut [Bachzelle],
) -> Vec<Lauf> {
    let n = r.blatt.zellen;
    let versatz = crate::abfluss::versatz(n);
    let ab = r.abtrag.bach_ab;
    // Oberhalb der Quelle läuft das Wasser nur bei Regen, in einer Rinne.
    let rinne = 0.12 * ab;
    let mut laeufe: Vec<Lauf> = Vec::new();
    // Von der Mündung her: Die Zelle am Ufer mit dem meisten Wasser ist die
    // Mündung des grössten Bachs. Aufwärts geht es zum stärksten Zufluss.
    let mut starts: Vec<usize> = flut
        .ordnung
        .iter()
        .map(|k| *k as usize)
        .filter(|k| q[*k] >= ab)
        .filter(|k| versatz.iter().any(|v| !land[k.wrapping_add_signed(*v)]))
        .collect();
    starts.sort_by(|a, b| q[*b].total_cmp(&q[*a]).then(a.cmp(b)));
    let mut offen: std::collections::VecDeque<(usize, Option<(u32, usize)>)> =
        starts.into_iter().map(|k| (k, None)).collect();
    while let Some((start, ziel)) = offen.pop_front() {
        // Dicht neben einem Bach beginnt kein zweiter.
        if in_der_naehe(belegt, start, n, ziel) {
            continue;
        }
        let nr = laeufe.len() as u32;
        let mut zug = vec![start];
        let mut k = start;
        loop {
            let hoeher = |v: &isize| {
                let m = k.wrapping_add_signed(*v);
                (land[m] && flut.gefuellt[m] > flut.gefuellt[k] && q[m] >= rinne).then_some(m)
            };
            let bester = versatz
                .iter()
                .filter_map(hoeher)
                .max_by(|a, b| q[*a].total_cmp(&q[*b]).then(b.cmp(a)));
            let Some(m) = bester else { break };
            zug.push(m);
            k = m;
        }
        // Unter 80 m ist es eine Rinne, kein Bach.
        if zug.len() < (80.0 / r.blatt.raster().weite) as usize {
            continue;
        }
        zug.reverse();
        for (i, k) in zug.iter().enumerate() {
            belegt[*k] = [nr as u16 + 1, i as u16 + 1];
        }
        // Zuflüsse: höhere Nachbarn mit Bachwasser, die nicht im Zug liegen.
        for (i, k) in zug.iter().enumerate() {
            for v in versatz {
                let m = k.wrapping_add_signed(v);
                if land[m]
                    && belegt[m][0] == 0
                    && q[m] >= 0.4 * ab
                    && flut.gefuellt[m] > flut.gefuellt[*k]
                {
                    offen.push_back((m, Some((nr, i))));
                }
            }
        }
        laeufe.push(Lauf { zellen: zug, ziel });
    }
    laeufe
}

/// Liegt nahe bei `k` schon ein Bach? Der eigene Hauptbach stört nicht, wenn
/// der Zufluss gleich von ihm wegführt.
fn in_der_naehe(belegt: &[Bachzelle], k: usize, n: usize, ziel: Option<(u32, usize)>) -> bool {
    if belegt[k][0] != 0 {
        return true;
    }
    let weit = 4_isize;
    for j in -weit..=weit {
        for i in -weit..=weit {
            let b = belegt[k.wrapping_add_signed(j * n as isize + i)];
            if b[0] == 0 {
                continue;
            }
            match ziel {
                Some((nr, _)) if u32::from(b[0]) == nr + 1 => {}
                _ => return true,
            }
        }
    }
    false
}

/// Glättet den Lauf und legt eine Sohle, die nie ansteigt.
fn ausformen(r: &Rezept, lauf: &Lauf, h: &Gitter<f32>, q: &[f32], fertig: &[Bach]) -> Bach {
    let raster = h.raster;
    let mut orte: Vec<Vec2> = lauf
        .zellen
        .iter()
        .map(|k| raster.ort_von(*k).as_vec2())
        .collect();
    let mut menge: Vec<f32> = lauf.zellen.iter().map(|k| q[*k]).collect();
    let ende = lauf.ziel.map(|(b, p)| {
        let bach = &fertig[b as usize];
        bach.punkte[p.min(bach.punkte.len() - 1)]
    });
    match ende {
        Some(p) => {
            orte.push(p.ort);
            menge.push(menge[menge.len() - 1]);
        }
        None => {
            // Über den Spülsaum hinaus, damit die Mündung im Wasser liegt.
            let m = orte.len();
            let vor = (orte[m - 1] - orte[m.saturating_sub(12)]).normalize_or_zero();
            for i in 1..=6_u8 {
                orte.push(orte[m - 1] + vor * f32::from(i) * raster.weite as f32);
                menge.push(menge[m - 1]);
            }
        }
    }
    let m = orte.len();
    for _ in 0..10 {
        let alt = orte.clone();
        for i in 1..m - 1 {
            orte[i] = alt[i] * 0.5 + (alt[i - 1] + alt[i + 1]) * 0.25;
        }
    }
    pendeln(r, &mut orte, &menge, h);
    let mut vor = f32::MAX;
    let mut punkte: Vec<Bachpunkt> = Vec::with_capacity(m);
    for (ort, abfluss) in orte.iter().zip(menge) {
        let breite = bachbreite(abfluss);
        let p = ort.as_dvec2();
        let ufer = h.kubisch(p) as f32;
        let tief = 0.12 + 0.36 * breite.min(1.3) + 0.08 * breite;
        let mut sohle = (ufer - tief).min(vor);
        if let Some(e) = ende {
            sohle = sohle.max(e.sohle);
        }
        vor = sohle;
        // Wechsel von Rausche und Becken.
        let wasser = (0.06 + 0.05 * breite) * (1.0 + 0.5 * rauschen(p, 13.0, r.saat ^ 0x73));
        punkte.push(Bachpunkt {
            ort: *ort,
            spiegel: sohle + wasser,
            sohle,
            breite,
            abfluss,
        });
    }
    // Am Meer staut sich der Bach auf Höhe des Ruhewassers. Der Spiegel fällt
    // nie unter den nächsten Punkt bachab.
    let meer = r.umwelt.meereshoehe as f32;
    let mut unten = ende.map_or(meer, |e| e.spiegel);
    for p in punkte.iter_mut().rev() {
        p.spiegel = p.spiegel.max(unten);
        unten = p.spiegel;
    }
    let groesster = punkte.iter().map(|p| p.abfluss).fold(0.0, f32::max);
    Bach {
        punkte,
        muendet_in: lauf.ziel.map(|z| z.0),
        dauernd: groesster > 2.2 * r.abtrag.bach_ab,
    }
}

/// Auf flachem Talboden schwingt der Bach seitlich aus, am Hang nicht.
fn pendeln(r: &Rezept, orte: &mut [Vec2], menge: &[f32], h: &Gitter<f32>) {
    let m = orte.len();
    if m < 20 {
        return;
    }
    let alt = orte.to_vec();
    let mut weg = 0.0_f64;
    let kennung = u64::from(alt[0].x.to_bits()) << 32 | u64::from(alt[0].y.to_bits());
    let ausschlag: Vec<f32> = (0..m)
        .map(|i| {
            let (a, b) = (i.saturating_sub(12), (i + 12).min(m - 1));
            let hoch = |i: usize| h.kubisch(alt[i].as_dvec2()) as f32;
            let gefaelle = (hoch(a) - hoch(b)).abs() / alt[a].distance(alt[b]).max(1.0);
            let breite = bachbreite(menge[i]);
            let ende = weich(0.0, 14.0, i.min(m - 1 - i) as f32);
            (4.0 + 7.0 * breite).min(17.0) * weich(0.16, 0.04, gefaelle).max(0.18) * ende
        })
        .collect();
    let mut glatt = ausschlag.clone();
    for (i, w) in glatt.iter_mut().enumerate() {
        let (a, b) = (i.saturating_sub(10), (i + 10).min(m - 1));
        *w = ausschlag[a..=b].iter().copied().fold(f32::MAX, f32::min);
    }
    for i in 1..m - 1 {
        weg += f64::from(alt[i].distance(alt[i - 1]));
        let (a, b) = (i.saturating_sub(6), (i + 6).min(m - 1));
        let quer = (alt[b] - alt[a]).normalize_or_zero().perp();
        let breite = f64::from(bachbreite(menge[i]));
        let s = DVec2::new(weg, 0.0);
        let bogen = rauschen(s, 26.0 + 14.0 * breite, r.saat ^ kennung ^ 0x74) * 1.9;
        orte[i] = alt[i] + quer * glatt[i] * bogen.clamp(-1.0, 1.0);
    }
    // Zellen folgen nun nicht mehr gleichmässig, darum noch einmal glätten.
    for _ in 0..3 {
        let alt = orte.to_vec();
        for i in 1..m - 1 {
            orte[i] = alt[i] * 0.5 + (alt[i - 1] + alt[i + 1]) * 0.25;
        }
    }
}

/// Höhe der Bettform `d` Meter neben der Bachmitte.
pub fn bett(p: &Bachpunkt, d: f32) -> f32 {
    let halb = p.breite * 0.5;
    let mulde = 0.25 * (d / halb).min(1.0).powi(2) * (0.15 + 0.1 * p.breite);
    // Im Sand am Strand sind die Ufer flach ausgewaschen.
    let ufer = 0.75 - 0.47 * weich(4.0, 1.2, p.sohle);
    p.sohle + mulde + (d - halb).max(0.0) * ufer
}

/// Richtung, Gefälle und Krümmung rund um den Punkt `nr`.
pub(crate) fn lauf(bach: &Bach, nr: usize) -> Bachlauf {
    let punkte = &bach.punkte;
    let bei = |weit: usize| {
        let bis = (nr + weit).min(punkte.len() - 1);
        (punkte[nr.saturating_sub(weit)], punkte[bis])
    };
    let (a, b) = bei(1);
    // Die Krümmung aus weiteren Nachbarn, sonst zählt jede Zacke des Rasters.
    let (vor, nach) = bei(3);
    let mitte = punkte[nr.min(punkte.len() - 1)].ort;
    let bogen = vor.ort + nach.ort - 2.0 * mitte;
    let weit = (0.5 * vor.ort.distance(nach.ort)).max(0.1);
    Bachlauf {
        strom: (b.ort - a.ort).normalize_or_zero(),
        gefaelle: (a.sohle - b.sohle) / a.ort.distance(b.ort).max(0.1),
        kruemmung: bogen / (weit * weit),
    }
}

/// Nächster Punkt auf dem Bach rund um den Punkt `nr`, dazu der Abstand.
pub fn naechster(bach: &Bach, nr: usize, ort: Vec2) -> (Bachpunkt, f32) {
    let von = nr.saturating_sub(4);
    let bis = (nr + 4).min(bach.punkte.len() - 1);
    let mut best = (bach.punkte[nr.min(bis)], f32::MAX);
    for z in bach.punkte[von..=bis].windows(2) {
        let ab = z[1].ort - z[0].ort;
        let t = ((ort - z[0].ort).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let d = ort.distance(z[0].ort + ab * t);
        if d < best.1 {
            let m = |a: f32, b: f32| a + (b - a) * t;
            best = (
                Bachpunkt {
                    ort: z[0].ort + ab * t,
                    spiegel: m(z[0].spiegel, z[1].spiegel),
                    sohle: m(z[0].sohle, z[1].sohle),
                    breite: m(z[0].breite, z[1].breite),
                    abfluss: m(z[0].abfluss, z[1].abfluss),
                },
                d,
            );
        }
    }
    best
}

/// Gräbt die Betten ins Raster und merkt sich, welcher Bach wo liegt.
fn graben(h: &mut Gitter<f32>, baeche: &[Bach], land: &[bool]) -> (Gitter<Bachzelle>, Gitter<f32>) {
    let raster = h.raster;
    let n = raster.n;
    let mut zellen = vec![[0_u16; 2]; n * n];
    let mut nah = vec![f32::MAX; n * n];
    let weit = (UFERWEITE / raster.weite as f32).ceil() as isize;
    for (b, bach) in baeche.iter().enumerate() {
        for (nr, p) in bach.punkte.iter().enumerate() {
            let (ci, cj) = raster.zelle(p.ort.as_dvec2());
            for j in -weit..=weit {
                for i in -weit..=weit {
                    let k = (cj * n + ci).wrapping_add_signed(j * n as isize + i);
                    let d = raster.ort_von(k).as_vec2().distance(p.ort);
                    if d < UFERWEITE && d < nah[k] {
                        nah[k] = d;
                        zellen[k] = [b as u16 + 1, nr as u16 + 1];
                    }
                }
            }
        }
    }
    for (k, z) in zellen.iter().enumerate() {
        if z[0] > 0 && land[k] {
            let ort = raster.ort_von(k).as_vec2();
            let (p, d) = naechster(&baeche[z[0] as usize - 1], z[1] as usize - 1, ort);
            nah[k] = d - p.breite * 0.5;
            let rand = weich(UFERWEITE, UFERWEITE * 0.6, d);
            let tief = bett(&p, d).min(h.werte[k]);
            h.werte[k] += (tief - h.werte[k]) * rand;
        }
    }
    let zellen = Gitter {
        raster,
        werte: zellen,
    };
    (zellen, Gitter { raster, werte: nah })
}

/// Höhe jeder Zelle über dem Gewässer, in das sie entwässert.
fn ueber_wasser(flut: &Flut, h: &Gitter<f32>, zellen: &Gitter<Bachzelle>) -> Gitter<f32> {
    let versatz = crate::abfluss::versatz(h.raster.n);
    let mut spiegel = vec![0.0_f32; h.werte.len()];
    for k in &flut.ordnung {
        let k = *k as usize;
        if zellen.werte[k][0] > 0 {
            spiegel[k] = h.werte[k];
            continue;
        }
        let tiefster = versatz
            .iter()
            .map(|v| k.wrapping_add_signed(*v))
            .min_by(|a, b| flut.gefuellt[*a].total_cmp(&flut.gefuellt[*b]))
            .expect("acht Nachbarn");
        spiegel[k] = spiegel[tiefster];
    }
    Gitter {
        raster: h.raster,
        werte: h
            .werte
            .iter()
            .zip(spiegel)
            .map(|(h, s)| (h - s).max(0.0))
            .collect(),
    }
}
