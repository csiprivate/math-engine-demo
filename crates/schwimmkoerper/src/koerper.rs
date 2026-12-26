//! Starrer Körper beliebiger geschlossener Form im Wasser.
//!
//! Gerechnet wird in Körperachsen um den Schwerpunkt: `x` längs, `y` nach oben,
//! `z` quer. Das mitschwingende Wasser gehört zur Trägheit (Kirchhoff), der
//! Druck wirkt auf die tatsächlich benetzte Haut. [`Schwimmkoerper::schritt`]
//! ist eine reine Funktion: gleicher Zustand und gleiche Lasten ergeben
//! dieselben Bits. Antriebe, Segel, Ruder und Ladung greifen von aussen als
//! [`Last`] an.

use std::{
    f64::consts::{PI, TAU},
    fmt,
};

use bauteile::{
    mathe::{Matrix6, Sechs, sechs, stufe, zwei},
    netz::{Masse, Netz},
};
use kern::{
    raum::{Bewegung, Bezug, Bezugsart, Drehung, Ort, Raumfehler, Vektor},
    zeit::{SCHRITTE_PRO_SEKUNDE, Schritt},
};

use crate::{
    auftrieb::{Druckecke, Wasserdruck, nasser_teil, unter_wasser},
    querschnitt::{Mitschwingen, breite_und_flaeche, meerwasser, mitschwingen, schneiden},
    schwingen::Schwingplatte,
    wasserfeld::{Fleck, SCHWERE, Stroemung, Wasserfeld, druckhoehe},
};

/// Abschnitte entlang der Länge für Strömungskräfte.
const ABSCHNITTE: u32 = 14;
/// Lagen je Abschnitt für den Widerstand quer zur Länge.
const LAGEN: u32 = 12;
/// Zähigkeit von Meerwasser in m²/s.
const ZAEHIGKEIT: f64 = 1.19e-6;

#[expect(clippy::cast_precision_loss)]
pub const DAUER: f64 = 1.0 / SCHRITTE_PRO_SEKUNDE as f64;

/// Gerechneter Zustand. Der Ort ist der Schwerpunkt, Geschwindigkeiten gelten
/// im äusseren System.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zustand {
    pub schritt: Schritt,
    pub bewegung: Bewegung,
}

/// Kraft auf den Körper, in Körperachsen und Körperkoordinaten. Sie gilt einen
/// Schritt lang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Last {
    pub kraft: Vektor,
    pub angriff: Vektor,
}

/// Masse, die sich mitbewegt, aber nicht mitdreht, etwa Wasser im Rumpf. Anders als
/// eine [`Last`] trägt sie zur Trägheit bei und darf schwerer sein als der Körper.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ladung {
    pub masse: f64,
    /// In Körperkoordinaten.
    pub ort: Vektor,
}

/// Erfahrungswerte, die sich nicht aus der Form ergeben.
#[derive(Clone, Debug, PartialEq)]
pub struct Beiwerte {
    /// Aufschlag auf die Reibung einer glatten Platte für Form und Rauheit.
    pub reibung: f64,
    /// Wellenwiderstand als Anteil des Gewichts über der Froudezahl, je Punkt
    /// `[Froudezahl, Anteil]`, aufsteigend.
    pub wellenwiderstand: Vec<[f64; 2]>,
    /// Widerstand quer zur Länge für runde und für scharfkantige, schmale
    /// Stellen wie einen Kiel.
    pub quer: [f64; 2],
    /// Lineare Rolldämpfung als Anteil der kritischen, für Wellen, Reibung und
    /// Wirbel an der Kimm. Für Rümpfe mit Kiel genügt 0,01, an dessen Kante
    /// rechnet [`crate::schwingen`].
    pub rolldaempfung: f64,
    /// Hinterkante eines Längskiels in Körperkoordinaten. An ihr bleibt beim
    /// Fahren mit Abdrift Querimpuls im Wasser zurück, das gibt Seitenkraft
    /// und Kursstabilität.
    pub hinterkante: Option<f64>,
}

impl Default for Beiwerte {
    /// Startwerte für Verdränger, nicht an einem Schleppversuch geeicht.
    ///
    /// Zur Rolldämpfung: Ein Rumpfmodell mit Kiel rollte nahe der Resonanz auf
    /// das 4,5- bis 6fache der Wellenneigung (Klaka und Renilson, 2004,
    /// Tabelle 4).
    fn default() -> Self {
        Self {
            reibung: 1.25,
            wellenwiderstand: vec![
                [0.0, 0.0],
                [0.15, 0.0002],
                [0.20, 0.0008],
                [0.25, 0.0022],
                [0.30, 0.0055],
                [0.35, 0.013],
                [0.40, 0.030],
                [0.45, 0.058],
                [0.60, 0.11],
            ],
            quer: [0.7, 1.2],
            rolldaempfung: 0.05,
            hinterkante: None,
        }
    }
}

/// Welche Kräfte wirken. Alles aus lässt nur Gewicht, Auftrieb und Trägheit,
/// die Energie bleibt dann erhalten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verluste {
    An,
    Aus,
}

