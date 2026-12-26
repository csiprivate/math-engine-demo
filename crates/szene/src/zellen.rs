//! Welche ruhenden Dinge beisammenliegen, und was davon schon auf der Karte steht.
//!
//! Wer Dinge zeichnet, die meist liegen, fasst sie nach Zellen zusammen, damit je Bild nur
//! Zellen Arbeit machen und nie ein einzelnes Ding. Dieses Modul führt nur Buch. Was ein Ding
//! ist, wie eine Zelle auf die Karte kommt und wie sie gezeichnet wird, weiss der Aufrufer.
//!
//! Schläft ein Ding ein, kommt es mit [`Zellen::legen`] in seine Zelle, wacht es auf, nimmt
//! [`Zellen::nehmen`] es heraus. Beides betrifft nur diese eine Zelle: Sie ist danach offen, bis
//! [`Zellen::gebaut`] meldet, dass sie wieder auf der Karte steht. So lange stehen ihre Dinge
//! unter [`Zellen::einzeln`], und der Aufrufer zeichnet sie wie alles, was sich bewegt.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::Hash,
    ops::RangeBounds,
};

/// Eine Zelle mit ihren Dingen `L`. `B` ist, was von ihr auf der Karte steht.
pub struct Zelle<S, D, L, B> {
    pub schluessel: S,
    pub dinge: Vec<(D, L)>,
    /// `None`, solange sie offen ist
    pub bau: Option<B>,
}

/// `D` nennt ein Ding, `S` seine Zelle.
pub struct Zellen<S, D, L, B> {
    alle: Vec<Option<Zelle<S, D, L, B>>>,
    platz: HashMap<S, usize>,
    liegt_in: HashMap<D, usize>,
    einzeln: BTreeSet<D>,
    offen: BTreeSet<usize>,
}

impl<S, D, L, B> Default for Zellen<S, D, L, B> {
    fn default() -> Self {
        Self {
            alle: Vec::new(),
            platz: HashMap::new(),
            liegt_in: HashMap::new(),
            einzeln: BTreeSet::new(),
            offen: BTreeSet::new(),
        }
    }
}

impl<S: Copy + Eq + Hash + Ord, D: Copy + Eq + Hash + Ord, L, B> Zellen<S, D, L, B> {
    /// Verteilt alles neu. `dinge` ohne Zelle bewegen sich. In jeder Zelle liegen sie nach
    /// `folge`. Ob dort dasselbe liegt wie zuvor, sagt `gleich`, dann bleibt ihr Bau. Nennt die Bauten, die niemand mehr braucht.
    pub fn verteilen(
        &mut self,
        dinge: impl Iterator<Item = (D, Option<(S, L)>)>,
        folge: impl Fn(&L) -> u64,
        gleich: impl Fn(&L, &L) -> bool,
    ) -> Vec<B> {
        let mut neu: BTreeMap<S, Vec<(D, L)>> = BTreeMap::new();
        self.einzeln.clear();
        for (d, wo) in dinge {
            // Bis eine Zelle steht, gilt es als einzeln.
            self.einzeln.insert(d);
            if let Some((s, l)) = wo {
                neu.entry(s).or_default().push((d, l));
            }
        }
        let alte = std::mem::take(&mut self.alle).into_iter().flatten();
        let mut alte: HashMap<S, _> = alte.map(|z| (z.schluessel, z)).collect();
        self.platz.clear();
        self.liegt_in.clear();
        self.offen.clear();
        let mut weg = Vec::new();
        for (nr, (schluessel, mut dinge)) in neu.into_iter().enumerate() {
            dinge.sort_by_key(|(_, l)| folge(l));
            let mut bau = None;
            if let Some(z) = alte.remove(&schluessel) {
                let mut paare = z.dinge.iter().zip(&dinge);
                let da = z.dinge.len() == dinge.len() && paare.all(|(a, b)| gleich(&a.1, &b.1));
                if da {
                    bau = z.bau;
                } else {
                    weg.extend(z.bau);
                }
            }
            self.platz.insert(schluessel, nr);
            for (d, _) in &dinge {
                self.liegt_in.insert(*d, nr);
                if bau.is_some() {
                    self.einzeln.remove(d);
                }
            }
            if bau.is_none() {
                self.offen.insert(nr);
            }
            self.alle.push(Some(Zelle {
                schluessel,
                dinge,
                bau,
            }));
        }
        weg.extend(alte.into_values().filter_map(|z| z.bau));
        weg
    }

