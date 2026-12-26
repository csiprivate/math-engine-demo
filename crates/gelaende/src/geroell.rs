//! Loses Geröll, je Kachel aus der Saat. Grössere Steine stehen in [`crate::felsen`].
//!
//! Alle Steine kommen aus einem Bestand. Was einer ist, nimmt er mit: Gestein, Grösse,
//! Rundung und Verwitterung. Der Ort bestimmt nur, welche Mischung dort liegt und in welchem
//! Zustand: wie viel Moos darauf wächst und wie tief ein Stein im Boden steckt.
//!
//! Eine Kachel fällt bei jedem Besuch und auf jedem Rechner gleich aus, auch wenn ihre
//! Nachbarn noch fehlen. Dafür nennt jede ihre [`Anwaerter`] für sich. Welche davon Platz
//! haben, entscheidet ein fester Rang, und dabei zählen die Anwärter der acht Nachbarn mit.

mod anliegen;
mod umkreis;
pub use anliegen::{Fester, Gestalt, HUELLE, Leger, Liegend};
pub use umkreis::{Umkreis, Vorratskachel, Wechsel};

use crate::{
    Bachpunkt, Boden, BodenartId, Gelaende, Ufer,
    boden::{
        BLOCKWERK, FELS, HUMUS, KIES, KORALLENSAND, STEINIGER_BODEN, TROPENBODEN, VULKANSAND,
        WALDBODEN,
    },
    felsen::{FELSKACHEL, Felsplatz},
    zufall::{Wuerfel, mischen, rauschen, weich},
};
use glam::{DVec2, IVec2, Vec2, Vec3Swizzles};
use std::{
    collections::HashMap,
    f32::consts::TAU,
    sync::{Arc, Mutex, PoisonError},
};
use stoffwerte::StoffId;

/// Kantenlänge einer Kachel in m. Kein Nest reicht weiter über ihren Rand hinaus.
pub const KACHEL: f64 = 8.0;
/// Halbe Länge des kleinsten und des grössten Steins in m.
pub const KLEINSTER: f32 = 0.0035;
pub const GROESSTER: f32 = 0.068;
/// Halbe Länge der grössten Blöcke im Bach in m. Es gibt sie nur in steilen Stücken.
pub const GROESSTER_BLOCK: f32 = 0.30;
/// So nah rücken Steine im Verhältnis zur Summe ihrer halben Längen zusammen.
const ENG: f32 = 0.82;
/// Dasselbe für Blöcke. Sie sind schmaler als lang und sollen sich berühren.
const BLOCKENG: f32 = 0.80;
/// So weit jenseits des Rands zählen fremde Anwärter mit, in m. Ein Stein verdrängt nur, was
/// er berührt, und ein verdrängter gibt seinen Platz frei. So wirkt es Stein für Stein weiter,
/// nach 1 m hat es sich verlaufen.
const NACHBARN: f64 = 1.0;
/// Dasselbe für Blöcke, die grösser sind als [`GROESSTER`].
const BLOCKNACHBARN: f64 = 3.0;
/// So hoch ragt die Mitte eines Kiesels im Bachbett höchstens, in halben Höhen über dem Grund.
const TIEF_IM_BETT: f32 = 0.1;
/// So gross ist im Bachbett der kleinste Kiesel, in m halbe Länge je Quadrat des Tempos. Er
/// hält verkeilt auch dort noch, wo das Wasser dreimal so schnell läuft wie im Mittel über
/// den Querschnitt. Zwischen Blöcken ist das Zweieinhalbfache üblich (gemessen). Reibung und
/// Schub wie in `fels/src/wandern.wgsl`.
const FEINSTER_IM_BETT: f32 = 0.061;
/// Weite des Suchgitters in m. Ein Stein steht in allen Zellen, die er berührt.
const RASTER: f64 = 0.14;

/// Was einen Stein hierher brachte. Danach richtet sich, welche Mischung hier liegt und wie
/// tief. Am Stein selbst steht es nicht, er ist überall derselbe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vorgang {
    /// Wellen sortieren und schleifen.
    Schwall,
    /// Der Bach nimmt mit und rundet.
    Stroemung,
    /// Im steilen Bach zwischen grösseren hängen geblieben.
    Klemme,
    /// Vom Fels gebrochen und liegen geblieben.
    Bruch,
    /// Steckt im Waldboden.
    Boden,
    /// Aus einer Ader, liegt offen und passt in eine Hand.
    Ader,
}

impl Vorgang {
    /// Mitte über dem Boden in halben Höhen des Steins.
    fn sitz(self) -> Option<[f32; 2]> {
        match self {
            Self::Schwall => Some([0.08, 0.74]),
            // Vom Wasser fest ineinander geschoben.
            Self::Stroemung => Some([-0.1, 0.6]),
            Self::Klemme => Some([-0.15, 0.55]),
            Self::Bruch => Some([0.0, 0.7]),
            // Meist steckt er zur Hälfte oder tiefer in Humus und Laub.
            Self::Boden => Some([-0.25, 0.45]),
            Self::Ader => None,
        }
    }

    fn kippt(self) -> f32 {
        match self {
            Self::Schwall | Self::Stroemung => 0.12,
            Self::Bruch | Self::Boden => 0.22,
            // Verkeilt liegt kaum einer flach.
            Self::Klemme => 0.30,
            Self::Ader => 0.0,
        }
    }

