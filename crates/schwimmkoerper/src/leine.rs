//! Leinen, Seile und Ketten zwischen zwei Punkten.
//!
//! Die Leine hängt zu jedem Zeitpunkt in ihrer Ruhelage (Kettenlinie mit
//! Dehnung). Sie hat keinen eigenen Zustand, ihr Zug ist eine Funktion der
//! beiden Enden. Das genügt, solange die Enden träge sind gegenüber der Leine.
//! Schwingungen und Peitschen der Leine selbst fehlen.

use kern::raum::Vektor;

/// Schritte beim Halbieren. Danach liegt der Zug auf rund 10⁻⁹ genau.
const HALBIERUNGEN: u32 = 48;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leine {
    /// Ungespannte Länge in m.
    pub laenge: f64,
    /// Gewicht im umgebenden Medium in N je m, grösser als null.
    pub gewicht: f64,
    /// Kraft in N, die sie auf das Doppelte dehnen würde (E mal Fläche).
    pub steife: f64,
}

/// Kräfte einer Leine auf ihre beiden Enden.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zug {
    /// Kraft auf das, woran das erste Ende hängt, in N.
    pub am_anfang: Vektor,
    pub am_ende: Vektor,
    /// Länge, die auf dem Grund liegt, in m.
    pub liegt: f64,
}

/// Lösung in der senkrechten Ebene durch beide Enden.
#[derive(Clone, Copy, Debug)]
struct Bogen {
    /// Waagrechter Zug, überall gleich.
    waag: f64,
    /// Senkrechter Zug nach oben am unteren und am oberen Ende.
    unten: f64,
    oben: f64,
    liegt: f64,
}

/// Grösstes `x`, für das `zu_klein` gilt, durch Verdoppeln und Halbieren.
fn suchen(mut b: f64, zu_klein: impl Fn(f64) -> bool) -> f64 {
    let mut a = 0.0;
    for _ in 0..80 {
        if !zu_klein(b) {
            break;
        }
        a = b;
        b *= 2.0;
    }
    for _ in 0..HALBIERUNGEN {
        let m = f64::midpoint(a, b);
        if zu_klein(m) { a = m } else { b = m }
    }
    f64::midpoint(a, b)
}

impl Leine {
    /// Waagrechte und senkrechte Spannweite eines frei hängenden Stücks der
    /// Länge `l`, dessen unteres Ende mit `unten` nach oben zieht.
    fn spannweite(&self, waag: f64, unten: f64, l: f64) -> [f64; 2] {
        let (w, e) = (self.gewicht, self.steife);
        let oben = unten + w * l;
        let betrag = |v: f64| waag.hypot(v);
        let weit = waag / w * ((oben / waag).asinh() - (unten / waag).asinh()) + waag * l / e;
        let hoch = (betrag(oben) - betrag(unten)) / w + (unten + oben) * l / (2.0 * e);
        [weit, hoch]
    }

    /// Bogen von einem Ende auf dem Grund. `None`, wenn die Leine dafür zu
    /// straff ist und das Ende vom Grund hebt.
    fn auf_grund(&self, weit: f64, hoch: f64) -> Option<Bogen> {
        let (w, e, l) = (self.gewicht, self.steife, self.laenge);
        // Frei hängende Länge, deren Fuss waagrecht ausläuft.
        let frei = |waag: f64| {
            let s = |hoch: f64| (hoch * hoch + 2.0 * hoch * waag / w).sqrt();
            // Die Dehnung hebt das obere Ende ein wenig, zwei Durchgänge genügen.
            let ohne = s(hoch);
            let mut hebt = w * ohne * ohne / (2.0 * e);
            hebt = w * s((hoch - hebt).max(0.0)).powi(2) / (2.0 * e);
            s((hoch - hebt).max(0.0))
        };
        let bei = |waag: f64| {
            let s = frei(waag);
            let liegt = l - s;
            let dehnung = waag * l / e;
            (liegt + waag / w * (w * s / waag).asinh() + dehnung, liegt)
        };
        let senkrecht = |liegt: f64| Bogen {
            waag: 0.0,
            unten: 0.0,
            oben: w * hoch,
            liegt,
        };
        if hoch >= l {
            return None;
        }
        // Mit genug Lose hängt sie senkrecht herab und der Rest liegt lose.
        if weit <= l - hoch {
            return Some(senkrecht(l - hoch));
        }
        // Der grösste Zug, bei dem gerade noch ein Glied aufliegt.
        let grenze = (w * (l * l - hoch * hoch) / (2.0 * hoch.max(1e-9))).max(0.0);
        if bei(grenze).1 < -1e-6 * l || bei(grenze).0 < weit {
            return None;
        }
        let waag = suchen(grenze / 2.0, |h| h <= 0.0 || bei(h).0 < weit).min(grenze);
        let s = frei(waag);
        Some(Bogen {
            waag,
            unten: 0.0,
            oben: w * s,
            liegt: (l - s).max(0.0),
        })
    }

