//! Gelände aus einem Rezept: Form, Boden, Klima und Ufer ohne Grafikkarte.
//!
//! [`erzeugen`] rechnet aus einem [`Rezept`] und einer [`Klimaquelle`] eine
//! [`Karte`]. Bild, Spieler, Physik, Schiff, Ton und Server fragen alle das
//! Trait [`Gelaende`], niemand baut eine eigene Höhenformel.
//!
//! Orte sind Meter auf einem ebenen Kartenblatt, `DVec2` heisst `(x, z)`. Der
//! Wind weht nach `+z`. Auf der Insel ist `-z` Osten, `+x` Süden, `+z` Westen
//! und `-x` Norden.
//!
//! # Ablauf
//!
//! 1. Umriss aus Stützpunkten, daraus Uferlinie, Abstand und Strecke.
//! 2. Rohform aus Kuppen, Talböden und Hochflächen mit mildem Abtrag, oder aus Gipfeln und Graten, Regen aus dem Wind über dieser Form.
//! 3. Heben und Abtragen in drei Rasterweiten, der Abfluss verteilt sich auf
//!    alle tieferen Nachbarn. Rippen aus zähem Gestein halten die Grate, auf
//!    ihnen kommt man zum Gipfel. Felsdome stehen darüber.
//! 4. Täler füllen sich mit Schwemmland, an der Mündung liegen Fächer.
//! 5. Das Meer schneidet Klippen und Felsküsten an, legt Strände davor.
//! 6. Bäche, Lagunen, Bodenarten und Standortfelder aus der fertigen Form.
//!
//! Gleiches Rezept und gleiche Klimaquelle ergeben auf demselben Rechner Bit
//! für Bit dieselbe Karte, unabhängig von der Zahl der Fäden.

mod abfluss;
pub mod bach;
pub mod bachstueck;
pub mod boden;
mod erzeugen;
pub mod feinform;
pub mod felsen;
pub mod geroell;
pub mod gitter;
mod huegel;
mod karte;
pub mod klima;
pub mod kronen;
mod kueste;
mod muendung;
pub mod namen;
pub mod rezept;
pub mod verschoben;
mod versickern;
pub mod waldboden;
pub mod waldgrund;
pub mod waldsteine;
pub mod wellen;
pub mod wildwechsel;
pub mod wind;
pub mod zufall;
pub mod zulauf;

pub use bach::{Bach, Bachpunkt, Teich};
pub use boden::{Boden, Bodenart, BodenartId, StoffNummer, Trittklang};
pub use erzeugen::{Zeiten, erzeugen, erzeugen_mit_zeiten};
pub use felsen::{Ader, FELSKACHEL, Felsplatz};
pub use karte::{Karte, holen_oder_erzeugen};
pub use klima::{Klima, Klimaquelle, Passat};
pub use rezept::Rezept;
pub use wellen::{Ankunftskarte, Wellengruppe};
pub use wind::{Windform, Windkarte, Windwirkung};

use gitter::Gitter;
use glam::{DVec2, IVec2, Vec2, Vec3};
use kern::{kennung::BezugId, pruefsumme::Pruefsumme};
use std::sync::{Arc, LazyLock};

/// Eine Landschaft auf einem ebenen Kartenblatt. Ein Planet hat viele Blätter.
///
/// Ausserhalb des Blatts gelten die Werte an seinem Rand weiter.
pub trait Gelaende: Send + Sync {
    /// Schlüssel für Zwischenspeicher und Vergleich zwischen Rechnern.
    fn kennung(&self) -> Pruefsumme;
    /// Womit die Namen aller Dinge beginnen, die auf diesem Blatt entstehen. Eine Welt mit
    /// mehreren Blättern gibt jedem eine eigene Zahl, und die ändert sich nie. 0 ist das
    /// äusserste Bezugssystem und kein Blatt.
    fn blatt(&self) -> BezugId {
        BezugId(1)
    }
    /// Oberfläche zu Beginn, in m über dem Ruhewasser.
    fn hoehe(&self, p: DVec2) -> f64;
    /// Fester Grund unter dem lockeren Boden.
    fn fest(&self, p: DVec2) -> f64;
    fn boden(&self, p: DVec2) -> Boden;
    /// Anteil blanker Fels am Boden, 0 bis 1. Er gilt auch dort, wo Loses darauf liegt.
    fn felsanteil(&self, _p: DVec2) -> f32 {
        0.0
    }
    /// Oberfläche und fester Grund. Anders als bei [`Self::fest`] liegt auf Fels nur Loses,
    /// wo es liegen bleibt.
    fn schichten(&self, p: DVec2) -> [f64; 2] {
        [self.hoehe(p), self.fest(p)]
    }
    fn standort(&self, p: DVec2) -> Standort;
    fn ufer(&self, p: DVec2) -> Ufer;
    /// Anteile von Fels und Klippe an der nächsten Küste, der Rest ist Strand.
    fn kuestenart(&self, _p: DVec2) -> [f32; 2] {
        [0.0; 2]
    }
    /// Wasserspiegel von Meer, Teich oder Bach. `None` heisst trocken.
    fn spiegel(&self, p: DVec2) -> Option<f64>;
    /// Tiefe von Bach oder Teich in m. Am Ufer daneben läuft sie unter 0 weiter und nennt,
    /// wie hoch der Boden über dem Wasser liegt. `None` heisst weitab von Süsswasser.
    fn suesswasser(&self, _p: DVec2) -> Option<f32> {
        None
    }
    /// Kreise, ausserhalb derer [`Self::suesswasser`] überall trocken ist: Mitte und
    /// Halbmesser in m.
    fn gewaesser(&self) -> Vec<(Vec2, f32)> {
        Vec::new()
    }
    /// Strömung der Bäche, je Bach von oben nach unten.
    fn bachstrom(&self) -> Vec<Vec<bachstueck::Stromstelle>> {
        Vec::new()
    }
    /// Einzelne Steine, deren Mitte in dieser Kachel zu [`FELSKACHEL`] liegt.
    fn felsen(&self, kachel: IVec2) -> Arc<[Felsplatz]>;
    fn umwelt(&self) -> &Umwelt;
    /// Adern, an denen Steine zum Feuerschlagen offen liegen.
    fn adern(&self) -> &[Ader] {
        &[]
    }

