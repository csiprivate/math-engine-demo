//! Stabile Kennungen.
//!
//! Eigene Typen verhindern Verwechslungen beim Kompilieren. Keine Kennung wird
//! wiederverwendet. Plätze in GPU-Puffern sind keine Kennungen, sie werden
//! weder gespeichert noch gesendet.
//!
//! Was in Spielstand und Netz steht, heisst nach [`Name`]. Den Plan dazu enthält
//! `docs/recherche/spielstand-haltbar.md`.

macro_rules! kennung {
    ($(#[$text:meta])* $name:ident($zahl:ty)) => {
        $(#[$text])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $zahl);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

kennung!(
    /// Ein Spieler, unabhängig von Verbindung und Rechner.
    SpielerId(u32)
);
kennung!(
    /// Ein Bezugssystem, 0 ist das äusserste.
    BezugId(u32)
);
/// Eine Kachel auf einem Blatt der Welt. Wie breit sie ist, sagt, wer den Namen vergibt. Zwei
/// Namen lassen sich darum nur innerhalb desselben Blocks vergleichen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Kachelname {
    pub blatt: BezugId,
    pub z: i32,
    pub x: i32,
}

kennung!(
    /// Eine Physikzone.
    ZoneId(u64)
);
kennung!(
    /// Ein Stoff, dessen Menge erhalten bleibt.
    StoffId(u16)
);
kennung!(
    /// Zählt die Rechnerwechsel einer Zone. Ergebnisse einer alten Epoche
    /// sind wirkungslos.
    Epoche(u32)
);
kennung!(
    /// Ein Gegenstand, ein Schiff oder ein Stück Boden.
    ObjektId(u64)
);

kennung!(
    /// Wer Dinge aus der Saat streut und damit benennt. Eine Nummer wird nie für etwas
    /// anderes wiederverwendet, auch wenn ihre Quelle verschwindet.
    Quelle(u16)
);

impl Name {
    /// Würfel für alles, was nur dieses Ding betrifft, etwa wie es bricht. Auf jedem Rechner
    /// derselbe.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn saat(&self) -> u32 {
        match *self {
            Self::Entstanden(id) => id.0 as u32,
            Self::Erzeugt {
                blatt,
                quelle,
                kachel: [x, z],
                nummer,
            } => {
                let ort = u64::from(x.cast_unsigned()) << 32 | u64::from(z.cast_unsigned());
                let teile = [u64::from(blatt.0) << 16 | u64::from(quelle.0), ort, nummer];
                let gemischt = teile.into_iter().fold(0_u64, |h, w| {
                    let h = (h ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                    h ^ h >> 29
                });
                (gemischt >> 32) as u32
            }
        }
    }
}

impl Quelle {
    /// Einzeln gesetzte Steine der Bucht und des Waldstücks, Kacheln zu 32 m
    pub const STEINE: Self = Self(1);
    /// Kiesel der Bucht rund um den Nullpunkt, Kacheln zu 32 m
    pub const KIESEL: Self = Self(2);
    /// Loses Geröll der Insel, Kacheln zu 8 m
    pub const GEROELL: Self = Self(3);
    /// Felsen der Insel, Kacheln zu 32 m
    pub const FELSEN: Self = Self(4);
    /// Pflanzen, die nach dem Anfang der Welt von selbst wuchsen. Ihr Zeitfach zählt mit,
    /// sonst hiesse der zweite Baum an einem Ort wie der erste.
    pub const NACHWUCHS: Self = Self(5);
}

/// Wie ein Ding für immer und auf jedem Rechner heisst. Nichts übernimmt den Namen eines
/// anderen, auch nicht, wenn es verbrannt oder zerbrochen ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Name {
    /// Kommt aus der Saat, siehe [`namen_aus_orten`].
    Erzeugt {
        /// Worauf es entstand. Ob das eine Insel, ein Schiff oder ein Stück eines Planeten
        /// ist, sagt die Zahl nicht, das steht in einer Tabelle des Spielstands.
        blatt: BezugId,
        quelle: Quelle,
        /// Wie weit eine Kachel reicht, legt die Quelle fest.
        kachel: [i32; 2],
        /// Folgt aus dem Ding selbst und aus keiner Liste.
        nummer: u64,
    },
    /// Kam im Spiel dazu, mit einer Nummer aus dem [`Kennungsvorrat`].
    Entstanden(ObjektId),
}

/// Stellen für einen Ort auf 1 mm je Achse. Keine Kachel ist darum weiter als 32 m.
const ORTSSTELLEN: u32 = 15;
/// Stellen für Dinge auf demselben Millimeter.
const FREIE_STELLEN: u32 = 8;

/// Benennt Dinge einer Quelle nach ihrem Ort auf 1 mm. `dinge` nennt je Ort in m und die
/// Nummer, unter der es gezogen wurde. Zurück kommen die Namen in derselben Folge.
///
/// `zeitfach` sagt, wann sie entstanden, und ist 0 für alles vom Anfang der Welt. Es hat
/// Platz bis 2²⁶.
///
/// Liegen mehrere auf demselben Millimeter, bekommt das zuerst gezogene die kleinste Zahl
/// und jedes weitere die nächste freie. Darum muss jede Kachel vollständig dabei sein, sonst
/// hinge der Name davon ab, was gerade geladen ist.
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn namen_aus_orten(
    blatt: BezugId,
    quelle: Quelle,
    kante: f64,
    zeitfach: u32,
    dinge: &[([f64; 2], u64)],
) -> Vec<Name> {
    debug_assert!(kante * 1e3 <= f64::from(1_u32 << ORTSSTELLEN), "{kante} m");
    debug_assert!(zeitfach >> (u64::BITS - 2 * ORTSSTELLEN - FREIE_STELLEN) == 0);
    let mut alle: Vec<_> = (dinge.iter().enumerate())
        .map(|(stelle, (ort, gezogen))| {
            let kachel = ort.map(|w| (w / kante).floor());
            let [x, z] = [0, 1].map(|i| ((ort[i] - kachel[i] * kante) * 1e3) as u64);
            let wann = u64::from(zeitfach) << (2 * ORTSSTELLEN);
            let nummer = (wann | x << ORTSSTELLEN | z) << FREIE_STELLEN;
            (kachel.map(|w| w as i32), nummer, *gezogen, stelle)
        })
        .collect();
    alle.sort_unstable();
    for i in 1..alle.len() {
        if alle[i].0 == alle[i - 1].0 {
            alle[i].1 = alle[i].1.max(alle[i - 1].1 + 1);
        }
    }
    alle.sort_unstable_by_key(|d| d.3);
    (alle.into_iter())
        .map(|(kachel, nummer, ..)| Name::Erzeugt {
            blatt,
            quelle,
            kachel,
            nummer,
        })
        .collect()
}

/// Kennungen, die ein Client selbst vergeben darf, `naechste` bis vor `ende`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kennungsblock {
    pub naechste: u64,
    pub ende: u64,
}

impl Kennungsblock {
    /// So viele Kennungen umfasst ein neuer Block.
    pub const GROESSE: u64 = 4096;

    pub fn vergeben(&mut self) -> Option<ObjektId> {
        (self.naechste < self.ende).then(|| {
            self.naechste += 1;
            ObjektId(self.naechste - 1)
        })
    }

    #[must_use]
    pub const fn leer(&self) -> bool {
        self.naechste >= self.ende
    }

    /// Verbraucht alle Kennungen bis und mit `id`. Falsch, wenn `id` nicht
    /// mehr oder nie zu diesem Block gehörte.
    pub fn verbrauchen(&mut self, id: ObjektId) -> bool {
        let frei = (self.naechste..self.ende).contains(&id.0);
        if frei {
            self.naechste = id.0 + 1;
        }
        frei
    }
}

/// Gibt im Einzelspiel Blöcke aus, wie es sonst der Server tut. Jeder Baustein mit neuen
/// Dingen hat seinen eigenen [`Kennungsvorrat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vergabe {
    /// Alles darunter ist vergeben. Gehört in den Spielstand.
    pub naechste: u64,
}

