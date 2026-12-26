//! Die Dünung der Bucht ohne Grafikkarte, für Server, Schwimmkörper und
//! Prüfungen. Es sind dieselben Einzelwellen, die [`crate::Wasser`] zeigt.

use szene::Bucht;

use crate::{
    SAAT,
    seegang::{Seegang, Welle},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Duenung {
    pub wellen: Vec<Welle>,
    /// Wassertiefe in m, über der ihre Wellenzahlen gelten.
    pub tiefe: f32,
    /// Saat der Dünung, auch die der Windwellen in [`crate::wellen`].
    pub saat: u32,
}

impl Duenung {
    /// Rechnet wie [`Seegang::neu`]. Eine Prüfung hält beide gleich.
    #[must_use]
    pub fn neu(bucht: &Bucht) -> Self {
        let [_, tiefe] = Seegang::tiefen(bucht);
        Self {
            wellen: Seegang::mischen(tiefe, SAAT),
            tiefe,
            saat: SAAT,
        }
    }
}
