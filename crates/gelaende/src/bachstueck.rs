//! Ein festes Stück Bach oder Lagune als Raster, damit der Wasserlöser es rechnen kann.
//!
//! Enthalten sind Bett, Ruhespiegel und Untergrund, dazu, wo wie viel Wasser hineinkommt
//! und wo es hinausläuft. Lose Steine fehlen: Der Spieler trägt sie weg, ihre Draufsicht
//! kommt aus `fels::geroell::draufsicht`.

use crate::bach::{Bach, Bachpunkt};
use crate::{Gelaende, Karte};
use glam::{DVec2, IVec2, UVec2, Vec2};
use kern::aufgaben::{Arena, im_spiel};

/// Höhe in trockenen Zellen von [`Bachstueck::spiegel`].
pub const TROCKEN: f32 = -1000.0;

/// Lage eines Stücks: Zellen zu `zelle` m ab der Ecke mit den kleinsten Koordinaten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ausschnitt {
    pub ecke: DVec2,
    pub zelle: f64,
    pub zahl: UVec2,
}

impl Ausschnitt {
    /// Vom Steilstück bis in die Lagune hinter der Ankerbucht der Pirateninsel, für das
    /// erste gerechnete Süsswasser. 32,768 m im Quadrat.
    pub const EINLAUF: Self = Self {
        ecke: DVec2::new(-135.168, 49.152),
        zelle: 0.064,
        zahl: UVec2::new(512, 512),
    };

    /// Mitte einer Zelle.
    #[must_use]
    pub fn ort(&self, zelle: IVec2) -> DVec2 {
        self.ecke + (zelle.as_dvec2() + 0.5) * self.zelle
    }

    #[must_use]
    pub fn mass(&self) -> DVec2 {
        self.zahl.as_dvec2() * self.zelle
    }

    fn enthaelt(&self, p: Vec2) -> bool {
        let q = p.as_dvec2() - self.ecke;
        q.cmpge(DVec2::ZERO).all() && q.cmplt(self.mass()).all()
    }
}

/// Wo der Bach den Rand eines Stücks quert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Randstelle {
    pub ort: Vec2,
    /// Fliessrichtung, Länge 1.
    pub nach: Vec2,
    /// Breite des Betts in m.
    pub breite: f32,
    /// Höhe der Bettmitte und des Ruhespiegels in m.
    pub sohle: f32,
    pub spiegel: f32,
    /// Grundabfluss in m³/s bei gewöhnlichem Wetter.
    pub zufluss: f32,
}

/// Raster zeilenweise, x läuft am schnellsten.
#[derive(Clone, Debug)]
pub struct Bachstueck {
    pub lage: Ausschnitt,
    /// Höhe des Bodens in m, ohne lose Steine.
    pub bett: Vec<f32>,
    /// Ruhespiegel in m, neben dem Wasser [`TROCKEN`].
    pub spiegel: Vec<f32>,
    /// Dicke des lockeren Bodens in m, für das Versickern.
    pub locker: Vec<f32>,
    pub hinein: Vec<Randstelle>,
    pub hinaus: Vec<Randstelle>,
}

impl Bachstueck {
    #[must_use]
    pub fn neu(karte: &Karte, lage: Ausschnitt) -> Self {
        let orte: Vec<DVec2> = (0..lage.zahl.y.cast_signed())
            .flat_map(|j| (0..lage.zahl.x.cast_signed()).map(move |i| lage.ort(IVec2::new(i, j))))
            .collect();
        let mut stueck = Self {
            lage,
            bett: orte.iter().map(|p| karte.hoehe(*p) as f32).collect(),
            spiegel: Vec::new(),
            locker: orte.iter().map(|p| karte.boden(*p).locker).collect(),
            hinein: Vec::new(),
            hinaus: Vec::new(),
        };
        stueck.spiegel = (orte.iter().zip(&stueck.bett))
            .map(|(p, h)| match karte.suesswasser(*p) {
                Some(t) if t > 0.0 => h + t,
                _ => TROCKEN,
            })
            .collect();
        for b in karte.baeche() {
            let q = grundabfluss(karte, b);
            for w in b.punkte.windows(2) {
                let stelle = |p: &Bachpunkt| Randstelle {
                    ort: p.ort,
                    nach: (w[1].ort - w[0].ort).normalize_or_zero(),
                    breite: p.breite,
                    sohle: p.sohle,
                    spiegel: p.spiegel,
                    zufluss: q,
                };
                match [&w[0], &w[1]].map(|p| lage.enthaelt(p.ort)) {
                    [false, true] => stueck.hinein.push(stelle(&w[1])),
                    [true, false] => stueck.hinaus.push(stelle(&w[0])),
                    _ => {}
                }
            }
        }
        stueck
    }
}

