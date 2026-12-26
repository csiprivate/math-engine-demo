//! Orte im Sonnensystem und Wechsel zwischen bewegten Bezugssystemen.
//!
//! Ein Ort besteht aus einer ganzzahligen Zelle zu 256 m und einem
//! `f64`-Versatz. Die Auflösung beträgt damit überall mindestens 2⁻⁴⁶ m, egal
//! wie weit der Ursprung entfernt ist. Ein einzelner `f64` ab Sonnenmitte
//! hätte bei 30 AE nur noch einen Zahlenabstand von 1 mm.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

use crate::doppelt::{Doppelt, EINS, NULL};
use crate::karte::Karte;
use crate::kennung::BezugId;
use crate::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};

/// Kantenlänge einer Zelle in Metern.
pub const ZELLE: f64 = 256.0;
/// Grösster erlaubter Zellindex, rund 30 000 AE. Darüber ist ein Ort ungültig.
pub const ZELLE_MAX: i64 = 1 << 44;
/// Raster der bestätigten Lagen, 2⁻¹⁶ m oder rund 15 µm.
pub const RASTER: f64 = 1.0 / 65_536.0;
/// Eine astronomische Einheit in Metern.
pub const AE: f64 = 149_597_870_700.0;
/// So viele Bezugssysteme dürfen ineinander stehen.
pub const TIEFE_MAX: usize = 16;