/// Warum eine Form nicht schwimmen kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formfehler {
    /// Das Netz hat Löcher oder verdrehte Dreiecke.
    Undicht,
    /// Der Körper ist schwerer als das Wasser, das er verdrängen kann.
    Sinkt,
}

impl fmt::Display for Formfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undicht => "die Aussenform ist nicht geschlossen",
            Self::Sinkt => "der Körper ist schwerer als das verdrängte Wasser",
        })
    }
}

impl std::error::Error for Formfehler {}

/// Abschnitt quer zur Länge.
#[derive(Clone, Copy, Debug)]
struct Abschnitt {
    /// Ort in der Wasserlinie ab Schwerpunkt.
    arm: Vektor,
    /// Schon mit der Abschnittslänge malgenommen.
    wasser: Mitschwingen,
    /// Dämpfung des Hubs durch abgestrahlte Wellen in kg/s.
    hubdaempfung: f64,
}

/// Stück der Längsebene für den Widerstand quer zur Länge.
#[derive(Clone, Copy, Debug)]
struct Feld {
    arm: Vektor,
    flaeche: f64,
    halbe_hoehe: f64,
    beiwert: f64,
    abschnitt: usize,
    /// Schmale Stelle, deren Kante beim Rollen Wirbel abreisst.
    scharf: bool,
    platte: Schwingplatte,
}

#[derive(Clone, Debug)]
pub struct Schwimmkoerper {
    pub masse: Masse,
    pub verluste: Verluste,
    beiwerte: Beiwerte,
    /// Aussenform mit Ecken ab Schwerpunkt.
    huelle: Netz,
    abschnitte: Vec<Abschnitt>,
    /// Abschnitt der Kielhinterkante und der nächstgelegene gewöhnliche.
    hinterkante: Option<(Abschnitt, usize)>,
    felder: Vec<Feld>,
    /// Starrer Körper und mitschwingendes Wasser zusammen.
    traegheit: Matrix6,
    umkehrung: Matrix6,
    /// Mitschwingendes Wasser längs.
    laengs: f64,
    /// Länge der benetzten Haut in Ruhe.
    laenge: f64,
    tiefgang: f64,
    /// Höhe des Verdrängungsschwerpunkts ab Schwerpunkt.
    druckpunkt: f64,
    wasserlinie: f64,
    /// Lineare Rolldämpfung in N·m·s.
    rolldaempfung: f64,
    /// Eigenperiode beim Rollen in s, 0 bei einem Körper, der nicht aufrichtet.
    rollperiode: f64,
    /// Halbe Seiten des Wasserflecks und sein Punktabstand.
    fleck: ([f64; 2], f64),
}

/// Lage innerhalb eines Schritts.
#[derive(Clone, Copy, Debug)]
struct Lage {
    /// Weg seit Schrittbeginn im äusseren System.
    weg: Vektor,
    drehung: Drehung,
    /// Bewegung in Körperachsen.
    v: Vektor,
    w: Vektor,
}

struct Aenderung {
    weg: Vektor,
    drehung: [f64; 4],
    bewegung: Sechs,
}

/// [`Ladung`] mit ihrem Arm ab Schwerpunkt und der Umkehrung der Trägheit samt ihr.
struct Beladen {
    masse: f64,
    arm: Vektor,
    umkehrung: Matrix6,
}

/// Wasser während eines Schritts, zu Beginn und am Ende abgefragt.
struct Umgebung {
    flecke: [Fleck; 2],
    stroemung: [Vec<Stroemung>; 2],
    /// Schwerpunkt zu Schrittbeginn ab Anker des Wasserfelds.
    ort: Vektor,
}

/// Quer, hoch und rollend: Geschwindigkeit eines Abschnitts aus der des
/// Schwerpunkts.
fn zeilen(r: Vektor) -> [Sechs; 3] {
    [
        [0.0, 0.0, 1.0, r.y, -r.x, 0.0],
        [0.0, 1.0, 0.0, -r.z, 0.0, r.x],
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    ]
}

impl Abschnitt {
    /// `frequenz` ist die Eigenfrequenz des Tauchens, dafür gilt die Dämpfung.
    /// `raeumlich` mindert das mitschwingende Wasser gedrungener Körper.
    fn neu(
        huelle: &Netz,
        [x, laenge]: [f64; 2],
        wasserlinie: f64,
        frequenz: f64,
        raeumlich: f64,
    ) -> Self {
        let schnitt = schneiden(huelle, x, wasserlinie);
        let m = mitschwingen(&schnitt, wasserlinie);
        let [b, flaeche] = breite_und_flaeche(&schnitt, wasserlinie);
        // Abgestrahlte Wellen nach der Näherung von Yamamoto: Verhältnis von
        // Wellenhöhe zu Hub, daraus die abgeführte Leistung.
        let k = frequenz * frequenz / SCHWERE;
        let hoehe = if b > 1e-6 {
            2.0 * (k * b / 2.0).min(PI / 2.0).sin() * (-k * flaeche / b).exp()
        } else {
            0.0
        };
        let f = raeumlich * laenge;
        Self {
            arm: Vektor::neu(x, wasserlinie, 0.0),
            wasser: Mitschwingen {
                quer: m.quer * f,
                quer_rollen: m.quer_rollen * f,
                rollen: m.rollen * f,
                hub: m.hub * f,
            },
            hubdaempfung: meerwasser() * SCHWERE * SCHWERE * hoehe * hoehe / frequenz.powi(3)
                * laenge,
        }
    }

