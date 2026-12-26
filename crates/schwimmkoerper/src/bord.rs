//! Menschen und lose Dinge auf einem bewegten Träger, gerechnet in dessen
//! Koordinaten.
//!
//! Fahrt, Ort und Entfernung vom Weltursprung kommen hier nicht vor. Die
//! Bewegung des Trägers wirkt nur als [`Bordbewegung`], also als örtliche
//! Schwere mit den Trägheitsanteilen eines beschleunigten und drehenden Bezugs.

use kern::raum::{Drehung, Vektor};

use bauteile::mathe::einheit;

use crate::{
    koerper::{DAUER, Last, Zustand},
    wasserfeld::SCHWERE,
};

/// Bewegung des Trägers während eines Schritts, in seinen Achsen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bordbewegung {
    /// Schwere abzüglich der Beschleunigung des Koordinatenursprungs.
    pub schwere: Vektor,
    pub omega: Vektor,
    /// Winkelbeschleunigung.
    pub alpha: Vektor,
}

impl Bordbewegung {
    /// Ruhender Boden mit fester Neigung.
    #[must_use]
    pub fn ruhend(drehung: Drehung) -> Self {
        Self {
            schwere: drehung.umgekehrt().drehen(Vektor::neu(0.0, -SCHWERE, 0.0)),
            ..Self::default()
        }
    }

    /// Mittlere Bewegung zwischen zwei aufeinanderfolgenden Zuständen.
    /// `schwerpunkt` ist der des Trägers in seinen eigenen Koordinaten.
    #[must_use]
    pub fn zwischen(schwerpunkt: Vektor, vorher: &Zustand, nachher: &Zustand) -> Self {
        let (a, b) = (&vorher.bewegung, &nachher.bewegung);
        let innen =
            |v: Vektor| (a.drehung.umgekehrt().drehen(v) + b.drehung.umgekehrt().drehen(v)) * 0.5;
        let omega = innen((a.omega + b.omega) * 0.5);
        let alpha = innen((b.omega - a.omega) * (1.0 / DAUER));
        let unten = innen((b.v - a.v) * (1.0 / DAUER) + Vektor::neu(0.0, SCHWERE, 0.0));
        // Vom Schwerpunkt zum Ursprung der Trägerkoordinaten.
        let r = -schwerpunkt;
        Self {
            schwere: -(unten + alpha.kreuz(r) + omega.kreuz(omega.kreuz(r))),
            omega,
            alpha,
        }
    }

    /// Beschleunigung eines freien Körpers am Ort `r` mit dem Tempo `v`, beide
    /// gegenüber dem Träger.
    #[must_use]
    pub fn an(&self, r: Vektor, v: Vektor) -> Vektor {
        self.schwere
            - self.alpha.kreuz(r)
            - self.omega.kreuz(self.omega.kreuz(r))
            - self.omega.kreuz(v) * 2.0
    }
}

/// Worauf man steht.
pub trait Boden {
    /// Höhe der Oberfläche, `None` daneben und über Öffnungen.
    fn hoehe(&self, x: f64, z: f64) -> Option<f64>;

    fn normale(&self, x: f64, z: f64) -> Vektor;

    /// Abstand zur Wand oder Brüstung und ihre Normale nach innen. Positiv ist innen.
    fn wand(&self, ort: Vektor) -> Option<(f64, Vektor)>;
}

/// Unbegrenzte ebene Fläche auf Höhe 0, für Prüfungen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ebene;

impl Boden for Ebene {
    fn hoehe(&self, _: f64, _: f64) -> Option<f64> {
        Some(0.0)
    }
    fn normale(&self, _: f64, _: f64) -> Vektor {
        Vektor::neu(0.0, 1.0, 0.0)
    }
    fn wand(&self, _: Vektor) -> Option<(f64, Vektor)> {
        None
    }
}

/// Rechteckige Plattform mit Brüstung ringsum, gemessen ab ihrer Mitte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plattform {
    /// Halbe Länge und halbe Breite.
    pub halb: [f64; 2],
    pub hoehe: f64,
    /// Höhe der Brüstung, 0 für einen offenen Rand.
    pub bruestung: f64,
}

impl Boden for Plattform {
    fn hoehe(&self, x: f64, z: f64) -> Option<f64> {
        (x.abs() <= self.halb[0] && z.abs() <= self.halb[1]).then_some(self.hoehe)
    }

    fn normale(&self, _: f64, _: f64) -> Vektor {
        Vektor::neu(0.0, 1.0, 0.0)
    }

