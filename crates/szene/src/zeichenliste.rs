//! Liste und Netze des gemeinsamen Zeichenwegs, siehe `docs/recherche/zeichenweg.md`.
//!
//! Ein Paket legt seine Netze in ein [`Netzlager`] und seine Teile in ein
//! [`Wachsend`](grafik::lager::Wachsend) mit einem Eintrag je Platz. Je Bild trägt es in eine
//! [`Zeichenliste`] ein, welche Plätze in welcher Ansicht zu sehen sind. Teile mit demselben Netz
//! und benachbarten Plätzen ergeben zusammen einen Aufruf.
//!
//! Im Shader ist `instance_index` der Platz. Als Gruppe im Kennungspuffer dient die erste eigene
//! Nummer plus Platz, `Oberflaeche::gruppen` nennt darum das Ende der Plätze. Ein Platz zeigt
//! höchstens [`DREIECKE_JE_STUECK`] Dreiecke, ein grösseres Netz braucht je Stück einen eigenen.
//!
//! Noch füllt der Prozessor die Liste. Der Aufbau ist schon der, den später die Karte schreibt.

use std::{marker::PhantomData, ops::Range};

use bytemuck::{Pod, Zeroable};
use grafik::{Geraet, lager::Wachsend, wgpu};
use kern::waechter::Folge;

/// So viele Dreiecke hat eine Gruppe im Renderingplan, Abschnitt 33.
pub const DREIECKE_JE_STUECK: u32 = 128;
const INDIZES_JE_STUECK: u32 = 3 * DREIECKE_JE_STUECK;

/// Ein Zeichenaufruf, wie ihn `draw_indexed_indirect` liest.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct Befehl {
    pub indizes: u32,
    pub instanzen: u32,
    pub index_ab: u32,
    pub ecke_ab: i32,
    pub platz_ab: u32,
}

/// Teil eines Netzes, den ein Platz zeigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stueck {
    pub indizes: u32,
    pub index_ab: u32,
    pub ecke_ab: i32,
}

/// Ein Netz in einem [`Netzlager`]. Wer es nicht mehr braucht, gibt es dort zurück.
#[derive(Debug, PartialEq, Eq)]
pub struct Netz {
    ecken: Range<u32>,
    indizes: Range<u32>,
}

impl Netz {
    /// Stücke in der Reihenfolge der Indizes.
    pub fn stuecke(&self) -> impl ExactSizeIterator<Item = Stueck> + use<> {
        let (ecke_ab, bis) = (self.ecken.start as i32, self.indizes.end);
        let schritte = self.indizes.clone().step_by(INDIZES_JE_STUECK as usize);
        schritte.map(move |ab| Stueck {
            indizes: INDIZES_JE_STUECK.min(bis - ab),
            index_ab: ab,
            ecke_ab,
        })
    }
}

/// Netze eines Pakets in einem Ecken- und einem Indexpuffer. `E` ist eine Ecke auf der Karte.
pub struct Netzlager<E> {
    ecken: Wachsend,
    indizes: Wachsend,
    ecke: PhantomData<E>,
}

impl<E: Pod> Netzlager<E> {
    /// Je Puffer sein Name und der seiner Stelle beim Wächter. Der Name gehört auch in die
    /// Liste `VERBLEIB` des Pakets.
    #[must_use]
    #[track_caller]
    pub fn neu(g: &Geraet, ecken: [&'static str; 2], indizes: [&'static str; 2]) -> Self {
        Self {
            ecken: Wachsend::neu::<E>(g, ecken, "Ecken", Folge::Vertagt, &[]),
            indizes: Wachsend::neu_fuer_indizes(g, indizes, Folge::Vertagt),
            ecke: PhantomData,
        }
    }

    /// Nimmt ein Netz auf. Die Indizes zählen ab seiner ersten Ecke. Danach ist neu zu binden,
    /// die Puffer können gewachsen sein. `None`: Die Karte fasst es nicht.
    #[track_caller]
    pub fn aufnehmen(&mut self, g: &Geraet, ecken: &[E], indizes: &[u32]) -> Option<Netz> {
        debug_assert!(indizes.len().is_multiple_of(3));
        debug_assert!(indizes.iter().all(|i| (*i as usize) < ecken.len()));
        let ecke_ab = self.ecken.ablegen(g, ecken, i32::MAX as u64)?;
        let zahl = ecken.len() as u32;
        let Some(index_ab) = self.indizes.ablegen(g, indizes, u64::from(u32::MAX)) else {
            self.ecken.geben(ecke_ab, zahl);
            return None;
        };
        Some(Netz {
            ecken: ecke_ab..ecke_ab + zahl,
            indizes: index_ab..index_ab + indizes.len() as u32,
        })
    }