    /// Rundung und Verwitterung. Die Bereiche überlappen, denn jeder Bach führt auch
    /// kantige Steine und jeder Hang auch runde. Alle Werte geschätzt.
    fn form(self, b: &Geroellboden, w: &mut Wuerfel) -> [f32; 2] {
        let (x, y) = (w.wurf(), w.wurf());
        let rund = match self {
            Self::Schwall if x < 0.15 => 2.4 * x,
            Self::Schwall => 0.45 + 0.55 * x,
            Self::Stroemung => 0.30 + 0.60 * x,
            // Wo der Bach flacher wird, sind sie schon weit gerollt.
            Self::Klemme => 0.05 + 0.30 * x + 0.45 * weich(0.100, 0.045, b.blockgroesse),
            Self::Bruch => 0.45 * x * x,
            Self::Boden => 0.05 + 0.40 * x * x,
            Self::Ader => 0.0,
        };
        let verwittert = match self {
            // Wellen und Bach scheuern die Rinde immer wieder ab.
            Self::Schwall => 0.10 + 0.50 * y,
            Self::Stroemung => 0.10 + 0.70 * y * y,
            Self::Klemme => 0.15 + 0.65 * y,
            Self::Bruch => 0.10 + 0.80 * y,
            Self::Boden => 0.40 + 0.60 * y,
            Self::Ader => 0.5,
        };
        [rund, verwittert]
    }

    /// Die Insel ist ein Vulkan mit einem Saum aus Korallen. Was sonst vorkommt, füllte
    /// Blasen und Spalten der Lava. Anteile geschätzt.
    fn stoff(self, b: &Geroellboden, p: DVec2, w: &mut Wuerfel) -> StoffId {
        let (x, y) = (w.wurf(), w.wurf());
        let am_meer = self == Self::Schwall;
        if am_meer && x < b.kalk {
            // Feuerstein wächst in Knollen im Kalk.
            return if y < 0.02 {
                StoffId::Feuerstein
            } else {
                StoffId::Korallenkalk
            };
        }
        // Ein Strom ist dicht, der nächste voller Blasen.
        let blasig = (0.24 + 0.30 * rauschen(p, 46.0, 0x5c5)).clamp(0.05, 0.6);
        match y {
            y if y < 0.012 && self != Self::Klemme => StoffId::Quarz,
            y if y < 0.045 && matches!(self, Self::Bruch | Self::Schwall) => StoffId::Stricklava,
            y if y > 1.0 - blasig => StoffId::BasaltBlasig,
            _ => StoffId::Basalt,
        }
    }

    /// Moos braucht Feuchte und Ruhe. Es wächst in Flecken, darum tragen Nachbarn ähnlich
    /// viel, und dazwischen ist einer blank.
    fn moos(self, b: &Geroellboden, p: DVec2, halb: f32, w: &mut Wuerfel) -> f32 {
        let x = w.wurf();
        if halb < MOOS_AB || matches!(self, Self::Schwall | Self::Ader) {
            return 0.0;
        }
        // Hochwasser scheuert die meisten blank.
        let ruhe = match self {
            Self::Stroemung => 0.25,
            Self::Klemme => 0.45,
            _ => 0.75,
        };
        let fleck = 0.30 * rauschen(p, 3.1, 0x5c6);
        let gross = weich(MOOS_AB, 0.09, halb);
        ((b.feucht * (ruhe + 0.55 * x) + fleck - 0.35) * (0.6 + 0.4 * gross) * 1.6).clamp(0.0, 1.0)
    }
}

/// Auf kleineren Steinen in m halber Länge wächst kein Moos, sie liegen nie lange still.
const MOOS_AB: f32 = 0.02;

/// Was der Boden an einem Ort hergibt, in Steinen je m².
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geroellboden {
    /// 0 bis 1: Anteil eines Strands, an dem Wellen Kiesel zu Nestern und Säumen sortieren.
    pub strand: f32,
    /// Anteil Riffkalk unter den Steinen am Meer, 0 bis 1.
    pub kalk: f32,
    /// Wie feucht Steine hier liegen, 0 in der Sonne, 1 im nassen Wald.
    pub feucht: f32,
    pub schotter: f32,
    /// Mittlere halbe Länge des Schotters in m. Breite Bäche tragen gröberen.
    pub schottergroesse: f32,
    /// Blöcke im Bach und wie lang sie im Mittel halb sind, in m.
    pub bloecke: f32,
    pub blockgroesse: f32,
    /// Wohin der Bach fliesst, Länge 1. Ohne Bach 0.
    pub strom: Vec2,
    pub schutt: f32,
    pub wald: f32,
}

/// Ein Stein einer Kachel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geroellstein {
    /// Mit der Kachel zusammen sein Name, für immer derselbe.
    pub nummer: u32,
    /// Wohin ihn die Streuung setzte. Danach heisst er, auch wenn er danach rückte.
    pub heim: DVec2,
    pub ort: DVec2,
    /// So viele m höher als sonst liegt er, eingeklemmt zwischen grösseren.
    pub gehoben: f32,
    /// Halbe längste Achse in m.
    pub halb: f32,
    pub stoff: StoffId,
    /// 0 frisch gebrochen, 1 vom Wasser gerundet.
    pub rund: f32,
    /// 0 frisch, 1 mit dicker brauner Rinde.
    pub verwittert: f32,
    /// So viel Moos wächst auf ihm, solange er hier liegt, 0 bis 1.
    pub moos: f32,
    /// So hoch liegt die Mitte über dem Boden, von bis in halben Höhen des Steins. Ohne
    /// Wert liegt er offen obenauf.
    pub sitz: Option<[f32; 2]>,
    /// So stark weicht er höchstens von der Lage des Hangs ab.
    pub kippt: f32,
    /// Vom Bach zwischen die übrigen geklemmt, bis ihn etwas löst.
    pub verkeilt: bool,
    /// Für alles, was der Baustein Fels sonst noch würfelt.
    pub saat: u32,
}

/// Mehr Steine als dieser Wert je m² nennt [`Geroellboden`] nirgends.
const SCHOTTER_MAX: f32 = 170.0;
const SCHUTT_MAX: f32 = 28.0;
const BLOECKE_MAX: f32 = 21.0;
/// Ab dieser halben Länge in m staut ein Block kleinere vor sich.
const STAUT: f32 = 0.13;
const WALD_MAX: f32 = 1.6;
/// Mitten von Strandnestern, Saumsteine und einzelne je m² Kachel, bevor der Ort sie
/// siebt [V], abgezählt am Strand der Bucht.
const NESTER: f32 = 0.55;
const SAUM: f32 = 95.0;
const EINZELNE: f32 = 1.6;
/// Auf so viele Steine kommt ein Fund, im Wald und unter den einzelnen am Strand.
const FUND: f32 = 600.0;
const STRANDFUND: f32 = 260.0;