    fn wand(&self, ort: Vektor) -> Option<(f64, Vektor)> {
        if !(0.0..self.bruestung).contains(&(ort.y - self.hoehe).max(0.0)) {
            return None;
        }
        let [x, z] = [self.halb[0] - ort.x.abs(), self.halb[1] - ort.z.abs()];
        Some(if x < z {
            (x, Vektor::neu(-ort.x.signum(), 0.0, 0.0))
        } else {
            (z, Vektor::neu(0.0, 0.0, -ort.z.signum()))
        })
    }
}

/// Lose Kiste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kiste {
    /// Halbe Kanten in m.
    pub halb: Vektor,
    pub masse: f64,
    pub haften: f64,
    pub gleiten: f64,
    pub ort: Vektor,
    pub drehung: Drehung,
    pub v: Vektor,
    pub omega: Vektor,
    /// Zahl der ruhigen Schritte. Ab [`RUHE`] liegt die Kiste fest, bis die
    /// Kräfte ihre Haftung oder ihre Standfläche überfordern.
    pub ruhig: u32,
}

/// Schritte ohne Bewegung, bis ein Körper ruht.
pub const RUHE: u32 = 24;
const TEILSCHRITTE: u32 = 4;
const DURCHLAEUFE: u32 = 24;
/// So tief darf eine Ecke eindringen, ohne dass der Löser sie hebt, in m.
const SPIEL: f64 = 0.0005;

struct Kontakt {
    arm: Vektor,
    normale: Vektor,
    quer: [Vektor; 2],
    abstand: f64,
    /// Gesammelte Stösse entlang der Normalen und quer dazu.
    stoss: [f64; 3],
}

impl Kiste {
    /// Kiste mit der Unterseite auf dem Boden, so gedreht, dass sie aufliegt.
    #[must_use]
    pub fn auf(boden: &dyn Boden, x: f64, z: f64, halb: Vektor, masse: f64) -> Self {
        let n = boden.normale(x, z);
        let hoch = Vektor::neu(0.0, 1.0, 0.0);
        let achse = hoch.kreuz(n);
        let drehung = Drehung::um(achse, achse.laenge().atan2(n.y));
        let mitte = Vektor::neu(x, boden.hoehe(x, z).unwrap_or(0.0), z);
        Self {
            halb,
            masse,
            // Holz auf nassem Holz, Startwerte bis zum Stoffsystem.
            haften: 0.5,
            gleiten: 0.35,
            ort: mitte + n * halb.y,
            drehung,
            v: Vektor::NULL,
            omega: Vektor::NULL,
            ruhig: 0,
        }
    }

    #[must_use]
    pub const fn ruht(&self) -> bool {
        self.ruhig >= RUHE
    }

    /// Ecken und dazu Punkte auf den vier stehenden Kanten. Ohne sie fände die
    /// Oberkante einer Brüstung an einer hohen Kiste keinen Halt.
    fn ecken(&self) -> impl Iterator<Item = Vektor> {
        const LAGEN: u8 = 5;
        let (h, d) = (self.halb, self.drehung);
        (0..4 * LAGEN).map(move |i| {
            let z = |bit: u8, h: f64| if i >> bit & 1 == 1 { h } else { -h };
            let hoch = 2.0 * f64::from(i / 4) / f64::from(LAGEN - 1) - 1.0;
            d.drehen(Vektor::neu(z(0, h.x), h.y * hoch, z(1, h.z)))
        })
    }

    fn kontakte(&self, boden: &dyn Boden, reichweite: f64) -> Vec<Kontakt> {
        let mut kontakte = Vec::new();
        for arm in self.ecken() {
            let p = self.ort + arm;
            let mut dazu = |abstand: f64, normale: Vektor| {
                if abstand < reichweite {
                    let hilfe = if normale.x.abs() < 0.7 {
                        Vektor::neu(1.0, 0.0, 0.0)
                    } else {
                        Vektor::neu(0.0, 0.0, 1.0)
                    };
                    let a = einheit(normale.kreuz(hilfe));
                    kontakte.push(Kontakt {
                        arm,
                        normale,
                        quer: [a, normale.kreuz(a)],
                        abstand,
                        stoss: [0.0; 3],
                    });
                }
            };
            if let Some(h) = boden.hoehe(p.x, p.z) {
                let n = boden.normale(p.x, p.z);
                let abstand = (p.y - h) * n.y;
                if abstand > -0.2 {
                    dazu(abstand, n);
                }
            }
            if let Some((abstand, n)) = boden.wand(p) {
                dazu(abstand, n);
            }
        }
        kontakte
    }

