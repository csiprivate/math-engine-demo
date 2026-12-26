//! Zahlen und Farben mit Herkunft. Ein belegter Wert ohne Quelle lässt sich
//! nicht schreiben.

/// Fundstellen im Netz. Einordnung nach den Quellenlisten der Recherche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quelle {
    /// Richtwerte der Geotechnik. Dichten stehen dort nur für ganze Gruppen.
    Geotechnik,
    /// Dichten von Gesteinen, zusammengestellt aus drei Handbüchern.
    Gesteinsdichte,
    /// Mittel aus Versuchen an Gesteinsproben, Druckfestigkeit und Steifigkeit.
    Gesteinsversuche,
    /// Reflexion von sauberem Korallensand, 400 bis 700 nm.
    Korallensand,
    /// Aufgespülter Korallensand vor Ort: 1430 bis 1480 kg/m³ nach dem Setzen, 1210 am
    /// lockersten, 1660 am dichtesten.
    Korallenlager,
    /// Lateritkrusten in Kamerun, Zuordnung wahrscheinlich.
    Lateritkruste,
    /// Festigkeit von Lateritblöcken.
    Lateritblock,
    /// Festigkeit ungeordneter Korallenproben.
    Korallenfestigkeit,
    /// Dichte und Poren an Astspitzen von acht *Acropora*-Arten.
    Korallendichte,
    /// Farbe von Holz nach Feuchte, Helligkeit und Buntheit gemessen.
    Holzfarbe,
    Stieleiche,
    Waldkiefer,
    Laerche,
    /// Dichte des Kokosstamms nach Lage.
    Kokosstamm,
    /// Dichte von Totholz in fünf Klassen.
    Totholz,
    /// Heizwert von Bauholz, 17,5 ± 2,5 MJ/kg.
    Holzbrand,
    /// Steifigkeit des Strandhafers nach Jahreszeit.
    Strandhafer,
    /// Korallenstein und Kalkmörtel in Sansibar.
    Kalkbau,
    /// Metallfarben, Dichten und Brechzahlen.
    Pbr,
    /// Verlustfaktoren üblicher Werkstoffe.
    Daempfung,
    /// Gewicht von Hanftauwerk je Länge.
    Hanfseil,
    /// Datenblatt für Kiefernteer.
    Holzteer,
    /// Versuche in Honduras an *Calophyllum brasiliense*, frisch und bei 12 %.
    Galbaholz,
    /// Datenblatt zu *Bursera simaruba*, frisch und bei 12 %.
    Weissgummiholz,
    /// Rohdichte von *Pterocarpus officinalis* und *P. rohrii*.
    Drachenblutholz,
    /// Festigkeit frischen Holzes aus der Dichte, 393 Einträge.
    Frischholz,
    /// Festigkeit und Brucharbeit amerikanischer Hölzer, frisch und gedarrt.
    Holzmechanik,
    /// Schlagzahlen beim Fällen junger Eichen mit Stein- und Stahlaxt.
    Faellversuch,
    /// Reibwerte üblicher Werkstoffe, als Bereiche.
    Reibwerte,
    /// Schüttdichte und Böschungswinkel von Strandsand.
    Strandsand,
}