/// Geröll nach Bodenart und Lage am Ufer, noch ohne Bach. Alle Mengen geschätzt.
#[must_use]
pub fn vom_boden(b: Boden, ufer: Ufer, [fels, klippe]: [f32; 2]) -> Geroellboden {
    let anteil = |id: BodenartId| {
        let m = b.mischung;
        f32::from(b.art[0] == id) * (1.0 - m) + f32::from(b.art[1] == id) * m
    };
    let am_meer = weich(30.0, 12.0, ufer.abstand) * weich(-20.0, -8.0, ufer.abstand);
    let kies = anteil(KIES);
    let lose = anteil(KORALLENSAND) + anteil(VULKANSAND) + kies;
    Geroellboden {
        strand: (lose * am_meer * (1.0 - fels) * (1.0 - klippe)).clamp(0.0, 1.0),
        schutt: SCHUTT_MAX.min(
            22.0 * kies * (1.0 - am_meer)
                + 14.0 * anteil(BLOCKWERK)
                + 5.0 * anteil(STEINIGER_BODEN)
                + 2.0 * anteil(FELS),
        ),
        wald: 1.1 * anteil(WALDBODEN) + 0.3 * (anteil(HUMUS) + anteil(TROPENBODEN)),
        kalk: (0.06 + 0.42 * anteil(KORALLENSAND)) * (1.0 - 0.7 * klippe),
        feucht: 0.80 * anteil(WALDBODEN)
            + 0.85 * anteil(HUMUS)
            + 0.55 * anteil(TROPENBODEN)
            + 0.30 * anteil(STEINIGER_BODEN)
            + 0.20 * anteil(BLOCKWERK),
        ..Geroellboden::default()
    }
}

/// Wie der Bach an einem Ort läuft.
#[derive(Default)]
pub(crate) struct Bachlauf {
    /// Fliessrichtung, Länge 1.
    pub strom: Vec2,
    pub gefaelle: f32,
    /// Krümmung in 1/m, zeigt zur Innenseite der Kurve.
    pub kruemmung: Vec2,
}

/// Schotter und Blöcke im Bett und auf den Bänken daneben, `d` m neben der Bachmitte und
/// `abstand` m vom Meer.
pub(crate) fn am_bach(
    b: &mut Geroellboden,
    (bach, d): (&Bachpunkt, f32),
    lauf: &Bachlauf,
    p: DVec2,
    abstand: f32,
    eigenes_bett: f32,
) {
    let halb = 0.5 * bach.breite;
    // Das Wasser sortiert: Bänke mit dichtem Schotter, dazwischen fast blanker Grund, und
    // wo es schnell läuft, bleibt nur Grobes.
    let bank = weich(
        -0.35,
        0.45,
        rauschen(p, 3.4, 0x5c1) + 0.4 * rauschen(p, 1.1, 0x5c2),
    );
    let grob = rauschen(p, 2.6, 0x5c3);
    let bett = weich(halb + 1.4, halb + 0.1, d) * weich(-6.0, -1.0, abstand) * eigenes_bett;
    // Auf den Ufern liegt vereinzelt, was Hochwasser hinauswarf.
    let ufer = 5.0 * weich(halb + 5.0, halb + 1.0, d) * weich(-1.0, 1.0, abstand) * eigenes_bett;
    // In der Innenkurve läuft das Wasser langsam und lädt ab, aussen räumt es.
    let quer = (p.as_vec2() - bach.ort).dot(lauf.kruemmung.normalize_or_zero());
    let kurve = weich(0.01, 0.06, lauf.kruemmung.length());
    let innen = eigenes_bett
        * kurve
        * weich(-0.2 * halb, 0.8 * halb, quer)
        * weich(halb + 2.6, halb + 0.8, d);
    let aussen = kurve * weich(0.0, 0.8 * halb, -quer);
    let bank = (bank * (1.0 - 0.7 * aussen)).max(innen);
    let bett = bett.max(0.8 * innen * weich(-1.0, 1.0, abstand));
    b.schotter =
        ufer * bank + SCHOTTER_MAX * bett * (0.08 + 0.92 * bank * (1.0 - 0.6 * grob.max(0.0)));
    b.schottergroesse = (0.009 + 0.004 * bach.breite.min(3.0)) * (0.7 * grob).exp();
    // In einer Rausche halten sich Blöcke, und zwischen ihnen fängt sich Kies. Sie liegen in
    // Gruppen. Weiter unten bleiben nur kleinere und rundere liegen.
    let rausche = weich(0.025, 0.10, lauf.gefaelle);
    // Die Blöcke lassen nur Lücken frei, dort passt vor allem Kleineres hinein.
    b.schotter = b.schotter.max(SCHOTTER_MAX * rausche * bett);
    b.schottergroesse *= 1.0 + 0.15 * rausche;
    let gruppe = weich(-0.5, 0.2, rauschen(p, 1.9, 0x5c4) + 0.5 * rausche);
    b.bloecke = BLOECKE_MAX
        * rausche
        * gruppe
        * weich(halb + 1.5, halb + 0.2, d)
        * weich(-3.0, 1.0, abstand)
        * eigenes_bett;
    b.blockgroesse = 0.045 + 0.055 * rausche;
    b.strom = lauf.strom;
    // Am Ufer hält das Wasser alles feucht, im Bett scheuert es das Moos ab.
    let ufer = weich(halb + 3.0, halb + 0.5, d) * (1.0 - 0.7 * weich(halb + 0.1, halb - 0.3, d));
    b.feucht = b.feucht.max(0.75 * ufer * weich(0.3, 1.5, abstand));
    // Wo der Bach räumt, bleibt nichts anderes liegen.
    let sonst = weich(halb, halb + 1.4, d);
    b.schutt *= sonst;
    b.wald *= sonst;
}