    /// Impuls des mitschwingenden Wassers bei Quer-, Hub- und Rolltempo.
    fn impuls(&self, [quer, hub, rollen]: [f64; 3]) -> [f64; 3] {
        let m = &self.wasser;
        [
            m.quer * quer + m.quer_rollen * rollen,
            m.hub * hub,
            m.quer_rollen * quer + m.rollen * rollen,
        ]
    }

    fn tempo(&self, v: Vektor, w: Vektor) -> [f64; 3] {
        let p = v + w.kreuz(self.arm);
        [p.z, p.y, w.x]
    }

    /// Verteilt Querkraft, Hubkraft und Rollmoment auf den Schwerpunkt.
    fn auf_schwerpunkt(&self, [quer, hub, rollen]: [f64; 3]) -> (Vektor, Vektor) {
        let kraft = Vektor::neu(0.0, hub, quer);
        (kraft, self.arm.kreuz(kraft) + Vektor::neu(rollen, 0.0, 0.0))
    }
}

/// Mitschwingendes Wasser eines gestreckten Ellipsoids nach Lamb, längs und
/// quer, als Anteil der verdrängten Masse. Eine Kugel hat beide Male ½.
fn ellipsoid(halbe_laenge: f64, halbmesser: f64) -> [f64; 2] {
    let e2 = 1.0 - (halbmesser / halbe_laenge).powi(2);
    if e2 < 1e-3 {
        return [0.5; 2];
    }
    let e = e2.sqrt();
    let ln = ((1.0 + e) / (1.0 - e)).ln();
    let a = 2.0 * (1.0 - e2) / e.powi(3) * (0.5 * ln - e);
    let b = 1.0 / e2 - (1.0 - e2) / (2.0 * e.powi(3)) * ln;
    [a / (2.0 - a), b / (2.0 - b)]
}

impl Schwimmkoerper {
    /// `huelle` ist die dichte Aussenform in Körperkoordinaten, `masse` die
    /// Massenverteilung im selben System.
    ///
    /// # Errors
    /// Das Netz muss geschlossen sein und genug Wasser verdrängen können.
    pub fn neu(huelle: &Netz, masse: Masse, beiwerte: Beiwerte) -> Result<Self, Formfehler> {
        let volumen = masse.masse / meerwasser();
        let ganz = huelle.kenngroessen().masse;
        if !huelle.geschlossen() || ganz <= 0.0 {
            return Err(Formfehler::Undicht);
        }
        if ganz <= volumen {
            return Err(Formfehler::Sinkt);
        }
        let g = masse.schwerpunkt;
        let wasserlinie = schwimmlage(huelle, volumen);
        let nass = unter_wasser(huelle, wasserlinie);
        let [hinten, vorn] = nasse_laenge(huelle, wasserlinie);
        let unten = huelle.ecken.iter().map(|e| e.y).fold(f64::MAX, f64::min);
        let laenge = vorn - hinten;
        let dx = laenge / f64::from(ABSCHNITTE);
        let mitten = || (0..ABSCHNITTE).map(|i| hinten + dx * (f64::from(i) + 0.5));
        let wasserflaeche: f64 = mitten()
            .map(|x| breite_und_flaeche(&schneiden(huelle, x, wasserlinie), wasserlinie)[0] * dx)
            .sum();
        let frequenz = (SCHWERE * meerwasser() * wasserflaeche / (1.9 * masse.masse)).sqrt();
        // Halbes Ellipsoid gleicher Länge und Verdrängung.
        let halbmesser = (1.5 * volumen / (PI * laenge / 2.0)).sqrt();
        let [laengs, quer] = ellipsoid(laenge / 2.0, halbmesser);
        let neu = |x: f64, l: f64| {
            let mut a = Abschnitt::neu(huelle, [x, l], wasserlinie, frequenz, quer);
            a.arm = a.arm - g;
            a
        };
        let abschnitte: Vec<Abschnitt> = mitten().map(|x| neu(x, dx)).collect();
        let hinterkante = beiwerte.hinterkante.map(|x| {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i = ((x - hinten) / dx).max(0.0) as usize;
            (neu(x, 1.0), i.min(abschnitte.len() - 1))
        });
        let laengs = laengs * masse.masse;
        let mut wasser = Matrix6::default();
        for a in &abschnitte {
            let [q, h, r] = zeilen(a.arm);
            wasser.dazu(&q, &q, a.wasser.quer);
            wasser.dazu(&h, &h, a.wasser.hub);
            wasser.dazu(&r, &r, a.wasser.rollen);
            wasser.dazu(&q, &r, a.wasser.quer_rollen);
            wasser.dazu(&r, &q, a.wasser.quer_rollen);
        }
        wasser.0[0][0] += laengs;
        let traegheit = Matrix6::starr(masse.masse, &masse.traegheit).plus(&wasser);
        let felder = mitten()
            .enumerate()
            .flat_map(|(i, x)| felder(huelle, i, [x, dx], &beiwerte.quer))
            .map(|f| Feld {
                arm: f.arm - g,
                ..f
            })
            .collect();
        let mut innen = huelle.clone();
        innen.ecken.iter_mut().for_each(|e| *e = *e - g);
        let reicht = |f: fn(&Vektor) -> f64| innen.ecken.iter().map(f).fold(0.0, f64::max) + 0.4;
        // Quer reicht der Fleck auch für einen gekenterten Körper.
        let halb = [reicht(|e| e.x.abs()), reicht(|e| e.y.hypot(e.z))];
        let mut k = Self {
            huelle: innen,
            umkehrung: traegheit.umgekehrt().unwrap_or_default(),
            verluste: Verluste::An,
            tiefgang: wasserlinie - unten,
            druckpunkt: nass.schwerpunkt.y - g.y,
            fleck: (halb, (laenge / 16.0).clamp(0.1, 0.8)),
            beiwerte,
            abschnitte,
            hinterkante,
            felder,
            traegheit,
            laengs,
            laenge,
            wasserlinie,
            masse,
            rolldaempfung: 0.0,
            rollperiode: 0.0,
        };
        let steife = k.aufrichtend(0.02) / 0.02;
        k.rolldaempfung =
            2.0 * k.beiwerte.rolldaempfung * (steife.max(0.0) * k.traegheit.0[3][3]).sqrt();
        if steife > 0.0 {
            k.rollperiode = TAU * (k.traegheit.0[3][3] / steife).sqrt();
            k.kanten(k.rollperiode);
        }
        Ok(k)
    }

