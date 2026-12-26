//! Wie ein Stoff beschrieben wird und wie daraus mit seiner Gruppe die fertige
//! Zeile entsteht.
//!
//! Gruppe und Stoff machen dieselbe Art von [`Angaben`]. Was der Stoff nicht nennt,
//! kommt aus der Gruppe. Nennt es keine von beiden, meldet [`Eintrag::fertig`] die
//! Lücke. Kämen die Einträge einmal aus Dateien, änderte sich nur, wer sie füllt.

use crate::{
    Farbe, Griffart, Gruppe, Modul, Module, Naesse, Stoff, StoffId, Wert,
    stoff::{Aussehen, Brand, Festigkeit, Feuer, Klang, Koerper, Muster},
};

/// Werte und Module, jede Angabe darf fehlen.
#[derive(Clone, Copy)]
pub(crate) struct Angaben {
    dazu: Module,
    weg: Module,
    muster: Option<Muster>,
    farbe: Option<Farbe>,
    zweit: Option<Farbe>,
    naesse: Option<Naesse>,
    rauheit: Option<Wert>,
    metall: Option<bool>,
    durchschein: Option<(f32, [f32; 3])>,
    dichte: Option<Wert>,
    stoffdichte: Option<f32>,
    wasser: Option<f32>,
    festigkeit: Option<Festigkeit>,
    klang: Option<Klang>,
    brand: Option<Brand>,
    griff: Option<Griffart>,
}

impl Angaben {
    pub const fn neu() -> Self {
        Self {
            dazu: Module::KEINE,
            weg: Module::KEINE,
            muster: None,
            farbe: None,
            zweit: None,
            naesse: None,
            rauheit: None,
            metall: None,
            durchschein: None,
            dichte: None,
            stoffdichte: None,
            wasser: None,
            festigkeit: None,
            klang: None,
            brand: None,
            griff: None,
        }
    }

    pub const fn module(mut self, dazu: &[Modul]) -> Self {
        self.dazu = Module::aus(dazu);
        self
    }