/// Schotter des Deltas vor einer Mündung. Nach aussen liegt weniger und nur noch Kleines.
pub(crate) fn im_delta(b: &mut Geroellboden, delta: f32, p: DVec2) {
    if delta <= 0.0 {
        return;
    }
    let bank = weich(
        -0.5,
        0.35,
        rauschen(p, 2.1, 0x5c5) + 0.4 * rauschen(p, 0.8, 0x5c6),
    );
    let dicht = SCHOTTER_MAX * delta * delta * (0.10 + 0.65 * bank);
    if dicht > b.schotter {
        b.schotter = dicht;
        b.schottergroesse = (0.006 + 0.011 * delta) * (0.5 * rauschen(p, 1.7, 0x5c7)).exp();
    }
    b.wald *= 1.0 - delta;
}

/// Kachel, in der ein Ort liegt.
#[must_use]
pub fn kachel(p: DVec2) -> IVec2 {
    (p / KACHEL).floor().as_ivec2()
}

/// Was eine Kachel vorschlägt, darunter Steine jenseits ihres Rands.
#[derive(Clone, Copy)]
struct Anwaerter {
    nummer: u32,
    ort: DVec2,
    halb: f32,
    saat: u32,
    art: Vorgang,
    /// Der Boden, der ihn hergab.
    boden: Geroellboden,
    im_bett: bool,
    /// Der höhere bekommt den Platz.
    rang: (u32, u64),
}

impl Anwaerter {
    /// Halbmesser in m, in dem kein anderer Stein liegt.
    fn platz(&self) -> f32 {
        let eng = if self.art == Vorgang::Klemme {
            BLOCKENG
        } else {
            ENG
        };
        eng * self.halb
    }

    /// Was für ein Stein hier liegt und wie. Die Würfel sind eigene, damit neue
    /// Eigenschaften keinen Stein verschieben.
    fn stein(&self) -> Geroellstein {
        let &Self {
            nummer,
            ort,
            halb,
            saat,
            art,
            boden: ref b,
            im_bett,
            ..
        } = self;
        let mut w = Wuerfel::neu(saat.into(), nummer.into(), 0x57e1);
        let stoff = match art {
            // Von beiden gleich viele.
            Vorgang::Ader if nummer.is_multiple_of(2) => StoffId::Jaspis,
            Vorgang::Ader => StoffId::Pyrit,
            _ => art.stoff(b, ort, &mut w),
        };
        let [rund, verwittert] = art.form(b, &mut w);
        // Was lose im Bett lag, hat der Bach längst mitgenommen. Geblieben ist, was tief im
        // Grund steckt und zwischen anderen klemmt.
        let sitz = art.sitz().map(|[von, bis]| {
            let bis = if im_bett { bis.min(TIEF_IM_BETT) } else { bis };
            [von, bis]
        });
        Geroellstein {
            nummer,
            heim: ort,
            ort,
            gehoben: 0.0,
            halb,
            stoff,
            rund,
            verwittert,
            moos: art.moos(b, ort, halb, &mut w),
            sitz,
            kippt: art.kippt(),
            verkeilt: im_bett,
            saat,
        }
    }
}

struct Sammler<'a> {
    form: &'a dyn Gelaende,
    /// Ort und Fluss aller Stellen der Bäche in dieser Kachel und um sie herum.
    strom: &'a [(Vec2, f32)],
    kachel: IVec2,
    ecke: DVec2,
    w: Wuerfel,
    gezogen: u32,
    liste: Vec<Anwaerter>,
}