    /// Setzt die Wirbel an schmalen Stellen unter Wasser für die Rollperiode in s.
    /// Der Rumpf darüber wirkt wie eine Wand, die Kielhöhe zählt deshalb doppelt.
    fn kanten(&mut self, periode: f64) {
        let linie = self.wasserlinie - self.masse.schwerpunkt.y;
        let zaehlt = |f: &Feld| f.scharf && f.arm.y < linie;
        let mut hoehen = vec![0.0; self.abschnitte.len()];
        for f in self.felder.iter().filter(|f| zaehlt(f)) {
            hoehen[f.abschnitt] += 2.0 * f.halbe_hoehe;
        }
        for f in self.felder.iter_mut().filter(|f| zaehlt(f)) {
            let breite = 2.0 * hoehen[f.abschnitt];
            f.platte = Schwingplatte::neu(meerwasser(), f.flaeche, breite, periode, f.beiwert);
        }
    }

    /// Eigenperiode beim Rollen in s ohne Kopplung an andere Bewegungen, 0 bei
    /// einem Körper, der sich nicht aufrichtet.
    #[must_use]
    pub const fn rollperiode(&self) -> f64 {
        self.rollperiode
    }

    /// Höhe der Wasserlinie in Körperkoordinaten bei gerader Lage.
    #[must_use]
    pub const fn wasserlinie(&self) -> f64 {
        self.wasserlinie
    }

    /// Trägheit samt mitschwingendem Wasser um den Schwerpunkt.
    #[must_use]
    pub const fn traegheit(&self) -> &Matrix6 {
        &self.traegheit
    }

    /// Ruhend in der Schwimmlage. `ort` liegt in der Wasserfläche, dort steht
    /// der Körper mit dem Ursprung seiner Koordinaten in der Wasserlinie.
    #[must_use]
    pub fn schwimmend(&self, ort: Ort, drehung: Drehung, schritt: Schritt) -> Zustand {
        let ab = self.masse.schwerpunkt - Vektor::neu(0.0, self.wasserlinie, 0.0);
        Zustand {
            schritt,
            bewegung: Bewegung {
                ort: ort.verschoben(drehung.drehen(ab)),
                drehung,
                v: Vektor::NULL,
                omega: Vektor::NULL,
            },
        }
    }

    /// Bezugssystem des Körpers für [`kern::raum`]. Sein Ursprung ist der der
    /// Körperkoordinaten, damit er beim Umladen nicht wandert.
    #[must_use]
    pub fn bezug(&self, z: &Zustand) -> Bezug {
        let b = &z.bewegung;
        let arm = b.drehung.drehen(-self.masse.schwerpunkt);
        Bezug {
            art: Bezugsart::Schiff,
            ort: b.ort.verschoben(arm),
            drehung: b.drehung,
            v: b.v + b.omega.kreuz(arm),
            omega: b.omega,
            bahn: None,
            gueltig_ab: z.schritt,
        }
    }

    /// Rechnet einen Schritt weiter.
    ///
    /// # Errors
    /// Wasserfeld und Körper müssen im selben Bezugssystem liegen.
    pub fn schritt(
        &self,
        z: &Zustand,
        wasser: &dyn Wasserfeld,
        lasten: &[Last],
    ) -> Result<Zustand, Raumfehler> {
        self.schritt_beladen(z, wasser, lasten, None)
    }

