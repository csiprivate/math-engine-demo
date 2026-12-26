//! Der Sand zieht mit dem Bereich um.
//!
//! - **Vorlauf:** Bodenart und Höhen des neuen Streifens rechnet der Hintergrund, sobald
//!   der Umzug angekündigt ist.
//! - **Davor:** Was im wegfallenden Streifen im Wasser schwebt, sinkt auf den Boden. Dann geht
//!   ins [Lager](crate::bodenlager), was dort jemand bearbeitet hat.
//! - **Danach:** Der neue Streifen beginnt wie eine frische Welt und wacht einmal auf. Was im
//!   Lager liegt, kommt darüber. Sonst wacht nichts auf.

use crate::{
    Sand,
    grob::{ERDE_N, Erdpunkte, erdpunkt},
    netz,
};
use glam::{IVec2, Vec2};
use grafik::{Geraet, wgpu};
use kern::{
    aufgaben::{Arena, im_spiel},
    nebenbei::Reihe,
};
use std::sync::Arc;
use szene::{
    Landschaft, Szene,
    bereich::{Bereich, Streifen, Umzug},
};

/// Weltzellen eines Streifens, Zeile für Zeile.
pub fn zellen(s: &Streifen) -> impl Iterator<Item = IVec2> + use<> {
    let (ab, g) = (s.zelle, s.groesse.as_ivec2());
    (0..g.x * g.y).map(move |k| ab + IVec2::new(k % g.x, k / g.x))
}

/// Was der Sand vom neuen Streifen vorher wissen muss.
pub struct Neuland {
    pub erde: Vec<(Streifen, Vec<Erdpunkte>)>,
    /// Kleinste und grösste Höhe je Feld des Netzes.
    pub hoehen: Vec<(IVec2, Vec2)>,
}

/// Zellen oder Felder je Block, das sind wenige ms.
const BLOCK: usize = 256;
/// So viele Blöcke rechnen höchstens nebeneinander.
const NEBENHER: usize = 4;

enum Teil {
    Erde(Vec<Erdpunkte>),
    Hoehen(Vec<(IVec2, Vec2)>),
}

/// Der neue Streifen, in Blöcke zerlegt.
struct Arbeit {
    erde: Vec<Streifen>,
    /// Zellen aller Streifen der Bodenart hintereinander.
    zellen: Vec<IVec2>,
    /// Felder des Netzes.
    felder: Vec<IVec2>,
}

impl Arbeit {
    fn neu(umzug: &Umzug) -> Self {
        let erde = umzug.streifen(ERDE_N);
        Self {
            zellen: erde.iter().flat_map(zellen).collect(),
            felder: netz::neue_felder(umzug),
            erde,
        }
    }

    fn bloecke(&self) -> usize {
        self.zellen.len().div_ceil(BLOCK) + self.felder.len().div_ceil(BLOCK)
    }

    fn block(&self, land: &Landschaft, nr: usize) -> Teil {
        if let Some(z) = self.zellen.chunks(BLOCK).nth(nr) {
            return Teil::Erde(z.iter().map(|z| erdpunkt(land, *z)).collect());
        }
        let nr = nr - self.zellen.len().div_ceil(BLOCK);
        let felder = self.felder.chunks(BLOCK).nth(nr).unwrap_or_default();
        Teil::Hoehen(netz::neue_hoehen(land, felder))
    }

    fn zusammensetzen(&self, teile: impl IntoIterator<Item = Teil>) -> Neuland {
        let (mut punkte, mut hoehen) = (Vec::new(), Vec::new());
        for t in teile {
            match t {
                Teil::Erde(e) => punkte.extend(e),
                Teil::Hoehen(h) => hoehen.extend(h),
            }
        }
        let mut punkte = punkte.into_iter();
        let erde = self.erde.iter().map(|s| {
            let zahl = s.groesse.element_product() as usize;
            (*s, punkte.by_ref().take(zahl).collect())
        });
        Neuland {
            erde: erde.collect(),
            hoehen,
        }
    }

    fn sofort(&self, land: &Landschaft) -> Neuland {
        let bloecke = |r: std::ops::Range<usize>| self.block(land, r.start);
        self.zusammensetzen(im_spiel(Arena::Welt).sammeln(self.bloecke(), 1, bloecke))
    }
}

