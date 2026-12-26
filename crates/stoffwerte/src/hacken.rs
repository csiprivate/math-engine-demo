//! Arbeit beim Hacken und Spalten von Holz.
//!
//! Eine Messung je Volumen fand sich nicht. Der Anker ist ein Fällversuch an
//! lebenden Eichen von 3,5 bis 5,6 cm: im Mittel rund 21 Schläge mit der Stahlaxt
//! und 168 mit Steinäxten, beide aus den genannten Einsparungen zurückgerechnet.
//! Mit angenommenen 40 J je Schlag und einer beidseitigen Kerbe von 90°, also
//! `d³ / 3`, folgen rund 26 und 210 J/cm³. Auf ein Mehrfaches genau ist das nicht.

use crate::{
    Beleg::Gerechnet,
    StoffId, Wert, Zustand,
    feuchte::FASERSATT,
    stoff,
    wert::{Quelle, ca, mit},
};

/// Frisches Holz von der Dichte der Galba unter einer scharfen Stahlaxt, in J/cm³.
const ANKER: Wert = mit(26.0, 10.0, 60.0, Gerechnet(Quelle::Faellversuch));

/// Schärfe nach dem Keilwinkel der Kante in Grad. Dass Stahläxte bei 30° und
/// Steinäxte bei 70° liegen, ist angenommen, das Verhältnis der beiden stammt aus
/// dem Fällversuch. Ab 120° quetscht die Kante nur noch.
const SCHAERFE: [[f32; 2]; 3] = [[30.0, 1.0], [70.0, 0.125], [120.0, 0.0]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hackarbeit {
    /// Quer zur Faser, je ausgeschlagenem Volumen in J/cm³, mit scharfer Kante.
    pub quer: Wert,
    /// Längs der Faser, je Fläche des Spalts in J/m². Beide Ufer zählen einmal.
    pub laengs: Wert,
}

/// Anteil der Schlagarbeit, der Späne löst, 1 bei einer scharfen Stahlaxt.
/// `winkel` ist der Keilwinkel der Kante in Grad.
#[must_use]
pub fn schaerfe(winkel: f32) -> f32 {
    let [scharf, _, stumpf] = SCHAERFE;
    if winkel <= scharf[0] {
        return scharf[1];
    }
    for p in SCHAERFE.windows(2) {
        let ([a, von], [b, bis]) = (p[0], p[1]);
        if winkel <= b {
            return von + (bis - von) * ((winkel - a) / (b - a));
        }
    }
    stumpf[1]
}

/// `None` für alles, was kein Holz ist. Die Arbeit quer wächst mit der Dichte und
/// mit der Biegefestigkeit, die Feuchte und Verfall übrig lassen. Geschätzt.
#[must_use]
pub fn hackarbeit(id: StoffId, feuchte: f32, zustand: &Zustand) -> Option<Hackarbeit> {
    if !id.holz() {
        return None;
    }
    let s = stoff(id);
    let biegung = |u, z: &Zustand| Some(s.festigkeit_bei(u, z)?.biegung_mpa.start);
    let fest = biegung(feuchte, zustand)? / biegung(FASERSATT, &Zustand::default())?;
    let schwer = s.koerper.dichte.start / stoff(StoffId::Galba).koerper.dichte.start;
    let k = fest * schwer;
    let quer = if k == 1.0 {
        ANKER
    } else {
        ca(k * ANKER.start, k * ANKER.von, k * ANKER.bis)
    };
    Some(Hackarbeit {
        quer,
        // Doppelte Brucharbeit längs aus `docs/recherche/insel/hoelzer.md`, 3.6.
        laengs: ca(200.0, 40.0, 360.0),
    })
}

impl Hackarbeit {
    /// Volumen in m³, das ein Schlag quer zur Faser löst. `energie` in J, `winkel`
    /// ist der Keilwinkel der Kante in Grad.
    #[must_use]
    pub fn kerbe(&self, energie: f32, winkel: f32) -> f32 {
        1e-6 * energie.max(0.0) * schaerfe(winkel) / self.quer.start
    }
}
