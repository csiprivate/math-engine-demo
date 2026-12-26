//! Holz nach Feuchte: frisch, lufttrocken, dürr.
//!
//! Der Katalog nennt Holz bei [`LUFTTROCKEN`]. Bis [`FASERSATT`] werden die
//! Fasern mit Wasser weicher, darüber füllt es nur noch Hohlräume und wiegt.
//! Dazwischen und bis [`DUERR`] hinunter läuft jeder Wert gerade. Hier stehen
//! nur Grundrechenarten, gleiche Eingaben geben darum überall gleiche Bits.
//!
//! Feuchte ist immer Wasser je trockener Masse.

use crate::{
    Beleg, Modul, Stoff, StoffId, Wert, Zustand, stoff,
    stoff::Festigkeit,
    wert::{Quelle, ca, mit},
};

/// Wie in einem luftigen Schuppen. Darauf beziehen sich die Werte im Katalog.
pub const LUFTTROCKEN: f32 = 0.12;
/// Ab hier wird Holz nicht mehr schwächer. Gemessen sind je nach Art 26 bis 29 %,
/// die Festigkeit bleibt schon etwas früher stehen. Geschätzt.
pub const FASERSATT: f32 = 0.25;
/// Trockener wird Holz im Freien nicht, darunter gilt derselbe Wert. Geschätzt.
pub const DUERR: f32 = 0.035;

/// So weit geht die Verformung über Spannung durch Steifigkeit hinaus, bis Holz
/// bricht: frisch, lufttrocken, dürr.
///
/// Frisch gerechnet aus der Arbeit bis zur Höchstlast bei Record, Tabelle IX: rund
/// 2,2-fach bei Sumpfkiefer und 4,8-fach bei Hickory. Die Form der Biegekurve ist
/// dabei angenommen. Trocken und dürr geschätzt.
const ZIEHT_NACH: [f32; 3] = [3.0, 1.3, 1.05];

/// Bis zu diesem Anteil der Höchstlast federt frisches Holz ganz zurück, darüber
/// bleibt es krumm. Für trockenes Holz fehlt eine Angabe.
pub const ELASTISCH: Wert = mit(0.55, 0.48, 0.70, Beleg::Gerechnet(Quelle::Frischholz));

/// Zug quer zur Faser im Verhältnis zur Biegefestigkeit längs, lufttrocken, und
/// was frisch davon bleibt. Gemessen an [`StoffId::Galba`]: 4,59 und 4,02 MPa.
const QUERZUG: [f32; 2] = [0.0525, 0.875];

impl StoffId {
    /// Ob der Stoff Holz ist, dessen Festigkeit mit der Feuchte wechselt.
    #[must_use]
    pub const fn holz(self) -> bool {
        stoff(self).module.hat(Modul::SpaltetLaengs)
    }
}

/// Feuchte im lebenden Baum, `None` ohne Angabe.
#[must_use]
pub fn saftfrisch(id: StoffId) -> Option<Wert> {
    Some(match id {
        StoffId::Galba => mit(0.70, 0.60, 0.75, Beleg::Belegt(Quelle::Galbaholz)),
        // Leichtes Holz fasst mehr Wasser.
        StoffId::Weissgummi => ca(1.35, 1.0, 1.7),
        StoffId::Drachenblut => ca(0.70, 0.5, 1.0),
        StoffId::Tropenholz => ca(0.70, 0.4, 1.2),
        // Aussen dicht und trockener, das weiche Innere hält ein Mehrfaches an Wasser.
        StoffId::Palmholz => ca(1.2, 0.6, 2.0),
        // Das Mark ist voll Wasser.
        StoffId::Farnholz => ca(2.0, 1.2, 3.5),
        _ => return None,
    })
}

/// Was von Druckfestigkeit, Biegefestigkeit und Steifigkeit frisch noch da ist,
/// und ob das an dieser Art gemessen wurde.
fn frisch(id: StoffId) -> ([f32; 3], bool) {
    match id {
        StoffId::Galba => ([30.4 / 44.8, 62.4 / 87.4, 9.28 / 10.5], true),
        StoffId::Weissgummi => ([10.4 / 21.2, 22.8 / 33.1, 3.86 / 5.10], true),
        // Mittlere Werte, geschätzt. Sie treffen auch die Versuche an Kiefer, Fichte
        // und Kastanie, die bis 3,5 % Feuchte reichen: Record 1914, Tabelle XV,
        // https://gutenberg.org/cache/epub/12299/pg12299-images.html
        _ => ([1.0 / 2.0, 1.0 / 1.5, 1.0 / 1.2], false),
    }
}