    /// Bogen, der nur an seinen Enden hängt.
    fn frei(&self, weit: f64, hoch: f64) -> Bogen {
        let (w, l) = (self.gewicht, self.laenge);
        // Genau übereinander gibt es keinen waagrechten Zug, dafür rechnet ein
        // winziger Abstand mit.
        let weit = weit.max(1e-6 * l);
        // Bei −w l / 2 lägen beide Enden gleich hoch. Weiter oben braucht das
        // obere Ende mehr Zug.
        let unten_bei = |waag: f64| {
            let mitte = -w * l / 2.0;
            mitte + suchen(w * l, |v| self.spannweite(waag, mitte + v, l)[1] < hoch)
        };
        let waag = suchen(w * l, |h| {
            h <= 0.0 || self.spannweite(h, unten_bei(h), l)[0] < weit
        });
        let unten = unten_bei(waag);
        Bogen {
            waag,
            unten,
            oben: unten + w * l,
            liegt: 0.0,
        }
    }

    /// Bogen, waagrechte Richtung vom unteren zum oberen Ende und ob das zweite
    /// Ende das obere ist.
    fn loesen(&self, a: Vektor, b: Vektor, grund: Option<f64>) -> (Bogen, Vektor, bool) {
        let steigt = b.y >= a.y;
        let (tief, hoch) = if steigt { (a, b) } else { (b, a) };
        let weg = hoch - tief;
        let weit = weg.x.hypot(weg.z);
        let richtung = if weit > 0.0 {
            Vektor::neu(weg.x / weit, 0.0, weg.z / weit)
        } else {
            Vektor::NULL
        };
        // Der Grund zählt nur, wenn das untere Ende auf ihm liegt.
        let liegt = grund.is_some_and(|g| tief.y <= g + 0.05);
        let bogen = liegt
            .then(|| self.auf_grund(weit, weg.y))
            .flatten()
            .unwrap_or_else(|| self.frei(weit, weg.y));
        (bogen, richtung, steigt)
    }

    /// Zug der Leine zwischen `a` und `b`, `y` zeigt nach oben. Liegt eines der
    /// Enden auf dem `grund`, darf sich die Leine dort ablegen.
    #[must_use]
    pub fn zug(&self, a: Vektor, b: Vektor, grund: Option<f64>) -> Zug {
        let (k, r, steigt) = self.loesen(a, b, grund);
        let hoch = |v: f64| Vektor::neu(0.0, v, 0.0);
        // Am oberen Ende zieht sie zurück und nach unten.
        let oben = r * -k.waag + hoch(-k.oben);
        let unten = r * k.waag + hoch(k.unten);
        let (am_anfang, am_ende) = if steigt { (unten, oben) } else { (oben, unten) };
        Zug {
            am_anfang,
            am_ende,
            liegt: k.liegt,
        }
    }

    /// Punkte entlang der Leine in gleichen Längen, `n + 1` Stück, zum Zeichnen.
    #[must_use]
    pub fn verlauf(&self, a: Vektor, b: Vektor, grund: Option<f64>, n: u32) -> Vec<Vektor> {
        let (k, r, steigt) = self.loesen(a, b, grund);
        let tief = if steigt { a } else { b };
        let weg = (if steigt { b } else { a }) - tief;
        let weit = weg.x.hypot(weg.z);
        // Lose Leine legt sich zusammen. Statt eines Haufens bleibt sie auf der
        // geraden Verbindung.
        let gerade = if k.waag > 0.0 { k.liegt } else { weit };
        let mut punkte: Vec<Vektor> = (0..=n)
            .map(|i| {
                let s = self.laenge * f64::from(i) / f64::from(n);
                if s <= k.liegt {
                    let f = if k.liegt > 0.0 { s / k.liegt } else { 0.0 };
                    return tief + r * (gerade * f);
                }
                if k.waag <= 0.0 {
                    let f = (s - k.liegt) / (self.laenge - k.liegt);
                    return tief + r * weit + Vektor::neu(0.0, weg.y * f, 0.0);
                }
                let [x, y] = self.spannweite(k.waag, k.unten, s - k.liegt);
                tief + r * (gerade + x) + Vektor::neu(0.0, y, 0.0)
            })
            .collect();
        if !steigt {
            punkte.reverse();
        }
        punkte
    }
}
