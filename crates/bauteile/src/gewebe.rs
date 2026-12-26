//! Tuch, das reisst und verbrennt: Segel, Fahnen, Zeltbahnen.
//!
//! Das Tuch liegt in Feldern. Jedes hält, solange der Zug an ihm kleiner ist als seine
//! Festigkeit. Fehlt ein Feld, müssen die Nachbarn mehr tragen, am Ende eines Risses am
//! meisten. Deshalb läuft ein Riss von selbst weiter, bis der Zug nachlässt. Wer Tuch
//! wegnimmt, Sturm oder Feuer, ist der Rechnung gleich.

/// Zugfestigkeit von gebrauchtem Segeltuch in N je m Breite.
///
/// Geschätzt: rund 0,9 kg/m² schweres Tuch, je Richtung die Hälfte der Fäden, 0,25 N/tex
/// für Flachsgarn, davon die Hälfte im Gewebe und nochmals die Hälfte nach Sonne und
/// Salz. Bereich 15 000 bis 50 000. Gemessene Werte für historisches Tuch fehlen.
pub const SEGELTUCH: f64 = 30_000.0;

/// Anteil des Zugs, den die Fäden längs `x` und längs `y` tragen. Ein Segel wölbt sich
/// vor allem von der festen zur freien Kante.
const TEILUNG: [f64; 2] = [0.75, 0.25];
/// Zug an einem Feld, das nur noch an einer Seite hängt und weht.
const WEHT: f64 = 0.12;
/// So schnell geht ein doppelt überlastetes Feld verloren, in 1/s.
const TEMPO: f64 = 12.0;
/// Ein loser Rand schlägt und franst aus, in 1/s bei Zug gleich Festigkeit.
const FRANST: f64 = 0.02;
/// So schnell flattern Streifen ab, die ein Brand übrig liess, in 1/s, geschätzt.
const BROECKELT: f64 = 0.3;
/// Ganz versengtes Tuch trägt noch diesen Anteil.
const VERSENGT: f32 = 0.1;
/// Unter diesem Rest hält ein Feld nichts mehr.
const HIN: f32 = 0.05;

#[derive(Clone, Debug, PartialEq)]
pub struct Gewebe {
    /// Kante eines Felds in m.
    pub weite: f64,
    pub spalten: usize,
    pub zeilen: usize,
    /// Kleinste Ecke des Rasters.
    pub ecke: [f64; 2],
    /// Anteil heiles Tuch je Feld, zeilenweise, 0 bis 1. Ausserhalb des Umrisses 0.
    tuch: Vec<f32>,
    /// Wie weit das Tuch je Feld verkohlt ist, 0 bis 1.
    versengt: Vec<f32>,
    /// Wie stark es je Feld gerade glüht, 0 bis 1. Nur fürs Bild, nach dem Laden kalt.
    glut: Vec<f32>,
    /// Festigkeit je Feld als Anteil, 0 heisst ausserhalb.
    halt: Vec<f32>,
}

impl Gewebe {
    /// Heiles Tuch in einem Vieleck. Die Bahnen laufen längs `y` und
    /// sind `naht` m breit, an einer Naht hält es weniger. `saat` verteilt die schwachen Stellen.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    #[expect(clippy::cast_precision_loss)]
    pub fn neu(umriss: &[[f64; 2]], weite: f64, naht: f64, saat: u64) -> Self {
        let grenze =
            |i: usize, f: fn(f64, f64) -> f64, a: f64| umriss.iter().map(|p| p[i]).fold(a, f);
        let ecke = [0, 1].map(|i| grenze(i, f64::min, f64::INFINITY));
        let zahl = [0, 1].map(|i| {
            let lang = grenze(i, f64::max, f64::NEG_INFINITY) - ecke[i];
            (lang / weite).ceil().max(1.0) as usize
        });
        let mut zufall = kern::zufall::Zufall::neu(saat);
        let mut halt = Vec::with_capacity(zahl[0] * zahl[1]);
        for z in 0..zahl[1] {
            for s in 0..zahl[0] {
                let p = [
                    ecke[0] + (s as f64 + 0.5) * weite,
                    ecke[1] + (z as f64 + 0.5) * weite,
                ];
                // Handgewebtes Tuch schwankt, eine Naht ist die schwächste Linie.
                let ungleich = 0.75 + 0.5 * zufall.anteil();
                let an_naht = (p[0] / naht).rem_euclid(1.0) * naht < weite;
                let h = ungleich * if an_naht { 0.85 } else { 1.0 };
                halt.push(if innen(umriss, p) { h as f32 } else { 0.0 });
            }
        }
        let tuch = halt.iter().map(|h| f32::from(*h > 0.0)).collect();
        Self {
            weite,
            spalten: zahl[0],
            zeilen: zahl[1],
            ecke,
            versengt: vec![0.0; halt.len()],
            glut: vec![0.0; halt.len()],
            tuch,
            halt,
        }
    }

