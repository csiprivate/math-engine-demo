//! Mitschwingendes Wasser eines Rumpfquerschnitts.
//!
//! Ein bewegter Rumpf muss Wasser aus dem Weg schieben. Die Trägheit dieses
//! Wassers folgt aus der reibungsfreien Strömung um den Querschnitt. Die
//! Randelemente tragen konstante Quellen (Hess und Smith, 1967), die
//! Wasserfläche ersetzt eine Spiegelung.

use std::f64::consts::TAU;

use bauteile::{mathe::ausraeumen, netz::Netz};

/// Dichte von Meerwasser in kg/m³.
#[must_use]
pub fn meerwasser() -> f64 {
    f64::from(stoffwerte::meerwasser().dichte.start)
}

/// Mitschwingende Masse je Meter Körperlänge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mitschwingen {
    /// Seitwärts, in kg/m.
    pub quer: f64,
    /// Kopplung von Querbewegung und Rollen um die Wasserlinie, kg. Negativ,
    /// weil der Druck unter der Wasserlinie angreift.
    pub quer_rollen: f64,
    /// Rollen um die Wasserlinie, kg·m.
    pub rollen: f64,
    /// Auf und ab, in kg/m.
    pub hub: f64,
}

struct Element {
    mitte: [f64; 2],
    laenge: f64,
    /// Einheitsvektor entlang des Elements und Normale ins Wasser.
    lang: [f64; 2],
    normale: [f64; 2],
}

/// Potential und Geschwindigkeit einer Quelle der Stärke 1 je Meter, verteilt
/// über ein Element. `selbst` steht für den Aufpunkt auf dem Element.
fn quelle(e: &Element, p: [f64; 2], selbst: bool) -> (f64, [f64; 2]) {
    let (dx, dy) = (p[0] - e.mitte[0], p[1] - e.mitte[1]);
    let s = dx * e.lang[0] + dy * e.lang[1];
    let h = dx * e.normale[0] + dy * e.normale[1];
    let (a, b) = (s + e.laenge / 2.0, s - e.laenge / 2.0);
    let ln = |t: f64| 0.5 * (t * t + h * h).ln();
    let winkel = if selbst {
        std::f64::consts::PI
    } else {
        (a / h).atan() - (b / h).atan()
    };
    let winkel = if h == 0.0 && !selbst { 0.0 } else { winkel };
    let potential = (a * ln(a) - b * ln(b) - (a - b) + h * winkel) / TAU;
    let (u, v) = ((ln(a) - ln(b)) / TAU, winkel / TAU);
    let g = |i: usize| u * e.lang[i] + v * e.normale[i];
    (potential, [g(0), g(1)])
}

/// Gerichtetes Stück der Haut im Querschnitt, je Punkt `[z, y]`. Der Körper
/// liegt in Laufrichtung links, `(dy, -dz)` zeigt ins Wasser.
pub type Stueck = [[f64; 2]; 2];

/// Schneidet ein geschlossenes Netz bei `x` und behält, was unter `hoehe`
/// liegt. Der Schnitt darf aus mehreren Teilen bestehen, etwa bei zwei Rümpfen.
#[must_use]
pub fn schneiden(netz: &Netz, x: f64, hoehe: f64) -> Vec<Stueck> {
    let mut stuecke = Vec::new();
    for d in &netz.dreiecke {
        let e = netz.dreieck(*d);
        let vorn = e.map(|p| p.x >= x);
        if vorn == [true; 3] || vorn == [false; 3] {
            continue;
        }
        let mut punkte = (0..3).filter(|i| vorn[*i] != vorn[(i + 1) % 3]).map(|i| {
            let (a, b) = (e[i], e[(i + 1) % 3]);
            let p = a + (b - a) * ((x - a.x) / (b.x - a.x));
            [p.z, p.y]
        });
        let (Some(mut a), Some(mut b)) = (punkte.next(), punkte.next()) else {
            continue;
        };
        let n = (e[1] - e[0]).kreuz(e[2] - e[0]);
        if (b[1] - a[1]) * n.z - (b[0] - a[0]) * n.y < 0.0 {
            (a, b) = (b, a);
        }
        if a[1] >= hoehe && b[1] >= hoehe {
            continue;
        }
        let f = (hoehe - a[1]) / (b[1] - a[1]);
        let rand = [a[0] + (b[0] - a[0]) * f, hoehe];
        if a[1] > hoehe {
            a = rand;
        } else if b[1] > hoehe {
            b = rand;
        }
        stuecke.push([a, b]);
    }
    stuecke
}