    /// Hält die Haftung die Kiste, und trifft die Last ihre Standfläche?
    #[must_use]
    pub fn haelt(&self, boden: &dyn Boden, an_bord: &Bordbewegung) -> bool {
        let last = an_bord.an(self.ort, Vektor::NULL);
        let kontakte: Vec<Kontakt> = self
            .kontakte(boden, 0.006)
            .into_iter()
            .filter(|k| k.normale.y > 0.5)
            .collect();
        if kontakte.len() < 3 {
            return false;
        }
        let n = einheit(kontakte.iter().fold(Vektor::NULL, |s, k| s + k.normale));
        let druck = -last.punkt(n);
        if druck <= 0.0 || (last + n * druck).laenge() > self.haften * druck {
            return false;
        }
        // Durchstosspunkt der Last in der Standebene, bezogen auf die Ecken.
        let tiefe = -kontakte.iter().map(|k| k.arm.punkt(n)).sum::<f64>() / kontakte.len() as f64;
        let fuss = last * (tiefe / druck);
        let mut ecken: Vec<[f64; 2]> = kontakte
            .iter()
            .map(|k| {
                let r = k.arm - fuss;
                [r.punkt(kontakte[0].quer[0]), r.punkt(kontakte[0].quer[1])]
            })
            .collect();
        ecken.sort_by(|a, b| a[1].atan2(a[0]).total_cmp(&b[1].atan2(b[0])));
        // Der Punkt liegt innen, wenn er von jeder Kante aus links liegt.
        (0..ecken.len()).all(|i| {
            let (a, b) = (ecken[i], ecken[(i + 1) % ecken.len()]);
            a[0] * b[1] - a[1] * b[0] > 0.0
        })
    }

    /// Rechnet einen Schritt und gibt die Last auf den Träger zurück.
    pub fn schritt(&mut self, boden: &dyn Boden, an_bord: &Bordbewegung) -> Last {
        let last = |s: &Self| Last {
            kraft: an_bord.an(s.ort, s.v) * s.masse,
            angriff: s.ort,
        };
        if self.ruht() {
            if self.haelt(boden, an_bord) {
                return last(self);
            }
            self.ruhig = 0;
        }
        let vorher = self.v;
        let h = DAUER / f64::from(TEILSCHRITTE);
        for _ in 0..TEILSCHRITTE {
            self.teilschritt(boden, an_bord, h);
        }
        let still = self.v.laenge() < 0.004 && self.omega.laenge() < 0.01;
        if still && self.haelt(boden, an_bord) {
            self.ruhig += 1;
            if self.ruht() {
                (self.v, self.omega) = (Vektor::NULL, Vektor::NULL);
            }
        } else {
            self.ruhig = 0;
        }
        // Was die Schwere nicht beschleunigt hat, trägt der Boden.
        let l = last(self);
        Last {
            kraft: l.kraft - (self.v - vorher) * (self.masse / DAUER),
            ..l
        }
    }

    fn teilschritt(&mut self, boden: &dyn Boden, an_bord: &Bordbewegung, h: f64) {
        self.v += an_bord.an(self.ort, self.v) * h;
        let halb = self.halb;
        let traegheit = [
            halb.y * halb.y + halb.z * halb.z,
            halb.x * halb.x + halb.z * halb.z,
            halb.x * halb.x + halb.y * halb.y,
        ]
        .map(|s| self.masse / 3.0 * s);
        let d = self.drehung;
        let umgekehrt = move |m: Vektor| {
            let [x, y, z] = d.umgekehrt().drehen(m).feld();
            d.drehen(Vektor::neu(
                x / traegheit[0],
                y / traegheit[1],
                z / traegheit[2],
            ))
        };
        // Die Kiste dreht im Raum frei, gegenüber dem Träger also gegenläufig.
        // Ihre Kreiselglieder sind bei diesen Drehzahlen vernachlässigt.
        self.omega += (-an_bord.alpha - an_bord.omega.kreuz(self.omega)) * h;
        let mut kontakte = self.kontakte(boden, 0.02);
        let traege = |r: Vektor, n: Vektor| {
            1.0 / (1.0 / self.masse + umgekehrt(r.kreuz(n)).kreuz(r).punkt(n))
        };
        let massen: Vec<[f64; 3]> = kontakte
            .iter()
            .map(|k| [k.normale, k.quer[0], k.quer[1]].map(|n| traege(k.arm, n)))
            .collect();
        for _ in 0..DURCHLAEUFE {
            for (k, m) in kontakte.iter_mut().zip(&massen) {
                let tempo = |s: &Self| s.v + s.omega.kreuz(k.arm);
                // Offene Spalte schliessen sich in diesem Teilschritt, tiefe
                // Ecken kommen sanft heraus.
                let ziel = if k.abstand > 0.0 {
                    -k.abstand / h
                } else {
                    ((-k.abstand - SPIEL).max(0.0) * 0.1 / h).min(0.4)
                };
                let neu = (k.stoss[0] + (ziel - tempo(self).punkt(k.normale)) * m[0]).max(0.0);
                let mut p = k.normale * (neu - k.stoss[0]);
                k.stoss[0] = neu;
                self.v += p * (1.0 / self.masse);
                self.omega += umgekehrt(k.arm.kreuz(p));
                // Haftung bremst ganz ab, darüber gleitet die Ecke.
                let t = self.v + self.omega.kreuz(k.arm);
                let wunsch = [0, 1].map(|i| k.stoss[i + 1] - t.punkt(k.quer[i]) * m[i + 1]);
                let betrag = wunsch[0].hypot(wunsch[1]);
                let f = if betrag > self.haften * k.stoss[0] {
                    self.gleiten * k.stoss[0] / betrag
                } else {
                    1.0
                };
                p = Vektor::NULL;
                for ((stoss, quer), wunsch) in k.stoss[1..].iter_mut().zip(k.quer).zip(wunsch) {
                    p += quer * (wunsch * f - *stoss);
                    *stoss = wunsch * f;
                }
                self.v += p * (1.0 / self.masse);
                self.omega += umgekehrt(k.arm.kreuz(p));
            }
        }
        self.ort += self.v * h;
        let w = self.omega;
        self.drehung = Drehung::um(w, w.laenge() * h).nach(self.drehung).normiert();
    }
}