/// Mittlere Tiefe und Fläche eines Querschnitts durch das Wasser, in m und m².
fn querschnitt(karte: &Karte, mitte: DVec2, quer: DVec2) -> (f64, f64) {
    const SCHRITT: f64 = 0.05;
    let tiefen = (-60..=60).filter_map(|i| {
        let t = karte.suesswasser(mitte + quer * (SCHRITT * f64::from(i)))?;
        (t > 0.0).then_some(f64::from(t))
    });
    let (summe, zahl) = tiefen.fold((0.0, 0), |(s, n), t| (s + t, n + 1));
    (summe / f64::from(zahl.max(1)), summe * SCHRITT)
}

/// Wie das Wasser an einem Punkt eines Bachs strömt. Bei `t` m Tiefe fliesst es mit
/// `fluss` · t^⅔ m/s, so kommt im ganzen Querschnitt der Grundabfluss heraus.
#[derive(Clone, Debug, PartialEq)]
pub struct Stromstelle {
    pub ort: Vec2,
    /// Fliessrichtung, Länge 1.
    pub nach: Vec2,
    pub fluss: f32,
    /// Gefälle des Spiegels.
    pub steil: f32,
    /// Höhe des Spiegels laut Landkarte in m.
    pub spiegel: f32,
    /// Breite des Betts in m, siehe [`Bachpunkt::breite`].
    pub breite: f32,
    /// Um so viele m steht der Spiegel anders als auf der Landkarte, bei jedem Zufluss von
    /// [`KLEINSTER`] an, Stufe um Stufe das Doppelte. Folgt aus dem Querschnitt, auch neben dem
    /// Bett, und aus dem Rückstau.
    pub stand: [f32; STUFEN],
    /// Das Tempo wächst mit dem Zufluss hoch `1 - frei`, zusätzlich zur Tiefe. 1, wo der
    /// Querschnitt genug fasst, weniger in Lagune und Meer. Beim 4- und beim 64-fachen Zufluss,
    /// siehe [`Stromstelle::frei_bei`].
    pub frei: [f32; 2],
    /// Gewöhnlicher Abfluss des ganzen Bachs in m³/s, siehe [`grundabfluss`].
    pub menge: f32,
}
impl Stromstelle {
    /// `frei` bei diesem Vielfachen des gewöhnlichen Abflusses, ebenso im Shader.
    #[must_use]
    pub fn frei_bei(&self, zufluss: f64) -> f64 {
        let teil = ((zufluss.log2() - 2.0) / 4.0).clamp(0.0, 1.0);
        let [a, b] = self.frei.map(f64::from);
        a + (b - a) * teil
    }
}
/// Stufen von [`Stromstelle::stand`], von 1/16 bis zum 128-fachen des gewöhnlichen Abflusses.
pub const STUFEN: usize = 12;
/// Vielfaches des gewöhnlichen Abflusses bei der ersten Stufe.
pub const KLEINSTER: f64 = 1.0 / 16.0;
/// Hier steht der gewöhnliche Abfluss.
const GEWOEHNLICH: usize = 4;

/// Vielfaches des gewöhnlichen Abflusses bei dieser Stufe
#[must_use]
pub fn zufluss_bei(stufe: usize) -> f64 {
    KLEINSTER * f64::from(1_u32 << stufe)
}

