//! Trockene Innenräume: wo kein Meer gezeichnet und gerechnet wird.
//!
//! Ein Rumpf verdrängt das Meer. Eine Wasserfläche, die nur Höhen kennt, liefe
//! mitten hindurch. [`Trockenraum`] beschreibt den Hohlraum als Tafel: zu jedem
//! Punkt der Grundfläche des Trägers die untere und die obere Grenze. Dieselben
//! Daten liest die Grafikkarte, siehe [`TROCKEN_WGSL`].

use bauteile::netz::Netz;
use kern::raum::Vektor;

use crate::traeger::Traegerlage;

/// Abfrage im Shader. Setzt keine anderen Quelltexte voraus.
pub const TROCKEN_WGSL: &str = include_str!("trocken.wgsl");

#[derive(Clone, Debug, PartialEq)]
pub struct Trockenraum {
    /// Ort des ersten Rasterpunkts, `[x, z]` in Trägerkoordinaten.
    pub ecke: [f32; 2],
    /// Punktabstand in m.
    pub schritt: [f32; 2],
    /// Punkte entlang `x` und `z`.
    pub zahl: [u32; 2],
    /// Untere und obere Grenze in m, `x` läuft am schnellsten. Ohne Hohlraum
    /// liegt die untere über der oberen.
    pub grenzen: Vec<[f32; 2]>,
    /// Je Punkt der Abstand zum Umriss von oben gesehen, innen positiv, und die Höhe des
    /// Decks, beides in m. Knapp ausserhalb läuft das Deck weiter, sonst fehlte innen am
    /// Schanzkleid ein Streifen von der Breite einer Masche.
    pub deck: Vec<[f32; 2]>,
    /// Je Punkt der nächste Ort auf dem Umriss, `[x, z]`.
    umriss: Vec<[f32; 2]>,
    /// Je Punkt, wie viel vom Schanzkleid am nächsten Ort des Umrisses noch steht, 0 bis 1.
    pub steht: Vec<f32>,
}

/// Lage eines Trockenraums in der Szene, entspricht `Trockenlage` im Shader.
/// Die Zeilen bilden einen Szenenpunkt auf Trägerkoordinaten ab.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Trockenlage {
    pub zeilen: [[f32; 4]; 3],
    /// Ecke und Kehrwerte des Punktabstands.
    pub ecke_je: [f32; 4],
    /// Zahl der Punkte in `x` und `z`, erster Platz in der gemeinsamen Tafel, 1
    /// für gültig.
    pub zahl_ab: [u32; 4],
}

/// So weit innerhalb des Umrisses steht das Schanzkleid in m. Wie in `bordwand.wgsl`.
const SCHANZKLEID: f32 = 0.01;

/// Je Punkt der Abstand zum Umriss und die Höhe des Decks, siehe [`Trockenraum::deck`],
/// dazu der nächste Ort auf dem Umriss.
#[expect(clippy::cast_possible_truncation)]
fn deck(
    huelle: &Netz,
    grenzen: &[[f64; 2]],
    zahl: [u32; 2],
    ort: impl Fn(u32, u32) -> [f64; 2],
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    // Am Umriss stösst eine Fläche, die nach oben zeigt, an eine, die es nicht tut.
    let mut kanten = std::collections::BTreeMap::<[u32; 2], [bool; 2]>::new();
    for d in &huelle.dreiecke {
        let e = huelle.dreieck(*d);
        let quer = (e[1].x - e[0].x) * (e[2].z - e[0].z) - (e[1].z - e[0].z) * (e[2].x - e[0].x);
        for k in 0..3 {
            let (a, b) = (d[k], d[(k + 1) % 3]);
            kanten.entry([a.min(b), a.max(b)]).or_default()[usize::from(quer < -1e-12)] = true;
        }
    }
    let umriss: Vec<[Vektor; 2]> = (kanten.iter())
        .filter(|(_, seiten)| **seiten == [true; 2])
        .map(|(k, _)| k.map(|i| huelle.ecken[i as usize]))
        .collect();
    let weg = |[x, z]: [f64; 2]| {
        let je = umriss.iter().map(|[a, b]| {
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let laengs = (x - a.x) * dx + (z - a.z) * dz;
            let t = (laengs / (dx * dx + dz * dz).max(1e-12)).clamp(0.0, 1.0);
            let [fx, fz] = [a.x + t * dx, a.z + t * dz];
            ((fx - x).hypot(fz - z), [fx as f32, fz as f32])
        });
        je.fold(
            (1e3, [x as f32, z as f32]),
            |a, b| if b.0 < a.0 { b } else { a },
        )
    };
    let da = |i: u32, j: u32| {
        let g = grenzen[(j * zahl[0] + i) as usize];
        (g[0] <= g[1]).then_some(g[1])
    };
    let punkt = |i: u32, j: u32| {
        let (abstand, fuss) = weg(ort(i, j));
        if let Some(oben) = da(i, j) {
            return ([abstand as f32, oben as f32], fuss);
        }
        // Aussen gilt das nächste Deck.
        let nah = (j.saturating_sub(2)..(j + 3).min(zahl[1]))
            .flat_map(|b| (i.saturating_sub(2)..(i + 3).min(zahl[0])).map(move |a| (a, b)))
            .filter_map(|(a, b)| Some((a.abs_diff(i).pow(2) + b.abs_diff(j).pow(2), da(a, b)?)))
            .min_by(|a, b| a.0.cmp(&b.0));
        ([-abstand as f32, nah.map_or(0.0, |n| n.1 as f32)], fuss)
    };
    (0..zahl[1])
        .flat_map(|j| (0..zahl[0]).map(move |i| (i, j)))
        .map(|(i, j)| punkt(i, j))
        .unzip()
}