    /// Ein Ding schläft ein. Nennt den Bau, der damit nicht mehr gilt. `folge` wie bei
    /// [`Self::verteilen`].
    pub fn legen(&mut self, d: D, s: S, l: L, folge: impl Fn(&L) -> u64) -> Option<B> {
        debug_assert!(!self.liegt_in.contains_key(&d));
        let nr = *self.platz.entry(s).or_insert_with(|| {
            let frei = self.alle.iter().position(Option::is_none);
            frei.unwrap_or_else(|| {
                self.alle.push(None);
                self.alle.len() - 1
            })
        });
        let z = self.alle[nr].get_or_insert_with(|| Zelle {
            schluessel: s,
            dinge: Vec::new(),
            bau: None,
        });
        let ab = z.dinge.partition_point(|(_, da)| folge(da) <= folge(&l));
        z.dinge.insert(ab, (d, l));
        self.liegt_in.insert(d, nr);
        self.einzeln.insert(d);
        self.oeffnen(nr)
    }

    /// Ein Ding wacht auf. Nennt den Bau, der damit nicht mehr gilt.
    pub fn nehmen(&mut self, d: D) -> Option<B> {
        self.einzeln.insert(d);
        let nr = self.liegt_in.remove(&d)?;
        let bau = self.oeffnen(nr);
        if let Some(z) = &mut self.alle[nr] {
            z.dinge.retain(|(da, _)| *da != d);
            if z.dinge.is_empty() {
                self.platz.remove(&z.schluessel);
                self.alle[nr] = None;
                self.offen.remove(&nr);
            }
        }
        bau
    }

    fn oeffnen(&mut self, nr: usize) -> Option<B> {
        self.offen.insert(nr);
        let z = self.alle[nr].as_mut()?;
        let bau = z.bau.take();
        if bau.is_some() {
            self.einzeln.extend(z.dinge.iter().map(|(d, _)| *d));
        }
        bau
    }

    /// Die Zelle steht auf der Karte.
    pub fn gebaut(&mut self, nr: usize, bau: B) {
        if let Some(z) = &mut self.alle[nr] {
            z.bau = Some(bau);
            self.offen.remove(&nr);
            for (d, _) in &z.dinge {
                self.einzeln.remove(d);
            }
        }
    }

    /// Eine Zelle, die noch nicht auf der Karte steht
    #[must_use]
    pub fn offene(&self) -> Option<usize> {
        self.offen.first().copied()
    }

    /// Dinge, die ihren eigenen Aufruf brauchen: Sie bewegen sich, oder ihre Zelle ist offen.
    pub fn einzeln(&self, bereich: impl RangeBounds<D>) -> impl Iterator<Item = D> {
        self.einzeln.range(bereich).copied()
    }

    /// Steht dieses Ding in einer Zelle auf der Karte?
    #[must_use]
    pub fn zeigt(&self, d: D) -> bool {
        self.liegt_in.contains_key(&d) && !self.einzeln.contains(&d)
    }

    #[must_use]
    pub fn zelle(&self, nr: usize) -> Option<&Zelle<S, D, L, B>> {
        self.alle.get(nr)?.as_ref()
    }

    pub fn zellen(&self) -> impl Iterator<Item = (usize, &Zelle<S, D, L, B>)> {
        let alle = self.alle.iter().enumerate();
        alle.filter_map(|(nr, z)| Some((nr, z.as_ref()?)))
    }

    pub fn zellen_mut(&mut self) -> impl Iterator<Item = &mut Zelle<S, D, L, B>> {
        self.alle.iter_mut().flatten()
    }
}