    /// Wie [`Self::schritt`] mit einer Masse, die sich mitbewegt. Der Zustand gilt
    /// weiter für den Schwerpunkt des leeren Körpers.
    ///
    /// # Errors
    /// Wasserfeld und Körper müssen im selben Bezugssystem liegen.
    pub fn schritt_beladen(
        &self,
        z: &Zustand,
        wasser: &dyn Wasserfeld,
        lasten: &[Last],
        ladung: Option<Ladung>,
    ) -> Result<Zustand, Raumfehler> {
        let b = &z.bewegung;
        let beladen = ladung.map(|l| self.beladen(l));
        let ort = b
            .ort
            .minus(&wasser.anker())
            .ok_or(Raumfehler::FalscherBezug(b.ort.bezug))?;
        let umgebung = self.umgebung(z, ort, wasser);
        let innen = b.drehung.umgekehrt();
        let start = Lage {
            weg: Vektor::NULL,
            drehung: b.drehung,
            v: innen.drehen(b.v),
            w: innen.drehen(b.omega),
        };
        let last = lasten.iter().fold([0.0; 6], |mut s, l| {
            let m = (l.angriff - self.masse.schwerpunkt).kreuz(l.kraft);
            s.iter_mut()
                .zip(sechs(l.kraft, m))
                .for_each(|(a, b)| *a += b);
            s
        });
        let f = |l: &Lage, t: f64| self.aenderung(l, t, &umgebung, &last, beladen.as_ref());
        // Runge-Kutta vierter Ordnung.
        let a = f(&start, 0.0);
        let b1 = f(&start.weiter(&a, DAUER / 2.0), 0.5);
        let c = f(&start.weiter(&b1, DAUER / 2.0), 0.5);
        let d = f(&start.weiter(&c, DAUER), 1.0);
        let ende = start.weiter(&mitteln(&a, &b1, &c, &d), DAUER);
        Ok(Zustand {
            schritt: z.schritt.naechster(),
            bewegung: Bewegung {
                ort: b.ort.verschoben(ende.weg),
                drehung: ende.drehung,
                v: ende.drehung.drehen(ende.v),
                omega: ende.drehung.drehen(ende.w),
            },
        })
    }

