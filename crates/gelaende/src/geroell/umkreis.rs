//! Welche Steine rund um den Spieler da sein müssen. Gerechnet wird nebenher.
//!
//! Ein Stein kommt und geht, solange er im Bild kleiner als ein Punkt ist. Grosse bleiben
//! darum weiter weg stehen als kleine. Jede Kachel ordnet ihre Steine nach Grösse, und je
//! näher sie rückt, desto länger ist der Anfang dieser Liste, der gebraucht wird.

use super::{GROESSTER, GROESSTER_BLOCK, Geroellstein, KACHEL, Streuung, hat_bloecke, kachel};
use glam::{DVec2, IVec2};
use kern::{
    aufgaben::{Arena, im_spiel},
    nebenbei::Kette,
};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// Ein Stein geht erst, wenn er um so viel weiter weg ist, als er beim Kommen war.
/// Sonst flackerte er, wenn jemand auf der Grenze steht.
const SPIEL: f64 = 1.2;
/// So viele m vor der Grenze ist eine Kachel schon gerechnet.
const VORLAUF: f64 = 2.0 * KACHEL;
/// Ein Vorrat reicht so viele m weiter, als man vom Startort aus sieht. Bis jemand dort ist,
/// hat der Hintergrund den Rest gerechnet.
const VORSPRUNG: f64 = 32.0;
/// So viele Kacheln rechnet der Hintergrund zugleich, das hält beim Rennen Schritt.
const NEBENHER: usize = 2;

/// Änderung für den Baustein, der die Steine zeichnet und bewegt.
#[derive(Clone, Debug)]
pub enum Wechsel<T> {
    /// Diese Steine der Kachel werden sichtbar, je mit der Nummer aus ihrem Namen, siehe
    /// [`crate::namen::geroell`].
    Dazu(IVec2, Vec<(u64, T)>),
    /// Diese Nummern der Kachel braucht niemand mehr zu sehen.
    Weg(IVec2, Vec<u64>),
}

/// Halbe Länge, Nummer und was der Aufrufer daraus macht. Der grösste zuerst.
type Liste<T> = Arc<[(f32, u64, T)]>;

struct Geladen<T> {
    steine: Liste<T>,
    /// So viele davon sind gemeldet.
    da: usize,
    /// Siehe [`Vorratskachel::ab`].
    ab: f32,
}

/// Eine fertige Kachel zum Aufheben bis zum nächsten Start.
#[derive(Clone, Debug)]
pub struct Vorratskachel<T> {
    pub kachel: IVec2,
    /// Steine mit kleinerer halber Länge fehlen noch, bei 0 keiner.
    pub ab: f32,
    /// Halbe Länge, Nummer und was der Aufrufer daraus machte, der grösste zuerst.
    pub steine: Vec<(f32, u64, T)>,
}

struct Auftraege<T> {
    /// Der dringendste zuletzt.
    offen: Vec<IVec2>,
    fertig: Vec<(IVec2, Liste<T>)>,
}

/// Macht aus allen Steinen einer Kachel, was der Aufrufer braucht, in derselben Reihenfolge.
type Formen<T> = dyn Fn(&[Geroellstein]) -> Vec<T> + Send + Sync;

struct Werkbank<T> {
    streuung: Streuung,
    /// Welche Kacheln dieser Umkreis streut. Die übrigen gehören jemand anderem.
    eigene: fn(IVec2) -> bool,
    formen: Box<Formen<T>>,
    auftraege: Mutex<Auftraege<T>>,
}

impl<T> Werkbank<T> {
    fn auftraege(&self) -> MutexGuard<'_, Auftraege<T>> {
        self.auftraege
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Rechnet die dringendste und sagt, ob es noch eine gab.
    fn eine_kachel(&self) -> bool {
        let Some(k) = self.auftraege().offen.pop() else {
            return false;
        };
        let steine = self.nach_groesse(k);
        self.auftraege().fertig.push((k, steine));
        true
    }

