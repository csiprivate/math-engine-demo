//! Führt die kurzen Wellen dem Seewind nach, ohne Sprung und auf jedem Rechner gleich.
//!
//! Alle [`STUFE`] Schritte wird der Seewind abgelesen. Ein Nebenfaden rechnet das
//! Spektrum dazu und hat dafür eine ganze Stufe Zeit. In der Stufe danach blendet das
//! Bild vom alten zum neuen über, gezählt in Schritten. Wie schnell der Faden war,
//! sieht man der Fläche deshalb nie an.

use std::thread::JoinHandle;

use kern::{
    aufgaben::{Arena, im_spiel},
    zeit::{SCHRITTE_PRO_SEKUNDE, Schritt},
};

use crate::{
    lange::{Lange, Meer},
    seewind::Seewind,
    wellen::{Eintrag, rauheit, spektren},
};

/// Schritte zwischen zwei abgelesenen Seewinden.
pub const STUFE: u64 = 2 * SCHRITTE_PRO_SEKUNDE;

/// Alles, was die kurzen Wellen vom Verlauf des Winds wissen. Zusammen mit der
/// Schrittnummer bestimmt es die Fläche. Es gehört zum Spielstand und zum Beitritt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seestand {
    /// Seewind im laufenden Schritt.
    pub see: Seewind,
    /// Zwischen diesen beiden abgelesenen blendet die Fläche.
    pub alt: Seewind,
    pub neu: Seewind,
    /// Zuletzt abgelesen, gilt ab der nächsten Stufe als `neu`.
    pub kommt: Seewind,
}

impl Default for Seestand {
    fn default() -> Self {
        let see = Seewind::default();
        Self {
            see,
            alt: see,
            neu: see,
            kommt: see,
        }
    }
}

impl Seestand {
    /// Rückt einen Schritt weiter. Wahr, wenn damit eine Stufe beginnt.
    pub fn schritt(&mut self, nr: Schritt, luft: [f64; 2]) -> bool {
        self.see.folgen(luft);
        let beginnt = nr.0.is_multiple_of(STUFE);
        if beginnt {
            (self.alt, self.neu, self.kommt) = (self.neu, self.kommt, self.see);
        }
        beginnt
    }

    /// Anteil des neuen Spektrums an der Fläche in diesem Schritt, 0 bis 1.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn anteil(&self, nr: Schritt) -> f32 {
        if self.alt == self.neu {
            0.0
        } else {
            (nr.0 % STUFE) as f32 / STUFE as f32
        }
    }
}

pub struct Windfolge {
    /// Mittlerer Wind in der Luft `[x, z]` in m/s.
    pub luft: [f64; 2],
    stand: Seestand,
    anteil: f32,
    /// Rechnet das Spektrum zu `stand.kommt`, wenn es vom neuen abweicht.
    faden: Option<JoinHandle<Vec<Eintrag>>>,
    /// Der Stand ist gesprungen, die Spektren auf der Karte passen nicht mehr dazu.
    gesprungen: bool,
    saat: u32,
    pub lange: Lange,
}

/// Was am Beginn einer Stufe mit den Spektren auf der Karte geschieht.
pub enum Wechsel {
    Nichts,
    /// Das neue wird zum alten.
    Tauschen,
    /// Ebenso, und dieses folgt als nächstes.
    Nachladen(Vec<Eintrag>),
}

impl Windfolge {
    #[must_use]
    pub fn neu(saat: u32, meer: Meer) -> Self {
        let stand = Seestand::default();
        Self {
            luft: stand.see.mittel,
            stand,
            anteil: 0.0,
            faden: None,
            gesprungen: false,
            saat,
            lange: Lange::neu(saat, meer),
        }
    }

    #[must_use]
    pub fn stand(&self) -> Seestand {
        self.stand
    }

    /// Setzt einen gespeicherten Stand ein, der nach Schritt `nr` galt.
    pub fn setzen(&mut self, nr: Schritt, stand: Seestand) {
        self.stand = stand;
        self.anteil = stand.anteil(nr);
        self.faden = None;
        self.gesprungen = true;
    }

