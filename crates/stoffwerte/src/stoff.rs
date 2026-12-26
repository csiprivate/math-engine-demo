//! Aufbau eines Eintrags im Stoffkatalog.

use crate::{
    Griffart, Gruppe, Module,
    naesse::Naesse,
    wert::{Beleg, Farbe, Wert, ca, mit},
};
use std::f32::consts::PI;

/// Grundmuster, das `stoff_muster` für einen Stoff rechnet. Die Nummern stehen
/// auch in `muster.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Muster {
    /// Nur Körnung und Flecken zwischen Farbe und Zweitfarbe.
    Koernig = 0,
    Eiche = 1,
    Kiefer = 2,
    /// Schwache Zuwachszonen statt Jahrringen.
    Tropenholz = 3,
    /// Faserbündel im Grundgewebe.
    Palmholz = 4,
    /// Lange Rippen mit Querbrüchen.
    BorkeRippen = 5,
    /// Platten aus Schuppenlagen.
    BorkePlatten = 6,
    /// Dünn, mit Korkwarzen und Querfalten.
    RindeGlatt = 7,
    Korallenkalk = 8,
    Stricklava = 9,
    Blasenstein = 10,
    Putz = 11,
    Moertel = 12,
    /// Eisen, das mit dem Alter rostet.
    Eisen = 13,
    /// Kupfer, das braun und dann grün anläuft.
    Kupfer = 14,
    /// Kiefer nach Jahren in Sonne und Regen, ohne Braun in den Ringen.
    Grauholz = 15,
    /// Tropenholz im selben Zustand.
    Treibholz = 16,
    /// Kokosstamm mit Blattnarben und Längsrissen.
    Palmstamm = 17,
    /// Rostbelag ohne Metall. Die Töne stehen in `metall.wgsl`.
    Rost = 18,
    /// Grünspanbelag ohne Metall. Die Töne stehen in `metall.wgsl`.
    Gruenspan = 19,
    /// Gusseisen mit Sandhaut, ohne Hammerspuren.
    Gusseisen = 20,
    /// Gegossene Bronze, läuft an wie Kupfer.
    Bronze = 21,
    /// Trossenschlag aus drei Litzen.
    Tauwerk = 22,
    /// Leinwandbindung mit Bahnen und Naht.
    Segeltuch = 23,
    Leder = 24,
    /// Palmblätter in überlappenden Reihen.
    Palmdach = 25,
    /// Einzelner Handziegel.
    Ziegel = 26,
    /// Ziegel im Blockverband mit Kalkmörtel.
    Ziegelmauer = 27,
    /// Bruchsteine aus Koralle in ungleichen Lagen.
    Korallenmauer = 28,
    /// Behauene Quader aus Kalkstein.
    Quadermauer = 29,
    /// Feldspat, Quarz und Glimmer.
    Granit = 30,
    /// Dichte Lava, in kantige Blöcke zerklüftet.
    Basalt = 31,
    /// Böden und Sande sind feste Punkte im Eingaberaum von `boden.wgsl`. Gelände
    /// ruft `stoff_boden` und `stoff_sand` mit eigenen Werten auf.
    Humus = 32,
    Tropenboden = 33,
    Laubstreu = 34,
    Korallensand = 35,
    Vulkansand = 36,
    Muschelgrus = 37,
    /// Dichte Kieselsäure: glasig und muschelig gebrochen unter matter Haut.
    Kiesel = 38,
    /// Messinggelbes Erz unter rostbrauner Haut.
    Pyrit = 39,
}