impl Sammler<'_> {
    fn irgendwo(&mut self) -> DVec2 {
        self.ecke + DVec2::new(f64::from(self.w.wurf()), f64::from(self.w.wurf())) * KACHEL
    }

    fn glocke(&mut self) -> f32 {
        let (a, b) = (self.w.wurf().max(1e-6), self.w.wurf());
        (-2.0 * a.ln()).sqrt() * (b * TAU).cos()
    }

    /// Tempo des Bachs bei gewöhnlichem Zufluss in m/s, im Mittel über den Querschnitt.
    /// `None` im Trockenen.
    fn tempo(&self, p: DVec2) -> Option<f32> {
        let weg = |s: &(Vec2, f32)| s.0.as_dvec2().distance_squared(p);
        let (_, fluss) = (self.strom.iter()).min_by(|a, b| weg(a).total_cmp(&weg(b)))?;
        let tiefe = self.form.suesswasser(p).filter(|t| *t > 0.0)?;
        Some((fluss * tiefe.powf(2.0 / 3.0)).min(3.0))
    }

    fn vorschlagen(&mut self, ort: DVec2, halb: f32, art: Vorgang, b: &Geroellboden) {
        // Die Nummer zählt auch, was der Rand verwirft, sonst verschöbe er alle folgenden.
        self.gezogen += 1;
        let drueben = kachel(ort) - self.kachel;
        if drueben.abs().max_element() > 1 {
            return;
        }
        // Mit der Herkunft vorn bleibt die Nummer in der Kachel des Orts einmalig.
        let woher = (drueben.y + 1) * 3 + drueben.x + 1;
        let nummer = woher.cast_unsigned() << 24 | self.gezogen;
        let wurf = mischen(
            i64::from(self.kachel.x),
            i64::from(self.kachel.y),
            0x9e11 ^ u64::from(self.gezogen),
        );
        let grenze = if art == Vorgang::Klemme {
            GROESSTER_BLOCK
        } else {
            GROESSTER
        };
        let tempo = matches!(art, Vorgang::Stroemung | Vorgang::Klemme)
            .then(|| self.tempo(ort))
            .flatten();
        // Feineres hat der Bach ausgespült, an seiner Stelle blieb Gröberes liegen.
        let feinster = FEINSTER_IM_BETT * tempo.unwrap_or(0.0).powi(2);
        let halb = if halb < feinster {
            feinster * (1.0 + 0.5 * (wurf >> 32) as f32 / u32::MAX as f32)
        } else {
            halb
        };
        let halb = halb.clamp(KLEINSTER, grenze);
        self.liste.push(Anwaerter {
            nummer,
            ort,
            halb,
            saat: wurf as u32,
            art,
            boden: *b,
            im_bett: tempo.is_some(),
            // Grosse zuerst, kleinere füllen die Lücken.
            rang: (halb.to_bits(), wurf),
        });
    }

    /// Zahl aus einem Mittelwert, so dass sie über viele Kacheln stimmt.
    fn anzahl(&mut self, mittel: f32) -> u32 {
        (mittel + self.w.wurf()) as u32
    }

    /// Höhe und Gefälle.
    fn hang(&self, p: DVec2) -> (f32, Vec2) {
        let e = 0.2;
        let h = |d: DVec2| self.form.hoehe(p + d);
        let steigt = DVec2::new(
            h(DVec2::X * e) - h(-DVec2::X * e),
            h(DVec2::Y * e) - h(-DVec2::Y * e),
        ) / (2.0 * e);
        (h(DVec2::ZERO) as f32, steigt.as_vec2())
    }

    /// Nächster Ort mit dieser Höhe und die Richtung hinauf. Nur wo der Strand flach
    /// genug ist, dass Kiesel liegen bleiben.
    fn hoehenlinie(&self, mut p: DVec2, hoehe: f32) -> Option<(DVec2, Vec2)> {
        let mut auf = Vec2::ZERO;
        for _ in 0..3 {
            let (h, steigt) = self.hang(p);
            let steil = steigt.length();
            if !(0.015..0.7).contains(&steil) {
                return None;
            }
            auf = steigt / steil;
            let weg = ((hoehe - h) / steil).clamp(-1.0, 1.0);
            p += (auf * weg).as_dvec2();
        }
        (f64::from(hoehe) - self.form.hoehe(p))
            .abs()
            .lt(&0.05)
            .then_some((p, auf))
    }

    /// Ein Fleck, wie ihn der Schwall zusammenträgt.
    fn nest(&mut self) {
        let p = self.irgendwo();
        // Zwei Höhen, auf denen die Flut stehen blieb, und Flecken überall dazwischen.
        let (hoehe, lang, breit, dicht, mittel) = match self.w.wurf() {
            x if x < 0.13 => (0.50, 0.8, 0.09, 2400.0, 0.016),
            x if x < 0.26 => (0.31, 0.8, 0.09, 2400.0, 0.011),
            _ => (
                0.02 + 0.75 * self.w.wurf().powf(1.4),
                0.35,
                0.18,
                3700.0,
                0.009,
            ),
        };
        let fleck = dicht > 3000.0;
        let lang = lang
            + if fleck {
                1.9 * self.w.wurf().powi(2)
            } else {
                1.6 * self.w.wurf()
            };
        let breit = breit + if fleck { 0.35 } else { 0.07 } * self.w.wurf();
        let mittel = if fleck {
            mittel + 0.010 * self.w.wurf().powi(2)
        } else {
            mittel * (0.25 * self.glocke()).exp()
        };
        let fuelle = 0.3 + self.w.wurf();
        let (h, steigt) = self.hang(p);
        if (hoehe - h).abs() > steigt.length().max(0.015) {
            return;
        }
        let Some((mitte, _)) = self.hoehenlinie(p, hoehe) else {
            return;
        };
        let b = self.form.geroell(mitte);
        let oben = ((hoehe - 0.30) / 0.12).clamp(0.0, 1.0);
        let zahl = self.anzahl(lang * breit * dicht * fuelle * (1.0 - 0.5 * oben) * b.strand);
        // Entlang der Höhenlinie wird sie in Schritten abgetastet, nicht für jeden Stein.
        let mut linie = HashMap::new();
        for _ in 0..zahl {
            let (laengs, quer) = (self.glocke(), self.glocke());
            let rand = laengs * laengs + quer * quer;
            let weg = f64::from(lang * laengs);
            #[expect(clippy::cast_possible_truncation)]
            let nr = (weg / 0.25).round() as i32;
            let stelle = *linie
                .entry(nr)
                .or_insert_with(|| self.entlang(mitte, hoehe, nr));
            // Der Schwall lässt Grobes oben liegen, der Rücklauf nimmt Feines mit. Zum Rand
            // hin dünnt der Fleck mit kleinen aus.
            let lage = 0.22 * quer.clamp(-2.0, 2.0) - 0.10 * rand.min(4.0);
            let r = mittel * (0.12 + lage + 0.5 * self.glocke()).exp();
            if let Some((q, auf)) = stelle {
                let rest = weg - f64::from(nr) * 0.25;
                let ort = q + auf.perp().as_dvec2() * rest + (auf * (breit * quer)).as_dvec2();
                self.vorschlagen(ort, r, Vorgang::Schwall, &b);
            }
        }
    }

    /// Der Ort `nr` Schritte zu 25 cm entlang der Höhenlinie.
    fn entlang(&self, mitte: DVec2, hoehe: f32, nr: i32) -> Option<(DVec2, Vec2)> {
        let mut stelle = self.hoehenlinie(mitte, hoehe)?;
        for _ in 0..nr.unsigned_abs().min(32) {
            let seite = stelle.1.perp().as_dvec2() * (0.25 * f64::from(nr.signum()));
            stelle = self.hoehenlinie(stelle.0 + seite, hoehe)?;
        }
        Some(stelle)
    }

    /// Der Saum läuft an der ganzen Wasserlinie durch, mal schmal und dünn, mal breit und
    /// dicht.
    fn saum(&mut self) {
        for _ in 0..self.anzahl(SAUM * (KACHEL * KACHEL) as f32) {
            let p = self.irgendwo();
            let (nimmt, quer) = (self.w.wurf(), self.glocke());
            let gross = (0.18 * quer.clamp(-2.0, 2.0) + 0.5 * self.glocke()).exp();
            // Die meisten Würfe liegen viel zu hoch oder zu tief. Mehr als 0,7 m weit reicht
            // unten keiner, und die Linie selbst schwankt um wenige cm.
            if (self.form.hoehe(p) as f32 - 0.30).abs() > 0.8 {
                continue;
            }
            let welle = |weit, saat| (0.5 + 0.7 * rauschen(p, weit, saat)).clamp(0.0, 1.0);
            let fuelle = 0.6 * welle(6.0, 0x5a01) + 0.4 * welle(1.7, 0x5a02);
            let hoehe = 0.30 + 0.04 * rauschen(p, 4.5, 0x5a03);
            let breit = 0.06 + 0.24 * fuelle * fuelle;
            let (h, steigt) = self.hang(p);
            let steil = steigt.length();
            if (hoehe - h).abs() > steil || !(0.015..0.7).contains(&steil) {
                continue;
            }
            let b = self.form.geroell(p);
            if nimmt > (0.45 + 0.55 * fuelle) * b.strand {
                continue;
            }
            let auf = steigt / steil;
            let ort = p + (auf * ((hoehe - h) / steil + breit * quer)).as_dvec2();
            let mittel = 0.0095 * (0.5 * rauschen(p, 2.9, 0x5a04)).exp();
            self.vorschlagen(ort, mittel * gross, Vorgang::Schwall, &b);
        }
    }

    /// Einzelne am Strand, Schotter, Schutt und Steine im Wald, jeder an seinem Ort gesiebt.
    fn flaeche(&mut self) {
        let sorten = [
            (Vorgang::Schwall, EINZELNE),
            (Vorgang::Stroemung, SCHOTTER_MAX),
            (Vorgang::Bruch, SCHUTT_MAX),
            (Vorgang::Boden, WALD_MAX),
        ];
        for (art, hoechstens) in sorten {
            for _ in 0..self.anzahl(hoechstens * (KACHEL * KACHEL) as f32) {
                let p = self.irgendwo();
                let (nimmt, glocke, fund) = (self.w.wurf(), self.glocke(), self.w.wurf());
                // Schotter hat bei Weitem die meisten Würfe, und fast nirgends läuft ein Bach.
                if art == Vorgang::Stroemung && !self.form.am_lauf(p) {
                    continue;
                }
                let b = self.form.geroell(p);
                let (dicht, halb, selten) = match art {
                    Vorgang::Schwall => {
                        let h = self.form.hoehe(p) as f32;
                        let hoch = weich(-0.5, -0.1, h) * weich(1.3, 0.5, h);
                        let halb = (0.0065 * (0.6 * glocke).exp()).min(0.05);
                        // Funken gibt nur ein trockener Stein.
                        let trocken = if h > 0.8 { STRANDFUND } else { f32::MAX };
                        (EINZELNE * b.strand * hoch, halb, trocken)
                    }
                    Vorgang::Stroemung => (
                        b.schotter,
                        b.schottergroesse * (0.7 * glocke).exp(),
                        f32::MAX,
                    ),
                    Vorgang::Bruch => (b.schutt, 0.019 * (0.7 * glocke).exp(), f32::MAX),
                    _ => (b.wald, (0.017 * (0.65 * glocke).exp()).max(0.006), FUND),
                };
                if nimmt * hoechstens >= dicht {
                    continue;
                }
                if fund * selten < 1.0 {
                    self.vorschlagen(p, halb.clamp(0.036, 0.052), Vorgang::Ader, &b);
                } else {
                    self.vorschlagen(p, halb, art, &b);
                }
            }
        }
    }
}