    /// Anteil heiles Tuch je Feld, für Bild und Spielstand.
    #[must_use]
    pub fn felder(&self) -> &[f32] {
        &self.tuch
    }

    /// Liegt das Feld im Umriss des Tuchs?
    #[must_use]
    pub fn gehoert(&self, feld: usize) -> bool {
        self.halt[feld] > 0.0
    }

    /// Wie weit das Tuch je Feld verkohlt ist.
    #[must_use]
    pub fn verkohlt(&self) -> &[f32] {
        &self.versengt
    }

    /// Setzt einen abgelegten Stand aus [`Self::felder`] und [`Self::verkohlt`] ein.
    /// `false`, wenn er nicht zu diesem Tuch passt, dann bleibt alles beim Alten.
    pub fn setzen(&mut self, felder: &[f32], verkohlt: &[f32]) -> bool {
        let passt = felder.len() == self.tuch.len()
            && verkohlt.len() == self.versengt.len()
            && felder
                .iter()
                .chain(verkohlt)
                .all(|f| (0.0..=1.0).contains(f))
            && felder
                .iter()
                .zip(&self.halt)
                .all(|(f, h)| *h > 0.0 || *f == 0.0);
        if passt {
            self.tuch.copy_from_slice(felder);
            self.versengt.copy_from_slice(verkohlt);
            self.glut.fill(0.0);
        }
        passt
    }

    /// Wieder ganz, etwa nach dem Wechsel des Segels.
    pub fn flicken(&mut self) {
        self.versengt.fill(0.0);
        self.glut.fill(0.0);
        for (t, h) in self.tuch.iter_mut().zip(&self.halt) {
            *t = f32::from(*h > 0.0);
        }
    }

    /// Nimmt an einem Ort Tuch weg, etwa durch Feuer oder ein Geschoss.
    pub fn nehmen(&mut self, ort: [f64; 2], menge: f32) {
        if let Some(i) = self.feld(ort) {
            self.tuch[i] = (self.tuch[i] - menge).max(0.0);
        }
    }

    /// Versengt das Tuch an einem Ort. Es wird dunkel und trägt weniger.
    pub fn versengen(&mut self, ort: [f64; 2], menge: f32) {
        if let Some(i) = self.feld(ort).filter(|i| self.halt[*i] > 0.0) {
            self.versengt[i] = (self.versengt[i] + menge).min(1.0);
        }
    }

    /// Sagt, wie stark das Tuch an einem Ort glüht.
    pub fn gluehen(&mut self, ort: [f64; 2], glut: f32) {
        if let Some(i) = self.feld(ort) {
            self.glut[i] = glut.clamp(0.0, 1.0);
        }
    }

    /// Glut je Feld.
    #[must_use]
    pub fn glut(&self) -> &[f32] {
        &self.glut
    }

    /// Ein Streifen von einem Feld Breite neben Verbranntem: Er hängt nur noch an
    /// seinen Enden und flattert ab.
    fn broeckelt(&self, i: usize) -> bool {
        let (s, z) = (i % self.spalten, i / self.spalten);
        let bei = |da: bool, n: usize| (da && self.gehoert(n)).then_some(n);
        let paare = [
            [
                bei(s > 0, i.wrapping_sub(1)),
                bei(s + 1 < self.spalten, i + 1),
            ],
            [
                bei(z > 0, i.wrapping_sub(self.spalten)),
                bei(z + 1 < self.zeilen, i + self.spalten),
            ],
        ];
        let weg = |n: &Option<usize>| n.is_none_or(|n| self.tuch[n] <= 0.0);
        let brannte = |n: &Option<usize>| n.is_some_and(|n| self.verbrannt(n));
        paare
            .iter()
            .any(|p| p.iter().all(weg) && p.iter().any(brannte))
    }

    /// Fehlt dieses Feld, weil es verbrannte, und nicht nur, weil es riss?
    #[must_use]
    pub fn verbrannt(&self, feld: usize) -> bool {
        self.tuch[feld] <= 0.0 && self.versengt[feld] > 0.5
    }

