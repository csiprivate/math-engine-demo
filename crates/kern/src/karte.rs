//! Sortierte Karte mit billigen Kopien.
//!
//! Einträge liegen in Blättern hinter `Arc`. Eine Kopie kostet einen Zähler,
//! eine Änderung kopiert nur das betroffene Blatt. So bleibt der bestätigte
//! Stand unverändert lesbar, während der nächste Schritt oder der
//! Speicherschreiber mit einer eigenen Fassung arbeitet. Der Vergleich zweier
//! Fassungen überspringt gemeinsame Blätter.

use std::cmp::Ordering;
use std::ops::{Bound, RangeBounds};
use std::sync::Arc;

use crate::kodierung::{Entpacker, Gelesen, Kodiert, Lesefehler, Packer};
use crate::pruefsumme::Pruefsumme;

/// Ab dieser Zahl teilt sich ein Blatt.
const BLATT_MAX: usize = 48;

/// Wert einer [`Karte`].
pub trait Wert: Kodiert + Clone {
    /// Schreibt den Wert im Vergleich zum alten Stand, den der Leser hat.
    fn schreiben_gegen(&self, alt: Option<&Self>, p: &mut Packer) {
        let _ = alt;
        self.schreiben(p);
    }

    fn lesen_gegen(alt: Option<&Self>, e: &mut Entpacker) -> Gelesen<Self> {
        let _ = alt;
        Self::lesen(e)
    }

    /// Bytes für die Prüfsumme. Grosse Werte setzen hier ihre eigene Summe ein.
    fn pruefform(&self, p: &mut Packer) {
        self.schreiben(p);
    }
}

#[derive(Clone, Debug)]
struct Eintrag<K, V> {
    k: K,
    v: V,
    summe: u128,
}

type Blatt<K, V> = Vec<Eintrag<K, V>>;

#[derive(Clone, Debug)]
struct Zeiger<K, V> {
    /// Kleinster Schlüssel des Blatts. Er steht hier noch einmal, damit die
    /// Suche nicht jedes Blatt anfassen muss.
    erster: K,
    blatt: Arc<Blatt<K, V>>,
}

#[derive(Clone, Debug)]
pub struct Karte<K, V> {
    blaetter: Arc<Vec<Zeiger<K, V>>>,
    anzahl: usize,
    summe: u128,
}

impl<K, V> Default for Karte<K, V> {
    fn default() -> Self {
        Self {
            blaetter: Arc::default(),
            anzahl: 0,
            summe: 0,
        }
    }
}

impl<K: Kodiert + Ord + Copy, V: Wert> Karte<K, V> {
    #[must_use]
    pub const fn anzahl(&self) -> usize {
        self.anzahl
    }

    #[must_use]
    pub const fn leer(&self) -> bool {
        self.anzahl == 0
    }

    /// Summe über alle Einträge. Sie hängt nur vom Inhalt ab, nicht von der
    /// Reihenfolge der Änderungen, und wird laufend nachgeführt.
    #[must_use]
    pub const fn pruefsumme(&self) -> Pruefsumme {
        Pruefsumme(self.summe)
    }

    /// Blatt, in dem `k` steht oder stehen müsste.
    fn blatt(&self, k: &K) -> usize {
        self.blaetter
            .partition_point(|z| z.erster <= *k)
            .saturating_sub(1)
    }

    #[must_use]
    pub fn holen(&self, k: &K) -> Option<&V> {
        let blatt = &self.blaetter.get(self.blatt(k))?.blatt;
        let i = blatt.binary_search_by(|e| e.k.cmp(k)).ok()?;
        Some(&blatt[i].v)
    }

    #[must_use]
    pub fn enthaelt(&self, k: &K) -> bool {
        self.holen(k).is_some()
    }