impl Sammler<'_> {
    /// Blöcke im steilen Bach. Grosse halten auf, was von oben kommt, darum verkeilen sich
    /// vor ihnen kleinere.
    fn bloecke(&mut self) {
        for _ in 0..self.anzahl(BLOECKE_MAX * (KACHEL * KACHEL) as f32) {
            let p = self.irgendwo();
            let (nimmt, glocke) = (self.w.wurf(), self.glocke());
            if !self.form.am_lauf(p) {
                continue;
            }
            let b = self.form.geroell(p);
            if nimmt * BLOECKE_MAX >= b.bloecke {
                continue;
            }
            let halb = (b.blockgroesse * (0.62 * glocke).exp()).clamp(0.03, GROESSTER_BLOCK);
            self.vorschlagen(p, halb, Vorgang::Klemme, &b);
            if halb > STAUT {
                for _ in 0..7 {
                    let klein = halb * self.w.zwischen(0.22, 0.60);
                    let seite = Vec2::from_angle(1.3 * self.w.zwischen(-1.0, 1.0));
                    let weg = 1.03 * BLOCKENG * (halb + klein);
                    let ort = p - (b.strom.rotate(seite) * weg).as_dvec2();
                    self.vorschlagen(ort, klein, Vorgang::Klemme, &b);
                }
            }
        }
    }
}

fn anwaerter(
    (form, strom): (&dyn Gelaende, &[(Vec2, f32)]),
    saat: u64,
    k: IVec2,
) -> Vec<Anwaerter> {
    let ecke = k.as_dvec2() * KACHEL;
    let mut s = Sammler {
        form,
        strom,
        kachel: k,
        ecke,
        w: Wuerfel::neu(i64::from(k.x), i64::from(k.y), saat ^ 0x6e55),
        gezogen: 0,
        liste: Vec::new(),
    };
    // Weitab vom Ufer lohnt die Suche nach Höhenlinien nicht.
    let am_wasser = (0..=4).any(|j| {
        (0..=4).any(|i| {
            let p = ecke + DVec2::new(f64::from(i), f64::from(j)) * (KACHEL / 4.0);
            (-1.2..2.5).contains(&form.hoehe(p))
        })
    });
    if am_wasser {
        for _ in 0..s.anzahl(NESTER * (KACHEL * KACHEL) as f32) {
            s.nest();
        }
        s.saum();
    }
    s.flaeche();
    if hat_bloecke(form, k) {
        s.bloecke();
    }
    s.liste
}