    /// Wie viel loses Geröll hier liegt, je Art. Einzelne Steine streut
    /// [`geroell::Streuung`] danach.
    fn geroell(&self, p: DVec2) -> geroell::Geroellboden {
        geroell::vom_boden(self.boden(p), self.ufer(p), self.kuestenart(p))
    }

    /// Ob ein Bach oder ein Delta hier Schotter oder Blöcke hinlegen könnte. Bei `false`
    /// nennt [`Self::geroell`] von beidem nichts, und niemand muss es fragen.
    fn am_lauf(&self, _p: DVec2) -> bool {
        true
    }

    /// Ob sich im gerechneten Gebiet Erde als Erde graben lässt. Wo Wiese wächst, zeigt
    /// das Gebiet sie noch nicht, dort bleibt vorerst alles Sand.
    fn erde_im_gebiet(&self) -> bool {
        false
    }

    /// Höhen als Raster für alle, die weit schauen, etwa Bergschatten und
    /// Fernbild. Wer nur einzelne Punkte kennt, hat keines.
    fn hoehenraster(&self) -> Option<&Gitter<f32>> {
        None
    }

    /// So viel tiefer als ringsum liegt der Ort, in m: über 0 in einer Mulde, unter 0 auf
    /// einer Kuppe, 0 am gleichmässigen Hang. Verglichen wird mit dem Boden im Abstand
    /// `weite` in m, etwa 1,5 für Tritte und Wurzelteller, 5 für Bodenwellen.
    ///
    /// Wie viel davon eine Mulde ist, hängt vom Gelände ab. Auf rauem Fels sind Zentimeter
    /// nichts, im ebenen Wald sammelt sich dort schon Laub.
    fn mulde(&self, p: DVec2, weite: f64) -> f32 {
        let ringsum: f64 = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y]
            .map(|r| self.hoehe(p + r * weite))
            .iter()
            .sum();
        (0.25 * ringsum - self.hoehe(p)) as f32
    }

    /// Fläche oberhalb in m², deren Regen je m Breite hier vorbeiläuft, aus dem groben
    /// Blatt. 0, wo das Gelände keinen Abfluss kennt. Fein rechnet [`zulauf::Zulauf`].
    fn zulauf(&self, _p: DVec2) -> f32 {
        0.0
    }

    /// Bisheriger Name von [`Self::hoehe`].
    fn sandhoehe(&self, p: Vec2) -> f32 {
        self.hoehe(p.as_dvec2()) as f32
    }
    /// Bisheriger Name von [`Self::fest`].
    fn grundhoehe(&self, p: Vec2) -> f32 {
        self.fest(p.as_dvec2()) as f32
    }
}

/// Fassungen der fremden Pakete und von Rust, siehe [`kern::pruefsumme::rechenwerk`].
/// Gehört in den Schlüssel von allem, was Zahlen aufhebt.
#[must_use]
pub fn rechenwerk() -> &'static [u8] {
    static ALLE: LazyLock<Vec<u8>> = LazyLock::new(|| {
        kern::pruefsumme::rechenwerk(
            include_str!("../../../Cargo.lock"),
            include_str!("../../../rust-toolchain.toml"),
        )
    });
    &ALLE
}

