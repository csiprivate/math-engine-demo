//! Bringt das Nahfeld nach der Arbeit zu den bearbeiteten Stellen zurück.
//!
//! Ausserhalb des Nahfelds rutscht nichts. Zieht es weg, solange sich ein Haufen noch setzt
//! oder ein Stein auf ihm noch wackelt, bliebe er so stehen: als Wand, unter einem Überhang
//! oder mit dem Abdruck eines Steins, der längst weitergerollt ist.
//!
//! Wo das Nahfeld liegt, bestimmt, wo Sand rutscht. Der Ort folgt darum allein aus dem Schritt
//! und den Eingaben. Ob der Sand noch rutscht, meldete die Karte erst Schritte später, und wie
//! viele, hinge vom Rechner ab: Gleiche Eingaben endeten verschieden.

use glam::{Vec2, Vec3, Vec3Swizzles};
use kern::{
    feldort::Feldort,
    kennung::BezugId,
    kodierung::{Entpacker, Gelesen, Kodiert, Lesefehler, Packer},
    raum::Vektor,
    waechter::{Angabe, Folge, Stelle, Waechter},
};
use spielstand::{Block, Blockart, Geladen};

const BLOCK: Blockart = Blockart {
    kennung: 1024,
    fassung: 1,
    liest_ab: 1,
    name: "Die offenen Stellen im Sand",
};

/// Schritte ohne Arbeit und ohne Tritt, bis das Nahfeld zurückkehrt.
const WARTEN: u64 = 90;
/// So viele Schritte setzt sich auch der kleinste Haufen. Dazu kommt je Schritt Arbeit einer:
/// Ein grosser rutscht länger nach.
const SETZEN: u64 = 240;
/// Länger als eine halbe Minute setzt sich kein Haufen.
const HOECHSTENS: u64 = 3600;
/// So viele Schritte nach dem Besuch schaut das Nahfeld noch einmal nach. Bis dahin liegen
/// auch Steine still, die auf dem Sand noch wackelten.
const NACHSCHAUEN: u64 = 1200;
/// Näher beieinander in m gelten zwei Stellen als eine. Das Nahfeld reicht 1,28 m weit.
const EINE: f32 = 0.8;
/// Weiter weg in m sieht niemand die Einzelheiten, und die Spuren liegen nicht auf der Karte.
const NAH: f32 = 6.0;
/// Weiter von der Mitte des Nahfelds in m setzt sich nicht mehr alles.
const INNEN: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bearbeitet {
    ort: Vec2,
    /// So viele Schritte wurde hier gearbeitet.
    arbeit: u64,
    /// Vorher ist die Stelle nicht dran.
    ab: u64,
    nachschau: bool,
}

pub struct Nachsorge {
    offen: Vec<Bearbeitet>,
    /// Wo das Nahfeld gerade ist und seit welchem Schritt.
    hier: Option<(Bearbeitet, u64)>,
    /// Wohin es zuletzt sollte.
    zuletzt: Option<Vec2>,
    gestoert: u64,
    stelle: Stelle,
    /// Nur für Messungen: Das Nahfeld bleibt, wo zuletzt gearbeitet wurde.
    pub ruht: bool,
}

/// Auf 8 µm, wie der Spielstand den Ort hält. So kehrt das Nahfeld nach dem Laden genau
/// dorthin zurück, wo es ohne Neustart läge.
fn feldort(ort: Vec2) -> Feldort {
    Feldort::neu(Vektor::neu(ort.x.into(), 0.0, ort.y.into()))
}
fn gerundet(o: &Feldort) -> Vec2 {
    Vec3::from(o.ab(&Feldort::default())).xz()
}

impl Bearbeitet {
    fn packen(&self, p: &mut Packer) {
        let Self {
            ort,
            arbeit,
            ab,
            nachschau,
        } = *self;
        feldort(ort).schreiben(p);
        p.u64(arbeit);
        p.u64(ab);
        p.u8(nachschau.into());
    }

    fn lesen(e: &mut Entpacker<'_>) -> Gelesen<Self> {
        Ok(Self {
            ort: gerundet(&Feldort::lesen(e)?),
            arbeit: e.u64()?,
            ab: e.u64()?,
            nachschau: e.u8()? != 0,
        })
    }
}

fn beisammen(a: Vec2, b: Vec2) -> bool {
    (a - b).abs().max_element() < INNEN
}

impl Nachsorge {
    /// Unter dieser Kennung steht sie im Spielstand.
    pub const BLOCK: Blockart = BLOCK;

    #[must_use]
    pub fn neu(waechter: &Waechter) -> Self {
        let angabe = Angabe {
            name: "sand/nachsorge",
            einheit: "Schritte",
            folge: Folge::Groeber,
            fest_weil: Some("die übrigen Stellen sollen auch drankommen"),
        };
        Self {
            offen: Vec::new(),
            hier: None,
            zuletzt: None,
            gestoert: 0,
            stelle: waechter.stelle(angabe, HOECHSTENS, 0),
            ruht: false,
        }
    }