    fn beladen(&self, l: Ladung) -> Beladen {
        let arm = l.ort - self.masse.schwerpunkt;
        let mut traegheit = self.traegheit;
        for achse in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            // Tempo der Ladung entlang der Achse aus dem des Schwerpunkts.
            let a = Vektor::from(achse);
            let zeile = sechs(a, arm.kreuz(a));
            traegheit.dazu(&zeile, &zeile, l.masse);
        }
        Beladen {
            masse: l.masse,
            arm,
            umkehrung: traegheit.umgekehrt().unwrap_or_default(),
        }
    }

    fn umgebung(&self, z: &Zustand, ort: Vektor, wasser: &dyn Wasserfeld) -> Umgebung {
        let b = &z.bewegung;
        let vorn = b.drehung.drehen(Vektor::neu(1.0, 0.0, 0.0));
        let waag = vorn.x.hypot(vorn.z);
        let voraus = if waag > 0.1 {
            [vorn.x / waag, vorn.z / waag]
        } else {
            [1.0, 0.0]
        };
        let zeiten = [(z.schritt, 0.0), (z.schritt.naechster(), DAUER)];
        Umgebung {
            flecke: zeiten.map(|(s, t)| {
                let m = ort + b.v * t;
                Fleck::neu(wasser, s, [m.x, m.z], voraus, self.fleck.0, self.fleck.1)
            }),
            stroemung: zeiten.map(|(s, t)| {
                let tief = Vektor::neu(0.0, 0.3 * self.tiefgang, 0.0);
                // Die Abschnitte stehen in gleichem Abstand auf einer Geraden.
                let [erster, zweiter] = [0, 1].map(|i| self.abschnitte[i].arm);
                let ab = ort + b.v * t + b.drehung.drehen(erster - tief);
                let weiter = b.drehung.drehen(zweiter - erster);
                wasser.stroemungen(ab, weiter, ABSCHNITTE, s)
            }),
            ort,
        }
    }

    /// Druck auf die Haut in Druckhöhen, Moment um den Schwerpunkt.
    fn druck(&self, matrix: &[Vektor; 3], hoehe: impl Fn(Vektor) -> f64) -> Wasserdruck {
        let ecken: Vec<Druckecke> = self
            .huelle
            .ecken
            .iter()
            .map(|e| Druckecke {
                ort: *e,
                druck: hoehe(drehen(matrix, *e)),
            })
            .collect();
        let mut druck = Wasserdruck::default();
        for d in &self.huelle.dreiecke {
            nasser_teil(d.map(|i| ecken[i as usize]), |t| druck.dazu(t));
        }
        druck
    }

    fn aenderung(
        &self,
        l: &Lage,
        zeit: f64,
        u: &Umgebung,
        last: &Sechs,
        beladen: Option<&Beladen>,
    ) -> Aenderung {
        let matrix = matrix(l.drehung);
        let ort = u.ort + l.weg;
        let mischen = |a: Vektor, b: Vektor| a + (b - a) * zeit;
        // Druckhöhe an einem Ort ab Schwerpunkt, schon in äusseren Achsen.
        let hoehe = |r: Vektor| {
            let p = ort + r;
            let (a, b) = (u.flecke[0].hoehen(p.x, p.z), u.flecke[1].hoehen(p.x, p.z));
            druckhoehe(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * zeit), p.y)
        };
        let druck = self.druck(&matrix, hoehe);
        let oben = zurueck(&matrix, Vektor::neu(0.0, 1.0, 0.0));
        let m = self.masse.masse;
        let mut kraft = druck.kraft * (meerwasser() * SCHWERE) - oben * (m * SCHWERE);
        let mut moment = druck.moment * (meerwasser() * SCHWERE);
        // Kreiselglieder des starren Körpers.
        kraft += l.v.kreuz(l.w) * m;
        moment += self.masse.traegheit.mal(l.w).kreuz(l.w);

        if let Some(b) = beladen {
            let tempo = l.v + l.w.kreuz(b.arm);
            let k = (tempo.kreuz(l.w) - oben * SCHWERE) * b.masse;
            kraft += k;
            moment += b.arm.kreuz(k);
        }

        // Mitschwingendes Wasser, gemessen gegen die örtliche Strömung.
        let [v, a]: [Vec<Vektor>; 2] = [|s: &Stroemung| s.v, |s: &Stroemung| s.a].map(|f| {
            let [an, ab] = &u.stroemung;
            an.iter()
                .zip(ab)
                .map(|(p, q)| zurueck(&matrix, mischen(f(p), f(q))))
                .collect()
        });
        let mittel = |w: &[Vektor]| {
            w.iter().fold(Vektor::NULL, |s, v| s + *v) * (1.0 / f64::from(ABSCHNITTE))
        };
        let (mitte, relativ) = (mittel(&v), l.v - mittel(&v));
        let mut impuls = (Vektor::neu(self.laengs * relativ.x, 0.0, 0.0), Vektor::NULL);
        for ((s, v), a) in self.abschnitte.iter().zip(&v).zip(&a) {
            let tempo = s.tempo(l.v - *v, l.w);
            let (p, q) = s.auf_schwerpunkt(s.impuls(tempo));
            impuls = (impuls.0 + p, impuls.1 + q);
            let welle = *a - l.w.kreuz(*v);
            let mut k = s.impuls([welle.z, welle.y, 0.0]);
            if self.verluste == Verluste::An {
                k[1] -= s.hubdaempfung * tempo[1];
            }
            let (p, q) = s.auf_schwerpunkt(k);
            kraft += p;
            moment += q;
        }
        kraft.x += self.laengs * (mittel(&a) - l.w.kreuz(mitte)).x;
        kraft += impuls.0.kreuz(l.w);
        moment += impuls.1.kreuz(l.w) + impuls.0.kreuz(relativ);

        if self.verluste == Verluste::An {
            let (k, q) = self.widerstand(l, relativ.x, &v, druck.flaeche, |r| {
                hoehe(drehen(&matrix, r))
            });
            kraft += k;
            moment += q;
        }
        let mut gesamt = sechs(kraft, moment);
        gesamt.iter_mut().zip(last).for_each(|(a, b)| *a += b);
        let q = l.drehung;
        let w = l.w * 0.5;
        Aenderung {
            weg: drehen(&matrix, l.v),
            drehung: [
                q.w * w.x + q.y * w.z - q.z * w.y,
                q.w * w.y + q.z * w.x - q.x * w.z,
                q.w * w.z + q.x * w.y - q.y * w.x,
                -(q.x * w.x + q.y * w.y + q.z * w.z),
            ],
            bewegung: beladen
                .map_or(&self.umkehrung, |b| &b.umkehrung)
                .mal(&gesamt),
        }
    }

    /// Reibung und Wellenwiderstand bei dieser Fahrt in m/s, in N. Beide bremsen.
    #[must_use]
    pub fn fahrwiderstand(&self, fahrt: f64, nasse_flaeche: f64) -> [f64; 2] {
        // Reibungslinie der ITTC von 1957.
        let reynolds = (fahrt.abs() * self.laenge / ZAEHIGKEIT).max(1e4);
        let reibung = self.beiwerte.reibung * 0.075 / (reynolds.log10() - 2.0).powi(2);
        let froude = fahrt.abs() / (SCHWERE * self.laenge).sqrt();
        let wellen = kurve(&self.beiwerte.wellenwiderstand, froude);
        [
            0.5 * meerwasser() * nasse_flaeche * reibung * fahrt * fahrt,
            wellen * self.masse.masse * SCHWERE,
        ]
    }

    /// Benetzte Fläche in Ruhe in m² und Länge in der Wasserlinie in m.
    #[must_use]
    pub fn benetzt(&self) -> [f64; 2] {
        let matrix = matrix(Drehung::default());
        let hoehe = self.wasserlinie() - self.masse.schwerpunkt.y;
        [self.druck(&matrix, |r| hoehe - r.y).flaeche, self.laenge]
    }

    /// Reibung, Wellenwiderstand, Querwiderstand und Seitenkraft des Kiels.
    fn widerstand(
        &self,
        l: &Lage,
        fahrt: f64,
        stroemung: &[Vektor],
        nasse_flaeche: f64,
        hoehe: impl Fn(Vektor) -> f64,
    ) -> (Vektor, Vektor) {
        let [reibung, wellen] = self.fahrwiderstand(fahrt, nasse_flaeche);
        let laengs = -fahrt.signum() * (reibung + wellen);
        let mut kraft = Vektor::neu(laengs, 0.0, 0.0);
        let mut moment = Vektor::neu(0.0, self.druckpunkt, 0.0).kreuz(kraft);
        moment.x -= self.rolldaempfung * l.w.x;

        for f in &self.felder {
            let nass = stufe(-f.halbe_hoehe, f.halbe_hoehe, hoehe(f.arm));
            if nass == 0.0 {
                continue;
            }
            let quer = (l.v - stroemung[f.abschnitt] + l.w.kreuz(f.arm)).z;
            let k = -0.5 * meerwasser() * f.beiwert * f.flaeche * nass * quer * quer.abs();
            // Nur das Rollen schwingt, Abdrift ist ein Dauerstrom.
            let k = Vektor::neu(0.0, 0.0, k + nass * f.platte.dazu(l.w.x * f.arm.y));
            kraft += k;
            moment += f.arm.kreuz(k);
        }
        // Schlanker Körper nach Jones.
        if let Some((k, i)) = &self.hinterkante
            && fahrt > 0.0
        {
            let [quer, _, rollen] = k.impuls(k.tempo(l.v - stroemung[*i], l.w));
            let (p, q) = k.auf_schwerpunkt([-fahrt * quer, 0.0, -fahrt * rollen]);
            kraft += p;
            moment += q;
        }
        (kraft, moment)
    }

    /// Bewegungs- und Lageenergie in glattem Wasser ohne Strömung in J. Ohne
    /// Verluste bleibt sie gleich. `ruhewasser` ist ein Ort in der Wasserfläche.
    #[must_use]
    pub fn energie(&self, z: &Zustand, ruhewasser: &Ort) -> Option<f64> {
        let b = &z.bewegung;
        let hoehe = b.ort.minus(ruhewasser)?.y;
        let innen = b.drehung.umgekehrt();
        let v = sechs(innen.drehen(b.v), innen.drehen(b.omega));
        let p = self.traegheit.mal(&v);
        let bewegung: f64 = v.iter().zip(p).map(|(a, b)| a * b / 2.0).sum();
        let mut netz = self.huelle.clone();
        for e in &mut netz.ecken {
            *e = b.drehung.drehen(*e) + Vektor::neu(0.0, hoehe, 0.0);
        }
        let nass = unter_wasser(&netz, 0.0);
        let lage = self.masse.masse * hoehe - meerwasser() * nass.masse * nass.schwerpunkt.y;
        Some(bewegung + SCHWERE * lage)
    }

    /// Aufrichtendes Moment in glattem Wasser bei fester Krängung, in N·m.
    /// Der Körper taucht so tief, dass Gewicht und Auftrieb gleich sind.
    #[must_use]
    pub fn aufrichtend(&self, kraengung: f64) -> f64 {
        let matrix = matrix(Drehung::um(Vektor::neu(1.0, 0.0, 0.0), kraengung));
        let volumen = self.masse.masse / meerwasser();
        let weit = self.fleck.0[0].max(self.fleck.0[1]);
        let hoehe = halbieren([-weit, weit], |h| {
            let d = self.druck(&matrix, |r| -(h + r.y));
            drehen(&matrix, d.kraft).y < volumen
        });
        let d = self.druck(&matrix, |r| -(hoehe + r.y));
        -d.moment.x * meerwasser() * SCHWERE
    }
}

