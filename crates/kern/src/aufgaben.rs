//! Rechenarbeit auf mehrere Kerne verteilen, mit gleichem Ergebnis bei jeder Zahl von
//! Kernen.
//!
//! Hier steht nur, was verteilt wird. Wer rechnet, sagt eine [`Laufzeit`]. Ohne sie läuft
//! alles der Reihe nach auf dem Aufrufer, das ist die Referenz. Im Spiel setzt das Paket
//! `fadenwerk` oneTBB ein.
//!
//! Die Blöcke stehen fest: Block `b` umfasst immer `b * koernung .. (b + 1) * koernung`.
//! Jeder läuft genau einmal, in beliebiger Folge. Ein Block schreibt nur in seinen eigenen
//! Bereich und liest nichts, was ein anderer schreibt. Zur Prüfung gibt es
//! [`Aufgaben::umgekehrt`].
//!
//! Verboten sind:
//! - ein Block oder Auftrag, der auf einen anderen Auftrag wartet,
//! - eine Sperre, die der Aufrufer über [`Aufgaben::bereiche`] oder [`Auftrag::holen`]
//!   hält und die ein Block oder Auftrag braucht,
//! - Entscheidungen nach Faden oder Uhr.

use crate::richtwert;
use std::{
    any::Any,
    cell::Cell,
    ops::Range,
    panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};

/// Wofür gerechnet wird. Wer wartet, hilft nur bei Arbeit derselben Art mit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arena {
    Welt,
    Bild,
    /// Für [`Aufgaben::starten`] und [`crate::nebenbei`]. Bekommt wenige Kerne und fehlt auf
    /// kleinen Rechnern. Blöcke verteilt hier nur, wer selbst schon im Hintergrund rechnet.
    Hintergrund,
}

pub type Arbeit = Box<dyn FnOnce() + Send>;

/// Verteilt Arbeit. Die übergebenen Funktionen brechen nie ab, das fängt [`Aufgaben`] ab.
pub trait Laufzeit: Send + Sync {
    /// Höchstzahl der Kerne, die gleichzeitig rechnen, den Aufrufer eingeschlossen.
    fn teilnehmer(&self) -> usize;

    /// Ruft `teil` so auf, dass jede Nummer unter `zahl` genau einmal vorkommt, und kehrt
    /// erst danach zurück.
    fn bloecke(&self, arena: Arena, zahl: usize, teil: &(dyn Fn(Range<usize>) + Sync));

    /// Ruft `daneben` genau einmal auf, während `hier` auf dem Faden des Aufrufers läuft,
    /// und kehrt zurück, wenn beide fertig sind.
    fn neben(&self, arena: Arena, daneben: &(dyn Fn() + Sync), hier: &mut dyn FnMut()) {
        let _ = arena;
        hier();
        daneben();
    }

    /// Führt `arbeit` irgendwann aus, ohne den Aufrufer aufzuhalten. Lässt sie fallen,
    /// wenn dafür niemand da ist.
    fn einreihen(&self, arena: Arena, arbeit: Arbeit);
}

static IM_SPIEL: OnceLock<&'static dyn Laufzeit> = OnceLock::new();

/// Legt fest, wer im ganzen Programm rechnet. Nur der erste Aufruf zählt.
pub fn einsetzen(laufzeit: &'static dyn Laufzeit) -> bool {
    IM_SPIEL.set(laufzeit).is_ok()
}

thread_local! {
    /// Für welche Arena dieser Faden gerade einen Block rechnet.
    static IM_BLOCK: Cell<Option<Arena>> = const { Cell::new(None) };
    /// Belegt, solange dieser Faden für [`gemessen`] rechnet, aber nicht in einem Block.
    static MESSUNG: Cell<Option<Rechenzeit>> = const { Cell::new(None) };
}

/// Wie sich die Dauer einer Arbeit zusammensetzt, siehe [`gemessen`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rechenzeit {
    pub gesamt: Duration,
    /// Davon in [`Aufgaben::bereiche`] mit mehr als einem Block, wo andere helfen konnten.
    pub verteilt: Duration,
    pub laengster_block: Duration,
}