/// Strömung aller Bäche, jeder von oben nach unten.
///
/// Sie folgt aus der Menge und nicht aus dem Gefälle der Landkarte. Vor der Mündung und in der
/// Lagune ist deren Spiegel eben, aus ihm stünde das Wasser dort still und schösse am ersten
/// Knick los.
pub(crate) fn stromstellen(karte: &Karte, baeche: &[Bach]) -> Vec<Vec<Stromstelle>> {
    // Ein Seitenbach staut sich am grösseren, der muss darum vorher fertig sein.
    let muendungen = |mut nr: usize| {
        let mut zahl = 0;
        while let Some(ziel) = baeche[nr].muendet_in {
            nr = ziel as usize;
            zahl += 1;
        }
        zahl
    };
    let mut folge: Vec<usize> = (0..baeche.len()).collect();
    folge.sort_by_key(|nr| muendungen(*nr));
    let mut fertig: Vec<Vec<Stromstelle>> = vec![Vec::new(); baeche.len()];
    for nr in folge {
        let ende = baeche[nr].punkte.last().map_or(Vec2::ZERO, |p| p.ort);
        let weit = |s: &&Stromstelle| s.ort.distance(ende);
        let unten = (baeche[nr].muendet_in)
            .and_then(|z| (fertig[z as usize].iter()).min_by(|a, b| weit(a).total_cmp(&weit(b))));
        fertig[nr] = entlang(karte, &baeche[nr], unten);
    }
    fertig
}

/// Ein Bach. `unten` ist die Stelle, an der er in einen grösseren mündet, sonst ist es das Meer.
fn entlang(karte: &Karte, bach: &Bach, unten: Option<&Stromstelle>) -> Vec<Stromstelle> {
    /// Punkte zu beiden Seiten, über die gemittelt wird, je rund 2 m.
    const GLATT: usize = 2;
    let menge = f64::from(grundabfluss(karte, bach));
    let p = &bach.punkte;
    let fenster = |i: usize| (i.saturating_sub(GLATT), (i + GLATT).min(p.len() - 1));
    let nach = |i: usize| {
        let (a, b) = fenster(i);
        (p[b].ort - p[a].ort).normalize_or_zero()
    };
    let schnitte = im_spiel(Arena::Welt).sammeln(p.len(), 1, |r| {
        Schnitt::neu(karte, &p[r.start], nach(r.start))
    });
    let im_meer: Vec<bool> = (p.iter())
        .map(|p| karte.uferabstand(p.ort.as_dvec2()) < 0.0)
        .collect();
    // Der Auslauf gehört dazu, bis sein Spiegel auf der Landkarte fällt.
    let mut in_lagune = vec![false; p.len()];
    for i in 0..p.len() {
        let drin = karte.lagunentiefe(p[i].ort.as_dvec2());
        let weiter = i > 0 && in_lagune[i - 1] && p[i - 1].spiegel - p[i].spiegel < 0.005;
        in_lagune[i] = weiter || drin.is_some_and(|t| t > 0.0);
    }
    let staende: [Vec<f64>; STUFEN] = std::array::from_fn(|k| {
        let unten = unten.map(|u| f64::from(u.spiegel + u.stand[k]));
        staende(
            p,
            &schnitte,
            &im_meer,
            &in_lagune,
            menge * zufluss_bei(k),
            unten,
        )
    });
    // Was der Querschnitt um diese Stelle bei dieser Stufe leitet
    let leitet = |i: usize, k: usize| {
        let (a, b) = fenster(i);
        let summe: f64 = (a..=b).map(|j| schnitte[j].leitet(staende[k][j])).sum();
        (summe / (b - a + 1) as f64).max(1e-4)
    };
    (0..p.len())
        .map(|i| {
            let (a, b) = fenster(i);
            let lang = p[a..=b]
                .windows(2)
                .map(|w| w[0].ort.distance(w[1].ort))
                .sum::<f32>();
            let gewoehnlich = leitet(i, GEWOEHNLICH);
            let frei = |k: usize| {
                let fasst = leitet(i, GEWOEHNLICH + k) / gewoehnlich;
                (fasst.log2() / k as f64).clamp(0.0, 2.0) as f32
            };
            Stromstelle {
                ort: p[i].ort,
                nach: nach(i),
                fluss: (menge / gewoehnlich) as f32,
                steil: ((p[a].spiegel - p[b].spiegel) / lang.max(0.1)).max(0.0),
                spiegel: p[i].spiegel,
                breite: p[i].breite,
                stand: std::array::from_fn(|k| staende[k][i] as f32),
                frei: [2, 6].map(frei),
                menge: menge as f32,
            }
        })
        .collect()
}

