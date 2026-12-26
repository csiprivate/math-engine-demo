//! Ausgangsboden rund um den Bereich, gerechnet, bevor ein Umzug ihn braucht.
//!
//! - **Liest:** die Form der Landschaft.
//! - **Gibt frei:** [`Bodenstreifen`] eines angekündigten Umzugs, siehe
//!   [`Szene::neuer_boden`](crate::Szene::neuer_boden).
//! - **Rechnet:** im Hintergrund in Kacheln der Welt. Zuerst kommt, was ein angekündigter
//!   Umzug braucht, dann, was der Spieler auf seinem Weg am ehesten erreicht.
//!
//! Eine Kachel hängt nur von ihrem Ort ab. Wer umkehrt oder schräg läuft, findet die alten
//! wieder. Reihenfolge und Zeitpunkt ändern darum nie ein Ergebnis.

use crate::Landschaft;
use crate::bereich::{Bereich, MITTIG, SPIEL, Streifen, UMZUG, Umzug};
use crate::felder::BODEN_N;
use glam::{IVec2, Vec2};
use kern::aufgaben::{Arena, im_spiel};
use kern::nebenbei::Kette;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Zellen je Kante einer Kachel. Eine kostet einige ms.
const KACHEL: i32 = 64;
/// Kacheln je Kante des Bereichs.
const KANTE: i32 = BODEN_N.cast_signed() / KACHEL;
/// Kacheln je Umzugsschritt.
const JE_UMZUG: i32 = KANTE / 16;
/// So viele Umzüge weit liegt der Boden rundum bereit.
const WEIT: i32 = 2;
/// So viele Kacheln weiter draussen fallen sie erst weg.
const NACHLASS: i32 = 2;
/// So viele Kacheln rechnen höchstens nebeneinander.
const NEBENHER: usize = 4;
/// Wer steht oder weggeht, könnte sich in m/s so schnell in jede Richtung wenden.
const WENDIG: f32 = 0.5;

/// Grund und Dicke des Losen je Zelle, Zeile für Zeile.
type Kachel = Arc<[[f32; 2]]>;

/// Ausgangsboden eines Streifens in m, Zeile für Zeile.
#[derive(Clone, Debug, PartialEq)]
pub struct Bodenstreifen {
    pub streifen: Streifen,
    /// Höhe des festen Grunds.
    pub grund: Vec<f32>,
    /// Dicke des Losen darüber.
    pub sand: Vec<f32>,
}

fn rechnen(land: &Landschaft, k: IVec2) -> Kachel {
    (0..KACHEL * KACHEL)
        .map(|i| {
            let zelle = k * KACHEL + IVec2::new(i % KACHEL, i / KACHEL);
            land.schichten(Bereich::zellort(zelle, BODEN_N))
        })
        .collect()
}

/// Kacheln eines Streifens. Streifen sind immer ganze Umzugsschritte breit.
fn kacheln(s: &Streifen) -> impl Iterator<Item = IVec2> + use<> {
    let ab = s.zelle / KACHEL;
    let n = s.groesse.as_ivec2() / KACHEL;
    debug_assert_eq!((ab * KACHEL, n * KACHEL), (s.zelle, s.groesse.as_ivec2()));
    (0..n.y).flat_map(move |z| (0..n.x).map(move |x| ab + IVec2::new(x, z)))
}

fn zusammensetzen(s: &Streifen, da: &HashMap<IVec2, Kachel>) -> Bodenstreifen {
    let zellen = s.groesse.element_product() as usize;
    let mut aus = Bodenstreifen {
        streifen: *s,
        grund: Vec::with_capacity(zellen),
        sand: Vec::with_capacity(zellen),
    };
    let breit = KACHEL as usize;
    let n = s.groesse.as_ivec2() / KACHEL;
    for z in 0..s.groesse.y as usize {
        #[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let reihe = s.zelle / KACHEL + IVec2::Y * (z / breit) as i32;
        for x in 0..n.x {
            let zeile = &da[&(reihe + IVec2::X * x)][z % breit * breit..][..breit];
            aus.grund.extend(zeile.iter().map(|w| w[0]));
            aus.sand.extend(zeile.iter().map(|w| w[1]));
        }
    }
    aus
}

#[derive(Default)]
struct Stand {
    /// Noch zu rechnen, das Dringendste zuletzt.
    offen: Vec<IVec2>,
    rechnet: Vec<IVec2>,
    da: HashMap<IVec2, Kachel>,
    /// Wohin der angekündigte Umzug führt. Boden für einen früheren will niemand mehr.
    ziel: Option<[IVec2; 2]>,
    /// Der angekündigte Umzug, bis jemand seinen Boden zusammensetzt.
    gefragt: Option<(Umzug, Vec<Streifen>)>,
    boden: Option<(Umzug, Vec<Bodenstreifen>)>,
}