/// Mensch an Bord.
///
/// Bestätigte Regel aus dem Physikplan: Bewegungen des Trägers allein bringen
/// Menschen weder ins Rutschen noch lassen sie den Boden verlieren. Fehlt der
/// Boden, fallen sie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figur {
    /// Fusspunkt in Trägerkoordinaten.
    pub ort: Vektor,
    /// Tempo gegenüber dem Träger.
    pub v: Vektor,
    pub masse: f64,
    pub steht: bool,
}

const FUSS: f64 = 0.12;
/// Beschleunigung beim Anlaufen und Anhalten in m/s².
const ANTRITT: f64 = 9.0;

impl Figur {
    #[must_use]
    pub fn auf(boden: &dyn Boden, x: f64, z: f64) -> Self {
        let h = boden.hoehe(x, z);
        Self {
            ort: Vektor::neu(x, h.unwrap_or(0.0), z),
            v: Vektor::NULL,
            masse: 80.0,
            steht: h.is_some(),
        }
    }

    /// Boden unter der Fussmitte oder einem Fussrand genügt.
    fn unterstuetzt(boden: &dyn Boden, x: f64, z: f64) -> Option<f64> {
        [
            (0.0, 0.0),
            (FUSS, 0.0),
            (-FUSS, 0.0),
            (0.0, FUSS),
            (0.0, -FUSS),
        ]
        .into_iter()
        .find_map(|(a, b)| boden.hoehe(x + a, z + b))
    }

    /// Rechnet einen Schritt. `gehen` ist das gewünschte Tempo in der
    /// Bodenebene. Gibt die Last auf den Träger zurück.
    pub fn schritt(&mut self, boden: &dyn Boden, an_bord: &Bordbewegung, gehen: [f64; 2]) -> Last {
        let schwere = an_bord.an(self.ort, self.v);
        let vorher = self.v;
        if self.steht {
            let fehlt = Vektor::neu(gehen[0] - self.v.x, 0.0, gehen[1] - self.v.z);
            let f = (ANTRITT * DAUER / fehlt.laenge().max(1e-12)).min(1.0);
            self.v += fehlt * f;
            self.v.y = 0.0;
        } else {
            self.v += schwere * DAUER;
        }
        let mut ziel = self.ort + self.v * DAUER;
        // Eine Brüstung hält Schultern zurück, deshalb gilt es in 0,3 m Höhe.
        let brust = Vektor::neu(ziel.x, ziel.y + 0.3, ziel.z);
        if let Some((abstand, n)) = boden.wand(brust)
            && abstand < 0.2
        {
            ziel += n * (0.2 - abstand);
            self.v = self.v - n * self.v.punkt(n).min(0.0);
        }
        match Self::unterstuetzt(boden, ziel.x, ziel.z) {
            Some(h) if self.steht || (self.ort.y >= h - 0.05 && ziel.y <= h) => {
                ziel.y = h;
                self.v.y = 0.0;
                self.steht = true;
            }
            _ => self.steht = false,
        }
        self.ort = ziel;
        Last {
            kraft: if self.steht {
                (schwere - (self.v - vorher) * (1.0 / DAUER)) * self.masse
            } else {
                Vektor::NULL
            },
            angriff: self.ort,
        }
    }
}