    fn nach_groesse(&self, k: IVec2) -> Liste<T> {
        let mut steine = self.streuung.benannt(k);
        steine.sort_by(|(_, a), (_, b)| b.halb.total_cmp(&a.halb).then(a.nummer.cmp(&b.nummer)));
        let (nummern, steine): (Vec<_>, Vec<_>) = steine.into_iter().unzip();
        let fertig = (self.formen)(&steine);
        (steine.iter().zip(nummern).zip(fertig))
            .map(|((s, nummer), f)| (s.halb, nummer, f))
            .collect()
    }
}

/// Folgt dem Spieler. Kacheln, in denen er nie war, kosten nichts.
pub struct Umkreis<T: Send + Sync + 'static> {
    bank: Arc<Werkbank<T>>,
    kette: Kette,
    kacheln: HashMap<IVec2, Geladen<T>>,
    /// Kacheln mit Blöcken im Bach. Die sieht man viel weiter als anderes Geröll.
    blockkacheln: HashSet<IVec2>,
    /// So viele m weit ist ein Stein von 1 m halber Länge grösser als ein Bildpunkt.
    sicht: f64,
    /// So viele m weit sieht man unter Wasser.
    wassersicht: f64,
    /// Siehe [`Streuung::tiefe`].
    tiefen: HashMap<IVec2, f64>,
    /// Beim letzten Warten fehlte nichts.
    alles_da: bool,
}