struct Werk {
    land: Landschaft,
    stand: Mutex<Stand>,
}

impl Werk {
    /// Gesperrt wird nur zum Eintragen und Nachsehen, nie beim Rechnen.
    fn stand(&self) -> MutexGuard<'_, Stand> {
        self.stand.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Eine Kachel und, wenn damit alles da ist, der Boden des Umzugs.
    fn schritt(&self) -> bool {
        let naechste = {
            let mut s = self.stand();
            let k = s.offen.pop();
            s.rechnet.extend(k);
            k
        };
        let neu = naechste.map(|k| (k, rechnen(&self.land, k)));
        let (gefragt, da) = {
            let mut s = self.stand();
            if let Some((k, kachel)) = neu {
                s.rechnet.retain(|r| *r != k);
                s.da.insert(k, kachel);
            }
            let s = &mut *s;
            let alles = |(_, wo): &mut (Umzug, Vec<Streifen>)| {
                wo.iter().flat_map(kacheln).all(|k| s.da.contains_key(&k))
            };
            let Some(gefragt) = s.gefragt.take_if(alles) else {
                return !s.offen.is_empty();
            };
            let noetig = gefragt.1.iter().flat_map(kacheln);
            let da: HashMap<_, _> = noetig.map(|k| (k, s.da[&k].clone())).collect();
            (gefragt, da)
        };
        let (umzug, wo) = gefragt;
        let boden = wo.iter().map(|s| zusammensetzen(s, &da)).collect();
        let mut s = self.stand();
        if s.ziel == Some(ziel(&umzug)) {
            s.boden = Some((umzug, boden));
        }
        !s.offen.is_empty()
    }
}

/// Wovon die Reihenfolge abhängt.
#[derive(Clone, Copy, PartialEq)]
struct Lage {
    ecke: IVec2,
    /// Kachel des Spielers und sein Tempo in ganzen m/s.
    spieler: IVec2,
    tempo: IVec2,
    /// Ecken des angekündigten Umzugs.
    umzug: Option<[IVec2; 2]>,
}

pub(crate) struct Bodenvorrat {
    werk: Arc<Werk>,
    kette: Kette,
    lage: Option<Lage>,
    zuletzt: Option<Vec2>,
    /// Geglättet, in m/s.
    tempo: Vec2,
    boden: Option<(Umzug, Vec<Bodenstreifen>)>,
}

/// Wohin der Umzug führt. Vertagen ändert daran nichts.
fn ziel(u: &Umzug) -> [IVec2; 2] {
    [u.von, u.nach]
}

/// In wie vielen s der Spieler die Kachel frühestens braucht. Keine Antwort für Kacheln,
/// die im Bereich an dieser Ecke liegen.
fn frist(k: IVec2, ecke: IVec2, spieler: Vec2, tempo: Vec2) -> Option<f32> {
    let ab = (ecke - MITTIG) * JE_UMZUG;
    let weg = spieler - (ecke - MITTIG).as_vec2() * UMZUG;
    let achse = |k: i32, ab: i32, weg: f32, tempo: f32| {
        let (draussen, weg, tempo) = if k < ab {
            (ab - k, -weg, -tempo)
        } else if k >= ab + KANTE {
            (k - ab - KANTE + 1, weg, tempo)
        } else {
            return None;
        };
        #[expect(clippy::cast_precision_loss)]
        let umzuege = ((draussen - 1) / JE_UMZUG) as f32;
        Some((SPIEL + umzuege * UMZUG - weg).max(0.0) / tempo.max(WENDIG))
    };
    let x = achse(k.x, ab.x, weg.x, tempo.x);
    let z = achse(k.y, ab.y, weg.y, tempo.y);
    x.into_iter().chain(z).reduce(f32::max)
}

impl Bodenvorrat {
    pub(crate) fn neu(land: &Landschaft) -> Self {
        let werk = Arc::new(Werk {
            land: land.nur_form(),
            stand: Mutex::default(),
        });
        let eigenes = werk.clone();
        Self {
            werk,
            kette: Kette::neu(NEBENHER, move || eigenes.schritt()),
            lage: None,
            zuletzt: None,
            tempo: Vec2::ZERO,
            boden: None,
        }
    }

