//! Wie hoch Wasser in Senken steht, wenn der Boden es verschluckt.
//!
//! Regen läuft bergab und verliert sich dabei im Boden. Was in einer Senke ankommt, staut
//! sich so weit, bis ihre nasse Fläche ebenso viel versickern lässt. Reicht der Platz bis
//! zum Überlauf nicht, läuft der Rest in die nächste Senke. Grosse Senken ohne Abfluss
//! bleiben darum bis auf ihre tiefste Stelle trocken.

use crate::abfluss::versatz;

/// Auf dieser Strecke verschluckt der Waldboden rund zwei Drittel des Wassers, in m [V].
const WEG: f32 = 8.0;
/// Jeder m² Zufluss hält so viele m² unter Wasser: starker Regen geteilt durch das, was
/// der Grund einer Senke schluckt [V].
const ANTEIL: f32 = 0.12;
/// Flachere Senken unterbrechen den Lauf des Wassers nicht, in m.
const SCHLUCKT: f32 = 0.25;

const KEINES: u32 = u32::MAX;

/// Wasser in den Senken eines Rasters.
pub struct Senken {
    /// Wassertiefe je Zelle in m
    pub tiefe: Vec<f32>,
    /// Tiefste Zellen der Senken, aus denen nichts überläuft
    pub schlucken: Vec<u32>,
}

/// Verbundene Zellen unter der gerade erreichten Höhe.
#[derive(Default)]
struct Becken {
    /// Von unten nach oben. Leer, wenn das Wasser den Rand des Rasters erreicht.
    zellen: Vec<u32>,
    /// Zufluss in m²
    zu: f32,
    offen: bool,
    /// Der Zufluss reicht nicht bis hierher.
    ruht: bool,
    /// Solange es ruht: Zellen und Zufluss der Teilsenke, die noch Platz hat
    platz: (Vec<u32>, f32),
    schlucken: Vec<u32>,
}

struct Rechnung<'a> {
    h: &'a [f32],
    zelle: f32,
    tiefe: Vec<f32>,
}

impl Rechnung<'_> {
    /// Füllt `zellen` mit `zu` m² Zufluss. Wahr, wenn alle unter Wasser stehen.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn fuellen(&mut self, zellen: &[u32], zu: f32) -> bool {
        let nass = (ANTEIL * zu / (self.zelle * self.zelle)) as usize;
        if nass >= zellen.len() {
            return true;
        }
        let spiegel = self.h[zellen[nass] as usize];
        self.bis(&zellen[..nass], spiegel);
        false
    }

    fn bis(&mut self, zellen: &[u32], spiegel: f32) {
        for k in zellen {
            let k = *k as usize;
            self.tiefe[k] = self.tiefe[k].max(spiegel - self.h[k]);
        }
    }

    /// Ab der Höhe `hier`: Steigt das Wasser im Becken noch weiter?
    fn pruefen(&mut self, b: &mut Becken) {
        if b.offen || b.ruht || self.fuellen(&b.zellen, b.zu) {
            return;
        }
        b.ruht = true;
        b.platz = (b.zellen.clone(), b.zu);
        b.schlucken = vec![b.zellen[0]];
    }

    /// Mehr Zufluss für ein ruhendes Becken.
    fn dazu(&mut self, b: &mut Becken, mehr: f32) {
        b.zu += mehr;
        b.platz.1 += mehr;
        let (zellen, zu) = std::mem::take(&mut b.platz);
        if !self.fuellen(&zellen, zu) {
            b.platz = (zellen, zu);
        } else if self.fuellen(&b.zellen, b.zu) {
            b.ruht = false;
            b.schlucken.clear();
        } else {
            b.platz = (b.zellen.clone(), b.zu);
            b.schlucken.truncate(1);
        }
    }

    /// Zwei Becken treffen sich auf der Höhe `sattel`.
    fn vereinen(&mut self, mut a: Becken, mut b: Becken, sattel: f32, rang: &[u32]) -> Becken {
        let tief = |b: &Becken| {
            let genug = |k: &&u32| sattel - self.h[**k as usize] > SCHLUCKT;
            b.schlucken
                .iter()
                .filter(genug)
                .copied()
                .collect::<Vec<_>>()
        };
        if a.offen || b.offen {
            let mut schlucken = Vec::new();
            for b in [&a, &b] {
                if b.offen {
                    schlucken.extend(&b.schlucken);
                } else if b.ruht {
                    schlucken.extend(tief(b));
                }
            }
            for b in [&a, &b] {
                if !b.offen && !b.ruht {
                    self.bis(&b.zellen, sattel);
                }
            }
            return Becken {
                offen: true,
                schlucken,
                ..Becken::default()
            };
        }
        if a.ruht != b.ruht {
            // Das volle läuft in das andere über.
            let (voll, leer) = if a.ruht { (&b, &mut a) } else { (&a, &mut b) };
            self.bis(&voll.zellen, sattel);
            #[expect(clippy::cast_precision_loss)]
            let bleibt = voll.zellen.len() as f32 * self.zelle * self.zelle / ANTEIL;
            self.dazu(leer, (voll.zu - bleibt).max(0.0));
            let gab = voll.zu.min(bleibt);
            // Gezählt wird unten der ganze Zufluss beider.
            leer.zu -= voll.zu - gab;
        }
        let ruht = a.ruht || b.ruht;
        let schlucken = if ruht {
            let mut s = tief(&a);
            s.extend(tief(&b));
            s
        } else {
            Vec::new()
        };
        let platz = match (a.ruht, b.ruht) {
            (true, true) if b.platz.1 > a.platz.1 => b.platz,
            (false, true) => b.platz,
            _ => a.platz,
        };
        let (mut zellen, klein) = if a.zellen.len() > b.zellen.len() {
            (a.zellen, b.zellen)
        } else {
            (b.zellen, a.zellen)
        };
        zellen.extend(klein);
        zellen.sort_by_key(|k| rang[*k as usize]);
        Becken {
            zellen,
            zu: a.zu + b.zu,
            offen: false,
            ruht,
            platz,
            schlucken,
        }
    }
}

