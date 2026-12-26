//! Steine liegen aneinander, statt ineinander zu stecken.
//!
//! [`Streuung`](super::Streuung) hält nur Kreise auseinander. Hier rückt jeder Stein so weit
//! von den grösseren weg, bis seine wirkliche Form frei ist. Der grössere bleibt liegen, bei
//! gleicher Grösse entscheidet der Name. Feste Felsen liegen immer.
//!
//! In jeder Runde rücken alle zugleich, und die Zahl der Runden ist fest. Ein Stein hängt
//! darum nur von einem begrenzten Umkreis ab. Jede Kachel kommt für sich zum selben Ergebnis,
//! gleich welche Nachbarn schon gerechnet sind.

use super::{GROESSTER, GROESSTER_BLOCK, Geroellstein, KACHEL, kachel};
use glam::{DVec2, IVec2, Quat, Vec3, Vec3Swizzles};
use std::{cell::OnceCell, collections::HashMap, sync::Arc};

/// Ein Stein mit Form und Lage, wie ihn Bild und Physik sehen.
#[derive(Clone, Copy, Debug)]
pub struct Liegend {
    pub ort: Vec3,
    pub lage: Quat,
    /// Halbe längste Achse in m.
    pub halb: f32,
    /// Nummer der Form, nur für [`Gestalt`].
    pub form: u32,
}

/// Darf sich den Boden merken, denn Nachbarn liegen oft in derselben Zelle.
pub type Leger<'a> = Box<dyn Fn(&Geroellstein) -> Liegend + 'a>;

/// Ein fester Felsen, dem Steine ausweichen.
pub trait Fester: Send + Sync {
    /// Mitte und Halbmesser, ausserhalb dessen nichts mehr von ihm liegt.
    fn huelle(&self) -> (DVec2, f32);
    /// Wie [`Gestalt::steckt`].
    fn steckt(&self, weicht: &Liegend) -> Option<(f32, Vec3)>;
}

/// Was das Gelände über die Formen der Steine wissen muss. Es kennt selbst keine.
pub trait Gestalt: Send + Sync {
    /// Sagt für die Steine einer Kachel, wie sie an ihrem Ort liegen.
    fn leger(&self) -> Leger<'_>;
    /// Wie tief `weicht` in `fest` steckt, in m, und in welche Richtung er hinauskommt.
    /// `None`, wenn sie sich nicht durchdringen.
    fn steckt(&self, weicht: &Liegend, fest: &Liegend) -> Option<(f32, Vec3)>;
    /// Alle festen Felsen, die bis auf `weit` m an diesen Ort reichen.
    fn felsen(&self, mitte: DVec2, weit: f64) -> Vec<Arc<dyn Fester>>;
    /// Vergisst Felsen, die weiter als `weit` m von `mitte` weg sind.
    fn vergessen(&self, mitte: DVec2, weit: f64);
}

/// Eine Runde trägt eine Verschiebung um einen Stein weiter.
pub(super) const RUNDEN: usize = 6;
/// So oft versucht ein Stein in einer Runde, allen grösseren zugleich auszuweichen.
const VERSUCHE: usize = 6;
/// So viel Luft bleibt nach dem Rücken in m. Eine gerundete Höhe füllt das nicht auf.
const LUFT: f32 = 0.0002;
/// Tiefer darf am Ende keiner stecken, sonst fällt der kleinere weg, in m.
const HOECHSTENS: f32 = 0.0008;
/// Weiter als so viele halbe Längen rückt kein Stein von seinem Ort weg.
const WEITESTER: f32 = 1.0;
/// So viele halbe Längen hebt es einen eingeklemmten Stein höchstens an.
const HOECHSTER: f32 = 0.3;
/// Kein Punkt einer Form liegt weiter von der Mitte weg als so viele halbe Längen.
pub const HUELLE: f32 = 1.25;

/// So weit wirkt ein Stein dieser Grösse höchstens auf einen anderen.
fn reicht(a: f32, b: f32) -> f64 {
    f64::from(HUELLE * (a + b))
}

/// So weit jenseits einer Kachel zählen Kiesel und Blöcke mit, in m. Je Runde einmal die
/// Reichweite, dazu eine für den Entscheid, wer wegfällt, und der Weg beider Steine.
pub(super) fn umkreis() -> [f64; 2] {
    let runden = RUNDEN as f64 + 1.0;
    let ruecken = |halb: f32| f64::from(2.0 * WEITESTER * halb);
    let kiesel = runden * reicht(GROESSTER, GROESSTER) + ruecken(GROESSTER);
    let bloecke = kiesel
        + reicht(GROESSTER, GROESSTER_BLOCK)
        + runden * reicht(GROESSTER_BLOCK, GROESSTER_BLOCK)
        + ruecken(GROESSTER_BLOCK);
    [kiesel, bloecke]
}