/// Vielfaches des lufttrockenen Werts, wenn frisch `rest` davon bleibt.
fn anteil(rest: f32, feuchte: f32) -> f32 {
    let u = feuchte.clamp(DUERR, FASERSATT);
    1.0 + (rest - 1.0) * ((u - LUFTTROCKEN) / (FASERSATT - LUFTTROCKEN))
}

fn mal(w: Wert, k: f32, gemessen: bool) -> Wert {
    if k == 1.0 {
        return w;
    }
    let quelle = w.beleg.quelle().filter(|_| gemessen);
    let beleg = quelle.map_or(Beleg::Geschaetzt, Beleg::Gerechnet);
    mit(k * w.start, k * w.von, k * w.bis, beleg)
}

impl Stoff {
    /// Festigkeit bei dieser Feuchte, samt Fäulnis, Bohrwurm und Kohle. Stoffe, die
    /// kein Holz sind, ändern sich mit der Feuchte nicht.
    #[must_use]
    pub fn festigkeit_bei(&self, feuchte: f32, zustand: &Zustand) -> Option<Festigkeit> {
        let f = self.festigkeit_im(zustand)?;
        if !self.id.holz() {
            return Some(f);
        }
        let (rest, gemessen) = frisch(self.id);
        let [druck, biegung, steif] = rest.map(|r| anteil(r, feuchte));
        Some(Festigkeit {
            druck_mpa: mal(f.druck_mpa, druck, gemessen),
            biegung_mpa: mal(f.biegung_mpa, biegung, gemessen),
            e_gpa: mal(f.e_gpa, steif, gemessen),
            quer: f.quer,
        })
    }

    /// Spannung in MPa, bei der gesundes Holz quer zur Faser auseinanderreisst.
    /// `None` für alles andere.
    #[must_use]
    pub fn querzug_bei(&self, feuchte: f32) -> Option<Wert> {
        let f = self.festigkeit.filter(|_| self.id.holz())?;
        let [quer, rest] = QUERZUG;
        let gemessen = self.id == StoffId::Galba;
        Some(mal(f.biegung_mpa, quer * anteil(rest, feuchte), gemessen))
    }

    /// Dehnung am Rand, bei der Holz in der Biegung bricht, 0,01 ist ein Prozent.
    /// Frisch gerechnet, sonst geschätzt. `None` für alles andere.
    ///
    /// Ein Stab vom Halbmesser `r` bricht beim Krümmungshalbmesser `r / dehnung`.
    #[must_use]
    pub fn bruchdehnung_bei(&self, feuchte: f32, zustand: &Zustand) -> Option<Wert> {
        let f = self
            .festigkeit_bei(feuchte, zustand)
            .filter(|_| self.id.holz())?;
        let [nass, luft, duerr] = ZIEHT_NACH;
        let u = feuchte.clamp(DUERR, FASERSATT);
        let (mehr, beleg) = if u >= FASERSATT {
            (nass, Beleg::Gerechnet(Quelle::Holzmechanik))
        } else if u >= LUFTTROCKEN {
            let t = (u - LUFTTROCKEN) / (FASERSATT - LUFTTROCKEN);
            (luft + (nass - luft) * t, Beleg::Geschaetzt)
        } else {
            let t = (u - DUERR) / (LUFTTROCKEN - DUERR);
            (duerr + (luft - duerr) * t, Beleg::Geschaetzt)
        };
        // Faules Holz bricht spröde.
        let mehr = 1.0 + (mehr - 1.0) * (1.0 - zustand.faeule.clamp(0.0, 1.0));
        // MPa durch GPa sind Tausendstel.
        let dehnung = 1e-3 * f.biegung_mpa.start / f.e_gpa.start * mehr;
        Some(mit(dehnung, 0.6 * dehnung, 1.7 * dehnung, beleg))
    }

    /// Dichte in kg/m³ von Holz bei dieser Feuchte, höchstens bis die Hohlräume
    /// voll sind. Das Volumen bleibt fest (Stoffplan, Entscheidung 45). `None` für
    /// alles andere.
    #[must_use]
    pub fn dichte_bei_feuchte(&self, feuchte: f32) -> Option<f32> {
        let k = &self.koerper;
        let mal = (1.0 + feuchte.max(0.0)) / (1.0 + LUFTTROCKEN);
        self.id
            .holz()
            .then(|| k.dichte.start * mal.min(1.0 + k.wasser))
    }
}