    /// Im Schritt `nr` braucht jemand das Nahfeld selbst. Mit `arbeit` bewegt er dort Sand oder
    /// Steine.
    pub fn stoeren(&mut self, nr: u64, ort: Vec2, arbeit: bool) {
        let ort = gerundet(&feldort(ort));
        // Was unterbrochen wurde, kommt später noch einmal ganz dran.
        if let Some((b, _)) = self.hier.take() {
            self.offen.push(b);
        }
        if arbeit {
            // Zwischen zwei Bildern vergehen Schritte, auch sie zählen zur Arbeit. Nach einer
            // Pause beginnt sie neu.
            let schritte = nr.saturating_sub(self.gestoert);
            let schritte = if schritte < WARTEN { schritte } else { 0 };
            let gleich = |b: &&mut Bearbeitet| b.ort.distance(ort) <= EINE;
            if let Some(b) = self.offen.iter_mut().find(gleich) {
                b.arbeit += schritte;
                b.ab = nr;
                b.nachschau = false;
            } else {
                self.offen.push(Bearbeitet {
                    ort,
                    arbeit: schritte,
                    ab: nr,
                    nachschau: false,
                });
            }
        }
        self.gestoert = nr;
        self.zuletzt = Some(ort);
    }

    /// Wohin das Nahfeld im Schritt `nr` soll, wenn es sonst niemand braucht. Weiter als 6 m vom
    /// `auge` lohnt es nicht.
    pub fn ort(&mut self, nr: u64, auge: Vec2) -> Option<Vec2> {
        if self.ruht || nr < self.gestoert + WARTEN {
            return None;
        }
        if let Some((b, seit)) = self.hier {
            let noetig = SETZEN + b.arbeit;
            if nr < seit + noetig.min(HOECHSTENS) {
                return Some(b.ort);
            }
            self.stelle.belegt(noetig.min(HOECHSTENS));
            self.stelle
                .entgangen(noetig.saturating_sub(HOECHSTENS).min(1));
            self.hier = None;
            // Was ringsum lag, hat sich mit gesetzt.
            self.offen
                .retain(|o| o.nachschau || !beisammen(b.ort, o.ort));
            if !b.nachschau {
                self.offen.push(Bearbeitet {
                    arbeit: 0,
                    ab: nr + NACHSCHAUEN,
                    nachschau: true,
                    ..b
                });
            }
        }
        self.offen.retain(|o| o.ort.distance(auge) < NAH);
        // Was um den letzten Ort noch im Nahfeld liegt, setzt sich schon und kommt zuletzt.
        let dran = |o: &Bearbeitet| nr >= o.ab;
        let draussen = |o: &Bearbeitet| self.zuletzt.is_none_or(|z| !beisammen(z, o.ort));
        let naechste = (self.offen.iter())
            .rposition(|o| dran(o) && draussen(o))
            .or_else(|| self.offen.iter().rposition(dran))?;
        let b = self.offen.remove(naechste);
        self.hier = Some((b, nr));
        self.zuletzt = Some(b.ort);
        Some(b.ort)
    }

    /// Für den Spielstand. Ohne die offenen Stellen setzte sich der Sand nach dem Laden nicht.
    #[must_use]
    pub fn packen(&self, blatt: BezugId) -> Block {
        let Self {
            offen,
            hier,
            zuletzt,
            gestoert,
            stelle: _,
            ruht: _,
        } = self;
        BLOCK.packen(|p| {
            blatt.schreiben(p);
            p.zahl(offen.len() as u64);
            for b in offen {
                b.packen(p);
            }
            p.u8(hier.is_some().into());
            if let Some((b, seit)) = hier {
                b.packen(p);
                p.u64(*seit);
            }
            p.u8(zuletzt.is_some().into());
            if let Some(ort) = zuletzt {
                feldort(*ort).schreiben(p);
            }
            p.u64(*gestoert);
        })
    }

    /// Umkehrung von [`Self::packen`]. Fehlt der Block oder gehört er zu einem anderen Blatt,
    /// ändert sich nichts.
    pub fn einsetzen(&mut self, blatt: BezugId, geladen: &mut Geladen) {
        if let Some(stand) = BLOCK.lesen(geladen, |e| Stand::lesen(e, blatt)) {
            self.uebernehmen(stand);
        }
    }

    fn uebernehmen(&mut self, stand: Stand) {
        let Stand {
            offen,
            hier,
            zuletzt,
            gestoert,
        } = stand;
        self.offen = offen;
        self.hier = hier;
        self.zuletzt = zuletzt;
        self.gestoert = gestoert;
    }
}

/// Was vom Spielstand kommt.
struct Stand {
    offen: Vec<Bearbeitet>,
    hier: Option<(Bearbeitet, u64)>,
    zuletzt: Option<Vec2>,
    gestoert: u64,
}

impl Stand {
    fn lesen(e: &mut Entpacker<'_>, blatt: BezugId) -> Gelesen<Self> {
        if BezugId::lesen(e)? != blatt {
            return Err(Lesefehler::Ungueltig("Blatt"));
        }
        Ok(Self {
            offen: (0..e.zahl()?)
                .map(|_| Bearbeitet::lesen(e))
                .collect::<Gelesen<_>>()?,
            hier: match e.u8()? {
                0 => None,
                _ => Some((Bearbeitet::lesen(e)?, e.u64()?)),
            },
            zuletzt: match e.u8()? {
                0 => None,
                _ => Some(gerundet(&Feldort::lesen(e)?)),
            },
            gestoert: e.u64()?,
        })
    }
}