    /// Gibt den Platz zurück. In der nächsten Liste darf das Netz nicht mehr stehen.
    pub fn freigeben(&mut self, netz: Netz) {
        self.ecken.geben(netz.ecken.start, netz.ecken.len() as u32);
        self.indizes
            .geben(netz.indizes.start, netz.indizes.len() as u32);
    }

    #[must_use]
    pub fn ecken(&self) -> &wgpu::Buffer {
        self.ecken.puffer()
    }

    #[must_use]
    pub fn indizes(&self) -> &wgpu::Buffer {
        self.indizes.puffer()
    }
}

/// Last einer Ansicht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Last {
    pub befehle: u32,
    pub instanzen: u64,
    pub dreiecke: u64,
}

/// Was in jeder Ansicht zu zeichnen ist. Ansicht 0 ist das Bild, danach kommen die
/// Schattenstufen.
pub struct Zeichenliste {
    ansichten: Vec<Vec<Befehl>>,
    puffer: Wachsend,
    /// Was im Puffer steht, und wo darin jede Ansicht liegt.
    oben: Vec<Befehl>,
    bereiche: Vec<Range<u32>>,
}

impl Zeichenliste {
    /// `namen` wie bei [`Netzlager::neu`].
    #[must_use]
    #[track_caller]
    pub fn neu(g: &Geraet, namen: [&'static str; 2], ansichten: usize) -> Self {
        Self {
            ansichten: vec![Vec::new(); ansichten],
            puffer: Wachsend::neu::<Befehl>(g, namen, "Aufrufe", Folge::Verloren, &[]),
            oben: Vec::new(),
            bereiche: vec![0..0; ansichten],
        }
    }

    /// Beginnt eine Ansicht neu. Die anderen bleiben, wie sie sind.
    pub fn leeren(&mut self, ansicht: usize) {
        self.ansichten[ansicht].clear();
    }

    /// Zeigt `stueck` an jedem dieser Plätze. Folgen die Plätze auf den vorigen Eintrag mit
    /// demselben Stück, wächst nur dessen Zahl.
    pub fn eintragen(&mut self, ansicht: usize, stueck: Stueck, plaetze: Range<u32>) {
        if plaetze.is_empty() || stueck.indizes == 0 {
            return;
        }
        let neu = Befehl {
            indizes: stueck.indizes,
            instanzen: plaetze.len() as u32,
            index_ab: stueck.index_ab,
            ecke_ab: stueck.ecke_ab,
            platz_ab: plaetze.start,
        };
        let liste = &mut self.ansichten[ansicht];
        if let Some(b) = liste.last_mut()
            && (b.indizes, b.index_ab, b.ecke_ab) == (neu.indizes, neu.index_ab, neu.ecke_ab)
            && b.platz_ab + b.instanzen == neu.platz_ab
        {
            b.instanzen += neu.instanzen;
        } else {
            liste.push(neu);
        }
    }

    /// Bringt die Liste auf die Karte, wenn sich etwas geändert hat. Gehört einmal je Bild vor
    /// das Zeichnen.
    #[track_caller]
    pub fn hochladen(&mut self, g: &Geraet) {
        if self.ansichten.iter().flatten().eq(&self.oben) && self.grenzen_stimmen() {
            return;
        }
        self.oben.clear();
        for (liste, bereich) in self.ansichten.iter().zip(&mut self.bereiche) {
            let ab = self.oben.len() as u32;
            self.oben.extend(liste);
            *bereich = ab..self.oben.len() as u32;
        }
        if !self.puffer.ersetzen(g, &self.oben) {
            self.oben.clear();
            self.bereiche.fill(0..0);
        }
    }

    fn grenzen_stimmen(&self) -> bool {
        let mut laengen = self.ansichten.iter().zip(&self.bereiche);
        laengen.all(|(l, b)| l.len() == b.len())
    }

    /// Zeichnet eine Ansicht. Pipeline, Gruppen und der Indexpuffer mit `Uint32` sind gebunden.
    pub fn zeichnen(&self, durchlauf: &mut wgpu::RenderPass<'_>, ansicht: usize) {
        let b = &self.bereiche[ansicht];
        if !b.is_empty() {
            let ab = u64::from(b.start) * size_of::<Befehl>() as u64;
            durchlauf.multi_draw_indexed_indirect(self.puffer.puffer(), ab, b.len() as u32);
        }
    }

    #[must_use]
    pub fn last(&self, ansicht: usize) -> Last {
        let liste = &self.ansichten[ansicht];
        liste.iter().fold(Last::default(), |l, b| Last {
            befehle: l.befehle + 1,
            instanzen: l.instanzen + u64::from(b.instanzen),
            dreiecke: l.dreiecke + u64::from(b.instanzen) * u64::from(b.indizes / 3),
        })
    }
}