impl Lage {
    fn weiter(&self, a: &Aenderung, dauer: f64) -> Self {
        let (v, w) = zwei(a.bewegung);
        let q = self.drehung;
        Self {
            weg: self.weg + a.weg * dauer,
            drehung: Drehung {
                x: q.x + a.drehung[0] * dauer,
                y: q.y + a.drehung[1] * dauer,
                z: q.z + a.drehung[2] * dauer,
                w: q.w + a.drehung[3] * dauer,
            }
            .normiert(),
            v: self.v + v * dauer,
            w: self.w + w * dauer,
        }
    }
}

fn mitteln(a: &Aenderung, b: &Aenderung, c: &Aenderung, d: &Aenderung) -> Aenderung {
    let m = |a: f64, b: f64, c: f64, d: f64| (a + 2.0 * (b + c) + d) / 6.0;
    Aenderung {
        weg: (a.weg + (b.weg + c.weg) * 2.0 + d.weg) * (1.0 / 6.0),
        drehung: std::array::from_fn(|i| m(a.drehung[i], b.drehung[i], c.drehung[i], d.drehung[i])),
        bewegung: std::array::from_fn(|i| {
            m(a.bewegung[i], b.bewegung[i], c.bewegung[i], d.bewegung[i])
        }),
    }
}

