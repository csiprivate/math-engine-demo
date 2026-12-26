//! Der gemeinsame Wind: ein mittlerer Wind mit Böen, die mit ihm ziehen.
//!
//! Der Wind ist eine reine Funktion von Ort und Zeit. Server, Spieler, Klang
//! und Shader (`wind.wgsl`) bekommen deshalb überall denselben, ohne ihn
//! auszutauschen. Die Böen sind Wirbel verschiedener Grösse, von 900 m bis
//! 11 m. Sie ziehen unverändert mit dem mittleren Wind (Taylor). An einem festen
//! Ort schwankt er dadurch in Minuten und in Sekunden.
//!
//! Das Muster wiederholt sich alle [`KACHEL`] Meter. Der zurückgelegte Weg
//! lässt sich so ohne Verlust klein halten, auch nach Tagen.

use std::{collections::VecDeque, f64::consts::TAU};

use glam::{Vec2, Vec4};
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};

/// Mittlerer Wind an der Küste in 10 m Höhe, in m/s. Eine schwache Brise.
pub const STAERKE: f64 = 5.0;
/// Wohin er weht, als Winkel von `+z` nach `+x`. Schräg auflandig.
pub const RICHTUNG: f64 = 0.42;
/// Streuung der Böen je Richtung, Anteil am mittleren Wind. Über See sind 0,1
/// bis 0,15 üblich, über Land mehr. Bis zu einer frischen Brise gilt dieser Wert,
/// darüber [`boeen`].
pub const BOEEN: f64 = 0.14;
/// Nach so vielen Metern wiederholt sich das Muster.
pub const KACHEL: f64 = 2048.0;
/// Rauheitslänge des Bodens in m, zwischen glattem Sand und Bewuchs.
const RAUHEIT: f64 = 0.005;

/// Wellenzahl in `x` und `z` je Kachel, Stärke, Phase. Die Stärken folgen dem
/// Spektrum von Kármán mit den stärksten Wirbeln um 250 m.
const WIRBEL: [[f64; 4]; 20] = [
    [2.0, 1.0, 0.3818, 0.0],
    [-3.0, 0.0, 0.432, 0.7549],
    [2.0, -2.0, 0.4219, 0.5098],
    [0.0, 4.0, 0.4802, 0.2646],
    [-3.0, -4.0, 0.5135, 0.0195],
    [7.0, 1.0, 0.5508, 0.7744],
    [-7.0, 5.0, 0.5611, 0.5293],
    [2.0, -10.0, 0.5628, 0.2841],
    [7.0, 12.0, 0.5503, 0.039],
    [-16.0, -5.0, 0.5346, 0.7939],
    [20.0, -9.0, 0.5055, 0.5488],
    [-11.0, 26.0, 0.474, 0.3037],
    [-12.0, -33.0, 0.4456, 0.0585],
    [40.0, 21.0, 0.4131, 0.8134],
    [-55.0, 15.0, 0.3841, 0.5683],
    [39.0, -61.0, 0.3558, 0.3232],
    [16.0, 90.0, 0.3298, 0.078],
    [-92.0, -71.0, 0.3048, 0.8329],
    [148.0, -12.0, 0.2811, 0.5878],
    [-128.0, 138.0, 0.2599, 0.3427],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    /// `[x, z]` in 10 m Höhe, in m/s.
    pub mittel: [f64; 2],
    /// Weg der Böen seit Beginn in m, innerhalb einer Kachel. Ändert sich der
    /// mittlere Wind, zählt der bisherige Weg weiter.
    pub weg: [f64; 2],
}

/// Anteil des Winds in 10 m Höhe, der `hoehe` m über dem Boden weht.
#[must_use]
pub fn profil(hoehe: f64) -> f64 {
    (hoehe.max(0.0) / RAUHEIT).ln_1p() / (10.0 / RAUHEIT).ln_1p()
}

/// Streuung der Böen bei `tempo` m/s im Mittel. Im Sturm wird die See rauer und der
/// Wind böiger, Startwert 0,19 ab 30 m/s.
#[must_use]
pub fn boeen(tempo: f64) -> f64 {
    let t = ((tempo - 10.0) / 20.0).clamp(0.0, 1.0);
    BOEEN + 0.05 * t * t * (3.0 - 2.0 * t)
}