/// Vektor in Metern, m/s oder rad/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vektor {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vektor {
    pub const NULL: Self = Self::neu(0.0, 0.0, 0.0);

    #[must_use]
    pub const fn neu(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn punkt(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    #[must_use]
    pub fn kreuz(self, b: Self) -> Self {
        Self::neu(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    #[must_use]
    pub fn laenge(self) -> f64 {
        self.punkt(self).sqrt()
    }

    #[must_use]
    pub fn endlich(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[must_use]
    pub const fn feld(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    fn breit(self) -> Breit {
        self.feld().map(Doppelt::from)
    }
}

impl From<[f64; 3]> for Vektor {
    fn from([x, y, z]: [f64; 3]) -> Self {
        Self { x, y, z }
    }
}

impl From<[f32; 3]> for Vektor {
    fn from(w: [f32; 3]) -> Self {
        w.map(f64::from).into()
    }
}

impl Add for Vektor {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self::neu(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl AddAssign for Vektor {
    fn add_assign(&mut self, b: Self) {
        *self = *self + b;
    }
}

impl Sub for Vektor {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self::neu(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Neg for Vektor {
    type Output = Self;
    fn neg(self) -> Self {
        Self::NULL - self
    }
}

impl Mul<f64> for Vektor {
    type Output = Self;
    fn mul(self, f: f64) -> Self {
        Self::neu(self.x * f, self.y * f, self.z * f)
    }
}

/// Drehung als Einheitsquaternion, dreht vom inneren ins äussere System.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drehung {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Default for Drehung {
    fn default() -> Self {
        Self::KEINE
    }
}

impl Drehung {
    pub const KEINE: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// Drehung um eine beliebig lange Achse, Winkel in Radiant.
    #[must_use]
    pub fn um(achse: Vektor, winkel: f64) -> Self {
        breite_drehung(achse, Doppelt::from(winkel)).map_or(Self::KEINE, |q| {
            let [x, y, z, w] = q.map(f64::from);
            Self { x, y, z, w }.normiert()
        })
    }

    /// Erst `b`, dann `self`.
    #[must_use]
    pub fn nach(self, b: Self) -> Self {
        let a = self;
        Self {
            x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        }
    }

    #[must_use]
    pub fn umgekehrt(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    #[must_use]
    pub fn normiert(self) -> Self {
        let n = self.betrag();
        Self {
            x: self.x / n,
            y: self.y / n,
            z: self.z / n,
            w: self.w / n,
        }
    }

    #[must_use]
    pub fn betrag(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt()
    }

    #[must_use]
    pub fn drehen(self, v: Vektor) -> Vektor {
        let u = Vektor::neu(self.x, self.y, self.z);
        let t = u.kreuz(v) * 2.0;
        v + t * self.w + u.kreuz(t)
    }

    /// Winkel zwischen zwei Drehungen in Radiant.
    #[must_use]
    pub fn abstand(self, b: Self) -> f64 {
        let d = self.umgekehrt().nach(b);
        2.0 * Vektor::neu(d.x, d.y, d.z).laenge().atan2(d.w.abs())
    }

    fn breit(self) -> [Doppelt; 4] {
        [self.x, self.y, self.z, self.w].map(Doppelt::from)
    }
}

/// Ort im Raum. Zwei Orte sind nur im selben Bezug direkt vergleichbar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ort {
    pub bezug: BezugId,
    pub zelle: [i64; 3],
    /// Meter ab Zellmitte, je Achse in `[-128, 128)`.
    pub versatz: Vektor,
}

impl Ort {
    /// Ort aus Metern ab Ursprung des Bezugs.
    #[must_use]
    pub fn neu(bezug: BezugId, meter: Vektor) -> Self {
        Self::aus(bezug, [0; 3], meter)
    }

    /// Setzt Zelle und beliebig grossen Versatz zur eindeutigen Form zusammen.
    #[must_use]
    pub fn aus(bezug: BezugId, zelle: [i64; 3], versatz: Vektor) -> Self {
        let mut z = zelle;
        let mut v = versatz.feld();
        for (z, v) in z.iter_mut().zip(&mut v) {
            let (n, rest) = zerlegt(Doppelt::from(*v));
            *z = z.saturating_add(n);
            *v = rest;
        }
        Self {
            bezug,
            zelle: z,
            versatz: v.into(),
        }
    }

    #[must_use]
    pub fn verschoben(self, d: Vektor) -> Self {
        Self::aus(self.bezug, self.zelle, self.versatz + d)
    }

    /// Weg von `b` nach `self` in Metern, `None` bei verschiedenem Bezug.
    ///
    /// Die Zellen werden zuerst ganzzahlig abgezogen, nahe Orte behalten damit
    /// die volle Auflösung.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn minus(&self, b: &Self) -> Option<Vektor> {
        if self.bezug != b.bezug {
            return None;
        }
        let z = |i: usize| self.zelle[i].saturating_sub(b.zelle[i]) as f64 * ZELLE;
        Some(Vektor::neu(z(0), z(1), z(2)) + (self.versatz - b.versatz))
    }

    /// Auf das Raster [`RASTER`] gerundet. Client und Server halten bewegte
    /// Körper auf diesem Raster, damit beide vom selben Stand weiterrechnen.
    #[must_use]
    pub fn gerundet(self) -> Self {
        // Die Addition von 0 macht aus -0 eine 0, sonst wichen Prüfsummen ab.
        let v = self
            .versatz
            .feld()
            .map(|w| (w / RASTER).round() * RASTER + 0.0);
        Self::aus(self.bezug, self.zelle, v.into())
    }

    /// Endlich, normiert und innerhalb von [`ZELLE_MAX`].
    #[must_use]
    pub fn gueltig(&self) -> bool {
        self.zelle
            .iter()
            .all(|z| (-ZELLE_MAX..=ZELLE_MAX).contains(z))
            && self
                .versatz
                .feld()
                .iter()
                .all(|v| (-ZELLE / 2.0..ZELLE / 2.0).contains(v))
    }

    fn weg_ab(&self, ursprung: &Self) -> Breit {
        let (a, b) = (self.versatz.feld(), ursprung.versatz.feld());
        std::array::from_fn(|i| {
            Doppelt::from(self.zelle[i].saturating_sub(ursprung.zelle[i])) * ZELLE.into()
                + (Doppelt::from(a[i]) - b[i].into())
        })
    }

    fn plus_breit(&self, bezug: BezugId, weg: Breit) -> Self {
        let v = self.versatz.feld();
        let mut zelle = self.zelle;
        let versatz = std::array::from_fn(|i| {
            let (n, rest) = zerlegt(weg[i] + v[i].into());
            zelle[i] = zelle[i].saturating_add(n);
            rest
        });
        Self {
            bezug,
            zelle,
            versatz: Vektor::from(versatz),
        }
    }
}

/// Teilt Meter in ganze Zellen und den Rest in `[-128, 128)`.
#[expect(clippy::cast_possible_truncation)]
fn zerlegt(meter: Doppelt) -> (i64, f64) {
    let halb = ZELLE / 2.0;
    let mut n = (meter.hoch / ZELLE).round();
    let mut rest = f64::from(meter - (Doppelt::from(n) * ZELLE.into()));
    if rest >= halb {
        n += 1.0;
        rest = f64::from(meter - (Doppelt::from(n) * ZELLE.into()));
    } else if rest < -halb {
        n -= 1.0;
        rest = f64::from(meter - (Doppelt::from(n) * ZELLE.into()));
        // Knapp unter der Grenze rundet der Rest auf genau +128.
        if rest >= halb {
            n += 1.0;
            rest = -halb;
        }
    }
    (n as i64, rest)
}

/// Wofür ein Bezugssystem steht. Die Rechnung ist für alle gleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bezugsart {
    System,
    Planet,
    Oberflaeche,
    Schiff,
}

/// Gleichförmiger Umlauf auf einem Kreis in der xz-Ebene der eigenen Lage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kreisbahn {
    pub radius: f64,
    /// Kippt die Bahnebene gegenüber dem äusseren System.
    pub lage: Drehung,
    /// rad/s
    pub tempo: f64,
    /// Winkel bei `gueltig_ab` in Radiant.
    pub anfang: f64,
}

/// Bewegtes Bezugssystem. Lage und Tempo gelten im äusseren System
/// (`ort.bezug`) zum Schritt `gueltig_ab`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezug {
    pub art: Bezugsart,
    pub ort: Ort,
    pub drehung: Drehung,
    pub v: Vektor,
    pub omega: Vektor,
    pub bahn: Option<Kreisbahn>,
    pub gueltig_ab: Schritt,
}

impl Bezug {
    /// Ruhendes System an einem Ort des äusseren Systems.
    #[must_use]
    pub fn ruhend(art: Bezugsart, ort: Ort) -> Self {
        Self {
            art,
            ort,
            drehung: Drehung::KEINE,
            v: Vektor::NULL,
            omega: Vektor::NULL,
            bahn: None,
            gueltig_ab: Schritt(0),
        }
    }

    /// Lage und Tempo zu einem Schritt. Die Zeit zählt ganzzahlig, der Winkel
    /// bleibt deshalb auch nach Jahrhunderten genau.
    #[must_use]
    pub fn stand(&self, bezug: BezugId, schritt: Schritt) -> Bezugsstand {
        #[expect(clippy::cast_possible_wrap, clippy::cast_precision_loss)]
        let zeit = Doppelt::from(schritt.0 as i64 - self.gueltig_ab.0 as i64)
            / (SCHRITTE_PRO_SEKUNDE as f64).into();
        let mut weg = self.v.breit().map(|v| v * zeit);
        let mut v = self.v;
        let mut a = Vektor::NULL;
        if let Some(b) = self.bahn {
            let winkel = Doppelt::from(b.anfang) + zeit * b.tempo.into();
            let (s, c) = winkel.sinus_kosinus();
            let r = Doppelt::from(b.radius);
            let arm = mal(&matrix(b.lage.breit()), [r * c, NULL, r * s]);
            let quer = mal(&matrix(b.lage.breit()), [-(r * s), NULL, r * c]);
            for i in 0..3 {
                weg[i] = weg[i] + arm[i];
            }
            v += schmal(quer) * b.tempo;
            a = schmal(arm) * (-b.tempo * b.tempo);
        }
        let q0 = self.drehung.breit();
        let q = breite_drehung(self.omega, zeit * self.omega.laenge().into())
            .map_or(q0, |d| breit_nach(d, q0));
        let [x, y, z, w] = q.map(f64::from);
        Bezugsstand {
            bezug,
            ursprung: self.ort.plus_breit(self.ort.bezug, weg),
            matrix: matrix(q),
            drehung: Drehung { x, y, z, w }.normiert(),
            v,
            omega: self.omega,
            beschleunigung: a,
        }
    }
}

/// Ein Bezugssystem zu einem festen Schritt.
#[derive(Clone, Copy, Debug)]
pub struct Bezugsstand {
    pub bezug: BezugId,
    /// Ursprung im äusseren System.
    pub ursprung: Ort,
    matrix: Matrix,
    pub drehung: Drehung,
    pub v: Vektor,
    pub omega: Vektor,
    /// Beschleunigung des Ursprungs.
    pub beschleunigung: Vektor,
}

/// Voller Bewegungszustand eines starren Körpers in seinem Bezug.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bewegung {
    pub ort: Ort,
    pub drehung: Drehung,
    pub v: Vektor,
    pub omega: Vektor,
}

impl Bezugsstand {
    /// Vom äusseren ins eigene System. `m.ort` muss im äusseren System liegen.
    ///
    /// Der Ort bleibt auf rund 1e-14 m genau. Das Tempo enthält `ω × r` und
    /// ist als `f64` nur auf dessen 2⁻⁵³ genau, ein drehendes System taugt
    /// deshalb nur für seine Umgebung.
    #[must_use]
    pub fn hinein(&self, m: &Bewegung) -> Bewegung {
        let r = m.ort.weg_ab(&self.ursprung);
        let mit = kreuz(self.omega.breit(), r);
        let v = std::array::from_fn(|i| {
            Doppelt::from(m.v.feld()[i]) - self.v.feld()[i].into() - mit[i]
        });
        Bewegung {
            ort: Ort::default().plus_breit(self.bezug, zurueck(&self.matrix, r)),
            drehung: self.drehung.umgekehrt().nach(m.drehung).normiert(),
            v: schmal(zurueck(&self.matrix, v)),
            omega: schmal(zurueck(&self.matrix, (m.omega - self.omega).breit())),
        }
    }

    /// Vom eigenen ins äussere System.
    #[must_use]
    pub fn hinaus(&self, m: &Bewegung) -> Bewegung {
        let r = mal(
            &self.matrix,
            m.ort.weg_ab(&Ort::neu(self.bezug, Vektor::NULL)),
        );
        let mit = kreuz(self.omega.breit(), r);
        let innen = mal(&self.matrix, m.v.breit());
        let v = std::array::from_fn(|i| innen[i] + mit[i] + self.v.feld()[i].into());
        Bewegung {
            ort: self.ursprung.plus_breit(self.ursprung.bezug, r),
            drehung: self.drehung.nach(m.drehung).normiert(),
            v: schmal(v),
            omega: schmal(mal(&self.matrix, m.omega.breit())) + self.omega,
        }
    }

    /// Scheinbeschleunigung an einem Ort dieses Systems: Coriolis,
    /// Fliehkraft und Beschleunigung des Ursprungs. Die Winkelbeschleunigung
    /// fehlt, weil [`Bezug`] nur gleichförmige Drehungen kennt.
    #[must_use]
    pub fn scheinbeschleunigung(&self, r: Vektor, v: Vektor) -> Vektor {
        let innen = |w: Vektor| schmal(zurueck(&self.matrix, w.breit()));
        let o = innen(self.omega);
        -(o.kreuz(v) * 2.0) - o.kreuz(o.kreuz(r)) - innen(self.beschleunigung)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raumfehler {
    UnbekannterBezug(BezugId),
    /// Mehr als [`TIEFE_MAX`] Ebenen, meist ein Kreis in den Eltern.
    ZuTief,
    /// Der umzurechnende Ort liegt nicht im vereinbarten Ausgangssystem.
    FalscherBezug(BezugId),
}

impl std::fmt::Display for Raumfehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnbekannterBezug(b) => write!(f, "Bezugssystem {b} ist nicht bekannt"),
            Self::ZuTief => write!(f, "mehr als {TIEFE_MAX} verschachtelte Bezugssysteme"),
            Self::FalscherBezug(b) => write!(f, "Ort liegt in Bezugssystem {b}"),
        }
    }
}

impl std::error::Error for Raumfehler {}

/// Umrechnung zwischen zwei Bezugssystemen zu einem Schritt.
///
/// Der Aufbau rechnet Bahnen und Winkel einmal aus, danach ist jeder Körper
/// billig.
#[derive(Clone, Debug)]
pub struct Uebergang {
    von: BezugId,
    hinaus: Vec<Bezugsstand>,
    hinein: Vec<Bezugsstand>,
}

/// Bezug 0 ist das äusserste System und steht nicht in der Karte.
pub type Bezuege = Karte<BezugId, Bezug>;

impl Uebergang {
    pub fn neu(
        bezuege: &Bezuege,
        von: BezugId,
        nach: BezugId,
        schritt: Schritt,
    ) -> Result<Self, Raumfehler> {
        let kette = |start: BezugId| {
            let mut k = Vec::new();
            let mut b = start;
            while b != BezugId(0) {
                if k.len() == TIEFE_MAX {
                    return Err(Raumfehler::ZuTief);
                }
                let bezug = bezuege.holen(&b).ok_or(Raumfehler::UnbekannterBezug(b))?;
                k.push((b, bezug));
                b = bezug.ort.bezug;
            }
            Ok(k)
        };
        let (mut a, mut b) = (kette(von)?, kette(nach)?);
        while let (Some(x), Some(y)) = (a.last(), b.last())
            && x.0 == y.0
        {
            a.pop();
            b.pop();
        }
        let stand = |(id, bezug): (BezugId, &Bezug)| bezug.stand(id, schritt);
        Ok(Self {
            von,
            hinaus: a.into_iter().map(stand).collect(),
            hinein: b.into_iter().rev().map(stand).collect(),
        })
    }

    pub fn anwenden(&self, m: &Bewegung) -> Result<Bewegung, Raumfehler> {
        if m.ort.bezug != self.von {
            return Err(Raumfehler::FalscherBezug(m.ort.bezug));
        }
        let m = self.hinaus.iter().fold(*m, |m, s| s.hinaus(&m));
        Ok(self.hinein.iter().fold(m, |m, s| s.hinein(&m)))
    }
}

type Breit = [Doppelt; 3];
type Matrix = [[Doppelt; 3]; 3];

fn schmal(v: Breit) -> Vektor {
    v.map(f64::from).into()
}

fn mal(m: &Matrix, v: Breit) -> Breit {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// Multiplikation mit der Transponierten, also der Umkehrung.
fn zurueck(m: &Matrix, v: Breit) -> Breit {
    std::array::from_fn(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2])
}

fn kreuz(a: Breit, b: Breit) -> Breit {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Quaternion um `achse`, `None` ohne Achse.
fn breite_drehung(achse: Vektor, winkel: Doppelt) -> Option<[Doppelt; 4]> {
    let l = achse.laenge();
    if l == 0.0 {
        return None;
    }
    let (s, c) = (winkel * 0.5.into()).sinus_kosinus();
    let [x, y, z] = achse.breit().map(|a| a / l.into() * s);
    Some([x, y, z, c])
}

fn breit_nach(a: [Doppelt; 4], b: [Doppelt; 4]) -> [Doppelt; 4] {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Drehmatrix auf 106 Bit. Ein `f64`-Quaternion ist nur auf 1e-16 normiert,
/// deshalb teilt die Formel durch das Betragsquadrat. Erst dadurch ist die
/// Transponierte wirklich die Umkehrung.
fn matrix([x, y, z, w]: [Doppelt; 4]) -> Matrix {
    let f = Doppelt::from(2.0) / (x * x + y * y + z * z + w * w);
    let p = |a: Doppelt, b: Doppelt| a * b * f;
    [
        [
            EINS - p(y, y) - p(z, z),
            p(x, y) - p(z, w),
            p(x, z) + p(y, w),
        ],
        [
            p(x, y) + p(z, w),
            EINS - p(x, x) - p(z, z),
            p(y, z) - p(x, w),
        ],
        [
            p(x, z) - p(y, w),
            p(y, z) + p(x, w),
            EINS - p(x, x) - p(y, y),
        ],
    ]
}