/// Zeilen der Drehmatrix, einmal gebildet billiger als viele Quaternionen.
fn matrix(q: Drehung) -> [Vektor; 3] {
    let spalte = |x, y, z| q.drehen(Vektor::neu(x, y, z)).feld();
    let s = [
        spalte(1.0, 0.0, 0.0),
        spalte(0.0, 1.0, 0.0),
        spalte(0.0, 0.0, 1.0),
    ];
    std::array::from_fn(|i| Vektor::neu(s[0][i], s[1][i], s[2][i]))
}

fn drehen(m: &[Vektor; 3], v: Vektor) -> Vektor {
    Vektor::neu(m[0].punkt(v), m[1].punkt(v), m[2].punkt(v))
}

fn zurueck(m: &[Vektor; 3], v: Vektor) -> Vektor {
    m[0] * v.x + m[1] * v.y + m[2] * v.z
}

/// Linear zwischen den Stützpunkten, am Ende fortgesetzt.
fn kurve(punkte: &[[f64; 2]], x: f64) -> f64 {
    if punkte.len() < 2 {
        return punkte.first().map_or(0.0, |p| p[1]);
    }
    let i = punkte
        .partition_point(|p| p[0] <= x)
        .clamp(1, punkte.len() - 1);
    let ([a, u], [b, v]) = (punkte[i - 1], punkte[i]);
    u + (v - u) * ((x - a) / (b - a))
}

/// Teilt die Längsebene eines Abschnitts in Lagen, noch in Körperkoordinaten.
fn felder(
    huelle: &Netz,
    abschnitt: usize,
    [x, dx]: [f64; 2],
    [rund, scharf]: &[f64; 2],
) -> Vec<Feld> {
    let schnitt = schneiden(huelle, x, f64::MAX);
    let hoehen = || schnitt.iter().flatten().map(|p| p[1]);
    let (unten, oben) = (
        hoehen().fold(f64::MAX, f64::min),
        hoehen().fold(f64::MIN, f64::max),
    );
    if unten >= oben {
        return Vec::new();
    }
    let h = (oben - unten) / f64::from(LAGEN);
    (0..LAGEN)
        .map(|j| {
            let y = unten + h * (f64::from(j) + 0.5);
            // Breite in dieser Höhe aus den Stücken, die sie kreuzen.
            let breite: f64 = schnitt
                .iter()
                .filter(|[p, q]| (p[1] < y) != (q[1] < y))
                .map(|[p, q]| {
                    let z = p[0] + (q[0] - p[0]) * ((y - p[1]) / (q[1] - p[1]));
                    if q[1] > p[1] { z } else { -z }
                })
                .sum();
            let schmal = breite < 0.15 * (oben - unten);
            Feld {
                arm: Vektor::neu(x, y, 0.0),
                flaeche: h * dx,
                halbe_hoehe: h / 2.0,
                beiwert: if schmal { *scharf } else { *rund },
                abschnitt,
                scharf: schmal,
                platte: Schwingplatte::default(),
            }
        })
        .collect()
}

/// Hinteres und vorderes Ende der benetzten Haut.
fn nasse_laenge(huelle: &Netz, wasserlinie: f64) -> [f64; 2] {
    let mut enden = [f64::MAX, f64::MIN];
    for d in &huelle.dreiecke {
        let e = huelle.dreieck(*d).map(|ort| Druckecke {
            ort,
            druck: wasserlinie - ort.y,
        });
        nasser_teil(e, |t| {
            for p in t {
                enden = [enden[0].min(p.ort.x), enden[1].max(p.ort.x)];
            }
        });
    }
    enden
}

/// Stelle, ab der `hoch` gilt, durch Halbieren.
fn halbieren([mut a, mut b]: [f64; 2], hoch: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..60 {
        let m = f64::midpoint(a, b);
        if hoch(m) { b = m } else { a = m }
    }
    f64::midpoint(a, b)
}

/// Höhe der Wasserlinie, bei der die Hülle das Volumen verdrängt.
fn schwimmlage(huelle: &Netz, volumen: f64) -> f64 {
    let hoehen = || huelle.ecken.iter().map(|e| e.y);
    let grenzen = [
        hoehen().fold(f64::MAX, f64::min),
        hoehen().fold(f64::MIN, f64::max),
    ];
    halbieren(grenzen, |h| unter_wasser(huelle, h).masse >= volumen)
}

/// Krängung um die Längsachse (`+z` taucht ein), Trimm (`+x` hoch) und Kurs in
/// Radiant. Der Kurs zählt von `+x` nach `+z`.
#[must_use]
pub fn winkel(drehung: Drehung) -> [f64; 3] {
    let vorn = drehung.drehen(Vektor::neu(1.0, 0.0, 0.0));
    let rechts = drehung.drehen(Vektor::neu(0.0, 0.0, 1.0));
    let hoch = drehung.drehen(Vektor::neu(0.0, 1.0, 0.0));
    [
        (-rechts.y).atan2(hoch.y),
        vorn.y.clamp(-1.0, 1.0).asin(),
        vorn.z.atan2(vorn.x),
    ]
}
