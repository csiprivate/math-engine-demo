//! Bearbeitung und Verfall von Holz als Schichten über dem Grundmuster.

use bytemuck::{Pod, Zeroable};

use crate::{Stoff, Wert, stoff::Festigkeit, wert::ca};

/// Spuren des letzten Werkzeugs. Die Nummern stehen auch in `zustand.wgsl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Spuren {
    #[default]
    Keine = 0,
    /// Schräge Rillen, jeder Zug etwas anders.
    Grubensaege = 1,
    /// Gerade, gleichmässige Rillen einer Säge mit Wasser- oder Windkraft.
    Gatter = 2,
    Beil = 3,
    Dechsel = 4,
    Hobel = 5,
    /// Gebrochene oder gespaltene Fläche.
    Bruch = 6,
}

/// Entspricht `StoffZustand` in `zustand.wgsl`, alle Mengen 0 bis 1.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Zustand {
    /// Farbe der Ölfarbe, dahinter der Anteil, der noch haftet.
    pub anstrich: [f32; 4],
    spuren: u32,
    /// Braunfäule.
    pub faeule: f32,
    /// Schiffsbohrwurm.
    pub wurm: f32,
    pub teer: f32,
    pub kohle: f32,
    frei: [u32; 3],
}

impl Zustand {
    #[must_use]
    pub const fn mit_spuren(mut self, spuren: Spuren) -> Self {
        self.spuren = spuren as u32;
        self
    }

    /// Ölfarbe, von der noch der Anteil `haftet` auf dem Holz sitzt.
    #[must_use]
    pub const fn mit_anstrich(mut self, [r, g, b]: [f32; 3], haftet: f32) -> Self {
        self.anstrich = [r, g, b, haftet];
        self
    }

    #[must_use]
    pub const fn mit_faeule(mut self, menge: f32) -> Self {
        self.faeule = menge;
        self
    }

    #[must_use]
    pub const fn mit_wurm(mut self, menge: f32) -> Self {
        self.wurm = menge;
        self
    }

    #[must_use]
    pub const fn mit_teer(mut self, menge: f32) -> Self {
        self.teer = menge;
        self
    }

    #[must_use]
    pub const fn mit_kohle(mut self, menge: f32) -> Self {
        self.kohle = menge;
        self
    }

    /// Ohne Schichten, der Shader darf den Aufruf überspringen.
    #[must_use]
    pub fn leer(&self) -> bool {
        self.spuren == 0
            && [
                self.anstrich[3],
                self.faeule,
                self.wurm,
                self.teer,
                self.kohle,
            ] == [0.0; 5]
    }

    /// Anteil von Druckfestigkeit, Biegefestigkeit und Steifigkeit, der bleibt.
    ///
    /// Alle drei Reihen sind geschätzt. Braunfäule baut zuerst die langen
    /// Zellulosefasern ab: Holz bricht spröde, lange bevor es leichter wird,
    /// darum fällt die Biegung am schnellsten. Bohrwurm und Kohle nehmen
    /// tragenden Querschnitt weg, in der Biegung zählt der Rand am meisten.
    #[must_use]
    pub fn rest(&self) -> [f32; 3] {
        let [faeule, wurm, kohle] = [self.faeule, self.wurm, self.kohle].map(|m| m.clamp(0.0, 1.0));
        let faul = [1.6, 3.2, 1.9].map(|k: f32| (-k * faeule).exp());
        let loch = [0.55, 0.70, 0.55].map(|k| 1.0 - k * wurm);
        let brand = [0.75, 0.90, 0.80].map(|k| 1.0 - k * kohle);
        std::array::from_fn(|i| faul[i] * loch[i] * brand[i])
    }
}

impl Stoff {
    /// Festigkeit samt Fäulnis, Bohrwurm und Kohle. Farbe, Teer und
    /// Werkzeugspuren ändern sie nicht.
    #[must_use]
    pub fn festigkeit_im(&self, zustand: &Zustand) -> Option<Festigkeit> {
        let f = self.festigkeit?;
        let [druck, biegung, steif] = zustand.rest();
        Some(Festigkeit {
            druck_mpa: mal(f.druck_mpa, druck),
            biegung_mpa: mal(f.biegung_mpa, biegung),
            e_gpa: mal(f.e_gpa, steif),
            quer: f.quer,
        })
    }
}

/// Ein gerechneter Wert ist auch dann geschätzt, wenn der frische belegt war.
fn mal(w: Wert, k: f32) -> Wert {
    if k == 1.0 {
        return w;
    }
    ca(k * w.start, k * w.von, k * w.bis)
}