    /// Setzt einen Wert und gibt den alten zurück.
    pub fn setzen(&mut self, k: K, v: V) -> Option<V> {
        let summe = eintragssumme(&k, &v);
        self.summe = self.summe.wrapping_add(summe);
        let i = self.blatt(&k);
        let blaetter = Arc::make_mut(&mut self.blaetter);
        let neu = Eintrag { k, v, summe };
        let Some(zeiger) = blaetter.get_mut(i) else {
            blaetter.push(Zeiger {
                erster: k,
                blatt: Arc::new(vec![neu]),
            });
            self.anzahl = 1;
            return None;
        };
        let blatt = Arc::make_mut(&mut zeiger.blatt);
        match blatt.binary_search_by(|e| e.k.cmp(&k)) {
            Ok(j) => {
                let alt = std::mem::replace(&mut blatt[j], neu);
                self.summe = self.summe.wrapping_sub(alt.summe);
                Some(alt.v)
            }
            Err(j) => {
                blatt.insert(j, neu);
                self.anzahl += 1;
                zeiger.erster = blatt[0].k;
                if blatt.len() > BLATT_MAX {
                    // Fortlaufende Kennungen füllen immer das letzte Blatt.
                    // Dort bleibt es beim Teilen fast voll.
                    let ab = if j + 1 == blatt.len() {
                        BLATT_MAX - 4
                    } else {
                        BLATT_MAX / 2
                    };
                    let hinten = blatt.split_off(ab);
                    blaetter.insert(
                        i + 1,
                        Zeiger {
                            erster: hinten[0].k,
                            blatt: Arc::new(hinten),
                        },
                    );
                }
                None
            }
        }
    }

    pub fn entfernen(&mut self, k: &K) -> Option<V> {
        let i = self.blatt(k);
        let j = self
            .blaetter
            .get(i)?
            .blatt
            .binary_search_by(|e| e.k.cmp(k))
            .ok()?;
        let blaetter = Arc::make_mut(&mut self.blaetter);
        let blatt = Arc::make_mut(&mut blaetter[i].blatt);
        let alt = blatt.remove(j);
        if let Some(e) = blatt.first() {
            blaetter[i].erster = e.k;
            // Kleine Nachbarn verschmelzen, sonst bliebe nach vielem Löschen
            // je Blatt nur ein Eintrag übrig.
            if blaetter[i].blatt.len() < BLATT_MAX / 4
                && let Some(n) = blaetter.get(i + 1)
                && n.blatt.len() < BLATT_MAX / 2
            {
                let n = blaetter.remove(i + 1);
                Arc::make_mut(&mut blaetter[i].blatt).extend(n.blatt.iter().cloned());
            }
        } else {
            blaetter.remove(i);
        }
        self.anzahl -= 1;
        self.summe = self.summe.wrapping_sub(alt.summe);
        Some(alt.v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.blaetter
            .iter()
            .flat_map(|z| z.blatt.iter().map(|e| (&e.k, &e.v)))
    }

    /// Einträge eines Schlüsselbereichs in Reihenfolge.
    pub fn bereich<R: RangeBounds<K>>(
        &self,
        r: R,
    ) -> impl Iterator<Item = (&K, &V)> + use<'_, K, V, R> {
        let (i, j) = match r.start_bound() {
            Bound::Unbounded => (0, 0),
            Bound::Included(k) | Bound::Excluded(k) => {
                let i = self.blatt(k);
                let aus = matches!(r.start_bound(), Bound::Excluded(_));
                let j = self.blaetter.get(i).map_or(0, |z| {
                    z.blatt
                        .partition_point(|e| if aus { e.k <= *k } else { e.k < *k })
                });
                (i, j)
            }
        };
        self.blaetter[i.min(self.blaetter.len())..]
            .iter()
            .flat_map(|z| &**z.blatt)
            .skip(j)
            .map(|e| (&e.k, &e.v))
            .take_while(move |(k, _)| match r.end_bound() {
                Bound::Unbounded => true,
                Bound::Included(e) => *k <= e,
                Bound::Excluded(e) => *k < e,
            })
    }

