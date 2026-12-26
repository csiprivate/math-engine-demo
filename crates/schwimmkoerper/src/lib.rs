//! Schwimmende und getragene Körper als CPU-Referenz.
//!
//! [`koerper`] bewegt eine beliebige geschlossene Form auf einem
//! [`wasserfeld`], [`bord`] hält Menschen und lose Dinge auf einem bewegten
//! Träger, auch wenn dieser nicht schwimmt. [`traeger`] zeigt ihn einer Szene
//! als Hindernis, [`leine`] verbindet ihn mit anderen Dingen, [`trocken`] hält
//! das Meer aus seinem Innern. Das Paket braucht weder Fenster noch
//! Grafikkarte.

pub mod auftrieb;
pub mod bord;
pub mod deckwasser;
pub mod flutraum;
pub mod koerper;
pub mod leine;
pub mod querschnitt;
pub mod schwingen;
pub mod traeger;
pub mod trocken;
pub mod wasserfeld;