/// Führt `arbeit` aus und misst sie samt den Blöcken, die sie selbst verteilt. Nur für
/// Wächter und Protokoll, kein Ergebnis darf davon abhängen.
pub fn gemessen<T>(arbeit: impl FnOnce() -> T) -> (T, Rechenzeit) {
    let vorher = MESSUNG.replace(Some(Rechenzeit::default()));
    let beginn = Instant::now();
    let ergebnis = arbeit();
    let gesamt = beginn.elapsed();
    let zeit = MESSUNG.replace(vorher).unwrap_or_default();
    (ergebnis, Rechenzeit { gesamt, ..zeit })
}

/// Merkt sich, dass dieser Faden gerade für `arena` rechnet.
pub(crate) fn im_block<R>(arena: Arena, arbeit: impl FnOnce() -> R) -> R {
    let vorher = IM_BLOCK.replace(Some(arena));
    let ergebnis = arbeit();
    IM_BLOCK.set(vorher);
    ergebnis
}

fn sperren<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Verteilt Arbeit einer [`Arena`].
#[derive(Clone, Copy)]
pub struct Aufgaben<'a> {
    laufzeit: Option<&'a dyn Laufzeit>,
    arena: Arena,
    umgekehrt: bool,
}

/// Was im Spiel rechnet, ohne [`einsetzen`] der Aufrufer allein.
#[must_use]
pub fn im_spiel(arena: Arena) -> Aufgaben<'static> {
    Aufgaben {
        laufzeit: IM_SPIEL.get().copied(),
        arena,
        umgekehrt: false,
    }
}

impl Aufgaben<'static> {
    /// Alles der Reihe nach auf dem Aufrufer.
    #[must_use]
    pub const fn direkt() -> Self {
        Self {
            laufzeit: None,
            arena: Arena::Bild,
            umgekehrt: false,
        }
    }

    /// Wie [`Self::direkt`], aber vom letzten Block zum ersten. Kommt etwas anderes heraus,
    /// hängen die Blöcke voneinander ab.
    #[must_use]
    pub const fn umgekehrt() -> Self {
        Self {
            laufzeit: None,
            arena: Arena::Bild,
            umgekehrt: true,
        }
    }
}

impl<'a> Aufgaben<'a> {
    #[must_use]
    pub fn mit(laufzeit: &'a dyn Laufzeit, arena: Arena) -> Self {
        Self {
            laufzeit: Some(laufzeit),
            arena,
            umgekehrt: false,
        }
    }

    #[must_use]
    pub fn teilnehmer(&self) -> usize {
        self.laufzeit.map_or(1, Laufzeit::teilnehmer)
    }