/// `h` in m, `land` falsch am Rand, wo alles abläuft. `quelle` ist die Fläche in m², deren
/// Regen in der Zelle beginnt.
pub fn senken(
    h: &[f32],
    land: &[bool],
    n: usize,
    zelle: f32,
    quelle: impl Fn(usize) -> f32,
) -> Senken {
    let nachbarn = versatz(n);
    #[expect(clippy::cast_possible_truncation)]
    let mut folge: Vec<u32> = (0..h.len() as u32).filter(|k| land[*k as usize]).collect();
    folge.sort_by(|a, b| h[*a as usize].total_cmp(&h[*b as usize]));
    let mut rang = vec![KEINES; h.len()];
    for (r, k) in (0..).zip(&folge) {
        rang[*k as usize] = r;
    }
    // Von oben nach unten: Jede Zelle gibt ihr Wasser dem steilsten tieferen Nachbarn.
    let mut zu = vec![0.0_f32; h.len()];
    for k in folge.iter().rev().map(|k| *k as usize) {
        zu[k] += quelle(k);
        let mut ziel = (0.0, k, 1.0);
        for (i, v) in nachbarn.iter().enumerate() {
            let m = k.wrapping_add_signed(*v);
            let l = if i < 4 { 1.0 } else { std::f32::consts::SQRT_2 };
            let fall = (h[k] - h[m]) / l;
            if fall > ziel.0 {
                ziel = (fall, m, l);
            }
        }
        if ziel.1 != k {
            zu[ziel.1] += zu[k] * (-ziel.2 * zelle / WEG).exp();
            zu[k] = 0.0;
        }
    }
    let mut r = Rechnung {
        h,
        zelle,
        tiefe: vec![0.0; h.len()],
    };
    let mut becken: Vec<Option<Becken>> = Vec::new();
    // Zu welchem Becken eine Zelle gehört, über seine Nachfolger.
    let mut von = vec![KEINES; h.len()];
    let mut nach: Vec<u32> = Vec::new();
    let mut schlucken = Vec::new();
    for k in &folge {
        let i = *k as usize;
        let mut hier: Vec<u32> = Vec::new();
        let mut rand = false;
        for v in &nachbarn {
            let m = i.wrapping_add_signed(*v);
            if !land[m] {
                rand = true;
            } else if von[m] != KEINES {
                let mut b = von[m];
                while nach[b as usize] != b {
                    nach[b as usize] = nach[nach[b as usize] as usize];
                    b = nach[b as usize];
                }
                if !hier.contains(&b) {
                    hier.push(b);
                }
            }
        }
        let mut neu: Option<Becken> = rand.then(|| Becken {
            offen: true,
            ..Becken::default()
        });
        for nr in &hier {
            let mut b = becken[*nr as usize].take().expect("ein Becken");
            r.pruefen(&mut b);
            neu = Some(match neu {
                None => b,
                Some(a) => r.vereinen(a, b, h[i], &rang),
            });
        }
        let mut b = neu.unwrap_or_default();
        b.zu += zu[i];
        if !b.offen {
            b.zellen.push(*k);
        }
        #[expect(clippy::cast_possible_truncation)]
        let nr = hier.first().copied().unwrap_or(becken.len() as u32);
        if hier.is_empty() {
            becken.push(None);
            nach.push(nr);
        }
        for alt in &hier {
            nach[*alt as usize] = nr;
        }
        von[i] = nr;
        becken[nr as usize] = Some(b);
    }
    for b in becken.into_iter().flatten() {
        schlucken.extend(b.schlucken);
    }
    Senken {
        tiefe: r.tiefe,
        schlucken,
    }
}
