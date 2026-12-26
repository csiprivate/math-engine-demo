//! Haltbare Namen für Steine, je Kachel aus der Saat und ohne Grafikkarte.
//!
//! Der Name eines Steins ist derselbe, gleich wann seine Kachel geladen wird und was
//! ringsum liegt, siehe [`kern::kennung::Name`].

use crate::{Felsplatz, Gelaende, geroell};
use glam::{DVec2, IVec2, Vec3Swizzles};
use kern::kennung::{BezugId, Name, Quelle, namen_aus_orten};

/// Namen aller Steine einer Kachel aus [`geroell::Streuung::kachel`], in derselben Folge.
/// `steine` muss die ganze Kachel sein.
#[must_use]
pub fn geroell(blatt: BezugId, steine: &[geroell::Geroellstein]) -> Vec<Name> {
    let dinge: Vec<_> = (steine.iter())
        .map(|s| (s.heim.to_array(), s.nummer.into()))
        .collect();
    namen_aus_orten(blatt, Quelle::GEROELL, geroell::KACHEL, 0, &dinge)
}

impl geroell::Streuung {
    /// Alle Steine der Kachel, je mit der Nummer aus ihrem Namen.
    #[must_use]
    pub fn benannt(&self, kachel: IVec2) -> Vec<(u64, geroell::Geroellstein)> {
        let steine = self.kachel(kachel);
        let nummer = |name| match name {
            Name::Erzeugt { nummer, .. } => nummer,
            Name::Entstanden(id) => id.0,
        };
        // Die Nummer hängt nicht am Blatt.
        let namen = geroell(BezugId(0), &steine).into_iter().map(nummer);
        namen.zip(steine).collect()
    }
}

/// Felsen heissen nach ihrem Feld in der Kachel zu [`crate::FELSKACHEL`]. In jedem Feld
/// liegt höchstens einer.
#[must_use]
pub fn felsen(blatt: BezugId, kachel: IVec2, f: &Felsplatz) -> Name {
    Name::Erzeugt {
        blatt,
        quelle: Quelle::FELSEN,
        kachel: kachel.to_array(),
        // Die untersten 8 Bit von `Felsplatz::id` sind das Feld.
        nummer: f.id & 0xff,
    }
}

/// Name und Ort aller Steine, die im Quadrat zu [`crate::FELSKACHEL`] liegen: erst die
/// Felsen, dann das Geröll. Zum Vergleich zweier Rechner. Was die Kachel an Geröll nicht
/// zeigt, etwa weil dort die alte Bucht liegt, weiss nur das Spiel.
#[must_use]
pub fn in_felskachel(
    form: &dyn Gelaende,
    streuung: &geroell::Streuung,
    kachel: IVec2,
) -> Vec<(Name, DVec2)> {
    #[expect(clippy::cast_possible_truncation)]
    const JE: i32 = (crate::FELSKACHEL / geroell::KACHEL) as i32;
    let blatt = form.blatt();
    let steine = form.felsen(kachel);
    let mut alle: Vec<_> = (steine.iter())
        .map(|f| (felsen(blatt, kachel, f), f.ort.xz()))
        .collect();
    for i in 0..JE * JE {
        let steine = streuung.kachel(kachel * JE + IVec2::new(i % JE, i / JE));
        alle.extend(
            geroell(blatt, &steine)
                .into_iter()
                .zip(steine)
                .map(|(n, s)| (n, s.ort)),
        );
    }
    alle
}