    /// Rückt nur den Stand weiter, etwa beim Aufholen vieler Schritte am Stück.
    pub fn nachzaehlen(&mut self, nr: Schritt) {
        let vorher = self.stand;
        self.stand.schritt(nr, self.luft);
        let stufe = |s: &Seestand| [s.alt, s.neu, s.kommt];
        if stufe(&vorher) != stufe(&self.stand) {
            self.setzen(nr, self.stand);
        }
        self.anteil = self.stand.anteil(nr);
    }

    /// Altes und neues Spektrum, falls der Stand gesprungen ist.
    pub fn nachladen(&mut self) -> Option<[Vec<Eintrag>; 2]> {
        if !std::mem::take(&mut self.gesprungen) {
            return None;
        }
        self.vorausrechnen();
        let mut see = vec![self.stand.alt, self.stand.neu];
        see.dedup();
        let mut fertig = im_spiel(Arena::Bild).sammeln(see.len(), 1, |k| {
            spektren(self.saat, &see[k.start], &self.lange)
        });
        let neu = fertig.pop()?;
        Some([fertig.pop().unwrap_or_else(|| neu.clone()), neu])
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 6: Spektren rechnen über `kern::aufgaben`"
    )]
    fn vorausrechnen(&mut self) {
        let (saat, see) = (self.saat, self.stand.kommt);
        let lange = self.lange.clone();
        self.faden = (see != self.stand.neu)
            .then(|| std::thread::spawn(move || spektren(saat, &see, &lange)));
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 6: Spektren rechnen über `kern::aufgaben`"
    )]
    pub fn schritt(&mut self, nr: Schritt) -> Wechsel {
        let vorher = self.stand;
        let mut wechsel = Wechsel::Nichts;
        if self.stand.schritt(nr, self.luft) {
            let saat = self.saat;
            if vorher.kommt != vorher.neu {
                // Warten kommt nur vor, wenn der Rechner zwei Sekunden lang stockt.
                let fertig = self.faden.take().and_then(|f| f.join().ok());
                wechsel = Wechsel::Nachladen(
                    fertig.unwrap_or_else(|| spektren(saat, &vorher.kommt, &self.lange)),
                );
            } else if vorher.alt != vorher.neu {
                wechsel = Wechsel::Tauschen;
            }
            self.vorausrechnen();
        }
        self.anteil = self.stand.anteil(nr);
        wechsel
    }

    /// Anteil des neuen Spektrums im Bild, 0 bis 1.
    #[must_use]
    pub fn anteil(&self) -> f32 {
        self.anteil
    }

    /// Kennzeichnende Höhe der langen Wellen in m, dann Stärke des Seewinds in m/s und
    /// wohin er weht.
    #[must_use]
    pub fn see_im_bild(&self) -> glam::Vec4 {
        let t = f64::from(self.anteil);
        let hoehe = |s: &Seewind| self.lange.meer.hoehe_und_periode(s)[0];
        let (a, b) = (&self.stand.alt, &self.stand.neu);
        let wind = [0, 1].map(|i| a.mittel[i] + (b.mittel[i] - a.mittel[i]) * t);
        let stark = wind[0].hypot(wind[1]).max(1e-6);
        glam::DVec4::new(
            hoehe(a) + (hoehe(b) - hoehe(a)) * t,
            stark,
            wind[0] / stark,
            wind[1] / stark,
        )
        .as_vec4()
    }

    /// Höhe in m und Periode in s der langen Wellen, das Grössere aus altem und neuem
    /// Stand, solange der eine in den anderen übergeht.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn wellen_hoechstens(&self) -> [f32; 2] {
        let [a, b] = [&self.stand.alt, &self.stand.neu]
            .map(|s| self.lange.meer.hoehe_und_periode(s).map(|w| w as f32));
        [a[0].max(b[0]), a[1].max(b[1])]
    }

    /// Wasserstand im Sturm fürs Bild.
    #[must_use]
    pub fn stau_im_bild(&self) -> crate::lange::Stau {
        self.lange.stau_mit(&self.stand, self.anteil)
    }

    /// Rauheit der kleinsten Wellen gegenüber der Vorgabe des Winds.
    #[must_use]
    pub fn rauheit(&self) -> f32 {
        let [a, b] = [&self.stand.alt, &self.stand.neu].map(rauheit);
        a + (b - a) * self.anteil
    }
}