/// Ob in dieser Kachel Blöcke im Bach liegen können.
pub(crate) fn hat_bloecke(form: &dyn Gelaende, k: IVec2) -> bool {
    const N: i32 = 5;
    let ecke = k.as_dvec2() * KACHEL;
    (0..N * N).any(|i| {
        let zelle = DVec2::new(f64::from(i % N), f64::from(i / N)) + 0.5;
        form.geroell(ecke + zelle * (KACHEL / f64::from(N))).bloecke > 0.0
    })
}

/// Stücke der Adern in dieser Kachel. Sie gehen allem anderen Geröll vor.
fn adergeroell(s: &Streuung, k: IVec2, liste: &mut Vec<Anwaerter>) {
    for (nr, a) in (0_u32..).zip(s.form.adern()) {
        let quer = (a.nach - a.von).normalize_or_zero().perp();
        let zahl = 2 * a.stuecke;
        for stueck in 0..zahl {
            let mut w = Wuerfel::neu(i64::from(nr), i64::from(stueck), 0x0f0e_0ade);
            // Der Reihe nach entlang der Ader, damit nicht alle auf einem Fleck liegen. In
            // einem Block fände das Stück niemand.
            let ort = (0..200).find_map(|_| {
                let t = (f64::from(stueck) + f64::from(w.wurf())) / f64::from(zahl);
                let seite = f64::from(w.zwischen(-1.0, 1.0)) * a.breit;
                let p = a.von.lerp(a.nach, t) + quer * seite;
                (!im_stein(&s.felsen_um(p, 0.0), p, 0.06)).then_some(p)
            });
            let halb = 0.040 + 0.012 * w.wurf();
            if let Some(ort) = ort.filter(|p| kachel(*p) == k) {
                liste.push(Anwaerter {
                    nummer: 0x0f << 24 | nr << 12 | stueck,
                    ort,
                    halb,
                    saat: w.wurf().to_bits() ^ stueck,
                    art: Vorgang::Ader,
                    boden: Geroellboden::default(),
                    im_bett: false,
                    rang: (u32::MAX, u64::from(nr << 12 | stueck)),
                });
            }
        }
    }
}

/// Mitte und Halbmesser grosser Steine.
type Kreise = Arc<[(DVec2, f32)]>;

fn im_stein(felsen: &[(DVec2, f32)], p: DVec2, r: f32) -> bool {
    let innen = |(q, s): &(DVec2, f32)| q.distance(p) < f64::from(0.8 * s + r);
    felsen.iter().any(innen)
}

/// Rechnet ohne Sperre. Schlimmstenfalls tun zwei Fäden dasselbe.
fn gemerkt<T: Clone>(karte: &Mutex<HashMap<IVec2, T>>, k: IVec2, rechnen: impl FnOnce() -> T) -> T {
    let sperren = || karte.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(da) = sperren().get(&k) {
        return da.clone();
    }
    let neu = rechnen();
    sperren().insert(k, neu.clone());
    neu
}

/// Streut Kachel um Kachel. Was Nachbarn vorschlugen, hebt sie auf, denn meist kommen sie
/// als Nächste dran. Am Ergebnis ändert das nichts.
pub struct Streuung {
    form: Arc<dyn Gelaende>,
    /// Je Kachel die Stellen der Bäche in ihr und ihren Nachbarn, mit Ort und
    /// [`Stromstelle::fluss`](crate::bachstueck::Stromstelle::fluss).
    strom: HashMap<IVec2, Vec<(Vec2, f32)>>,
    saat: u64,
    vorschlaege: Mutex<HashMap<IVec2, Arc<[Anwaerter]>>>,
    /// Je Kachel zu [`FELSKACHEL`].
    felsen: Mutex<HashMap<IVec2, Kreise>>,
    /// Ohne sie stecken Steine ineinander, wo ihre Kreise sich überlappen.
    gestalt: Option<Arc<dyn Gestalt>>,
    /// Wer in jeder Kachel Platz fand, noch an seinem ersten Ort.
    gewaehlt: Mutex<HashMap<IVec2, Arc<[Geroellstein]>>>,
}

impl Streuung {
    #[must_use]
    pub fn neu(form: Arc<dyn Gelaende>, saat: u64) -> Self {
        let mut strom: HashMap<IVec2, Vec<_>> = HashMap::new();
        for s in form.bachstrom().into_iter().flatten() {
            let k = kachel(s.ort.as_dvec2());
            for i in 0..9 {
                let k = k + IVec2::new(i % 3 - 1, i / 3 - 1);
                strom.entry(k).or_default().push((s.ort, s.fluss));
            }
        }
        Self {
            form,
            strom,
            saat,
            vorschlaege: Mutex::default(),
            felsen: Mutex::default(),
            gestalt: None,
            gewaehlt: Mutex::default(),
        }
    }

    /// Steine rücken, bis sie mit dieser Form aneinander liegen.
    #[must_use]
    pub fn mit_gestalt(self, gestalt: Arc<dyn Gestalt>) -> Self {
        Self {
            gestalt: Some(gestalt),
            ..self
        }
    }

    fn vorschlaege(&self, k: IVec2) -> Arc<[Anwaerter]> {
        gemerkt(&self.vorschlaege, k, || {
            let strom = self.strom.get(&k).map_or(&[][..], Vec::as_slice);
            anwaerter((&*self.form, strom), self.saat, k).into()
        })
    }

    /// Alle grossen Steine bis `weit` m um einen Ort.
    fn felsen_um(&self, p: DVec2, weit: f64) -> Vec<(DVec2, f32)> {
        let rand = DVec2::splat(weit + 4.0);
        let zelle = |q: DVec2| (q / FELSKACHEL).floor().as_ivec2();
        let (von, bis) = (zelle(p - rand), zelle(p + rand));
        let kreise = |k| -> Kreise {
            let felsen = self.form.felsen(k);
            let kreis = |s: &Felsplatz| (s.ort.xz(), s.groesse.x.min(s.groesse.z));
            felsen.iter().map(kreis).collect()
        };
        (von.y..=bis.y)
            .flat_map(|y| (von.x..=bis.x).map(move |x| IVec2::new(x, y)))
            .flat_map(|k| gemerkt(&self.felsen, k, || kreise(k)).to_vec())
            .collect()
    }