/// Quelltext aller Regeln dieses Pakets samt [`rechenwerk`]. Wer Gerechnetes aufhebt, nimmt ihn in den
/// Schlüssel: Ändert sich eine Regel, gilt nichts Altes mehr.
#[must_use]
pub fn quelltext() -> Vec<u8> {
    let teile: &[&[u8]] = &[
        rechenwerk(),
        include_bytes!("lib.rs"),
        include_bytes!("karte/ablage.rs"),
        include_bytes!("abfluss.rs"),
        include_bytes!("bach.rs"),
        include_bytes!("bachstueck.rs"),
        include_bytes!("boden.rs"),
        include_bytes!("erzeugen.rs"),
        include_bytes!("feinform.rs"),
        include_bytes!("felsen.rs"),
        include_bytes!("geroell.rs"),
        include_bytes!("geroell/anliegen.rs"),
        include_bytes!("gitter.rs"),
        include_bytes!("huegel.rs"),
        include_bytes!("karte.rs"),
        include_bytes!("klima.rs"),
        include_bytes!("kronen.rs"),
        include_bytes!("kueste.rs"),
        include_bytes!("muendung.rs"),
        include_bytes!("rezept.rs"),
        include_bytes!("versickern.rs"),
        include_bytes!("waldgrund.rs"),
        include_bytes!("waldsteine.rs"),
        include_bytes!("wellen.rs"),
        include_bytes!("wildwechsel.rs"),
        include_bytes!("wind.rs"),
        include_bytes!("zufall.rs"),
        include_bytes!("zulauf.rs"),
    ];
    teile.concat()
}

/// Was für den ganzen Körper gilt, auf dem das Gelände liegt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Umwelt {
    /// Fallbeschleunigung in m/s².
    pub schwere: f64,
    /// Luftdichte auf Meereshöhe in kg/m³.
    pub luftdichte: f64,
    /// Höhe des Ruhewassers in m.
    pub meereshoehe: f64,
    /// Halber Unterschied zwischen Hoch- und Niedrigwasser in m.
    pub tide: f32,
    /// Woraus der helle Sand der Strände besteht.
    pub sand: Sandart,
}

/// Heller Strandsand einer Welt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sandart {
    /// Anteil des Lichts, den er trocken zurückwirft, je Farbe.
    pub ton: Vec3,
    /// Anteil Kalk aus Korallen und Schalen, der Rest ist Quarz, Feldspat und
    /// dunkles Schwermineral.
    pub kalk: f32,
}

impl Sandart {
    /// Gelblicher Quarzsand.
    pub const QUARZ: Self = Self {
        ton: Vec3::new(0.505, 0.395, 0.262),
        kalk: 0.0,
    };
    /// Zerriebene Korallen und Schalen, hell mit einem Hauch Rosa. Reiner Korallensand am
    /// Meeresgrund wirft bei 450, 550 und 650 nm 0,34, 0,46 und 0,56 zurück (Maritorena,
    /// Morel und Gentili 1994). Trocken ist er heller, um wie viel, ist geschätzt.
    pub const KORALLE: Self = Self {
        ton: Vec3::new(0.62, 0.56, 0.475),
        kalk: 1.0,
    };
}

/// Lage zum Ufer der Hauptinsel. Einzelne Felsen im Meer zählen nicht dazu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ufer {
    /// Weg entlang der Uferlinie in m, das Land liegt rechts. Er läuft von 0
    /// bis zum Umfang, an der Naht springt er zurück.
    pub strecke: f32,
    /// Abstand zum Ufer in m, positiv im Land, negativ im Meer. Vor einem
    /// geraden Ufer nach `-z` ist das genau `z`.
    pub abstand: f32,
    /// Richtung zum offenen Wasser, Länge 1.
    pub see: Vec2,
    /// Stärke des Seegangs vor diesem Uferstück, 0 geschützt bis 1 offen.
    pub kraft: f32,
}

/// Bedingungen für Pflanzen, Boden und Klang an einem Ort.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Standort {
    /// Jahresregen geteilt durch 1500 mm, mit Zuschlag in Mulden.
    pub feuchte: f32,
    /// Monate im Jahr mit weniger Regen als Verdunstung.
    pub trockenzeit: f32,
    /// Salzfracht, 0 bis 1.
    pub salz: f32,
    /// Durchwurzelbare Tiefe in m.
    pub tiefe: f32,
    /// Abstand zum Grundwasser in m.
    pub grundwasser: f32,
    /// Anteil der Zeit unter Wasser, 0 bis 1.
    pub flut: f32,
    /// Sonne auf der Fläche im Verhältnis zu ebenem Boden.
    pub sonne: f32,
    /// Hangneigung in Grad.
    pub neigung: f32,
    /// Frische Rutschung oder Windriss, 0 bis 1.
    pub stoerung: f32,
    /// Offenes Land ohne Bäume, 0 bis 1. Wege und Wiesen aus dem Rezept.
    pub lichtung: f32,
    /// Jahresmittel in °C.
    pub temperatur: f32,
}