    pub(crate) fn laufzeit(&self) -> Option<&'a dyn Laufzeit> {
        self.laufzeit
    }

    fn darf_warten(&self) -> bool {
        match (self.arena, IM_BLOCK.get()) {
            // Von aussen wartet niemand auf den Hintergrund. Wer dort rechnet, darf teilen.
            (Arena::Hintergrund, block) => block == Some(Arena::Hintergrund),
            (_, block) => block.is_none_or(|a| a == self.arena),
        }
    }

    /// Ruft `block` für jeden Block von `0..anzahl` genau einmal und kehrt erst danach
    /// zurück. Blöcke dürfen selbst wieder verteilen, in derselben Arena. In einer anderen
    /// rechnet der Faden dann alles selbst.
    ///
    /// Wer in einem Block wieder verteilt, rechnet beim Warten vielleicht einen anderen
    /// Block. Eine Sperre darf er dabei nicht halten.
    ///
    /// # Panics
    ///
    /// Bei Körnung 0, und wenn ein Block abbrach. Die übrigen laufen dann trotzdem zu
    /// Ende, und der Abbruch mit der kleinsten Nummer kommt beim Aufrufer an.
    pub fn bereiche(
        &self,
        anzahl: usize,
        koernung: usize,
        block: impl Fn(usize, Range<usize>) + Sync,
    ) {
        assert!(koernung > 0, "Körnung 0 ergibt keine Blöcke");
        let zahl = anzahl.div_ceil(koernung);
        let abbruch: Mutex<Option<(usize, Box<dyn Any + Send>)>> = Mutex::new(None);
        // Fehlt, wenn niemand misst. In den Blöcken misst dieser Faden nicht noch einmal.
        let messung = MESSUNG.take().map(|m| (m, Instant::now()));
        let laengster = AtomicU64::new(0);
        let einer = |b: usize| {
            let beginn = messung.is_some().then(Instant::now);
            let von = b * koernung;
            let bis = anzahl.min(von.saturating_add(koernung));
            let vorher = IM_BLOCK.replace(Some(self.arena));
            let ergebnis = catch_unwind(AssertUnwindSafe(|| block(b, von..bis)));
            IM_BLOCK.set(vorher);
            if let Some(t) = beginn {
                let ns = u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX);
                laengster.fetch_max(ns, Relaxed);
            }
            if let Err(grund) = ergebnis {
                let mut a = sperren(&abbruch);
                if a.as_ref().is_none_or(|(n, _)| b < *n) {
                    *a = Some((b, grund));
                }
            }
        };
        match self.laufzeit {
            Some(l) if zahl > 1 && self.darf_warten() => {
                l.bloecke(self.arena, zahl, &|teil| teil.for_each(&einer));
            }
            _ if self.umgekehrt => (0..zahl).rev().for_each(einer),
            _ => (0..zahl).for_each(einer),
        }
        if let Some((mut m, beginn)) = messung {
            if zahl > 1 {
                m.verteilt += beginn.elapsed();
                let laengster = Duration::from_nanos(laengster.into_inner());
                m.laengster_block = m.laengster_block.max(laengster);
            }
            MESSUNG.set(Some(m));
        }
        let abbruch = abbruch.into_inner();
        if let Some((_, grund)) = abbruch.unwrap_or_else(PoisonError::into_inner) {
            resume_unwind(grund);
        }
    }

    /// Wie [`Self::bereiche`], mit den Ergebnissen in der Folge der Blöcke.
    pub fn sammeln<T: Send + Sync>(
        &self,
        anzahl: usize,
        koernung: usize,
        block: impl Fn(Range<usize>) -> T + Sync,
    ) -> Vec<T> {
        assert!(koernung > 0, "Körnung 0 ergibt keine Blöcke");
        let mut plaetze = Vec::new();
        plaetze.resize_with(anzahl.div_ceil(koernung), OnceLock::new);
        self.bereiche(anzahl, koernung, |b, bereich| {
            let neu = plaetze[b].set(block(bereich)).is_ok();
            assert!(neu, "Block {b} lief zweimal");
        });
        let fertig = plaetze.into_iter().map(OnceLock::into_inner);
        fertig.map(|p| p.expect("jeder Block lief")).collect()
    }

    /// Verändert `werte` in Blöcken, jeder bekommt nur seinen eigenen Teil und die Nummer
    /// seines ersten Werts.
    pub fn aendern<T: Send>(
        &self,
        werte: &mut [T],
        koernung: usize,
        block: impl Fn(usize, &mut [T]) + Sync,
    ) {
        assert!(koernung > 0, "Körnung 0 ergibt keine Blöcke");
        let anzahl = werte.len();
        let teile: Vec<_> = werte.chunks_mut(koernung).map(Mutex::new).collect();
        self.bereiche(anzahl, koernung, |b, bereich| {
            block(bereich.start, &mut sperren(&teile[b]));
        });
    }

    /// Rechnet beides, wenn möglich zugleich. `hier` läuft immer auf dem Faden des
    /// Aufrufers und darf darum Dinge anfassen, die nicht in andere Fäden dürfen.
    ///
    /// # Panics
    ///
    /// Wenn eines von beiden abbrach, erst nachdem auch das andere fertig ist.
    pub fn neben<A, B: Send>(
        &self,
        hier: impl FnOnce() -> A,
        daneben: impl FnOnce() -> B + Send,
    ) -> (A, B) {
        let (mut hier, mut a) = (Some(hier), None);
        let mut hier = || {
            a = hier.take().map(|h| catch_unwind(AssertUnwindSafe(h)));
        };
        let platz = Mutex::new((Some(daneben), None));
        let daneben = || {
            let arbeit = sperren(&platz).0.take();
            let vorher = IM_BLOCK.replace(Some(self.arena));
            let ergebnis = arbeit.map(|d| catch_unwind(AssertUnwindSafe(d)));
            IM_BLOCK.set(vorher);
            sperren(&platz).1 = ergebnis;
        };
        match self.laufzeit {
            Some(l) if self.darf_warten() && self.arena != Arena::Hintergrund => {
                l.neben(self.arena, &daneben, &mut hier);
            }
            _ if self.umgekehrt => {
                daneben();
                hier();
            }
            _ => {
                hier();
                daneben();
            }
        }
        let b = platz.into_inner().unwrap_or_else(PoisonError::into_inner).1;
        match (a.expect("lief"), b.expect("lief")) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(grund), _) | (_, Err(grund)) => resume_unwind(grund),
        }
    }

    /// Für [`crate::runden`]: `arbeit` fängt Abbrüche selbst. Ohne Helfer rechnet der Aufrufer.
    pub(crate) fn nur_einreihen(&self, arbeit: Arbeit) {
        match self.laufzeit {
            Some(l) if l.teilnehmer() > 1 => l.einreihen(self.arena, arbeit),
            _ => arbeit(),
        }
    }

    /// Lässt etwas rechnen, während der Aufrufer weitermacht, siehe [`Auftrag::holen`]. Im
    /// Hintergrund stattdessen [`crate::nebenbei`], sonst fehlt der Vortritt für Dringendes.
    #[track_caller]
    pub fn starten<T: Send + 'static>(
        &self,
        arbeit: impl FnOnce() -> T + Send + 'static,
    ) -> Auftrag<T> {
        let (senden, ankunft) = mpsc::channel();
        let wer = (self.arena == Arena::Hintergrund).then(Location::caller);
        let arbeit: Arbeit = Box::new(move || {
            let seit = Instant::now();
            // Wer das Ergebnis nicht mehr will, hat den Empfänger verworfen.
            let _ = senden.send(catch_unwind(AssertUnwindSafe(arbeit)));
            if let Some(wer) = wer {
                richtwert::fertig(wer, seit);
            }
        });
        let stelle: Stelle = Arc::new(Mutex::new(Some(arbeit)));
        if let Some(l) = self.laufzeit {
            let stelle = stelle.clone();
            l.einreihen(self.arena, Box::new(move || rechnen(&stelle)));
        }
        Auftrag { stelle, ankunft }
    }
}

/// Leer, sobald jemand angefangen hat.
type Stelle = Arc<Mutex<Option<Arbeit>>>;

fn rechnen(stelle: &Stelle) {
    let arbeit = sperren(stelle).take();
    if let Some(a) = arbeit {
        a();
    }
}

/// Ein Ergebnis, das vielleicht schon jemand rechnet.
pub struct Auftrag<T> {
    stelle: Stelle,
    ankunft: mpsc::Receiver<std::thread::Result<T>>,
}

impl<T> Auftrag<T> {
    /// Rechnet selbst, wenn noch niemand angefangen hat. Der Aufrufer wartet also nie auf
    /// Arbeit, die in einer Schlange steht.
    ///
    /// # Panics
    ///
    /// Wenn die Arbeit abbrach, mit demselben Grund.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 10: wartet auf einen Auftrag, den schon jemand rechnet"
    )]
    pub fn holen(self) -> T {
        rechnen(&self.stelle);
        match self.ankunft.recv().expect("jeder Auftrag antwortet") {
            Ok(wert) => wert,
            Err(grund) => resume_unwind(grund),
        }
    }
}