    /// Vergisst Zwischenergebnisse, die weiter als `weit` m von `mitte` weg sind.
    pub fn vergessen(&self, mitte: DVec2, weit: f64) {
        fn behalten<T>(karte: &Mutex<HashMap<IVec2, T>>, kante: f64, mitte: DVec2, weit: f64) {
            let mut karte = karte.lock().unwrap_or_else(PoisonError::into_inner);
            karte.retain(|k, _| ((k.as_dvec2() + 0.5) * kante).distance(mitte) <= weit + kante);
        }
        behalten(&self.vorschlaege, KACHEL, mitte, weit);
        behalten(&self.gewaehlt, KACHEL, mitte, weit);
        behalten(&self.felsen, FELSKACHEL, mitte, weit);
        if let Some(gestalt) = &self.gestalt {
            gestalt.vergessen(mitte, weit + FELSKACHEL);
        }
    }

    /// So tief liegt die Kachel unter dem Meer, an ihrer flachsten Stelle in m. 0 im
    /// Trockenen.
    fn tiefe(&self, k: IVec2) -> f64 {
        let ecke = k.as_dvec2() * KACHEL;
        let orte =
            (0..9).map(|i| ecke + DVec2::new(f64::from(i % 3), f64::from(i / 3)) * 0.5 * KACHEL);
        let oben = orte.map(|p| self.form.hoehe(p)).fold(f64::MIN, f64::max);
        // Dazwischen kann noch ein Block oder eine Kuppe aufragen.
        (self.form.umwelt().meereshoehe - oben - 1.0).max(0.0)
    }

    /// Alle Steine der Kachel, nach Nummern geordnet. Am Rand rückt einer vielleicht einige
    /// Zentimeter hinüber, er gehört dann trotzdem hierher.
    #[must_use]
    pub fn kachel(&self, k: IVec2) -> Vec<Geroellstein> {
        let gewaehlt = |k| gemerkt(&self.gewaehlt, k, || self.waehlen(k).into());
        let Some(gestalt) = &self.gestalt else {
            return gewaehlt(k).to_vec();
        };
        let mitte = (k.as_dvec2() + 0.5) * KACHEL;
        let [kiesel, bloecke] = anliegen::umkreis().map(|w| 0.5 * KACHEL + w);
        let zaehlt = |s: &Geroellstein| {
            let weit = if s.halb > GROESSTER { bloecke } else { kiesel };
            (s.heim - mitte).abs().max_element() < weit
        };
        let ringe = ((bloecke / KACHEL - 0.5).ceil()) as i32;
        let steine = (-ringe..=ringe)
            .flat_map(|y| (-ringe..=ringe).map(move |x| k + IVec2::new(x, y)))
            .flat_map(|n| gewaehlt(n).to_vec());
        anliegen::anlegen(&**gestalt, k, steine.filter(zaehlt).collect())
    }

    /// Welche Steine dieser Kachel Platz haben, wenn jeder ein Kreis wäre.
    fn waehlen(&self, k: IVec2) -> Vec<Geroellstein> {
        let ecke = k.as_dvec2() * KACHEL;
        let mitte = ecke + 0.5 * KACHEL;
        let mut alle: Vec<Anwaerter> = (-1..=1)
            .flat_map(|y| (-1..=1).map(move |x| k + IVec2::new(x, y)))
            .flat_map(|n| self.vorschlaege(n).to_vec())
            .filter(|a| {
                let zaehlt = if a.halb > GROESSTER {
                    BLOCKNACHBARN
                } else {
                    NACHBARN
                };
                (a.ort - mitte).abs().max_element() < 0.5 * KACHEL + zaehlt
            })
            .collect();
        for y in -1..=1 {
            for x in -1..=1 {
                adergeroell(self, k + IVec2::new(x, y), &mut alle);
            }
        }
        // Gleicher Rang kommt nur bei gleicher Nummer vor, der Ort entscheidet dann.
        alle.sort_by(|a, b| {
            (b.rang.cmp(&a.rang))
                .then(a.ort.x.total_cmp(&b.ort.x))
                .then(a.ort.y.total_cmp(&b.ort.y))
        });
        let felsen = self.felsen_um(mitte, 0.5 * KACHEL + BLOCKNACHBARN);
        let mut belegt: HashMap<IVec2, Vec<(DVec2, f32)>> = HashMap::new();
        let mut steine = Vec::new();
        for a in alle {
            let (p, r) = (a.ort, a.platz());
            // Jeder Stein steht in allen Zellen, die sein Quadrat berührt. Zwei, die sich
            // berühren, haben darum immer eine gemeinsam.
            let zellen = || {
                let rand = DVec2::splat(r.into());
                let (von, bis) = ((p - rand) / RASTER, (p + rand) / RASTER);
                let (von, bis) = (von.floor().as_ivec2(), bis.floor().as_ivec2());
                (von.y..=bis.y).flat_map(move |y| (von.x..=bis.x).map(move |x| IVec2::new(x, y)))
            };
            let frei = zellen().all(|z| {
                belegt.get(&z).is_none_or(|v| {
                    v.iter()
                        .all(|(q, s)| p.distance_squared(*q) > f64::from(r + s).powi(2))
                })
            });
            if !frei || im_stein(&felsen, p, a.halb) {
                continue;
            }
            for z in zellen() {
                belegt.entry(z).or_default().push((p, r));
            }
            if kachel(p) == k {
                steine.push(a.stein());
            }
        }
        steine.sort_unstable_by_key(|s| s.nummer);
        steine
    }
}