impl Default for Vergabe {
    fn default() -> Self {
        // 0 bleibt frei, damit eine vergessene Kennung auffällt.
        Self { naechste: 1 }
    }
}

impl Vergabe {
    fn block(&mut self) -> Kennungsblock {
        let naechste = self.naechste;
        self.naechste += Kennungsblock::GROESSE;
        Kennungsblock {
            naechste,
            ende: self.naechste,
        }
    }

    /// Hält einen vollen zweiten Block bereit. Vor jedem Schritt.
    pub fn nachfuellen(&mut self, v: &mut Kennungsvorrat) {
        v.nachruecken();
        for b in [&mut v.jetzt, &mut v.danach] {
            if b.leer() {
                *b = self.block();
            }
        }
    }
}

/// Aufeinanderfolgende Nummern für [`Name::Entstanden`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Namensreihe {
    pub erste: ObjektId,
    pub zahl: u32,
}

impl Namensreihe {
    pub fn namen(self) -> impl Iterator<Item = Name> {
        let ids = (self.erste.0..).take(self.zahl as usize);
        ids.map(|id| Name::Entstanden(ObjektId(id)))
    }

    #[must_use]
    pub fn enthaelt(&self, name: &Name) -> bool {
        let Name::Entstanden(id) = name else {
            return false;
        };
        (id.0.checked_sub(self.erste.0)).is_some_and(|n| n < self.zahl.into())
    }
}

