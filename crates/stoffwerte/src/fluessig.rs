//! Flüssigkeiten. Sie haben keine feste Form, kein Muster und keine Festigkeit, darum
//! stehen sie neben dem Katalog der festen und losen Stoffe.
//!
//! Luft steht hier nicht: Ihre Dichte gehört zur Welt und kommt aus `Umgebung::luft`.

use crate::wert::{Wert, ca};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluessigkeit {
    pub name: &'static str,
    /// In kg/m³.
    pub dichte: Wert,
}

/// Mit rund 35 g Salz je kg. Warmes Wasser an der Oberfläche liegt eher tiefer im Bereich.
static MEERWASSER: Fluessigkeit = Fluessigkeit {
    name: "Meerwasser",
    dichte: ca(1025.0, 1020.0, 1030.0),
};

#[must_use]
pub fn meerwasser() -> &'static Fluessigkeit {
    &MEERWASSER
}