/// Schwächung des Lichts durch Salzdunst und Gischt je km, zusätzlich zu der einer
/// schwachen Brise. Die Masse des Meersalzes in der Luft wächst mit
/// `exp(0,16 u)`, je µg/m³ sind es bei feuchter Luft rund 0,004 je km. Beides ist
/// Lehrbuchwissen ohne geöffnete Quelle und gilt bis etwa 20 m/s. Ab 35 m/s steigt es
/// hier viel langsamer weiter: Bei 70 m/s stehen Wellen bis rund 200 m noch als dunkle
/// Wände im Weiss, im stärksten Wind reicht die Sicht 270 m weit.
#[must_use]
pub fn salzdunst(tempo: f64) -> f64 {
    let je = |u: f64| 0.004 * (0.16 * u + 1.45).exp();
    let sturm = 1.0 + 0.01 * (tempo - 35.0).max(0.0);
    ((je(tempo.min(35.0)) - je(STAERKE)) * sturm * sturm).max(0.0)
}

impl Wind {
    /// Der Wind an der Küste nach so vielen Schritten.
    #[must_use]
    pub fn kueste(nr: Schritt) -> Self {
        let (s, c) = RICHTUNG.sin_cos();
        Self::gleichmaessig([STAERKE * s, STAERKE * c], nr)
    }

    /// Mittlerer Wind, der seit dem Schritt 0 unverändert weht.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn gleichmaessig(mittel: [f64; 2], nr: Schritt) -> Self {
        let zeit = nr.0 as f64 / SCHRITTE_PRO_SEKUNDE as f64;
        Self {
            mittel,
            weg: mittel.map(|v| (v * zeit).rem_euclid(KACHEL)),
        }
    }

    /// Wind `[x, z]` in m/s am Ort `[x, z]`, `hoehe` m über dem Boden.
    #[must_use]
    pub fn bei(&self, ort: [f64; 2], hoehe: f64) -> [f64; 2] {
        let q = [0, 1].map(|i| (ort[i] - self.weg[i]) / KACHEL);
        let mut boe = [0.0; 2];
        for [x, z, staerke, phase] in WIRBEL {
            // Quer zur Wellenzahl, so staut sich nirgends Luft.
            let a = staerke / x.hypot(z) * (TAU * (x * q[0] + z * q[1] + phase).fract()).cos();
            boe[0] -= z * a;
            boe[1] += x * a;
        }
        let tempo = self.mittel[0].hypot(self.mittel[1]);
        let stark = boeen(tempo) * tempo;
        [0, 1].map(|i| (self.mittel[i] + boe[i] * stark) * profil(hoehe))
    }

    /// Für `bild.wind` und `wind_feld` im Shader.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn daten(&self) -> Vec4 {
        let [a, b] = self.mittel;
        let [c, d] = self.weg;
        Vec4::from([a, b, c, d].map(|w| w as f32))
    }
}

/// Halbe Weiten in m, über die ein Hang die Luft hebt: Dünenkante, Hang, Bergrücken.
const HANGWEITEN: [f32; 3] = [4.0, 16.0, 64.0];
/// So viele Weiten hoch klingt der Aufwind auf ein Drittel ab. Geschätzt.
const KLINGT_AB: f32 = 1.5;
/// Weniger als dieser Anteil zählt nicht.
const SPUERBAR: f32 = 0.05;

/// Senkrechter Wind in m/s, `hoch` m über dem Boden: Die Luft folgt dem Hang, am Luvhang
/// hinauf, im Lee hinunter. Je breiter er ist, desto höher reicht das. `boden` nennt die
/// Höhe an einem Ort.
#[must_use]
pub fn hangwind(wind: Vec2, ort: Vec2, hoch: f32, boden: impl Fn(Vec2) -> f32) -> f32 {
    let mut auf = 0.0;
    let mut davor = 0.0;
    // Jede Weite trägt nur bei, was die nächstgrössere nicht schon enthält.
    for r in HANGWEITEN.into_iter().rev() {
        let klingt = (-hoch.max(0.0) / (KLINGT_AB * r)).exp();
        // So weit oben spürt man auch die kleineren nicht mehr, das spart ihre Höhen.
        if klingt < SPUERBAR {
            break;
        }
        let [w, o, n, s] = [Vec2::NEG_X, Vec2::X, Vec2::NEG_Y, Vec2::Y].map(|d| boden(ort + r * d));
        let steigt = wind.dot(Vec2::new(o - w, s - n)) / (2.0 * r);
        // Weich bis null, sonst spränge der Wind an der Grenze.
        auf += (steigt - davor) * (klingt - SPUERBAR) / (1.0 - SPUERBAR);
        davor = steigt;
    }
    auf
}