pub struct Vorlauf {
    umzug: Umzug,
    arbeit: Arc<Arbeit>,
    /// Bis der letzte Block da ist.
    reihe: Option<Reihe<Teil>>,
    da: Option<Neuland>,
}

/// Ziel und Streifen einer Ankündigung bleiben, nur der Schritt kann sich verschieben.
fn derselbe(a: &Umzug, b: &Umzug) -> bool {
    (a.von, a.nach) == (b.von, b.nach)
}

impl Sand {
    /// Einmal je Schritt: beginnt den Vorlauf und sieht nach, ob er fertig ist.
    pub(crate) fn vorlaufen(&mut self, szene: &Szene) {
        let Some(umzug) = szene.bereich.angekuendigt() else {
            return;
        };
        (self.nah.bild.spuren).vorlaufen(&Bereich::bei(umzug.nach));
        if self
            .vorlauf
            .as_ref()
            .is_none_or(|v| !derselbe(&v.umzug, &umzug))
        {
            let arbeit = Arc::new(Arbeit::neu(&umzug));
            let (land, eigene) = (szene.bucht.clone(), arbeit.clone());
            let reihe = Reihe::starten(arbeit.bloecke(), 1, NEBENHER, move |b| {
                eigene.block(&land, b.start)
            });
            self.vorlauf = Some(Vorlauf {
                umzug,
                arbeit,
                reihe: Some(reihe),
                da: None,
            });
        }
        let Some(v) = &mut self.vorlauf else { return };
        if let Some(reihe) = v.reihe.take_if(|r| r.fertig()) {
            v.da = Some(v.arbeit.zusammensetzen(reihe.nehmen()));
        }
    }

    /// Ob der angekündigte Umzug jetzt geht. Nein, solange der Vorlauf rechnet, das
    /// Nahfeld selbst umzieht oder Spuren unterwegs sind. Die Antwort hängt an der Uhr, der
    /// Aufrufer zeichnet sie auf.
    #[must_use]
    pub fn darf_umziehen(&self) -> bool {
        let da = (self.vorlauf.as_ref()).is_some_and(|v| v.da.is_some());
        da && self.nah.steht() && self.nah.bild.spuren.bereit() && self.lager.bereit()
    }

    /// Vor [`Szene::umziehen`], im selben Befehlspuffer: Was im wegfallenden Streifen
    /// schwebt, sinkt restlos auf den Boden. Danach geht er ins Lager.
    ///
    /// Läge das Nahfeld nicht mehr im Bereich, übergibt es vorher seine Menge und beginnt
    /// danach neu.
    #[expect(clippy::cast_possible_truncation)]
    pub fn vor_umzug(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        let nr = umzug.ab_schritt as u32;
        self.grob.absinken(befehle, umzug);
        let vorher = self.nah.ecke_mm();
        self.nah.einziehen(g, szene, befehle, nr, umzug);
        self.nah.spuren_vor_umzug(g, befehle, umzug, vorher);
        self.lager.vor_umzug(g, &self.grob, befehle, umzug);
    }

    /// Nach [`Szene::umziehen`], im selben Befehlspuffer und vor dem Schritt. Dann stehen
    /// Ecke, Grund und Ausgangssand des neuen Streifens schon.
    pub fn nach_umzug(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        let vorlauf = self.vorlauf.take().filter(|v| derselbe(&v.umzug, umzug));
        // Beim Laden und beim Abspielen einer Aufzeichnung fehlt er, dann rechnet er hier.
        let neu =
            (vorlauf.and_then(|v| v.da)).unwrap_or_else(|| Arbeit::neu(umzug).sofort(&szene.bucht));
        self.grob.umziehen(g, szene, befehle, umzug, &neu.erde);
        self.lager.nach_umzug(g, &self.grob, befehle, umzug);
        self.grob.naesse_fortsetzen(szene, befehle, umzug);
        self.nah.spuren_nach_umzug(g, befehle, umzug);
        let hat_fels = self.grob.hat_fels();
        self.aussehen
            .umziehen(szene, befehle, umzug, &neu.hoehen, hat_fels);
    }
}
