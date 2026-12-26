//! Ordnet bewegte Lichter zu einem Baum, damit viele Flammen wenig kosten.
//!
//! Jeder Knoten fasst die Lichter unter sich zusammen: Stärke als Summe, Ort als ihr
//! Schwerpunkt. Ein Shader steigt nur so tief hinab, wie eine Gruppe von ihm aus gross
//! erscheint, siehe `lampe_reicht` in `licht.wgsl`. Von einer 30 m breiten Feuerfront
//! bleiben so aus 10 m Abstand rund zehn Lichter. Die Schwelle streut je Bildpunkt und Bild, darum
//! gleiten die Stufen ineinander.
//!
//! Die Knoten liegen in der Reihenfolge, in der man absteigt. `weiter` nennt den ersten
//! hinter allen Kindern, ein Stapel ist damit unnötig.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};

use crate::Lichtquelle;

/// Entspricht `Lampe` in `licht.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Lampenknoten {
    pub ort: Vec3,
    /// Mittlerer Halbmesser des Leuchtenden in m, für Glanz und Halbschatten.
    pub halbmesser: f32,
    /// cd je Kanal
    pub staerke: Vec3,
    /// So weit weg vom Ort liegt höchstens noch ein Licht der Gruppe, 0 bei einem Blatt.
    pub weite: f32,
    /// Nummer des Knotens nach diesem und allen seinen Kindern.
    pub weiter: u32,
    /// Längsachse der Gruppe, so lang wie ihre mittlere Streuung in m. Wer in ihrer
    /// Verlängerung steht, bekommt mehr Licht als vom Schwerpunkt allein.
    pub achse: Vec3,
}

/// Ein Licht beim Ordnen, klein, damit das Sortieren schnell geht.
#[derive(Clone, Copy)]
struct Punkt {
    ort: Vec3,
    hell: f32,
    nr: u32,
}

/// Was eine Gruppe an ihre Eltern weitergibt. Alles addiert sich, so zählt jede Ebene
/// des Baums nur ihre Kinder. Orte gelten gegenüber dem ersten Licht, sonst ginge in
/// der Streuung die Genauigkeit verloren.
#[derive(Clone, Copy)]
struct Summe {
    hell: f32,
    staerke: Vec3,
    /// Helligkeit mal Ort.
    ort: Vec3,
    /// Helligkeit mal Ort mal Ort, dazu die Halbmesser im Quadrat.
    quadrat: Mat3,
    halbmesser: f32,
}

/// Baum über alle leuchtenden Quellen.
#[must_use]
pub fn ordnen(lichter: &[Lichtquelle]) -> Vec<Lampenknoten> {
    let mut punkte: Vec<_> = (0..)
        .zip(lichter)
        .map(|(nr, l)| Punkt {
            ort: l.ort,
            hell: l.candela(),
            nr,
        })
        .filter(|p| p.hell > 0.0 && p.ort.is_finite())
        .collect();
    // Dieselben Quellen geben denselben Baum, gleich in welcher Folge sie kommen.
    let kennung = |p: &Punkt| lichter[p.nr as usize].kennung;
    punkte.sort_by_key(kennung);
    let mut baum = Vec::with_capacity(2 * punkte.len());
    if let Some(erster) = punkte.first() {
        let null = erster.ort;
        for (platz, p) in (0..).zip(&mut punkte) {
            p.ort -= null;
            // Bei gleichem Ort entscheidet ab hier die Kennung.
            p.nr = platz;
        }
        let mut quellen: Vec<_> = lichter
            .iter()
            .filter(|l| l.candela() > 0.0 && l.ort.is_finite())
            .collect();
        quellen.sort_by_key(|l| l.kennung);
        zweig(&mut punkte, &quellen, null, &mut baum);
    }
    baum
}

/// Bereitet einen Baum darauf vor, hinter `ab` Knoten eines anderen zu stehen. Wer absteigt,
/// sieht beide nacheinander.
pub fn verschieben(baum: &mut [Lampenknoten], ab: usize) {
    let ab = u32::try_from(ab).expect("so viele Lichter fasst kein Speicher");
    for k in baum {
        k.weiter += ab;
    }
}