/// Kennzeichnet Punkte ohne Hohlraum.
const LEER: [f32; 2] = [1.0, -1.0];

impl Trockenraum {
    /// Tastet einen dichten Rumpf senkrecht ab. Die Wände bleiben um `wand`
    /// dicker als das Netz, damit die Grenze unsichtbar im Holz oder Stahl liegt.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn aus_huelle(huelle: &Netz, weite: f64, wand: f64) -> Self {
        let reicht = |f: fn(&Vektor) -> f64| {
            huelle
                .ecken
                .iter()
                .map(f)
                .fold([f64::MAX, f64::MIN], |[a, b], w| [a.min(w), b.max(w)])
        };
        let seiten = [reicht(|e| e.x), reicht(|e| e.z)];
        let zahl = seiten.map(|[a, b]| ((b - a) / weite).ceil().max(1.0) as u32 + 1);
        let schritt = [0, 1].map(|i| (seiten[i][1] - seiten[i][0]) / f64::from(zahl[i] - 1));
        let n = (zahl[0] * zahl[1]) as usize;
        let mut grenzen = vec![[f64::MAX, f64::MIN]; n];
        for d in &huelle.dreiecke {
            let e = huelle.dreieck(*d);
            // Doppelte Fläche von oben gesehen, senkrechte Wände zählen nicht.
            let quer = |a: Vektor, b: Vektor, x: f64, z: f64| {
                (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x)
            };
            let ganz = quer(e[0], e[1], e[2].x, e[2].z);
            if ganz.abs() < 1e-12 {
                continue;
            }
            let bereich = |f: fn(&Vektor) -> f64, i: usize| {
                let w = e.map(|p| (f(&p) - seiten[i][0]) / schritt[i]);
                let klein = w.iter().fold(f64::MAX, |a, b| a.min(*b));
                let gross = w.iter().fold(f64::MIN, |a, b| a.max(*b));
                (klein - 1e-9).ceil().max(0.0) as u32
                    ..=((gross + 1e-9).floor().max(0.0) as u32).min(zahl[i] - 1)
            };
            for j in bereich(|p| p.z, 1) {
                for i in bereich(|p| p.x, 0) {
                    let x = seiten[0][0] + f64::from(i) * schritt[0];
                    let z = seiten[1][0] + f64::from(j) * schritt[1];
                    let g = [
                        quer(e[1], e[2], x, z) / ganz,
                        quer(e[2], e[0], x, z) / ganz,
                        quer(e[0], e[1], x, z) / ganz,
                    ];
                    if g.iter().any(|w| *w < -1e-9) {
                        continue;
                    }
                    let y = g.iter().zip(e).map(|(g, p)| g * p.y).sum::<f64>();
                    let platz = &mut grenzen[(j * zahl[0] + i) as usize];
                    *platz = [platz[0].min(y), platz[1].max(y)];
                }
            }
        }
        let (deck, umriss) = deck(huelle, &grenzen, zahl, |i, j| {
            [
                seiten[0][0] + f64::from(i) * schritt[0],
                seiten[1][0] + f64::from(j) * schritt[1],
            ]
        });
        Self {
            ecke: seiten.map(|s| s[0] as f32),
            schritt: schritt.map(|s| s as f32),
            zahl,
            steht: vec![1.0; deck.len()],
            deck,
            umriss,
            grenzen: grenzen
                .into_iter()
                .map(|[u, o]| {
                    if o - u > 2.0 * wand {
                        [(u + wand) as f32, (o - wand) as f32]
                    } else {
                        LEER
                    }
                })
                .collect(),
        }
    }

    /// Liegt ein Punkt in Trägerkoordinaten im Hohlraum? Rechnet wie der
    /// Shader: Zwischen vier Punkten mit Hohlraum linear, sonst ausserhalb.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn enthaelt(&self, p: Vektor) -> bool {
        let q = [p.x as f32, p.z as f32];
        let u = [0, 1].map(|i| (q[i] - self.ecke[i]) / self.schritt[i]);
        if (0..2).any(|i| u[i] < 0.0 || u[i] >= (self.zahl[i] - 1) as f32) {
            return false;
        }
        let (i, j) = (u[0] as u32, u[1] as u32);
        let (fx, fz) = (u[0].fract(), u[1].fract());
        let an = |a: u32, b: u32| self.grenzen[((j + b) * self.zahl[0] + i + a) as usize];
        let e = [an(0, 0), an(1, 0), an(0, 1), an(1, 1)];
        if e.iter().any(|g| g[0] > g[1]) {
            return false;
        }
        let g = |k: usize| {
            let vorn = e[0][k] + (e[1][k] - e[0][k]) * fx;
            let hinten = e[2][k] + (e[3][k] - e[2][k]) * fx;
            vorn + (hinten - vorn) * fz
        };
        let y = p.y as f32;
        y > g(0) && y < g(1)
    }

    /// Nach einem Schaden: `steht` nennt zu einem Ort `[x, z]` auf dem Umriss, welcher
    /// Anteil der Höhe des Schanzkleids dort noch dicht ist. Durch die Lücke läuft das Meer
    /// herein.
    pub fn schanzkleid(&mut self, steht: impl Fn([f32; 2]) -> f32) {
        self.steht = self.umriss.iter().map(|p| steht(*p)).collect();
    }

    /// Höhe über dem Deck, wenn der Punkt in Trägerkoordinaten innerhalb des Schanzkleids
    /// und nicht darunter liegt. `None` heisst daneben oder unter Deck.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn ueber_deck(&self, p: Vektor) -> Option<f32> {
        let q = [p.x as f32, p.z as f32];
        let u = [0, 1].map(|i| (q[i] - self.ecke[i]) / self.schritt[i]);
        if (0..2).any(|i| u[i] < 0.0 || u[i] >= (self.zahl[i] - 1) as f32) {
            return None;
        }
        let (i, j) = (u[0] as u32, u[1] as u32);
        let an = |a: u32, b: u32| self.deck[((j + b) * self.zahl[0] + i + a) as usize];
        let e = [an(0, 0), an(1, 0), an(0, 1), an(1, 1)];
        let [abstand, hoehe] = [0, 1].map(|k| {
            let vorn = e[0][k] + (e[1][k] - e[0][k]) * u[0].fract();
            let hinten = e[2][k] + (e[3][k] - e[2][k]) * u[0].fract();
            vorn + (hinten - vorn) * u[1].fract()
        });
        let ueber = p.y as f32 - hoehe;
        (abstand > SCHANZKLEID && ueber > -0.1).then_some(ueber)
    }

    /// Daten für die Grafikkarte. `ab` ist der Platz dieses Raums in einer
    /// Tafel, die sich mehrere Träger teilen.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn lage(&self, traeger: &Traegerlage, ab: u32) -> Trockenlage {
        let achse = |x: f64, y: f64, z: f64| traeger.drehung.drehen(Vektor::neu(x, y, z));
        let zeile = |a: Vektor| {
            let weg = -a.punkt(traeger.ursprung);
            [a.x as f32, a.y as f32, a.z as f32, weg as f32]
        };
        Trockenlage {
            zeilen: [
                zeile(achse(1.0, 0.0, 0.0)),
                zeile(achse(0.0, 1.0, 0.0)),
                zeile(achse(0.0, 0.0, 1.0)),
            ],
            ecke_je: [
                self.ecke[0],
                self.ecke[1],
                self.schritt[0].recip(),
                self.schritt[1].recip(),
            ],
            zahl_ab: [self.zahl[0], self.zahl[1], ab, 1],
        }
    }
}