    /// Einmal je Schritt: bestellt, was der Spieler als Nächstes braucht. Wartet nie.
    pub(crate) fn fuehren(&mut self, bereich: &Bereich, spieler: Vec2) {
        #[expect(clippy::cast_precision_loss)]
        let je_s = kern::zeit::SCHRITTE_PRO_SEKUNDE as f32;
        let jetzt = (spieler - self.zuletzt.unwrap_or(spieler)) * je_s;
        self.zuletzt = Some(spieler);
        // Ein Sprung ist kein Lauf.
        if jetzt.length() < 30.0 {
            self.tempo += (jetzt - self.tempo) * 0.05;
        }
        let umzug = bereich.angekuendigt();
        let lage = Lage {
            ecke: bereich.ecke(),
            spieler: Bereich::zelle(spieler, BODEN_N).div_euclid(IVec2::splat(KACHEL)),
            tempo: self.tempo.round().as_ivec2(),
            umzug: umzug.as_ref().map(ziel),
        };
        if self.lage != Some(lage) {
            self.lage = Some(lage);
            self.bestellen(bereich.ecke(), spieler, umzug);
            self.kette.anstossen();
        } else if umzug.is_some() {
            self.kette.nachsehen();
        }
    }

    fn bestellen(&self, ecke: IVec2, spieler: Vec2, umzug: Option<Umzug>) {
        let streifen = umzug.map(|u| (u, u.streifen(BODEN_N)));
        let sofort: HashSet<_> = (streifen.iter())
            .flat_map(|(_, wo)| wo.iter().flat_map(kacheln))
            .collect();
        // Nach dem Umzug liegt der Bereich woanders, darum rechnet der Ring schon ab dort.
        let ecke = umzug.map_or(ecke, |u| u.nach);
        let ab = (ecke - MITTIG) * JE_UMZUG;
        let weit = WEIT * JE_UMZUG;
        let ring = (-weit..KANTE + weit)
            .flat_map(|z| (-weit..KANTE + weit).map(move |x| ab + IVec2::new(x, z)));
        let ring = ring.filter(|k| !sofort.contains(k));
        let mut offen: Vec<_> = ring
            .filter_map(|k| Some((frist(k, ecke, spieler, self.tempo)?, k)))
            .collect();
        offen.sort_by(|a, b| b.0.total_cmp(&a.0));
        let offen = offen.into_iter().map(|(_, k)| k);
        let mut s = self.werk.stand();
        let s = &mut *s;
        let behalten = weit + NACHLASS;
        s.da.retain(|k, _| {
            let innen = (*k - ab).cmpge(IVec2::splat(-behalten)).all()
                && (*k - ab).cmplt(IVec2::splat(KANTE + behalten)).all();
            innen || sofort.contains(k)
        });
        s.offen = offen
            .chain(sofort.iter().copied())
            .filter(|k| !s.da.contains_key(k) && !s.rechnet.contains(k))
            .collect();
        s.ziel = umzug.as_ref().map(ziel);
        let fertig = |b: &Option<(Umzug, Vec<Bodenstreifen>)>| {
            let da = b.as_ref().map(|(u, _)| ziel(u));
            da.is_some() && da == umzug.as_ref().map(ziel)
        };
        if !fertig(&self.boden) && !fertig(&s.boden) {
            s.boden = None;
            s.gefragt = streifen;
        }
    }

    /// Der Boden dieses Umzugs, sobald er da ist. Wartet nie.
    pub(crate) fn boden(&mut self, umzug: &Umzug) -> Option<&[Bodenstreifen]> {
        let gilt = |b: &(Umzug, Vec<Bodenstreifen>)| ziel(&b.0) == ziel(umzug);
        if !self.boden.as_ref().is_some_and(gilt) {
            self.boden = self.werk.stand().boden.take_if(|b| gilt(b));
        }
        self.boden.as_ref().map(|(_, b)| b.as_slice())
    }

    /// Wie [`Self::boden`] und gibt ihn her. Was fehlt, rechnet es hier und jetzt, das
    /// geschieht nur beim Laden und beim Abspielen einer Aufzeichnung.
    pub(crate) fn holen(&mut self, umzug: &Umzug) -> Vec<Bodenstreifen> {
        if self.boden(umzug).is_some()
            && let Some((_, boden)) = self.boden.take()
        {
            return boden;
        }
        let wo = umzug.streifen(BODEN_N);
        let mut da: HashMap<_, _> = {
            let mut s = self.werk.stand();
            s.gefragt = None;
            let vorhanden = wo.iter().flat_map(kacheln);
            vorhanden
                .filter_map(|k| Some((k, s.da.get(&k)?.clone())))
                .collect()
        };
        let fehlen = wo.iter().flat_map(kacheln);
        let fehlen: Vec<_> = fehlen.filter(|k| !da.contains_key(k)).collect();
        let neu = im_spiel(Arena::Welt).sammeln(fehlen.len(), 1, |r| {
            rechnen(&self.werk.land, fehlen[r.start])
        });
        da.extend(fehlen.into_iter().zip(neu));
        wo.iter().map(|s| zusammensetzen(s, &da)).collect()
    }
}