fn zweig(
    punkte: &mut [Punkt],
    quellen: &[&Lichtquelle],
    null: Vec3,
    baum: &mut Vec<Lampenknoten>,
) -> Summe {
    let nr = baum.len();
    baum.push(Lampenknoten::zeroed());
    let summe = if let [p] = punkte {
        let l = quellen[p.nr as usize];
        Summe {
            hell: p.hell,
            staerke: l.staerke,
            ort: p.ort * p.hell,
            quadrat: aussen(p.ort) * p.hell,
            halbmesser: l.halbmesser.powi(2) * p.hell,
        }
    } else {
        let (l, r) = teilen(punkte);
        let a = zweig(l, quellen, null, baum);
        let b = zweig(r, quellen, null, baum);
        Summe {
            hell: a.hell + b.hell,
            staerke: a.staerke + b.staerke,
            ort: a.ort + b.ort,
            quadrat: a.quadrat + b.quadrat,
            halbmesser: a.halbmesser + b.halbmesser,
        }
    };
    let mitte = summe.ort / summe.hell;
    let einzeln = punkte.len() == 1;
    let weite = punkte
        .iter()
        .map(|p| p.ort.distance_squared(mitte))
        .fold(0.0, f32::max)
        .sqrt();
    let streuung = if einzeln {
        Mat3::ZERO
    } else {
        summe.quadrat * (1.0 / summe.hell) - aussen(mitte)
    };
    let spur = (streuung.x_axis.x + streuung.y_axis.y + streuung.z_axis.z).max(0.0);
    baum[nr] = Lampenknoten {
        ort: null + mitte,
        halbmesser: (spur + summe.halbmesser / summe.hell).sqrt().max(1e-3),
        staerke: summe.staerke,
        weite: if einzeln { 0.0 } else { weite.max(1e-6) },
        weiter: u32::try_from(baum.len()).expect("so viele Lichter fasst kein Speicher"),
        achse: laengsachse(streuung),
    };
    summe
}

fn aussen(v: Vec3) -> Mat3 {
    Mat3::from_cols(v * v.x, v * v.y, v * v.z)
}

/// Grösste Hauptachse der Streuung, mit ihrer Länge.
fn laengsachse(streuung: Mat3) -> Vec3 {
    // Wiederholtes Anwenden dreht jede Richtung in die Hauptachse. Genau muss es nicht sein.
    let mut achse = Vec3::new(0.61, 0.32, 0.72);
    for _ in 0..6 {
        achse = (streuung * achse).normalize_or_zero();
    }
    achse * (streuung * achse).length().sqrt()
}

/// Teilt an der grössten Lücke entlang der längsten Achse. Nimmt sie mehr als ein Drittel
/// ein, stehen dort zwei Feuer für sich, egal wie ungleich. Sonst behalten beide Hälften
/// mindestens ein Viertel, damit aus einer gleichmässigen Front keine Kette wird.
fn teilen(punkte: &mut [Punkt]) -> (&mut [Punkt], &mut [Punkt]) {
    let klein = punkte.iter().fold(Vec3::MAX, |a, p| a.min(p.ort));
    let gross = punkte.iter().fold(Vec3::MIN, |a, p| a.max(p.ort));
    let achse = (gross - klein).max_position();
    punkte.sort_unstable_by(|a, b| (a.ort[achse].total_cmp(&b.ort[achse])).then(a.nr.cmp(&b.nr)));
    let n = punkte.len();
    let groesste = |rand: usize| {
        let mut best = (f32::NEG_INFINITY, n / 2);
        for i in rand..=n - rand {
            let luecke = punkte[i].ort[achse] - punkte[i - 1].ort[achse];
            // Bei gleichen Lücken gilt die Mitte.
            let naeher = i.abs_diff(n / 2) < best.1.abs_diff(n / 2);
            if luecke > best.0 || luecke >= best.0 && naeher {
                best = (luecke, i);
            }
        }
        best
    };
    let (luecke, mut schnitt) = groesste(1);
    if luecke * 3.0 < gross[achse] - klein[achse] {
        schnitt = groesste((n / 4).max(1)).1;
    }
    punkte.split_at_mut(schnitt)
}