/// Kennungen eines Clients. Der zweite Block überbrückt die Laufzeit, bis der
/// Server nachgefüllt hat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kennungsvorrat {
    pub jetzt: Kennungsblock,
    pub danach: Kennungsblock,
    /// Version, mit der `danach` entstand. Erst wenn sie dauerhaft gespeichert
    /// ist, darf der Client den Block benutzen: nach einem Absturz könnte der
    /// Server ihn sonst noch einmal vergeben.
    pub danach_ab: u64,
}

impl Kennungsvorrat {
    #[must_use]
    pub const fn leer(&self) -> bool {
        self.jetzt.leer() && self.danach.leer()
    }

    pub fn vergeben(&mut self) -> Option<ObjektId> {
        self.nachruecken();
        self.jetzt.vergeben()
    }

    pub fn verbrauchen(&mut self, id: ObjektId) -> bool {
        if self.jetzt.verbrauchen(id) {
            return true;
        }
        let danach = self.danach.verbrauchen(id);
        if danach {
            self.jetzt = std::mem::take(&mut self.danach);
        }
        danach
    }

    /// Vergibt `zahl` aufeinanderfolgende Kennungen. Reicht der Rest des
    /// Blocks nicht, verfällt er. `None` heisst, der Aufrufer wartet auf den nächsten Block.
    /// Mehr als [`Kennungsblock::GROESSE`] auf einmal gibt es nie.
    pub fn vergeben_reihe(&mut self, zahl: u32) -> Option<Namensreihe> {
        self.nachruecken();
        let reicht = |b: &Kennungsblock| b.ende.saturating_sub(b.naechste) >= zahl.into();
        if !reicht(&self.jetzt) {
            if !reicht(&self.danach) {
                return None;
            }
            self.jetzt = std::mem::take(&mut self.danach);
        }
        let erste = ObjektId(self.jetzt.naechste);
        self.jetzt.naechste += u64::from(zahl);
        Some(Namensreihe { erste, zahl })
    }

    fn nachruecken(&mut self) {
        if self.jetzt.leer() {
            self.jetzt = std::mem::take(&mut self.danach);
        }
    }

    /// Höchstens so viele davon. Mehr neue Körper darf ein Fenster nicht melden.
    #[must_use]
    pub fn begrenzt(mut self, hoechstens: u64) -> Self {
        let kuerzen = |b: &mut Kennungsblock, n: u64| {
            b.ende = b.ende.min(b.naechste.saturating_add(n));
            n - b.ende.saturating_sub(b.naechste).min(n)
        };
        let rest = kuerzen(&mut self.jetzt, hoechstens);
        kuerzen(&mut self.danach, rest);
        self
    }

    /// Ohne den Block, der noch verloren gehen könnte.
    #[must_use]
    pub fn gesichert(mut self, dauerhaft: u64) -> Self {
        if self.danach_ab > dauerhaft {
            self.danach = Kennungsblock::default();
        }
        self
    }
}