/// Wind für kommende Schritte, die eine Quelle für alles, was weht. Ohne
/// Stützstellen ist es unverändert der Wind der Küste.
///
/// Mit Wetter gibt es eine Stützstelle je Sekunde, bei Wetter von Hand je Schritt, dazwischen läuft er gerade
/// weiter. Er hängt nur an der Nummer des Schritts, nicht daran, wie viele in
/// einem Paket stehen.
#[derive(Clone, Debug)]
pub struct Verlauf {
    /// Nummer der ersten Stützstelle.
    ab: u64,
    /// Schritte von einer Stützstelle zur nächsten.
    abstand: u64,
    werte: Vec<Wind>,
    /// Frühere Stützstellen, höchstens eine je Sekunde, die älteste zuerst.
    frueher: VecDeque<(u64, Wind)>,
}

/// So viele Sekunden reicht [`Verlauf::gewesen`] zurück.
pub const GEDAECHTNIS: u64 = 900;
/// So viele Augenblicke nennt [`Verlauf::zwischen`] höchstens.
const PROBEN: u64 = 64;

impl Default for Verlauf {
    fn default() -> Self {
        Self {
            ab: 0,
            abstand: SCHRITTE_PRO_SEKUNDE,
            werte: Vec::new(),
            frueher: VecDeque::new(),
        }
    }
}

impl Verlauf {
    /// Ersetzt den Verlauf, `werte[0]` gilt zu Beginn der Sekunde `ab`. Die letzte
    /// Stützstelle muss hinter dem letzten Schritt liegen, der gefragt wird.
    pub fn setzen(&mut self, ab: u64, werte: Vec<Wind>) {
        self.merken();
        (self.ab, self.abstand, self.werte) = (ab, SCHRITTE_PRO_SEKUNDE, werte);
    }

    /// Wie [`Self::setzen`] mit einem Wert je Schritt, für Wind, der sich in
    /// Sekundenbruchteilen ändert. `werte[0]` gilt im Schritt `ab`.
    pub fn setzen_je_schritt(&mut self, ab: Schritt, werte: Vec<Wind>) {
        self.merken();
        (self.ab, self.abstand, self.werte) = (ab.0, 1, werte);
    }

    /// Hebt auf, was gleich ersetzt wird.
    fn merken(&mut self) {
        for (i, w) in (0..).zip(&self.werte) {
            let nr = (self.ab + i) * self.abstand;
            let letzter = self.frueher.back().map(|f| f.0);
            if letzter.is_none_or(|l| nr >= l + SCHRITTE_PRO_SEKUNDE) {
                self.frueher.push_back((nr, *w));
            }
        }
        while self.frueher.len() as u64 > GEDAECHTNIS {
            self.frueher.pop_front();
        }
    }

    /// Wie [`Self::bei`], auch für Schritte, die bis zu [`GEDAECHTNIS`] Sekunden
    /// zurückliegen, auf eine Sekunde genau.
    #[must_use]
    pub fn gewesen(&self, nr: Schritt) -> Wind {
        if nr.0 >= self.ab * self.abstand || self.frueher.is_empty() {
            return self.bei(nr);
        }
        let i = self.frueher.partition_point(|f| f.0 <= nr.0);
        self.frueher[i.saturating_sub(1)].1
    }

    /// Wind in gleichen Abständen von `von` bis `bis`, wie [`Self::gewesen`]. Für die stärkste
    /// Bö an einem Ort.
    pub fn zwischen(&self, von: Schritt, bis: Schritt) -> impl Iterator<Item = Wind> + '_ {
        let weit = bis.0.saturating_sub(von.0);
        let zahl = weit.clamp(1, PROBEN);
        (0..=zahl).map(move |k| self.gewesen(Schritt(von.0 + weit * k / zahl)))
    }

    #[must_use]
    pub fn leer(&self) -> bool {
        self.werte.is_empty()
    }

    /// Wind im Schritt `nr`.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn bei(&self, nr: Schritt) -> Wind {
        let Some(letzter) = self.werte.len().checked_sub(1) else {
            return Wind::kueste(nr);
        };
        let (stelle, rest) = (nr.0 / self.abstand, nr.0 % self.abstand);
        if stelle < self.ab {
            return self.werte[0];
        }
        let i = (stelle - self.ab) as usize;
        if i >= letzter {
            return self.werte[letzter];
        }
        let (a, b) = (self.werte[i], self.werte[i + 1]);
        let teil = rest as f64 / self.abstand as f64;
        Wind {
            mittel: [0, 1].map(|k| a.mittel[k] + (b.mittel[k] - a.mittel[k]) * teil),
            weg: [0, 1].map(|k| {
                // Der kürzere Weg, falls die Kachel dazwischen umläuft.
                let d = b.weg[k] - a.weg[k];
                let d = d - KACHEL * (d / KACHEL).round();
                (a.weg[k] + d * teil).rem_euclid(KACHEL)
            }),
        }
    }
}