impl Quelle {
    #[must_use]
    pub const fn adresse(self) -> &'static str {
        match self {
            Self::Geotechnik => {
                "https://tu-freiberg.de/sites/default/files/2023-11/56%20Useful%20Numbers%20for%20Geotechnical%20Engineers%206.pdf"
            }
            Self::Gesteinsdichte => "https://matmake.com/properties/density-of-rocks.html",
            Self::Gesteinsversuche => {
                "https://rockmass.net/files/strength_and_deform_values%20.pdf"
            }
            Self::Korallensand => {
                "https://misclab.umeoce.maine.edu/ftp/classes/OO2011/incoming/Fernanda/HE5/data/botmrefl/coral_sand.txt"
            }
            Self::Korallenlager => "https://www.mdpi.com/2077-1312/11/12/2288",
            Self::Lateritkruste => "https://link.springer.com/article/10.1186/s40703-021-00168-x",
            Self::Lateritblock => {
                "https://www.issmge.org/publications/publication/assessing-of-the-optimal-sample-size-for-representative-measurement-of-laterite-stone-main-mechanical-properties"
            }
            Self::Korallenfestigkeit => "https://pmc.ncbi.nlm.nih.gov/articles/PMC4424696",
            Self::Korallendichte => {
                "https://hero.epa.gov/hero/index.cfm/reference/details/reference_id/7874012"
            }
            Self::Holzfarbe => "https://wfs.swst.org/index.php/wfs/article/download/2721/2526",
            Self::Stieleiche => "https://www.wood-database.com/english-oak/",
            Self::Waldkiefer => "https://www.wood-database.com/scots-pine/",
            Self::Laerche => "https://www.wood-database.com/european-larch/",
            Self::Kokosstamm => "https://www.fao.org/4/w7731e/w7731e07.htm",
            Self::Totholz => "https://research.fs.usda.gov/treesearch/30199",
            Self::Holzbrand => "https://link.springer.com/article/10.1007/s10694-018-0787-y",
            Self::Strandhafer => "https://esurf.copernicus.org/articles/13/791/2025/",
            Self::Kalkbau => "https://www.mdpi.com/2075-5309/14/7/2129/html",
            Self::Pbr => "https://api.physicallybased.info/materials",
            Self::Daempfung => {
                "https://help.solidworks.com/2017/english/solidworks/cworks/r_viscous_damping_ratios.htm"
            }
            Self::Hanfseil => "https://www.langmanropes.com/?p=960",
            Self::Galbaholz => {
                "https://www.itto.int/files/itto_project_db_input/2286/technical/pd47-94-1d%20rev3(I)%20s_Santa%20Maria_S.pdf"
            }
            Self::Weissgummiholz => {
                "https://dendro.cnre.vt.edu/DENDROLOGY/woodtech/bursera_simaruba.pdf"
            }
            Self::Drachenblutholz => {
                "https://www-archiv.fdm.uni-hamburg.de/b-online/wood/english/papptoff.htm"
            }
            Self::Frischholz => "https://auf.isa-arbor.com/content/isa/39/5/218.full.pdf",
            Self::Holzmechanik => "https://gutenberg.org/cache/epub/12299/pg12299-images.html",
            Self::Faellversuch => "https://mdpi.com/1999-4907/14/2/202",
            Self::Reibwerte => {
                "https://www.engineeringtoolbox.com/friction-coefficients-d_778.html"
            }
            Self::Strandsand => "https://link.aps.org/accepted/10.1103/PhysRevE.87.052208",
            Self::Holzteer => "https://www.homeland.ie/cdn/shop/files/SDS-STOCKHOLM-TAR.pdf",
        }
    }

    /// Falsch: nur aus einem Suchauszug bekannt, vor einer Festlegung nachlesen.
    #[must_use]
    pub const fn gelesen(self) -> bool {
        matches!(
            self,
            Self::Geotechnik
                | Self::Gesteinsdichte
                | Self::Gesteinsversuche
                | Self::Korallensand
                | Self::Korallenlager
                | Self::Holzfarbe
                | Self::Stieleiche
                | Self::Waldkiefer
                | Self::Kokosstamm
                | Self::Kalkbau
                | Self::Galbaholz
                | Self::Weissgummiholz
                | Self::Drachenblutholz
                | Self::Frischholz
                | Self::Holzmechanik
                | Self::Faellversuch
                | Self::Reibwerte
                | Self::Pbr
        )
    }
}

/// Sicherheit eines Werts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beleg {
    Belegt(Quelle),
    /// Aus belegten Werten gerechnet.
    Gerechnet(Quelle),
    Geschaetzt,
    /// Plausibel, vor dem Einsatz zu prüfen.
    Vermutet,
}

impl Beleg {
    #[must_use]
    pub const fn quelle(self) -> Option<Quelle> {
        match self {
            Self::Belegt(q) | Self::Gerechnet(q) => Some(q),
            Self::Geschaetzt | Self::Vermutet => None,
        }
    }
}

/// Startwert mit dem Bereich, in dem ein Generator streuen darf.
///
/// Bei `Belegt` stammt je nach Quelle der Startwert oder der Bereich von dort,
/// das andere ist gesetzt. Genaueres steht im Abschnitt der Recherche.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wert {
    pub start: f32,
    pub von: f32,
    pub bis: f32,
    pub beleg: Beleg,
}

/// Linear RGB, Rec. 709.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Farbe {
    pub rgb: [f32; 3],
    pub beleg: Beleg,
}

/// Geschätzter Wert.
pub(crate) const fn ca(start: f32, von: f32, bis: f32) -> Wert {
    mit(start, von, bis, Beleg::Geschaetzt)
}

pub(crate) const fn mit(start: f32, von: f32, bis: f32, beleg: Beleg) -> Wert {
    Wert {
        start,
        von,
        bis,
        beleg,
    }
}

/// Geschätzte Farbe.
pub(crate) const fn ton(r: f32, g: f32, b: f32) -> Farbe {
    ton_mit(r, g, b, Beleg::Geschaetzt)
}

pub(crate) const fn ton_mit(r: f32, g: f32, b: f32, beleg: Beleg) -> Farbe {
    Farbe {
        rgb: [r, g, b],
        beleg,
    }
}