    /// Nummer des Felds an einem Ort im Raster.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn feld(&self, ort: [f64; 2]) -> Option<usize> {
        let [s, z] = [0, 1].map(|i| (ort[i] - self.ecke[i]) / self.weite);
        (s >= 0.0 && z >= 0.0)
            .then_some((s as usize, z as usize))
            .filter(|(s, z)| *s < self.spalten && *z < self.zeilen)
            .map(|(s, z)| z * self.spalten + s)
    }

    /// Übriger Anteil der Fläche, 1 für heiles Tuch.
    #[must_use]
    pub fn anteil(&self) -> f64 {
        let ganz = self.halt.iter().filter(|h| **h > 0.0).count();
        let rest: f64 = self.tuch.iter().map(|t| f64::from(*t)).sum();
        #[expect(clippy::cast_precision_loss)]
        let ganz = ganz.max(1) as f64;
        rest / ganz
    }

    /// Wie weit die Mitte des übrigen Tuchs von der des heilen liegt, in m.
    #[must_use]
    pub fn versatz(&self) -> [f64; 2] {
        let mitte = |gewicht: &dyn Fn(usize) -> f64| {
            let mut summe = [0.0; 3];
            for i in 0..self.tuch.len() {
                #[expect(clippy::cast_precision_loss)]
                let ort = [(i % self.spalten) as f64, (i / self.spalten) as f64];
                let g = gewicht(i);
                summe[0] += g * ort[0];
                summe[1] += g * ort[1];
                summe[2] += g;
            }
            [0, 1].map(|k| summe[k] / summe[2].max(1e-9) * self.weite)
        };
        let ganz = mitte(&|i| f64::from(u8::from(self.halt[i] > 0.0)));
        if self.tuch.iter().all(|t| *t == 0.0) {
            return [0.0; 2];
        }
        let rest = mitte(&|i| f64::from(self.tuch[i]));
        [0, 1].map(|k| rest[k] - ganz[k])
    }

    #[must_use]
    pub fn heil(&self) -> bool {
        self.versengt.iter().all(|v| *v == 0.0)
            && self
                .tuch
                .iter()
                .zip(&self.halt)
                .all(|(t, h)| *h == 0.0 || *t >= 1.0)
    }

    /// Ein Schritt unter dem Zug `zug` in N je m, das ist Winddruck mal Halbmesser der
    /// Wölbung. Zurück kommt die Fläche in m², die dabei verloren ging.
    pub fn schritt(&mut self, zug: f64, festigkeit: f64, dt: f64) -> f64 {
        // Heiles Tuch reisst erst, wenn sein schwächstes Feld nachgibt.
        if self.heil() && zug * TEILUNG[0] < 0.6 * festigkeit {
            return 0.0;
        }
        // Durch die Löcher entweicht der Wind, der Druck sinkt.
        let zug = zug * self.anteil();
        let [laengs, hoch] = [self.zuege(false), self.zuege(true)];
        let mut weg = 0.0;
        for i in 0..self.tuch.len() {
            let da = self.tuch[i];
            if da <= 0.0 {
                continue;
            }
            let (x, y) = (laengs[i], hoch[i]);
            // Trägt eine Richtung nicht mehr, übernimmt die andere alles.
            let teile = match (x.haelt, y.haelt) {
                (true, true) => TEILUNG,
                (true, false) => [1.0, 0.0],
                (false, true) => [0.0, 1.0],
                (false, false) => [WEHT, WEHT],
            };
            let spitze = (teile[0] * y.kerbe).max(teile[1] * x.kerbe) * zug;
            let sengt = 1.0 - (1.0 - VERSENGT) * self.versengt[i];
            let traegt = festigkeit * f64::from(self.halt[i] * da * sengt);
            let mut tempo = TEMPO * (spitze / traegt - 1.0).clamp(0.0, 4.0);
            if x.kerbe > 1.0 || y.kerbe > 1.0 {
                tempo += FRANST * (zug / festigkeit).powi(2);
            }
            if self.broeckelt(i) {
                tempo += BROECKELT;
            }
            if tempo <= 0.0 {
                continue;
            }
            #[expect(clippy::cast_possible_truncation)]
            let mut rest = da - (tempo * dt) as f32;
            if rest < HIN {
                rest = 0.0;
            }
            weg += f64::from(da - rest) * self.weite * self.weite;
            self.tuch[i] = rest;
        }
        if weg > 0.0 {
            weg += self.loses_wegwehen();
        }
        weg
    }

    /// Stücke ohne Verbindung zum Rand hält nichts mehr, der Wind nimmt sie mit. Zurück
    /// kommt ihre Fläche in m².
    fn loses_wegwehen(&mut self) -> f64 {
        let (b, h) = (self.spalten, self.zeilen);
        let nachbarn = |i: usize| {
            let (s, z) = (i % b, i / b);
            [
                (s > 0).then(|| i - 1),
                (s + 1 < b).then_some(i + 1),
                (z > 0).then(|| i - b),
                (z + 1 < h).then_some(i + b),
            ]
        };
        // Der Rand ist, wo daneben kein Tuch hingehört.
        let am_rand = |i: usize| {
            nachbarn(i)
                .iter()
                .any(|n| n.is_none_or(|n| self.halt[n] == 0.0))
        };
        let mut haengt = vec![false; self.tuch.len()];
        let mut offen: Vec<usize> = (0..self.tuch.len())
            .filter(|i| self.tuch[*i] > 0.0 && am_rand(*i))
            .collect();
        while let Some(i) = offen.pop() {
            if !std::mem::replace(&mut haengt[i], true) {
                let weiter = nachbarn(i).into_iter().flatten();
                offen.extend(weiter.filter(|n| self.tuch[*n] > 0.0 && !haengt[*n]));
            }
        }
        let mut weg = 0.0;
        for (t, haengt) in self.tuch.iter_mut().zip(haengt) {
            if !haengt {
                weg += f64::from(std::mem::take(t)) * self.weite * self.weite;
            }
        }
        weg
    }

    /// Geht jede Zeile (`hoch` jede Spalte) entlang und sieht nach, ob ihr Tuch an
    /// beiden Enden am Rand hält und wie weit von jedem Feld der Riss reicht.
    fn zuege(&self, hoch: bool) -> Vec<Zug> {
        let (linien, lang) = if hoch {
            (self.spalten, self.zeilen)
        } else {
            (self.zeilen, self.spalten)
        };
        let nr = |l: usize, i: usize| {
            if hoch {
                i * self.spalten + l
            } else {
                l * self.spalten + i
            }
        };
        let mut aus = vec![Zug::default(); self.tuch.len()];
        for l in 0..linien {
            let da = |i: usize| self.tuch[nr(l, i)] > 0.0;
            let gehoert = |i: usize| self.halt[nr(l, i)] > 0.0;
            let mut i = 0;
            while i < lang {
                if !da(i) {
                    i += 1;
                    continue;
                }
                let von = i;
                while i < lang && da(i) {
                    i += 1;
                }
                // Der Rand des Tuchs ist mit einem Tau eingefasst und hält. Fehlt
                // daneben Tuch, ist dort ein Loch.
                let loch = [
                    (0..von)
                        .rev()
                        .take_while(|k| gehoert(*k))
                        .take_while(|k| !da(*k))
                        .count(),
                    (i..lang)
                        .take_while(|k| gehoert(*k))
                        .take_while(|k| !da(*k))
                        .count(),
                ];
                let haelt = loch == [0, 0];
                for k in von..i {
                    // Nur das Feld an der Rissspitze trägt mehr.
                    let neben = (if k == von { loch[0] } else { 0 }).max(if k + 1 == i {
                        loch[1]
                    } else {
                        0
                    });
                    #[expect(clippy::cast_precision_loss)]
                    let kerbe = 1.0 + 2.0 * (neben as f64).sqrt();
                    aus[nr(l, k)] = Zug { haelt, kerbe };
                }
            }
        }
        aus
    }
}

/// Was ein Feld von seiner Zeile oder Spalte spürt.
#[derive(Clone, Copy, Debug)]
struct Zug {
    haelt: bool,
    /// Überhöhung am Ende eines Risses, der in dieser Richtung liegt. Näherung nach
    /// Inglis mit einer Rissspitze von einem halben Feld.
    kerbe: f64,
}

impl Default for Zug {
    fn default() -> Self {
        Self {
            haelt: false,
            kerbe: 1.0,
        }
    }
}

/// Liegt der Punkt im Vieleck?
fn innen(umriss: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut drin = false;
    for (i, a) in umriss.iter().enumerate() {
        let b = umriss[(i + 1) % umriss.len()];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
        {
            drin = !drin;
        }
    }
    drin
}
