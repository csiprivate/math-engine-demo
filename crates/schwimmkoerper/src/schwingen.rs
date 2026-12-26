//! Widerstand scharfer Kanten, die im Wasser oder in der Luft hin und her
//! schwingen, etwa Kiel und Segel eines rollenden Schiffs.
//!
//! Bei kleinen Ausschlägen reisst an jeder Kante mit jedem Schwung ein neuer
//! Wirbel ab, bevor sich eine Strömung wie im Dauerstrom ausbildet. Der Beiwert
//! hängt an der Zahl von Keulegan und Carpenter `K = U T / D` und ist viel
//! grösser als im Dauerstrom: `C = c K^(-1/3)` (Graham 1980).

/// `c` für einen Kiel. Freie ebene Platten haben rund 10. Geeicht ist der Wert am
/// Ausrollversuch eines Modells mit ebenem Kiel, Dämpfungsgrad 0,149 (Klaka und
/// Renilson 2004), mit geschätzten 5° mittlerem Ausschlag.
pub const KANTE: f64 = 6.2;

/// Gleiche Arbeit je Schwingung, wenn statt des grössten Tempos das augenblickliche
/// im Beiwert steht: Mittel von |cos|³ durch das von |cos|^(8/3).
const ARBEIT: f64 = 0.952;

/// Eine Platte, die mit einer Periode quer zu ihrer Fläche schwingt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Schwingplatte {
    /// Kraft in N bei 1 m/s.
    kraft: f64,
    /// Dieselbe Platte im Dauerstrom, in N bei 1 m/s.
    stetig: f64,
}

impl Schwingplatte {
    /// `breite` ist der Abstand der freien Kanten in m. Sitzt die Platte an einer
    /// Wand, zählt sie doppelt. `stetig` ist der Beiwert im Dauerstrom.
    #[must_use]
    pub fn neu(dichte: f64, flaeche: f64, breite: f64, periode: f64, stetig: f64) -> Self {
        let staudruck = 0.5 * dichte * flaeche;
        Self {
            kraft: staudruck * KANTE * ARBEIT * (breite / periode).cbrt(),
            stetig: staudruck * stetig,
        }
    }

    /// Was zum Widerstand im Dauerstrom hinzukommt, in N gegen `tempo` in m/s.
    #[must_use]
    pub fn dazu(&self, tempo: f64) -> f64 {
        let u = tempo.abs();
        let mehr = (self.kraft * u.powf(5.0 / 3.0) - self.stetig * u * u).max(0.0);
        -tempo.signum() * mehr
    }
}
