//! Wasser an Deck: Es kommt über die Bordwand, läuft mit der Neigung hin und her und
//! durch die Speigatten wieder ab.
//!
//! Gerechnet wird in den Achsen des Trägers auf einem Raster aus Wassersäulen. Zwischen
//! Nachbarn fliesst es, getrieben von der Schwere, die an Bord gerade gilt. Das reicht
//! für Schwappen und Ablaufen, einen brechenden Kamm zeigt es nicht.

use kern::raum::Vektor;

use crate::{querschnitt::meerwasser, wasserfeld::SCHWERE};

/// Beiwert für Überfall über eine Kante, in √m/s.
const UEBERFALL: f64 = 1.7;
/// Beiwert für den Durchfluss einer scharfkantigen Öffnung.
const DURCHFLUSS: f64 = 0.6;
/// Ein Kamm, der über das Schanzkleid bricht, fällt nicht dahinter senkrecht herunter. Dieser
/// Anteil fliegt weiter und verteilt sich so weit in m über das Deck, geschätzt.
const WIRFT: f64 = 0.5;
const WURF: f64 = 2.5;
/// Reibung am Deck, bremst dünne Schichten stärker, dimensionslos.
const REIBUNG: f64 = 0.012;
/// Dünner ist kein Wasser mehr, nur Nässe, in m.
const FILM: f64 = 0.0005;
/// In dieser Zeit in s trocknet nasses Holz.
const TROCKNET: f64 = 240.0;
/// So tief im Schiff muss die Schwere noch auf das Deck drücken, als Anteil. Steht das
/// Deck steiler, fällt das Wasser herunter.
const LIEGT_AB: f64 = 0.08;

/// Die Kante des Decks an einer Zelle.
#[derive(Clone, Debug, PartialEq)]
struct Rand {
    zelle: usize,
    /// Länge der Kante in m und Höhe des Schanzkleids über dem Deck.
    lang: f64,
    hoch: f64,
    /// Fläche der Speigatten an diesem Stück in m².
    gatt: f64,
    /// Zellen weiter innen, auf die ein brechender Kamm fällt.
    wurf: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deckwasser {
    /// Mitte der ersten Zelle, `[x, z]`, Kante der Zellen und Zahl in `x` und `z`.
    pub ecke: [f64; 2],
    pub weite: f64,
    pub zahl: [usize; 2],
    /// Höhe des Decks je Zelle, `None` ausserhalb.
    boden: Vec<Option<f64>>,
    /// Wassertiefe in m, Nässe von 0 bis 1 und Fluss zum Nachbarn in `x` und `z` in m²/s.
    tiefe: Vec<f64>,
    nass: Vec<f64>,
    fluss: Vec<[f64; 2]>,
    rand: Vec<Rand>,
    /// Bis zu dieser Höhe über dem Deck hält das nächste Schanzkleid das Meer ab, in m.
    haelt: Vec<f64>,
    /// Höhe des unversehrten Schanzkleids in m.
    bordwand: f64,
    /// Steht irgendwo Wasser?
    da: bool,
    /// Das Meer um das Deck im letzten Schritt.
    meer: Option<Meeresebene>,
}

/// Gewicht des Wassers an Deck.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decklast {
    /// In kg, ohne das, was auch das Meer darüber schon wiegt.
    pub masse: f64,
    pub schwerpunkt: Vektor,
    /// Meer, das neben dem Schanzkleid höher steht als das Wasser an Deck, in kg. Es drückt
    /// aussen bis zur Welle, aber nicht auf das Deck. Der Auftrieb eines Rumpfs, der am Deck
    /// endet, kennt nur das eine mit dem anderen, darum hebt diese Masse das Schiff.
    pub verdraengt: f64,
    pub mitte: Vektor,
}