/// Aussehen der trockenen Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aussehen {
    /// Bei Metallen die Spiegelfarbe bei senkrechtem Blick.
    pub farbe: Farbe,
    /// Zweiter Ton des Musters: Verwitterungshaut, Zuschlag, Rostton. Bei Kiefer
    /// der Kern, bei anderem Holz Streifen in nachgedunkelter, warmer oder
    /// schmutziger Farbe. Das Spätholz ist ein Faktor in `holz.wgsl`.
    pub zweit: Farbe,
    pub naesse: Naesse,
    pub rauheit: Wert,
    pub metall: bool,
    /// Weg des Lichts im Stoff bis auf 1/e, in mm. 0 ist undurchsichtig.
    pub tiefe_mm: f32,
    /// Anteil des Lichts durch ein übliches dünnes Stück (Blatt, Tuch).
    pub durchlicht: [f32; 3],
}

impl Aussehen {
    #[must_use]
    pub fn farbe_bei(&self, saettigung: f32) -> [f32; 3] {
        self.naesse.farbe(self.farbe.rgb, saettigung)
    }
}

/// Masse und Poren. Lose Stoffe stehen mit ihrer Schüttdichte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Koerper {
    /// Rohdichte lufttrocken in kg/m³.
    pub dichte: Wert,
    /// Dichte des porenfreien Stoffs in kg/m³.
    pub stoffdichte: f32,
    /// Wasser bei voller Sättigung je lufttrockener Masse. Geschätzt, höchstens
    /// der Porenraum, weil das Volumen nach Entscheidung 45 fest bleibt.
    pub wasser: f32,
}

impl Koerper {
    /// Anteil der Hohlräume am Volumen.
    #[must_use]
    pub fn poren(&self) -> f32 {
        1.0 - self.dichte.start / self.stoffdichte
    }

    #[must_use]
    pub fn dichte_bei(&self, saettigung: f32) -> f32 {
        self.dichte.start * (1.0 + self.wasser * saettigung.clamp(0.0, 1.0))
    }
}

/// Nur feste Stoffe. Bei Holz längs der Faser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Festigkeit {
    pub druck_mpa: Wert,
    pub biegung_mpa: Wert,
    pub e_gpa: Wert,
    /// Steifigkeit quer zur Faser im Verhältnis zu längs, 1 ohne Richtung.
    pub quer: f32,
}

impl Festigkeit {
    /// Geschätzte Werte ohne Vorzugsrichtung, Bereich 0,5- bis 1,7-fach.
    pub(crate) const fn grob(druck: f32, biegung: f32, e: f32) -> Self {
        Self::neu(rund(druck), rund(biegung), rund(e), 1.0)
    }

    pub(crate) const fn neu(druck_mpa: Wert, biegung_mpa: Wert, e_gpa: Wert, quer: f32) -> Self {
        Self {
            druck_mpa,
            biegung_mpa,
            e_gpa,
            quer,
        }
    }

    /// Druck, Biegung und Steifigkeit längs in Pa, wie `bauteile::tragkraft` sie
    /// erwartet.
    #[must_use]
    pub fn pascal(&self) -> [f64; 3] {
        [
            f64::from(self.druck_mpa.start) * 1e6,
            f64::from(self.biegung_mpa.start) * 1e6,
            f64::from(self.e_gpa.start) * 1e9,
        ]
    }
}

const fn rund(w: f32) -> Wert {
    ca(w, 0.5 * w, 1.7 * w)
}

/// Woher das Geräusch bei Berührung kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Klangart {
    /// Schwingt mit eigenen Tönen aus Form und Steifigkeit.
    Koerper,
    /// Viele Stösse einzelner Körner oder Bruchstücke.
    Koerner,
    /// Reiben und Knacken von Fasern, Blättern, Halmen.
    Fasern,
    /// Eigener Ton kaum hörbar, der Belag dämpft den Untergrund.
    Belag,
}

/// Alle Klangwerte sind geschätzt, ausser `verlust` nennt eine Quelle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Klang {
    pub art: Klangart,
    /// Schwerpunkt des trockenen Berührungsgeräuschs in Hz.
    pub band: [f32; 2],
    /// Verlustfaktor des freien Stücks. Auflage und Fugen kommen dazu.
    pub verlust: Wert,
    /// Vielfaches des Verlusts bei voller Nässe.
    pub nass: f32,
}