/// Der grössere zuerst. Kein Ort zählt, der sich noch ändert.
fn rang(s: &Geroellstein) -> (u32, [i32; 2], u32) {
    (s.halb.to_bits(), kachel(s.heim).to_array(), s.nummer)
}

struct Stelle {
    stein: Geroellstein,
    /// Erst wenn ihm einer nahe kommt. Die meisten Kiesel liegen für sich allein.
    liegt: OnceCell<Liegend>,
    /// In der letzten Runde gerückt.
    neu: bool,
}

impl Stelle {
    fn liegt(&self, legen: &Leger) -> &Liegend {
        self.liegt.get_or_init(|| legen(&self.stein))
    }
}

/// Steine einer Grössenklasse, nach Ort. Ein Nachbar liegt höchstens eine Zelle weiter.
struct Gitter {
    zelle: f64,
    da: HashMap<IVec2, Vec<u32>>,
}

/// So weit weg kann ein Stein liegen und dieser ihn nach dem Rücken beider noch berühren.
fn trifft(a: f32, b: f32) -> f64 {
    reicht(a, b) + f64::from(WEITESTER * (a + b))
}

impl Gitter {
    /// `groesster` nennt die halbe Länge des grössten Steins, der hineinkommt, `sucht` die des
    /// grössten, der sucht.
    fn neu(groesster: f32, sucht: f32) -> Self {
        Self {
            zelle: trifft(groesster, sucht),
            da: HashMap::new(),
        }
    }

    fn zelle(&self, p: DVec2) -> IVec2 {
        (p / self.zelle).floor().as_ivec2()
    }

    fn dazu(&mut self, p: DVec2, nr: u32) {
        self.da.entry(self.zelle(p)).or_default().push(nr);
    }

    fn um(&self, p: DVec2) -> impl Iterator<Item = u32> {
        let hier = self.zelle(p);
        (0..9)
            .filter_map(move |i| self.da.get(&(hier + IVec2::new(i % 3 - 1, i / 3 - 1))))
            .flatten()
            .copied()
    }
}

/// Je Stein alle grösseren, die er je berühren könnte. `steine` beginnt mit dem grössten.
fn groessere(steine: &[Geroellstein]) -> Vec<Vec<u32>> {
    let mut kiesel = Gitter::neu(GROESSTER, GROESSTER);
    // Kiesel suchen auch hier, aber nie weiter als ein Block.
    let mut bloecke = Gitter::neu(GROESSTER_BLOCK, GROESSTER_BLOCK);
    let suchen = |(nr, s): (u32, &Geroellstein)| {
        let nahe = |j: &u32| {
            let b = &steine[*j as usize];
            s.heim.distance_squared(b.heim) < trifft(s.halb, b.halb).powi(2)
        };
        let mut wer: Vec<_> = bloecke.um(s.heim).filter(nahe).collect();
        if s.halb > GROESSTER {
            bloecke.dazu(s.heim, nr);
        } else {
            wer.extend(kiesel.um(s.heim).filter(nahe));
            kiesel.dazu(s.heim, nr);
        }
        wer.sort_unstable();
        wer
    };
    (0..).zip(steine).map(suchen).collect()
}

/// Liefert die Steine aus `steine`, deren Name in die Kachel `k` gehört, an ihren endgültigen
/// Orten. `steine` muss alles aus [`umkreis`] enthalten.
pub(super) fn anlegen(
    gestalt: &dyn Gestalt,
    k: IVec2,
    mut steine: Vec<Geroellstein>,
) -> Vec<Geroellstein> {
    steine.sort_unstable_by_key(|s| std::cmp::Reverse(rang(s)));
    let groessere = groessere(&steine);
    let mitte = (k.as_dvec2() + 0.5) * KACHEL;
    // Bis in die Ecken, sonst rechneten zwei Kacheln mit verschiedenen Felsen.
    let weit = std::f64::consts::SQRT_2 * (0.5 * KACHEL + umkreis()[1]);
    let formen = &Formen {
        gestalt,
        legen: gestalt.leger(),
        felsen: gestalt.felsen(mitte, weit),
    };
    let mut alle: Vec<Stelle> = (steine.into_iter())
        .map(|stein| Stelle {
            stein,
            liegt: OnceCell::new(),
            neu: true,
        })
        .collect();
    for _ in 0..RUNDEN {
        let ziele: Vec<Option<(DVec2, f32)>> = (alle.iter().zip(&groessere))
            .map(|(s, wer)| {
                let stoert = s.neu || wer.iter().any(|j| alle[*j as usize].neu);
                stoert.then(|| ausweichen(formen, s, wer, &alle)).flatten()
            })
            .collect();
        let mut ruht = true;
        for (s, ziel) in alle.iter_mut().zip(ziele) {
            s.neu = ziel.is_some();
            if let Some((ort, gehoben)) = ziel {
                s.stein.ort = ort;
                s.stein.gehoben = gehoben;
                s.liegt = OnceCell::new();
                ruht = false;
            }
        }
        if ruht {
            break;
        }
    }
    let frei = |s: &Stelle, wer: &[u32]| {
        let tief = tiefster(formen, s, Vec3::ZERO, wer, &alle);
        tief.is_none_or(|(tief, _)| tief < HOECHSTENS)
    };
    let mut fertig: Vec<_> = (alle.iter().zip(&groessere))
        .filter(|(s, wer)| kachel(s.stein.heim) == k && frei(s, wer))
        .map(|(s, _)| s.stein)
        .collect();
    fertig.sort_unstable_by_key(|s| s.nummer);
    fertig
}