impl Deckwasser {
    /// `deck` gibt zu `[x, z]` die Höhe, `None` neben dem Deck. `bordwand` ist die Höhe
    /// des Schanzkleids darüber, `gatt` der Anteil seiner Länge mit einem Spalt von
    /// `spalt` m Höhe am Deck.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    #[expect(clippy::cast_precision_loss)]
    pub fn neu(
        [von, bis]: [[f64; 2]; 2],
        weite: f64,
        deck: impl Fn([f64; 2]) -> Option<f64>,
        bordwand: f64,
        (gatt, spalt): (f64, f64),
    ) -> Self {
        let zahl = [0, 1].map(|i| ((bis[i] - von[i]) / weite).ceil().max(1.0) as usize);
        let ecke = von.map(|w| w + 0.5 * weite);
        let boden: Vec<Option<f64>> = (0..zahl[0] * zahl[1])
            .map(|i| {
                let (s, z) = ((i % zahl[0]) as f64, (i / zahl[0]) as f64);
                deck([ecke[0] + s * weite, ecke[1] + z * weite])
            })
            .collect();
        let mut s = Self {
            ecke,
            weite,
            zahl,
            tiefe: vec![0.0; boden.len()],
            nass: vec![0.0; boden.len()],
            fluss: vec![[0.0; 2]; boden.len()],
            haelt: vec![bordwand; boden.len()],
            boden,
            rand: Vec::new(),
            bordwand,
            da: false,
            meer: None,
        };
        for i in (0..s.boden.len()).filter(|i| s.boden[*i].is_some()) {
            let nachbarn = s.nachbarn(i);
            let offen = nachbarn.iter().filter(|n| n.is_none()).count();
            if offen > 0 {
                let lang = offen as f64 * weite;
                s.rand.push(Rand {
                    zelle: i,
                    lang,
                    hoch: bordwand,
                    gatt: lang * gatt * spalt,
                    // Quer zum Schiff, an Bug und Heck längs.
                    wurf: [(2, 3), (3, 2), (0, 1), (1, 0)]
                        .into_iter()
                        .find(|(aussen, _)| nachbarn[*aussen].is_none())
                        .map(|(_, innen)| {
                            std::iter::successors(s.nachbarn(i)[innen], |n| s.nachbarn(*n)[innen])
                                .take((WURF / weite) as usize)
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }
        s
    }

    /// Nachbarn mit Deck: vor, zurück, nach Steuerbord, nach Backbord.
    fn nachbarn(&self, i: usize) -> [Option<usize>; 4] {
        let (s, z) = (i % self.zahl[0], i / self.zahl[0]);
        [
            (s + 1 < self.zahl[0]).then_some(i + 1),
            (s > 0).then(|| i - 1),
            (z + 1 < self.zahl[1]).then_some(i + self.zahl[0]),
            (z > 0).then(|| i - self.zahl[0]),
        ]
        .map(|n| n.filter(|n| self.boden[*n].is_some()))
    }

    #[expect(clippy::cast_precision_loss)]
    fn ort(&self, i: usize) -> Vektor {
        let (s, z) = ((i % self.zahl[0]) as f64, (i / self.zahl[0]) as f64);
        Vektor::neu(
            self.ecke[0] + s * self.weite,
            self.boden[i].unwrap_or(0.0),
            self.ecke[1] + z * self.weite,
        )
    }

    /// Wassertiefe in m und Nässe je Zelle, zeilenweise mit `x` am schnellsten.
    pub fn zellen(&self) -> impl Iterator<Item = [f64; 2]> {
        self.tiefe.iter().zip(&self.nass).map(|(t, n)| [*t, *n])
    }

    /// Höhe des Decks je Zelle in den Achsen des Trägers, `None` daneben.
    #[must_use]
    pub fn boden(&self) -> &[Option<f64>] {
        &self.boden
    }

    /// Ist oder war hier kürzlich Wasser?
    #[must_use]
    pub fn feucht(&self) -> bool {
        self.da || self.nass.iter().any(|n| *n > 0.0)
    }

    /// Wassertiefe an einem Ort in m.
    #[must_use]
    pub fn tiefe_bei(&self, ort: [f64; 2]) -> f64 {
        self.zelle_bei(ort).map_or(0.0, |i| self.tiefe[i])
    }

    /// Wie hoch das Meer im letzten Schritt über einem Ort des Trägers stand, in m und
    /// negativ darunter. Aus wenigen Orten entlang beider Seiten, dafür billig.
    ///
    /// Hinter dem Schanzkleid steht es nicht, auch wenn eine Welle daneben höher ist als das
    /// Deck. Dort zählt [`Self::tiefe_bei`], bis das Deck so voll ist wie das Meer daneben.
    #[must_use]
    pub fn meer_ueber(&self, ort: Vektor) -> f64 {
        let Some(m) = self.meer else {
            return f64::NEG_INFINITY;
        };
        let see = m.ueber(ort);
        let an_deck = self.zelle_bei([ort.x, ort.z]).and_then(|i| {
            let ueber = ort.y - self.boden[i]?;
            (ueber > -0.1).then_some(self.tiefe[i] - ueber)
        });
        match an_deck {
            Some(innen) if innen + 0.05 < see => see.min(0.0),
            _ => see,
        }
    }

    /// Wie hoch über dem Deck das Schanzkleid das Meer abhält, in m. Je voller das Deck,
    /// desto weniger, und wo es bis zur Kante steht, gehört es zum Meer.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn haelt_ab(&self) -> f64 {
        let voll = self.rand.iter().map(|r| self.tiefe[r.zelle]).sum::<f64>()
            / self.rand.len().max(1) as f64;
        self.bordwand * (2.0 - 2.0 * voll / self.bordwand.max(1e-6)).clamp(0.0, 1.0)
    }

    /// Nach einem Schaden: `steht` nennt zu einem Ort `[x, z]` am Rand des Decks, welcher
    /// Anteil der Höhe des Schanzkleids dort noch dicht ist. Wie
    /// [`crate::trocken::Trockenraum::schanzkleid`].
    pub fn schanzkleid(&mut self, steht: impl Fn([f64; 2]) -> f64) {
        for i in 0..self.rand.len() {
            let p = self.ort(self.rand[i].zelle);
            self.rand[i].hoch = self.bordwand * steht([p.x, p.z]);
        }
        for i in 0..self.haelt.len() {
            let p = self.ort(i);
            let weg = |r: &Rand| {
                let q = self.ort(r.zelle);
                (q.x - p.x).hypot(q.z - p.z)
            };
            let nah = (self.rand.iter()).min_by(|a, b| weg(a).total_cmp(&weg(b)));
            self.haelt[i] = nah.map_or(0.0, |r| r.hoch);
        }
    }

    /// Nässe an einem Ort von 0 bis 1.
    #[must_use]
    pub fn nass_bei(&self, ort: [f64; 2]) -> f64 {
        self.zelle_bei(ort).map_or(0.0, |i| self.nass[i])
    }

    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn zelle_bei(&self, ort: [f64; 2]) -> Option<usize> {
        let [s, z] = [0, 1].map(|i| (ort[i] - self.ecke[i]) / self.weite + 0.5);
        if s < 0.0 || z < 0.0 {
            return None;
        }
        let (s, z) = (s as usize, z as usize);
        (s < self.zahl[0] && z < self.zahl[1]).then_some(z * self.zahl[0] + s)
    }

    /// Nimmt an einem Ort Wasser weg, etwa durch eine offene Luke. Zurück kommt die
    /// Menge in m³, höchstens `menge`.
    pub fn ablassen(&mut self, ort: [f64; 2], menge: f64) -> f64 {
        let je = self.weite * self.weite;
        let (mut weg, mut rest) = (0.0, menge);
        for i in 0..self.tiefe.len() {
            let o = self.ort(i);
            if self.tiefe[i] > FILM && (o.x - ort[0]).hypot(o.z - ort[1]) < 1.5 * self.weite {
                let nimmt = rest.min(self.tiefe[i] * je);
                self.tiefe[i] -= nimmt / je;
                weg += nimmt;
                rest -= nimmt;
            }
        }
        weg
    }

    /// Nimmt aus den Zellen, für die `drin` gilt, diesen Anteil des Wassers weg, etwa wo es
    /// in einen Schacht fällt oder durch Nähte sickert. Zurück kommt die Menge in m³.
    pub fn abziehen(&mut self, drin: impl Fn([f64; 2]) -> bool, anteil: f64) -> f64 {
        if !self.da {
            return 0.0;
        }
        let mut weg = 0.0;
        for i in 0..self.tiefe.len() {
            let o = self.ort(i);
            if self.tiefe[i] > FILM && drin([o.x, o.z]) {
                let nimmt = self.tiefe[i] * anteil.clamp(0.0, 1.0);
                self.tiefe[i] -= nimmt;
                weg += nimmt;
            }
        }
        weg * self.weite * self.weite
    }

    /// Ein Schritt. `schwere` gilt an Bord, in den Achsen des Trägers, siehe
    /// [`crate::bord::Bordbewegung`]. `see` sagt, wie hoch das Meer über einem Ort des
    /// Trägers steht, in m und negativ darunter. Sie wird nur an wenigen Orten gefragt.
    pub fn schritt(&mut self, schwere: Vektor, see: impl Fn(Vektor) -> f64, dt: f64) -> Decklast {
        let see = Meeresebene::neu(self, see);
        self.meer = Some(see);
        let kommt = |r: &Rand| see.ueber(self.ort(r.zelle)) > 0.0;
        if !self.da && !self.rand.iter().any(kommt) {
            for n in self.nass.iter_mut().filter(|n| **n > 0.0) {
                *n = (*n - dt / TROCKNET).max(0.0);
            }
            return Decklast::default();
        }
        let drueckt = -schwere.y;
        if drueckt < LIEGT_AB * SCHWERE {
            // Fast senkrecht oder kopfüber hält sich nichts mehr.
            self.tiefe.fill(0.0);
            self.fluss.fill([0.0; 2]);
        }
        self.fliessen(schwere, dt);
        self.ueber_den_rand(&see, dt);
        self.wiegen(&see, dt)
    }

    /// Fluss zwischen den Säulen, nie mehr, als in einer steht.
    fn fliessen(&mut self, schwere: Vektor, dt: f64) {
        let lage = |s: &Self, i: usize| {
            let p = s.ort(i);
            -(schwere.x * p.x + schwere.y * (p.y + s.tiefe[i]) + schwere.z * p.z)
        };
        let mut hinaus = vec![0.0; self.tiefe.len()];
        for i in 0..self.tiefe.len() {
            let [vor, _, quer, _] = self.nachbarn(i);
            for (achse, n) in [(0, vor), (1, quer)] {
                let Some(n) = n.filter(|_| self.boden[i].is_some()) else {
                    self.fluss[i][achse] = 0.0;
                    continue;
                };
                let faellt = lage(self, i) - lage(self, n);
                // Die Seite, von der es kommt, bestimmt die Tiefe.
                let h = self.tiefe[if faellt > 0.0 { i } else { n }];
                if h <= FILM {
                    self.fluss[i][achse] = 0.0;
                    continue;
                }
                let q = self.fluss[i][achse] + dt * h * faellt / self.weite;
                let bremst = 1.0 + dt * REIBUNG * SCHWERE * q.abs() / h.powf(7.0 / 3.0) * 0.1;
                self.fluss[i][achse] = q / bremst;
                hinaus[if q > 0.0 { i } else { n }] += q.abs() / bremst;
            }
        }
        // Eine Säule gibt höchstens ihren Inhalt her.
        let anteil: Vec<f64> = hinaus
            .iter()
            .zip(&self.tiefe)
            .map(|(q, h)| {
                if *q > 0.0 {
                    (h * self.weite / (q * dt)).min(1.0)
                } else {
                    1.0
                }
            })
            .collect();
        for i in 0..self.tiefe.len() {
            for (achse, n) in [(0, i + 1), (1, i + self.zahl[0])] {
                let q = self.fluss[i][achse];
                if q != 0.0 {
                    let q = q * anteil[if q > 0.0 { i } else { n }];
                    self.fluss[i][achse] = q;
                    self.tiefe[i] -= q * dt / self.weite;
                    self.tiefe[n] += q * dt / self.weite;
                }
            }
        }
    }

    fn ueber_den_rand(&mut self, see: &Meeresebene, dt: f64) {
        let je = self.weite * self.weite;
        for r in &self.rand {
            let aussen = see.ueber(self.ort(r.zelle));
            let innen = self.tiefe[r.zelle];
            // Über die Kante des Schanzkleids.
            let ueberfall = |h: f64| UEBERFALL * h.max(0.0).powf(1.5) * r.lang;
            let bricht = ueberfall(aussen - r.hoch);
            let mut q = bricht - ueberfall(innen - r.hoch);
            // Durch die Speigatten, hinaus oder herein.
            let gefaelle = aussen.max(0.0) - innen;
            let tempo = (2.0 * SCHWERE * gefaelle.abs()).sqrt().copysign(gefaelle);
            q += DURCHFLUSS * r.gatt * tempo;
            // Nicht weiter als bis zum Ausgleich.
            let neu = innen + q * dt / je;
            let ziel = aussen.max(0.0);
            self.tiefe[r.zelle] = if q > 0.0 {
                neu.min(ziel.max(innen))
            } else {
                neu.max(ziel.min(innen))
            };
            let dazu = self.tiefe[r.zelle] - innen;
            if bricht > 0.0 && dazu > 0.0 && !r.wurf.is_empty() {
                let fliegt = WIRFT * dazu * (bricht / q).min(1.0);
                self.tiefe[r.zelle] -= fliegt;
                #[expect(clippy::cast_precision_loss)]
                let je_zelle = fliegt / r.wurf.len() as f64;
                for i in &r.wurf {
                    self.tiefe[*i] += je_zelle;
                }
            }
        }
    }

    fn wiegen(&mut self, see: &Meeresebene, dt: f64) -> Decklast {
        let je = self.weite * self.weite;
        let mut last = Decklast::default();
        self.da = false;
        for i in 0..self.tiefe.len() {
            let h = self.tiefe[i];
            self.nass[i] = if h > FILM {
                self.da = true;
                1.0
            } else {
                (self.nass[i] - dt / TROCKNET).max(0.0)
            };
            if self.boden[i].is_none() {
                continue;
            }
            // Steht das Meer über dem Deck, drückt es im Auftrieb schon mit.
            let p = self.ort(i);
            let aussen = see.ueber(p).max(0.0);
            // Über der Kante hält nichts mehr das Meer vom Deck ab.
            let fehlt = aussen.min(self.haelt[i]) - h;
            if fehlt > 0.0 {
                let m = fehlt * je * meerwasser();
                last.verdraengt += m;
                last.mitte += (p + Vektor::neu(0.0, h + 0.5 * fehlt, 0.0)) * m;
            }
            let mehr = (h - aussen).max(0.0);
            if mehr > 0.0 {
                let m = mehr * je * meerwasser();
                last.masse += m;
                last.schwerpunkt += (p + Vektor::neu(0.0, 0.5 * h, 0.0)) * m;
            }
        }
        if last.masse > 0.0 {
            last.schwerpunkt = last.schwerpunkt * (1.0 / last.masse);
        }
        if last.verdraengt > 0.0 {
            last.mitte = last.mitte * (1.0 / last.verdraengt);
        }
        last
    }
}

/// Höhe des Meers über dem Deck, aus wenigen Orten entlang beider Seiten.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Meeresebene {
    x: [f64; 2],
    z: [f64; 2],
    /// Höhe des Decks im Mittel, dort ist gemessen.
    y: f64,
    werte: [[f64; 2]; Self::ORTE],
}

impl Meeresebene {
    const ORTE: usize = 7;

    #[expect(clippy::cast_precision_loss)]
    fn neu(d: &Deckwasser, see: impl Fn(Vektor) -> f64) -> Self {
        let weit = [0, 1].map(|i| (d.zahl[i].max(2) - 1) as f64 * d.weite);
        let [x, z] = [0, 1].map(|i| [d.ecke[i], weit[i]]);
        let hoehen = || d.boden.iter().flatten();
        let y = hoehen().sum::<f64>() / hoehen().count().max(1) as f64;
        let werte = std::array::from_fn(|k| {
            let t = k as f64 / (Self::ORTE - 1) as f64;
            [0.0, 1.0].map(|s| see(Vektor::neu(x[0] + t * x[1], y, z[0] + s * z[1])))
        });
        Self { x, z, y, werte }
    }

    /// Wie hoch das Meer über `p` steht. Quer zum Träger gilt dieselbe Neigung.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    #[expect(clippy::cast_precision_loss)]
    fn ueber(&self, p: Vektor) -> f64 {
        let t = ((p.x - self.x[0]) / self.x[1]).clamp(0.0, 1.0) * (Self::ORTE - 1) as f64;
        let i = (t as usize).min(Self::ORTE - 2);
        let s = ((p.z - self.z[0]) / self.z[1]).clamp(0.0, 1.0);
        let [a, b] = [self.werte[i], self.werte[i + 1]].map(|w| w[0] + (w[1] - w[0]) * s);
        a + (b - a) * (t - i as f64) - (p.y - self.y)
    }
}