    /// Module der Gruppe, die dieser Stoff nicht hat.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "noch passt jede Gruppe zu ihren Stoffen")
    )]
    pub const fn ohne(mut self, weg: &[Modul]) -> Self {
        self.weg = Module::aus(weg);
        self
    }

    pub const fn muster(mut self, muster: Muster) -> Self {
        self.muster = Some(muster);
        self
    }

    /// Farbe und Zweitfarbe, siehe [`Aussehen`].
    pub const fn farben(mut self, farbe: Farbe, zweit: Farbe) -> Self {
        self.farbe = Some(farbe);
        self.zweit = Some(zweit);
        self
    }

    pub const fn naesse(mut self, naesse: Naesse) -> Self {
        self.naesse = Some(naesse);
        self
    }

    pub const fn rauheit(mut self, rauheit: Wert) -> Self {
        self.rauheit = Some(rauheit);
        self
    }

    /// Die Farbe ist die Spiegelfarbe von blankem Metall.
    pub const fn metallisch(mut self) -> Self {
        self.metall = Some(true);
        self
    }

    /// Weg des Lichts im Stoff in mm und Anteil durch ein dünnes Stück.
    pub const fn durch(mut self, tiefe_mm: f32, durchlicht: [f32; 3]) -> Self {
        self.durchschein = Some((tiefe_mm, durchlicht));
        self
    }

    /// Lufttrocken in kg/m³, bei losen Stoffen geschüttet.
    pub const fn dichte(mut self, dichte: Wert) -> Self {
        self.dichte = Some(dichte);
        self
    }

    /// Dichte ohne Poren in kg/m³.
    pub const fn stoffdichte(mut self, dichte: f32) -> Self {
        self.stoffdichte = Some(dichte);
        self
    }

    /// Wasser bei voller Sättigung je lufttrockener Masse.
    pub const fn wasser(mut self, wasser: f32) -> Self {
        self.wasser = Some(wasser);
        self
    }

    pub const fn festigkeit(mut self, festigkeit: Festigkeit) -> Self {
        self.festigkeit = Some(festigkeit);
        self
    }

    pub const fn klang(mut self, klang: Klang) -> Self {
        self.klang = Some(klang);
        self
    }

    pub const fn brand(mut self, brand: Brand) -> Self {
        self.brand = Some(brand);
        self
    }

    pub const fn griff(mut self, griff: Griffart) -> Self {
        self.griff = Some(griff);
        self
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Eintrag {
    pub id: StoffId,
    pub gruppe: Gruppe,
    pub name: &'static str,
    /// Siehe [`Stoff::recherche`].
    pub recherche: &'static str,
    /// Was der Stoff anders macht als seine Gruppe.
    pub eigen: Angaben,
}

/// Der eigene Wert, sonst der aus der Gruppe, sonst der dritte.
macro_rules! erbt {
    ($eigen:expr, $gruppe:expr, $sonst:expr) => {
        match ($eigen, $gruppe) {
            (Some(w), _) | (None, Some(w)) => w,
            (None, None) => $sonst,
        }
    };
}

impl Eintrag {
    /// Löst die Vererbung auf.
    ///
    /// # Errors
    /// Nennt die fehlende Angabe oder das Modul, zu dem die Werte nicht passen.
    pub const fn fertig(&self) -> Result<Stoff, &'static str> {
        let (e, g) = (&self.eigen, &self.gruppe.vorlage());
        let (tiefe_mm, durchlicht) = erbt!(e.durchschein, g.durchschein, (0.0, [0.0; 3]));
        let s = Stoff {
            id: self.id,
            gruppe: self.gruppe,
            module: g.dazu.mit(e.dazu).ohne(e.weg),
            name: self.name,
            recherche: self.recherche,
            muster: erbt!(e.muster, g.muster, return Err("Muster fehlt")),
            aussehen: Aussehen {
                farbe: erbt!(e.farbe, g.farbe, return Err("Farbe fehlt")),
                zweit: erbt!(e.zweit, g.zweit, return Err("Zweitfarbe fehlt")),
                naesse: erbt!(e.naesse, g.naesse, return Err("Nässeart fehlt")),
                rauheit: erbt!(e.rauheit, g.rauheit, return Err("Rauheit fehlt")),
                metall: erbt!(e.metall, g.metall, false),
                tiefe_mm,
                durchlicht,
            },
            koerper: Koerper {
                dichte: erbt!(e.dichte, g.dichte, return Err("Dichte fehlt")),
                stoffdichte: erbt!(
                    e.stoffdichte,
                    g.stoffdichte,
                    return Err("Stoffdichte fehlt")
                ),
                wasser: erbt!(e.wasser, g.wasser, return Err("Wasseraufnahme fehlt")),
            },
            festigkeit: match e.festigkeit {
                None => g.festigkeit,
                eigen => eigen,
            },
            klang: erbt!(e.klang, g.klang, return Err("Klang fehlt")),
            brand: erbt!(e.brand, g.brand, return Err("Brand fehlt")),
            griff: match e.griff {
                None => g.griff,
                eigen => eigen,
            },
        };
        match luecke(&s) {
            None => Ok(s),
            Some(was) => Err(was),
        }
    }
}

/// Module und Werte, die nicht zusammenpassen. Pech und Holzteer haben «Schmilzt»,
/// aber noch keine Temperatur dazu, das meldet sie darum nicht.
const fn luecke(s: &Stoff) -> Option<&'static str> {
    let m = s.module;
    let bricht = m.hat(Modul::Fest) || m.hat(Modul::BrichtSproede) || m.hat(Modul::SpaltetLaengs);
    let brennt = matches!(s.brand.feuer, Feuer::Brennt | Feuer::Schwelt);
    if bricht && s.festigkeit.is_none() {
        Some("Festes braucht eine Festigkeit")
    } else if m.hat(Modul::SaugtWasser) && s.koerper.wasser <= 0.0 {
        Some("«Saugt Wasser» braucht eine Wasseraufnahme")
    } else if m.hat(Modul::Brennt) != brennt {
        Some("«Brennt» und die Brandwerte widersprechen sich")
    } else if brennt && (s.brand.heizwert.start <= 0.0 || s.brand.grenzfeuchte <= 0.0) {
        Some("«Brennt» braucht Heizwert und Grenzfeuchte")
    } else if matches!(s.brand.feuer, Feuer::Schmilzt) && !m.hat(Modul::Schmilzt) {
        Some("Brandwerte zum Schmelzen ohne «Schmilzt»")
    } else {
        None
    }
}