/// Alles, was eine Kachel zum Vergleichen braucht.
struct Formen<'a> {
    gestalt: &'a dyn Gestalt,
    legen: Leger<'a>,
    felsen: Vec<Arc<dyn Fester>>,
}

/// In welchem grösseren er am tiefsten steckt, wenn er um `weg` neben seinem Ort läge.
fn tiefster(
    formen: &Formen,
    s: &Stelle,
    weg: Vec3,
    wer: &[u32],
    alle: &[Stelle],
) -> Option<(f32, Vec3)> {
    let Formen {
        gestalt,
        legen,
        felsen,
    } = formen;
    let hier = s.stein.ort + weg.xz().as_dvec2();
    let liegt = || {
        let hier = *s.liegt(legen);
        Liegend {
            ort: hier.ort + weg,
            ..hier
        }
    };
    let aus_felsen = felsen.iter().filter_map(|f| {
        let (mitte, radius) = f.huelle();
        let weit = f64::from(radius + HUELLE * s.stein.halb);
        (hier.distance_squared(mitte) < weit * weit)
            .then(|| f.steckt(&liegt()))
            .flatten()
    });
    let aus_steinen = wer.iter().filter_map(|j| {
        let b = &alle[*j as usize];
        let weit = reicht(s.stein.halb, b.stein.halb);
        (hier.distance_squared(b.stein.ort) < weit * weit)
            .then(|| gestalt.steckt(&liegt(), b.liegt(legen)))
            .flatten()
    });
    aus_felsen
        .chain(aus_steinen)
        .reduce(|a, b| if b.0 > a.0 { b } else { a })
}

/// Wohin der Stein rückt und wie hoch er danach über dem Grund liegt, `None`, wenn er liegen
/// bleibt.
fn ausweichen(formen: &Formen, s: &Stelle, wer: &[u32], alle: &[Stelle]) -> Option<(DVec2, f32)> {
    // Immer vom Grund aus. Rückt der grössere noch weg, schwebte er sonst.
    let grund = -s.stein.gehoben * Vec3::Y;
    let mut weg = Vec3::ZERO;
    // Erst nur zur Seite. Wer so nicht freikommt, klemmt und legt sich auf die anderen.
    for versuch in 0..2 * VERSUCHE {
        let Some((tief, hinaus)) = tiefster(formen, s, grund + weg, wer, alle) else {
            break;
        };
        if tief < LUFT {
            break;
        }
        if versuch < VERSUCHE {
            // Bis er in Richtung der Fläche weit genug ist. Zeigt sie fast nach oben oder
            // unten, ginge das ins Weite.
            let flach = hinaus.xz().length();
            let seite = hinaus.with_y(0.0) / flach.max(1e-6);
            weg += seite * ((tief + LUFT) / flach.max(0.4));
        } else {
            weg += hinaus * (tief + LUFT);
        }
        let versatz = (s.stein.ort - s.stein.heim).as_vec2() + weg.xz();
        let weit = WEITESTER * s.stein.halb;
        if versatz.length_squared() > weit * weit {
            let zuviel = versatz - versatz * (weit / versatz.length());
            weg -= Vec3::new(zuviel.x, 0.0, zuviel.y);
        }
        weg.y = weg.y.clamp(0.0, HOECHSTER * s.stein.halb);
    }
    let ort = s.stein.ort + weg.xz().as_dvec2();
    (weg != Vec3::new(0.0, s.stein.gehoben, 0.0)).then_some((ort, weg.y))
}