    /// Ruft `f(schlüssel, alt, neu)` für jeden Eintrag auf, der sich zwischen
    /// `alt` und `self` unterscheidet, in Reihenfolge der Schlüssel.
    pub fn unterschiede<'a>(
        &'a self,
        alt: &'a Self,
        mut f: impl FnMut(&'a K, Option<&'a V>, Option<&'a V>),
    ) {
        let (a, b) = (&alt.blaetter[..], &self.blaetter[..]);
        let ((mut ai, mut aj), (mut bi, mut bj)) = ((0, 0), (0, 0));
        loop {
            if aj == 0
                && bj == 0
                && let (Some(x), Some(y)) = (a.get(ai), b.get(bi))
                && Arc::ptr_eq(&x.blatt, &y.blatt)
            {
                (ai, bi) = (ai + 1, bi + 1);
                continue;
            }
            let x = a.get(ai).map(|z| &z.blatt[aj]);
            let y = b.get(bi).map(|z| &z.blatt[bj]);
            let ordnung = match (x, y) {
                (None, None) => return,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(x), Some(y)) => x.k.cmp(&y.k),
            };
            match (x, y) {
                (Some(x), Some(y)) if ordnung.is_eq() => {
                    if x.summe != y.summe {
                        f(&x.k, Some(&x.v), Some(&y.v));
                    }
                }
                (Some(x), _) if ordnung.is_lt() => f(&x.k, Some(&x.v), None),
                (_, Some(y)) => f(&y.k, None, Some(&y.v)),
                _ => unreachable!(),
            }
            if ordnung.is_le() {
                aj += 1;
                if aj == a[ai].blatt.len() {
                    (ai, aj) = (ai + 1, 0);
                }
            }
            if ordnung.is_ge() {
                bj += 1;
                if bj == b[bi].blatt.len() {
                    (bi, bj) = (bi + 1, 0);
                }
            }
        }
    }

    /// Schreibt alles, was `alt` zu `self` macht.
    pub fn unterschied_schreiben(&self, alt: &Self, p: &mut Packer) {
        let (mut weg, mut gesetzt) = (Vec::new(), Vec::new());
        self.unterschiede(alt, |k, a, n| match n {
            None => weg.push(*k),
            Some(n) => gesetzt.push((*k, a, n)),
        });
        p.liste(&weg);
        p.zahl(gesetzt.len() as u64);
        for (k, a, n) in gesetzt {
            k.schreiben(p);
            n.schreiben_gegen(a, p);
        }
    }

    /// Liest eine Änderung und meldet jeden Eintrag an `f`, `None` für weg.
    /// Mehr als `hoechstens` neue oder geänderte sind ein Fehler.
    pub fn unterschied_lesen(
        &self,
        e: &mut Entpacker,
        hoechstens: usize,
        mut f: impl FnMut(K, Option<V>),
    ) -> Gelesen<()> {
        // Löschen lässt sich nur, was da ist, und das nur einmal. Der erste
        // andere Schlüssel bricht ab, bevor eine lange Liste Speicher füllt.
        let mut vorher = None;
        for _ in 0..e.laenge(e.rest().len())? {
            let k = K::lesen(e)?;
            if vorher.is_some_and(|v| v >= k) || !self.enthaelt(&k) {
                return Err(Lesefehler::Ungueltig("Schlüssel"));
            }
            vorher = Some(k);
            f(k, None);
        }
        let zahl = e.laenge(e.rest().len())?;
        if zahl > hoechstens {
            return Err(ZU_VIELE);
        }
        for _ in 0..zahl {
            let k = K::lesen(e)?;
            let v = V::lesen_gegen(self.holen(&k), e)?;
            f(k, Some(v));
        }
        Ok(())
    }
}

/// Mehr Einträge, als der Leser annimmt.
pub(crate) const ZU_VIELE: Lesefehler = Lesefehler::Ungueltig("zu viele Einträge");

fn eintragssumme<K: Kodiert, V: Wert>(k: &K, v: &V) -> u128 {
    let mut p = Packer::default();
    k.schreiben(&mut p);
    let saat = p.0.len() as u64;
    v.pruefform(&mut p);
    Pruefsumme::von(saat, &p.0).0
}

impl Wert for u64 {}
impl Wert for i128 {}
impl Wert for crate::raum::Bezug {}
