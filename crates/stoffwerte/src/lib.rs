//! Stoffkatalog der Engine, die gemeinsame Quelle aller Stoffwerte.
//!
//! [`stoff()`] liefert zu einer [`StoffId`] Aussehen, Dichte, Festigkeit,
//! Wasseraufnahme, Klang und Verhalten im Feuer. Jeder Wert nennt seine
//! Sicherheit, belegte Werte auch ihre Quelle. Gemessen hat dieses Projekt
//! davon nichts.
//!
//! Ein Stoff gehört zu einer [`Gruppe`], hängt sich Verhalten als [`Modul`] an und
//! übernimmt, was er nicht selbst nennt. Fertig aufgelöst liegt er in einer Tabelle.
//!
//! Das Paket braucht weder Grafikkarte noch andere Pakete der Engine, darum kann
//! jedes es benutzen. Die Muster dazu rechnet `stoffe`, das alles hier weiterreicht.

pub mod daten;
mod eintrag;
pub mod feuchte;
pub mod fluessig;
pub mod hacken;
pub mod haerte;
pub mod katalog;
pub mod kontakt;
pub mod module;
pub mod naesse;
pub mod spanne;
pub mod stoff;
pub mod wert;
pub mod zuordnung;
pub mod zustand;

pub use daten::{Stoffdaten, tabelle};
pub use fluessig::{Fluessigkeit, meerwasser};
pub use haerte::mohs;
pub use katalog::{Gruppe, StoffId, alle, stoff};
pub use kontakt::{Griffart, Kontakt, Paar, kontakt};
pub use module::{Modul, Module};
pub use naesse::Naesse;
pub use stoff::{Feuer, Klangart, Muster, Stoff};
pub use wert::{Beleg, Farbe, Quelle, Wert};
pub use zustand::{Spuren, Zustand};