/// Breite in der Schnitthöhe und Fläche darunter.
#[must_use]
pub fn breite_und_flaeche(stuecke: &[Stueck], hoehe: f64) -> [f64; 2] {
    stuecke.iter().fold([0.0; 2], |[b, f], [p, q]| {
        let dz = q[0] - p[0];
        [b + dz, f + dz * (hoehe - f64::midpoint(p[1], q[1]))]
    })
}

/// Rechnet einen Querschnitt aus [`schneiden`]. Die Wasserlinie liegt bei
/// `wasserlinie`.
///
/// Quer und beim Rollen verhält sich die Oberfläche bei langsamer Bewegung wie
/// ein Deckel, beim schnellen Hub wie eine Fläche ohne Druck. Das sind die
/// beiden Grenzfälle ohne Wellenabstrahlung.
#[must_use]
pub fn mitschwingen(stuecke: &[Stueck], wasserlinie: f64) -> Mitschwingen {
    // Rund zwanzig Elemente je Seite, unabhängig von der Grösse des Körpers.
    let umfang: f64 = stuecke
        .iter()
        .map(|[p, q]| (q[0] - p[0]).hypot(q[1] - p[1]))
        .sum();
    let element = umfang / 45.0;
    let elemente: Vec<Element> = stuecke
        .iter()
        .flat_map(|[p, q]| {
            let (a, b) = ([p[0], p[1] - wasserlinie], [q[0], q[1] - wasserlinie]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = (l / element).ceil().max(1.0) as u32;
            let lang = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            (0..n).filter(move |_| l > 1e-9).map(move |i| {
                let f = (f64::from(i) + 0.5) / f64::from(n);
                Element {
                    mitte: [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f],
                    laenge: l / f64::from(n),
                    lang,
                    normale: [lang[1], -lang[0]],
                }
            })
        })
        .collect();
    if elemente.is_empty() {
        return Mitschwingen::default();
    }
    // Normalgeschwindigkeit der Haut bei Einheitsbewegung.
    let quer = |e: &Element| e.normale[0];
    let rollen = |e: &Element| e.mitte[1] * e.normale[0] - e.mitte[0] * e.normale[1];
    let hub = |e: &Element| e.normale[1];
    let seite = potentiale(&elemente, 1.0, &[&quer, &rollen]);
    let hoehe = potentiale(&elemente, -1.0, &[&hub]);
    let summe = |phi: &[f64], bewegung: &dyn Fn(&Element) -> f64| {
        let s: f64 = elemente
            .iter()
            .zip(phi)
            .map(|(e, p)| p * bewegung(e) * e.laenge)
            .sum();
        -meerwasser() * s
    };
    Mitschwingen {
        quer: summe(&seite[0], &quer),
        quer_rollen: f64::midpoint(summe(&seite[0], &rollen), summe(&seite[1], &quer)),
        rollen: summe(&seite[1], &rollen).max(0.0),
        hub: summe(&hoehe[0], &hub),
    }
}

/// Potential auf jedem Element zu jeder Bewegung. `spiegel` ist das Vorzeichen
/// der Quellen über der Wasserfläche.
fn potentiale(
    elemente: &[Element],
    spiegel: f64,
    bewegungen: &[&dyn Fn(&Element) -> f64],
) -> Vec<Vec<f64>> {
    let n = elemente.len();
    let wirkung = |i: usize, j: usize| {
        let (ziel, e) = (&elemente[i], &elemente[j]);
        let (p, g) = quelle(e, ziel.mitte, i == j);
        // Statt die Quelle zu spiegeln, wird der Aufpunkt gespiegelt.
        let (q, k) = quelle(e, [ziel.mitte[0], -ziel.mitte[1]], false);
        let normal = |g: [f64; 2]| g[0] * ziel.normale[0] + g[1] * ziel.normale[1];
        (p + spiegel * q, normal(g) + spiegel * normal([k[0], -k[1]]))
    };
    let mut system: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut z: Vec<f64> = (0..n).map(|j| wirkung(i, j).1).collect();
            z.extend(bewegungen.iter().map(|b| b(&elemente[i])));
            z
        })
        .collect();
    if ausraeumen(&mut system).is_none() {
        return vec![vec![0.0; n]; bewegungen.len()];
    }
    (0..bewegungen.len())
        .map(|m| {
            (0..n)
                .map(|i| (0..n).map(|j| wirkung(i, j).0 * system[j][n + m]).sum())
                .collect()
        })
        .collect()
}
