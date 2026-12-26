//! Wasserdruck auf die benetzte Haut.

use kern::raum::Vektor;

use bauteile::netz::{Masse, Netz};

/// Ecke eines Dreiecks mit der Druckhöhe in m Wassersäule. Über null liegt sie
/// unter Wasser.
#[derive(Clone, Copy, Debug, Default)]
pub struct Druckecke {
    pub ort: Vektor,
    pub druck: f64,
}

/// Schneidet den nassen Teil eines Dreiecks heraus. Er besteht aus null bis
/// zwei Dreiecken mit demselben Umlaufsinn.
pub fn nasser_teil(e: [Druckecke; 3], mut je_dreieck: impl FnMut([Druckecke; 3])) {
    let nass = e.map(|p| p.druck > 0.0);
    let schnitt = |a: Druckecke, b: Druckecke| Druckecke {
        ort: a.ort + (b.ort - a.ort) * (a.druck / (a.druck - b.druck)),
        druck: 0.0,
    };
    match nass.iter().filter(|n| **n).count() {
        0 => {}
        3 => je_dreieck(e),
        n => {
            // Dreht so, dass die einzelne Ecke vorn steht.
            let i = nass.iter().position(|w| *w == (n == 1)).unwrap_or(0);
            let [a, b, c] = [e[i], e[(i + 1) % 3], e[(i + 2) % 3]];
            let (ab, ac) = (schnitt(a, b), schnitt(a, c));
            if n == 1 {
                je_dreieck([a, ab, ac]);
            } else {
                je_dreieck([ab, b, c]);
                je_dreieck([ab, c, ac]);
            }
        }
    }
}

/// Kraft, Moment und benetzte Fläche. Druckhöhen statt Drücken: für Newton
/// noch mit Dichte und Fallbeschleunigung malnehmen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wasserdruck {
    pub kraft: Vektor,
    /// Um den Ursprung der Ecken.
    pub moment: Vektor,
    pub flaeche: f64,
}

impl Wasserdruck {
    /// Zählt ein ganz benetztes Dreieck dazu. Bei linearem Druck ist das
    /// Integral exakt.
    pub fn dazu(&mut self, [a, b, c]: [Druckecke; 3]) {
        // Zeigt nach aussen, Länge doppelte Fläche.
        let n = (b.ort - a.ort).kreuz(c.ort - a.ort);
        let druck = a.druck + b.druck + c.druck;
        self.kraft += n * (-druck / 6.0);
        let arm =
            (a.ort + b.ort + c.ort) * druck + a.ort * a.druck + b.ort * b.druck + c.ort * c.druck;
        self.moment += n.kreuz(arm) * (1.0 / 24.0);
        self.flaeche += n.laenge() / 2.0;
    }
}

/// Eingetauchtes Volumen eines geschlossenen Netzes unter einer waagrechten
/// Wasserfläche, exakt mit Deckel auf Höhe der Wasserlinie.
#[must_use]
pub fn unter_wasser(netz: &Netz, wasserlinie: f64) -> Masse {
    let mut nass = Netz::default();
    // Dreiecke im Deckel tragen nichts zum Volumen bei, wenn der Bezugspunkt in
    // der Wasserlinie liegt. Deshalb steht er als erste Ecke im Netz.
    nass.ecken.push(Vektor::neu(0.0, wasserlinie, 0.0));
    let mut traegt = Vec::new();
    for d in &netz.dreiecke {
        let e = netz.dreieck(*d).map(|ort| Druckecke {
            ort,
            druck: wasserlinie - ort.y,
        });
        nasser_teil(e, |t| traegt.push(t.map(|p| p.ort)));
    }
    for t in traegt {
        let i = u32::try_from(nass.ecken.len()).unwrap_or(u32::MAX);
        nass.ecken.extend(t);
        nass.dreiecke.push([i, i + 1, i + 2]);
    }
    nass.kenngroessen()
}