impl<T: Clone + Send + Sync + 'static> Umkreis<T> {
    /// `formen` läuft im Hintergrund und macht aus jedem Stein einer Kachel, was der Aufrufer
    /// braucht.
    /// `eigene` nennt die Kacheln, die dieser Umkreis streut. `sicht` ist die Entfernung
    /// in m, aus der ein Stein von 1 m halber Länge gerade noch zu sehen ist,
    /// `wassersicht` die Strecke, nach der im Wasser nichts mehr zu erkennen ist.
    #[must_use]
    pub fn neu(
        streuung: Streuung,
        formen: impl Fn(&[Geroellstein]) -> Vec<T> + Send + Sync + 'static,
        eigene: fn(IVec2) -> bool,
        [sicht, wassersicht]: [f64; 2],
    ) -> Self {
        let form = streuung.form.clone();
        let mut am_bach = HashSet::new();
        for (mitte, weit) in form.gewaesser() {
            // Teiche sind weiter, in ihnen liegen keine Blöcke.
            let rand = DVec2::splat(f64::from(weit.min(6.0)));
            let (von, bis) = (
                kachel(mitte.as_dvec2() - rand),
                kachel(mitte.as_dvec2() + rand),
            );
            am_bach.extend(
                (von.y..=bis.y).flat_map(|y| (von.x..=bis.x).map(move |x| IVec2::new(x, y))),
            );
        }
        am_bach.retain(|k| eigene(*k) && hat_bloecke(&*form, *k));
        let bank = Arc::new(Werkbank {
            streuung,
            eigene,
            formen: Box::new(formen),
            auftraege: Mutex::new(Auftraege {
                offen: Vec::new(),
                fertig: Vec::new(),
            }),
        });
        let eigene = bank.clone();
        let kette = Kette::neu(NEBENHER, move || eigene.eine_kachel());
        Self {
            bank,
            kette,
            kacheln: HashMap::new(),
            blockkacheln: am_bach,
            sicht,
            wassersicht,
            tiefen: HashMap::new(),
            alles_da: false,
        }
    }

    /// Nach einer neuen Bildgrösse.
    pub fn sicht_setzen(&mut self, sicht: f64) {
        self.sicht = sicht;
    }

    /// Weiteste Entfernung, aus der man irgendeinen Stein sieht. Dazu dieselbe für Kacheln
    /// mit Blöcken.
    fn reichweite(&self) -> [f64; 2] {
        [GROESSTER, GROESSTER_BLOCK].map(|r| f64::from(r) * self.sicht)
    }

    /// Einmal je Bild. `warten` hält an, bis alles Sichtbare da ist, etwa beim Laden oder
    /// nach einem Sprung.
    ///
    /// # Panics
    /// Wenn das Rechnen einer Kachel abgebrochen ist.
    pub fn fuehren(&mut self, auge: DVec2, warten: bool) -> Vec<Wechsel<T>> {
        self.bestellen(auge, warten);
        let fertig = std::mem::take(&mut self.bank.auftraege().fertig);
        for (k, steine) in fertig {
            match self.kacheln.entry(k) {
                Entry::Vacant(leer) => {
                    leer.insert(Geladen {
                        steine,
                        da: 0,
                        ab: 0.0,
                    });
                }
                // Der Vorrat ist der Anfang derselben Liste, was gemeldet ist, bleibt es.
                Entry::Occupied(mut da) if da.get().ab > 0.0 => {
                    da.get_mut().steine = steine;
                    da.get_mut().ab = 0.0;
                }
                Entry::Occupied(_) => {}
            }
        }
        let mut wechsel = Vec::new();
        let (sicht, weit) = (self.sicht, self.reichweite());
        let (tiefen, wassersicht) = (&self.tiefen, self.wassersicht);
        let blockkacheln = &self.blockkacheln;
        self.kacheln.retain(|k, g| {
            let d = abstand(*k, auge);
            let zahl = |halb_ab: f64| g.steine.partition_point(|s| f64::from(s.0) >= halb_ab);
            // Liegt der Grund tiefer, als man durchs Wasser sieht, zeigt ihn nur ein Taucher,
            // und auch der nur aus der Nähe. An dieser Grenze ist schon alles verblasst.
            let tief = tiefen.get(k).is_some_and(|t| *t > wassersicht);
            let sieht = |spiel: f64| {
                if tief && d > spiel * wassersicht {
                    0
                } else {
                    zahl(d / (spiel * sicht))
                }
            };
            let (soll, hoechstens) = (sieht(1.0), sieht(SPIEL));
            if soll > g.da {
                wechsel.push(Wechsel::Dazu(
                    *k,
                    g.steine[g.da..soll]
                        .iter()
                        .map(|s| (s.1, s.2.clone()))
                        .collect(),
                ));
                g.da = soll;
            } else if hoechstens < g.da {
                let weg = g.steine[hoechstens..g.da].iter().map(|s| s.1);
                wechsel.push(Wechsel::Weg(*k, weg.collect()));
                g.da = hoechstens;
            }
            let weit = weit[usize::from(blockkacheln.contains(k))];
            g.da > 0 || d <= SPIEL * weit + 2.0 * VORLAUF
        });
        wechsel
    }

    /// Was von `auge` aus zu sehen ist und bald zu sehen sein wird.
    #[must_use]
    pub fn vorrat(&self, auge: DVec2) -> Vec<Vorratskachel<T>> {
        #[expect(clippy::cast_possible_truncation)]
        let vorraetig = |(k, g): (&IVec2, &Geladen<T>)| {
            let ab = ((abstand(*k, auge) - VORSPRUNG).max(0.0) / self.sicht) as f32;
            let zahl = g.steine.partition_point(|s| s.0 >= ab);
            let ganz = g.ab <= 0.0 && zahl == g.steine.len();
            Vorratskachel {
                kachel: *k,
                ab: if ganz { 0.0 } else { ab.max(g.ab) },
                steine: g.steine[..zahl].to_vec(),
            }
        };
        self.kacheln.iter().map(vorraetig).collect()
    }

    /// Ob beim letzten Warten alles schon da war und niemand rechnen musste.
    #[must_use]
    pub fn vorrat_reichte(&self) -> bool {
        self.alles_da
    }

    /// Nimmt einen Vorrat an. Was darin fehlt, rechnet der Hintergrund nach.
    pub fn einsetzen(&mut self, vorrat: Vec<Vorratskachel<T>>) {
        for v in vorrat {
            self.kacheln.entry(v.kachel).or_insert(Geladen {
                steine: v.steine.into(),
                da: 0,
                ab: v.ab,
            });
        }
    }

    fn bestellen(&mut self, auge: DVec2, warten: bool) {
        let vorlauf = if warten { 0.0 } else { VORLAUF };
        let [weit, blockweit] = self.reichweite().map(|w| w + vorlauf);
        let (von, bis) = (kachel(auge - weit), kachel(auge + weit));
        let nah = self.wassersicht + vorlauf;
        let bloecke = self.blockkacheln.iter().copied();
        let bloecke = bloecke.filter(|k| (weit..=blockweit).contains(&abstand(*k, auge)));
        let (kacheln, bank, tiefen) = (&self.kacheln, &self.bank, &mut self.tiefen);
        let sicht = self.sicht;
        // So viele m näher darf das Auge kommen, bis der Vorrat nicht mehr reicht.
        let reicht = |k: &IVec2| {
            let ab = kacheln.get(k).map(|g| f64::from(g.ab))?;
            Some(if ab > 0.0 {
                abstand(*k, auge) - ab * sicht
            } else {
                f64::INFINITY
            })
        };
        let genug = |k: &IVec2| {
            reicht(k).is_some_and(|m| if warten { m >= 0.0 } else { m == f64::INFINITY })
        };
        let mut fehlen: Vec<_> = (von.y..=bis.y)
            .flat_map(|y| (von.x..=bis.x).map(move |x| IVec2::new(x, y)))
            .filter(|k| abstand(*k, auge) <= weit)
            .chain(bloecke)
            .filter(|k| !genug(k))
            .filter(|k| (bank.eigene)(*k))
            .filter(|k| {
                let tiefe = tiefen.entry(*k).or_insert_with(|| bank.streuung.tiefe(*k));
                *tiefe <= self.wassersicht || abstand(*k, auge) <= nah
            })
            .collect();
        tiefen.retain(|k, _| abstand(*k, auge) <= 2.0 * weit.max(blockweit));
        if warten {
            self.alles_da = fehlen.is_empty();
            // Alle Kerne, denn das Spiel steht ohnehin.
            let bank = &self.bank;
            let neu = im_spiel(Arena::Bild).sammeln(fehlen.len(), 1, |k| {
                let k = fehlen[k.start];
                (k, bank.nach_groesse(k))
            });
            self.bank.auftraege().fertig.extend(neu);
            return;
        }
        // Zuerst, was am ehesten sichtbar fehlte.
        let eilt = |k: &IVec2| {
            reicht(k).unwrap_or_else(|| {
                let sichtbar = if tiefen.get(k).is_some_and(|t| *t > self.wassersicht) {
                    self.wassersicht
                } else if self.blockkacheln.contains(k) {
                    blockweit - vorlauf
                } else {
                    weit - vorlauf
                };
                abstand(*k, auge) - sichtbar
            })
        };
        fehlen.sort_by(|a, b| eilt(b).total_cmp(&eilt(a)));
        let mut a = self.bank.auftraege();
        // Was gerade in Arbeit ist, käme ein zweites Mal dran. Das schadet nicht.
        let fertige: Vec<_> = a.fertig.iter().map(|f| f.0).collect();
        fehlen.retain(|k| !fertige.contains(k));
        a.offen = fehlen;
        drop(a);
        self.kette.anstossen();
        // Weit draussen kommen nur Kacheln mit Blöcken dran. Auch die brauchen ihre Nachbarn.
        let weit = weit.max(blockweit);
        self.bank.streuung.vergessen(auge, weit + 4.0 * KACHEL);
    }
}

/// Weg vom Auge bis an die Kachel, in ihr 0.
fn abstand(k: IVec2, auge: DVec2) -> f64 {
    let ecke = k.as_dvec2() * KACHEL;
    auge.distance(auge.clamp(ecke, ecke + KACHEL))
}