impl Klang {
    pub(crate) const fn neu(art: Klangart, band: [f32; 2], verlust: Wert, nass: f32) -> Self {
        Self {
            art,
            band,
            verlust,
            nass,
        }
    }

    /// Zeit bis zum Abfall um 60 dB in s.
    #[must_use]
    pub fn abklingen(&self, hz: f32, saettigung: f32) -> f32 {
        let nass = 1.0 + (self.nass - 1.0) * saettigung.clamp(0.0, 1.0);
        2.2 / (self.verlust.start * nass * hz)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feuer {
    Unbrennbar,
    /// Gibt Wasser ab und zerfällt, brennt nicht.
    Zerfaellt,
    /// Wird weich oder schmilzt.
    Schmilzt,
    /// Glimmt oder verkohlt ohne eigene Flamme.
    Schwelt,
    Brennt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brand {
    pub feuer: Feuer,
    /// Temperatur in °C, ab der es geschieht. Geschätzt.
    pub ab: f32,
    /// MJ/kg trocken, 0 ohne Beitrag zum Feuer.
    pub heizwert: Wert,
    /// Wasser je trockener Masse, ab dem es sich nicht mehr entzündet. Geschätzt.
    pub grenzfeuchte: f32,
}

impl Brand {
    pub(crate) const NIE: Self = Self::ohne(Feuer::Unbrennbar, 0.0);
    /// Kalk wird zu Branntkalk.
    pub(crate) const KALK: Self = Self::ohne(Feuer::Zerfaellt, 850.0);

    pub(crate) const fn ohne(feuer: Feuer, ab: f32) -> Self {
        Self {
            feuer,
            ab,
            heizwert: mit(0.0, 0.0, 0.0, Beleg::Geschaetzt),
            grenzfeuchte: 0.0,
        }
    }

    pub(crate) const fn mit(feuer: Feuer, ab: f32, heizwert: Wert, grenzfeuchte: f32) -> Self {
        Self {
            feuer,
            ab,
            heizwert,
            grenzfeuchte,
        }
    }

    #[must_use]
    pub fn zuendet(&self, celsius: f32, feuchte: f32) -> bool {
        matches!(self.feuer, Feuer::Brennt | Feuer::Schwelt)
            && celsius >= self.ab
            && feuchte < self.grenzfeuchte
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stoff {
    pub id: crate::StoffId,
    pub gruppe: Gruppe,
    pub module: Module,
    pub name: &'static str,
    /// Datei und Abschnitt unter `docs/recherche/insel/`.
    pub recherche: &'static str,
    pub muster: Muster,
    pub aussehen: Aussehen,
    pub koerper: Koerper,
    /// `None` für lose und weiche Stoffe.
    pub festigkeit: Option<Festigkeit>,
    pub klang: Klang,
    pub brand: Brand,
    /// `None` ohne Werte zur Reibung.
    pub griff: Option<Griffart>,
}

impl Stoff {
    /// Schallgeschwindigkeit im Stab längs der Faser in m/s.
    #[must_use]
    pub fn schall(&self) -> Option<f32> {
        let f = self.festigkeit?;
        Some((f.e_gpa.start * 1e9 / self.koerper.dichte.start).sqrt())
    }

    /// Tiefster Biegeton eines freien Stabs, `dick` in Schwingrichtung, in m.
    #[must_use]
    pub fn stabton(&self, dick: f32, lang: f32) -> Option<f32> {
        Some(1.028 * dick / (lang * lang) * self.schall()?)
    }

    /// Tiefster Biegeton einer freien runden Scheibe mit Querzahl 0,3, in m.
    #[must_use]
    pub fn scheibenton(&self, dick: f32, radius: f32) -> Option<f32> {
        let platte = self.schall()? / (12.0_f32 * (1.0 - 0.09)).sqrt();
        Some(5.25 / (2.0 * PI * radius * radius) * dick * platte)
    }
}