/// Um so viele m steht der Spiegel an jedem Punkt anders als auf der Landkarte, wenn `menge`
/// m³/s fliessen. Von unten her Punkt um Punkt: Was die Reibung auf dem Weg an Höhe braucht,
/// steht das Wasser oben höher. So staut es sich vor Engstellen, und eine Lagune steigt, sobald
/// ihr Auslauf es verlangt. Gegen den Löser gemessen liegt es im Median 0 bis 3 cm daneben,
/// von 1- bis 64-fach.
fn staende(
    p: &[Bachpunkt],
    schnitte: &[Schnitt],
    im_meer: &[bool],
    in_lagune: &[bool],
    menge: f64,
    unten: Option<f64>,
) -> Vec<f64> {
    // Steiler als eins zu eins verliert Wasser im Bett keine Höhe, es fällt.
    let verlust = |s: &Schnitt, stand: f64| {
        let fasst = s.leitet(stand) / MANNING;
        (menge / fasst.max(1e-6)).powi(2).min(1.0)
    };
    let mut aus = vec![0.0; p.len()];
    // Spiegel und Gefälle am Punkt darunter
    let mut davor = unten.map(|spiegel| (spiegel, 0.0));
    for i in (0..p.len()).rev() {
        let karte = f64::from(p[i].spiegel);
        // Das Meer steigt mit keinem Bach.
        let steht = im_meer[i].then_some((karte, 0.0));
        let Some((spiegel, steil)) = davor.filter(|_| steht.is_none()) else {
            davor = steht.or(Some((karte, verlust(&schnitte[i], 0.0))));
            continue;
        };
        let lang = p
            .get(i + 1)
            .map_or(0.0, |q| f64::from(q.ort.distance(p[i].ort)));
        let zuviel = |h: usize| {
            let stand = STAND_AB + STAND_JE * h as f64;
            let braucht = 0.5 * lang * (verlust(&schnitte[i], stand) + steil);
            karte + stand - spiegel - braucht
        };
        // Steigt mit `h`, die Nullstelle ist der gesuchte Stand.
        // An einer Steilstufe hält kein Rückstau, dort bleibt die Tiefe, die im freien Fall
        // noch alles fasst.
        let zu_wenig = |l: &f64| *l < menge * MANNING;
        let tiefster = schnitte[i].0.partition_point(zu_wenig).min(STAENDE - 2);
        let (mut a, mut b) = (tiefster, STAENDE - 1);
        while b - a > 1 {
            let m = usize::midpoint(a, b);
            if zuviel(m) > 0.0 { b = m } else { a = m }
        }
        let (u, o) = (zuviel(a), zuviel(b));
        let teil = if o > u {
            (-u / (o - u)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        aus[i] = STAND_AB + STAND_JE * (a as f64 + teil);
        // Der Strandwall hält eine Lagune auf der Höhe der Landkarte.
        if in_lagune[i] {
            aus[i] = aus[i].max(0.0);
        }
        davor = Some((karte + aus[i], verlust(&schnitte[i], aus[i])));
    }
    aus
}

/// Rauheit nach Manning, ebenso in `wasser::bach`, sonst stünde das Wasser am Rand des
/// gerechneten Stücks anders als daneben.
const MANNING: f64 = 0.040;
/// Stände, für die ein Querschnitt gerechnet wird: der tiefste gegen die Landkarte und der
/// Abstand in m.
const STAENDE: usize = 181;
const STAND_AB: f64 = -0.6;
const STAND_JE: f64 = 0.02;

/// Je Stand die Summe von t^5/3 quer über den Bach
struct Schnitt([f64; STAENDE]);
impl Schnitt {
    fn neu(karte: &Karte, p: &Bachpunkt, nach: Vec2) -> Self {
        let (mitte, quer) = (p.ort.as_dvec2(), nach.as_dvec2().perp());
        // In der Rinne eng, daneben genügt es gröber.
        let innen = (-24..=24).map(|k| (0.125 * f64::from(k), 0.125));
        let aussen = (13..=64).flat_map(|k| [1.0, -1.0].map(|r| (r * 0.25 * f64::from(k), 0.25)));
        let mut summe = [0.0; STAENDE];
        for (weg, breit) in innen.chain(aussen) {
            let ort = mitte + quer * weg;
            let tief = f64::from(p.spiegel) - karte.hoehe(ort);
            // Eine Lagune ist viel breiter als der Bach, der durch sie läuft.
            let lagune = karte.lagunentiefe(ort);
            for (h, s) in summe.iter_mut().enumerate() {
                let stand = STAND_AB + STAND_JE * h as f64;
                let t = ueber_ufer(tief, stand, weg.abs(), f64::from(p.breite));
                let t = lagune.map_or(t, |l| t.max(f64::from(l) + stand));
                if t > 0.0 {
                    *s += t.powf(5.0 / 3.0) * breit;
                }
            }
        }
        Self(summe)
    }

    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn leitet(&self, stand: f64) -> f64 {
        let stelle = ((stand - STAND_AB) / STAND_JE).clamp(0.0, (STAENDE - 1) as f64);
        let i = (stelle as usize).min(STAENDE - 2);
        self.0[i] + (self.0[i + 1] - self.0[i]) * (stelle - i as f64)
    }
}

/// Tiefe in m, wenn der Spiegel `hoch` m über dem der Landkarte steht, `weg` m neben der Mitte
/// und `tief` unter ihm. Je höher, desto weiter tritt der Bach über. Ebenso `hochwasserlage` im
/// Shader.
#[must_use]
pub fn ueber_ufer(tief: f64, hoch: f64, weg: f64, breite: f64) -> f64 {
    let aussen = weg - breite - 8.0 * hoch.clamp(0.0, 1.0);
    let voll = tief + hoch;
    if aussen > 0.0 {
        voll.min(0.25 - 0.35 * aussen)
    } else {
        voll
    }
}

/// Was der Bach bei seinem Ruhespiegel führt, in m³/s: der mittlere Wert über alle Strecken
/// mit gleichmässigem Gefälle. Einer für den ganzen Bach, sonst entstünde und verschwände
/// unterwegs Wasser.
#[must_use]
pub fn grundabfluss(karte: &Karte, bach: &Bach) -> f32 {
    let mut mengen: Vec<f64> = (bach.punkte.windows(2))
        .filter_map(|w| {
            let (a, b) = (w[0].ort.as_dvec2(), w[1].ort.as_dvec2());
            let lang = a.distance(b);
            let steil = f64::from(w[0].spiegel - w[1].spiegel) / lang;
            if !(0.015..0.10).contains(&steil) {
                return None;
            }
            let (tief, flaeche) = querschnitt(karte, 0.5 * (a + b), ((b - a) / lang).perp());
            let rau = (0.32 * steil.powf(0.38) * tief.max(0.01).powf(-0.16)).max(0.045);
            Some(flaeche * tief.powf(2.0 / 3.0) * steil.sqrt() / rau)
        })
        .collect();
    mengen.sort_by(f64::total_cmp);
    mengen.get(mengen.len() / 2).copied().unwrap_or(0.0) as f32
}
