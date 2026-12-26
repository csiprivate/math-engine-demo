//! Hintergrundarbeit in kleinen Stücken, auf die niemand wartet.
//!
//! Der Hintergrund hat wenige Kerne und nimmt sich, was zuerst kam. Läge eine lange Arbeit
//! dort am Stück, stünde alles andere so lange an. Eine [`Kette`] rechnet darum ein Stück und
//! stellt sich danach wieder hinten an, so kommt jeder reihum dran. Eine [`Reihe`] ist eine
//! Kette mit fester Zahl von Blöcken und einem Ergebnis je Block.
//!
//! Es gibt zwei Stufen. Dringend ist, worauf etwas mit fester Zeit wartet, etwa ein Bruch oder
//! der Umzug des Bereichs. Alles andere rechnet auf Vorrat voraus. Solange Dringendes ansteht
//! oder rechnet, stellt sich Vorrat nach seinem laufenden Stück beiseite. Die freien Kerne
//! helfen dann der dringenden Arbeit, wenn sie sich mit [`Aufgaben::bereiche`] teilt. Nach
//! jedem vierten dringenden Stück kommt trotzdem eines aus dem Vorrat dran, damit er nicht
//! verhungert. Ein Stück lässt sich nicht unterbrechen, es dauert darum nur wenige ms.
//! Längere nennt [`crate::richtwert`].
//!
//! Gibt es keinen Hintergrund, etwa auf kleinen Rechnern oder ohne [`einsetzen`], rechnet der
//! Aufrufer bei jedem Nachsehen ein Stück selbst. Es geht dann langsamer, aber immer weiter.
//!
//! [`einsetzen`]: crate::aufgaben::einsetzen

use crate::{
    aufgaben::{Arena, Aufgaben, Laufzeit, im_block, im_spiel},
    richtwert,
};
use std::{
    any::Any,
    collections::{BTreeMap, VecDeque},
    ops::Range,
    panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

fn sperren<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type Abbruch = Box<dyn Any + Send>;

/// So viele dringende Stücke kommen auf eines aus dem Vorrat, das warten musste.
const JE_VORRAT: usize = 4;

/// Was im Hintergrund vorgeht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stufe {
    Dringend,
    Vorrat,
}

struct Vortritt {
    /// So viele dringende Läufer stehen an oder rechnen.
    dringende: usize,
    /// Vorrat, der darum wartet, der älteste vorn.
    beiseite: VecDeque<(&'static dyn Laufzeit, Laeufer)>,
    /// Dringende Stücke, seit zuletzt eines aus dem Vorrat vorgelassen wurde.
    seither: usize,
    /// Seit wann dringende Läufer anstehen, je mit ihrer Nummer.
    stehen_an: BTreeMap<u64, Instant>,
    naechste: u64,
    laengste: Duration,
}

static VORTRITT: Mutex<Vortritt> = Mutex::new(Vortritt {
    dringende: 0,
    beiseite: VecDeque::new(),
    seither: 0,
    stehen_an: BTreeMap::new(),
    naechste: 0,
    laengste: Duration::ZERO,
});

/// Wie lange ein dringendes Stück seit der letzten Frage höchstens anstand, bevor es begann.
/// Zählt auch, was noch immer ansteht. Fürs Protokoll, entscheiden darf danach niemand.
pub fn laengste_wartezeit() -> Duration {
    let mut v = sperren(&VORTRITT);
    let offen = v.stehen_an.values().next().map(Instant::elapsed);
    std::mem::take(&mut v.laengste).max(offen.unwrap_or_default())
}

/// Hält Vorrat zurück, solange ein dringender Läufer ihn besitzt.
struct Eile {
    /// Fehlt, während er rechnet.
    steht_an: Option<u64>,
}

impl Eile {
    fn neu() -> Self {
        sperren(&VORTRITT).dringende += 1;
        Self { steht_an: None }
    }

    fn anstehen(&mut self) {
        let mut v = sperren(&VORTRITT);
        v.naechste += 1;
        let nr = v.naechste;
        v.stehen_an.insert(nr, Instant::now());
        self.steht_an = Some(nr);
    }

    fn beginnen(&mut self) {
        let Some(nr) = self.steht_an.take() else {
            return;
        };
        let mut v = sperren(&VORTRITT);
        let gewartet = v.stehen_an.remove(&nr).map(|seit| seit.elapsed());
        v.laengste = v.laengste.max(gewartet.unwrap_or_default());
    }

    /// Ein dringendes Stück ist fertig. Lässt ab und zu eines aus dem Vorrat vor.
    fn stueck_fertig() {
        let mut v = sperren(&VORTRITT);
        v.seither += 1;
        if v.seither < JE_VORRAT {
            return;
        }
        let Some((l, mut laeufer)) = v.beiseite.pop_front() else {
            return;
        };
        v.seither = 0;
        drop(v);
        laeufer.vorgelassen = true;
        laeufer.einreihen(l);
    }
}

impl Drop for Eile {
    fn drop(&mut self) {
        self.beginnen();
        let mut v = sperren(&VORTRITT);
        v.dringende -= 1;
        let weiter = if v.dringende == 0 {
            std::mem::take(&mut v.beiseite)
        } else {
            VecDeque::new()
        };
        drop(v);
        for (l, laeufer) in weiter {
            laeufer.einreihen(l);
        }
    }
}

struct Glied {
    /// Rechnet ein Stück und sagt, ob noch eines da ist.
    schritt: Box<dyn Fn() -> bool + Send + Sync>,
    laufzeit: Option<&'static dyn Laufzeit>,
    zugleich: usize,
    /// So viele Läufer stehen an oder rechnen.
    laufend: AtomicUsize,
    /// Zählt jedes Anstossen. Kommt eines, während ein Läufer aufhört, sieht er es hier.
    angestossen: AtomicUsize,
    /// Niemand nimmt die Arbeit an.
    allein: AtomicBool,
    ende: AtomicBool,
    abbruch: Mutex<Option<Abbruch>>,
    stufe: Stufe,
    /// Wer ihn bestellte, für [`crate::richtwert`].
    wer: &'static Location<'static>,
}

/// Steht in der Schlange des Hintergrunds. Fällt er ungerechnet weg, gibt es keinen.
struct Laeufer {
    glied: Arc<Glied>,
    gerechnet: bool,
    /// Darf trotz dringender Arbeit ein Stück rechnen.
    vorgelassen: bool,
    /// Nur bei dringender Arbeit.
    eile: Option<Eile>,
}

impl Drop for Laeufer {
    fn drop(&mut self) {
        if !self.gerechnet {
            self.glied.allein.store(true, SeqCst);
            self.glied.laufend.fetch_sub(1, SeqCst);
        }
    }
}

impl Glied {
    /// Stellt so viele Läufer an, wie noch fehlen.
    fn anstellen(self: &Arc<Self>) {
        let Some(l) = self.laufzeit else { return };
        let platz = |n: usize| (n < self.zugleich).then_some(n + 1);
        while !self.allein.load(SeqCst) && self.laufend.try_update(SeqCst, SeqCst, platz).is_ok() {
            Laeufer {
                glied: self.clone(),
                gerechnet: false,
                vorgelassen: false,
                eile: (self.stufe == Stufe::Dringend).then(Eile::neu),
            }
            .einreihen(l);
        }
    }

    /// Ein Stück. Falsch, wenn nichts mehr da ist, die Kette endet oder das Stück abbrach.
    fn rechnen(&self) -> bool {
        if self.ende.load(SeqCst) {
            return false;
        }
        match catch_unwind(AssertUnwindSafe(|| (self.schritt)())) {
            Ok(mehr) => mehr,
            Err(grund) => {
                self.ende.store(true, SeqCst);
                sperren(&self.abbruch).get_or_insert(grund);
                false
            }
        }
    }
}

impl Laeufer {
    fn einreihen(mut self, l: &'static dyn Laufzeit) {
        if let Some(eile) = &mut self.eile {
            eile.anstehen();
        }
        l.einreihen(Arena::Hintergrund, Box::new(move || self.laufen(l)));
    }

    fn laufen(mut self, l: &'static dyn Laufzeit) {
        if let Some(eile) = &mut self.eile {
            eile.beginnen();
        } else if !std::mem::take(&mut self.vorgelassen) {
            let mut v = sperren(&VORTRITT);
            if v.dringende > 0 {
                v.beiseite.push_back((l, self));
                return;
            }
        }
        // Fällt er jetzt weg, hat er gerechnet.
        self.gerechnet = true;
        let glied = self.glied.clone();
        let gesehen = glied.angestossen.load(SeqCst);
        let seit = Instant::now();
        let mehr = im_block(Arena::Hintergrund, || glied.rechnen());
        richtwert::fertig(glied.wer, seit);
        if self.eile.is_some() {
            Eile::stueck_fertig();
        }
        if mehr {
            self.gerechnet = false;
            self.einreihen(l);
            return;
        }
        glied.laufend.fetch_sub(1, SeqCst);
        if glied.angestossen.load(SeqCst) != gesehen && !glied.ende.load(SeqCst) {
            glied.anstellen();
        }
    }
}

/// Arbeit, die immer wieder anfällt. Wer sie fallen lässt, bekommt höchstens noch das
/// laufende Stück zu Ende gerechnet.
pub struct Kette {
    glied: Arc<Glied>,
}

impl Kette {
    /// `schritt` rechnet ein Stück und sagt, ob noch eines da ist. Höchstens `zugleich`
    /// Stücke laufen nebeneinander. Beginnt mit [`Self::anstossen`].
    #[must_use]
    #[track_caller]
    pub fn neu(zugleich: usize, schritt: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self::mit(im_spiel(Arena::Hintergrund), zugleich, schritt)
    }

    /// Wie [`Self::neu`] für Arbeit, auf die etwas mit fester Zeit wartet.
    #[must_use]
    #[track_caller]
    pub fn dringend(zugleich: usize, schritt: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let hinten = im_spiel(Arena::Hintergrund);
        Self::bauen(hinten, zugleich, Stufe::Dringend, schritt)
    }

    /// Wie [`Self::dringend`] mit eigener Laufzeit, für Prüfungen.
    #[must_use]
    pub fn dringend_mit(
        aufgaben: Aufgaben<'static>,
        zugleich: usize,
        schritt: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        Self::bauen(aufgaben, zugleich, Stufe::Dringend, schritt)
    }

    /// Wie [`Self::neu`] mit eigener Laufzeit, für Prüfungen.
    #[must_use]
    #[track_caller]
    pub fn mit(
        aufgaben: Aufgaben<'static>,
        zugleich: usize,
        schritt: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        Self::bauen(aufgaben, zugleich, Stufe::Vorrat, schritt)
    }

    #[track_caller]
    fn bauen(
        aufgaben: Aufgaben<'static>,
        zugleich: usize,
        stufe: Stufe,
        schritt: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        let laufzeit = aufgaben.laufzeit();
        Self {
            glied: Arc::new(Glied {
                schritt: Box::new(schritt),
                laufzeit,
                zugleich: zugleich.max(1),
                laufend: AtomicUsize::new(0),
                angestossen: AtomicUsize::new(0),
                allein: AtomicBool::new(laufzeit.is_none()),
                ende: AtomicBool::new(false),
                abbruch: Mutex::new(None),
                stufe,
                wer: Location::caller(),
            }),
        }
    }

    /// Es gibt etwas zu tun. Kehrt sofort zurück, ohne Hintergrund nach einem Stück.
    ///
    /// # Panics
    ///
    /// Wenn ein früheres Stück abbrach, mit demselben Grund.
    pub fn anstossen(&self) {
        self.glied.angestossen.fetch_add(1, SeqCst);
        self.glied.anstellen();
        self.nachsehen();
    }

    /// Meldet Abbrüche und rechnet ein Stück, wenn es sonst niemand tut.
    ///
    /// # Panics
    ///
    /// Wie [`Self::anstossen`].
    pub fn nachsehen(&self) {
        if self.glied.allein.load(SeqCst) {
            self.glied.rechnen();
        }
        let abbruch = sperren(&self.glied.abbruch).take();
        if let Some(grund) = abbruch {
            resume_unwind(grund);
        }
    }
}

impl Drop for Kette {
    fn drop(&mut self) {
        self.glied.ende.store(true, SeqCst);
    }
}

struct Bloecke<T> {
    block: Box<dyn Fn(usize) -> T + Send + Sync>,
    plaetze: Vec<Mutex<Option<Result<T, Abbruch>>>>,
    naechster: AtomicUsize,
    offen: AtomicUsize,
}

impl<T> Bloecke<T> {
    fn einer(&self) -> bool {
        let b = self.naechster.fetch_add(1, SeqCst);
        let Some(platz) = self.plaetze.get(b) else {
            return false;
        };
        let ergebnis = catch_unwind(AssertUnwindSafe(|| (self.block)(b)));
        *sperren(platz) = Some(ergebnis);
        self.offen.fetch_sub(1, SeqCst);
        b + 1 < self.plaetze.len()
    }
}

/// Eine längere Rechnung aus Blöcken, die der Reihe nach begonnen werden. Die Ergebnisse
/// stehen in ihrer Folge, gleich wer sie rechnete.
pub struct Reihe<T> {
    bloecke: Arc<Bloecke<T>>,
    kette: Kette,
}

impl<T: Send + 'static> Reihe<T> {
    /// Rechnet `block` für jeden Block von `0..anzahl`, höchstens `zugleich` nebeneinander.
    /// Die Blöcke stehen fest wie bei [`Aufgaben::bereiche`].
    ///
    /// # Panics
    ///
    /// Bei Körnung 0.
    #[must_use]
    #[track_caller]
    pub fn starten(
        anzahl: usize,
        koernung: usize,
        zugleich: usize,
        block: impl Fn(Range<usize>) -> T + Send + Sync + 'static,
    ) -> Self {
        let hinten = im_spiel(Arena::Hintergrund);
        Self::mit(hinten, (anzahl, koernung), zugleich, block)
    }

    /// Wie [`Self::starten`] für Arbeit, auf die etwas mit fester Zeit wartet. Ein Block darf
    /// sich selbst mit [`Aufgaben::bereiche`] der Arena `Hintergrund` teilen.
    ///
    /// # Panics
    ///
    /// Bei Körnung 0.
    #[must_use]
    #[track_caller]
    pub fn dringend(
        anzahl: usize,
        koernung: usize,
        zugleich: usize,
        block: impl Fn(Range<usize>) -> T + Send + Sync + 'static,
    ) -> Self {
        let hinten = im_spiel(Arena::Hintergrund);
        Self::dringend_mit(hinten, (anzahl, koernung), zugleich, block)
    }

    /// Wie [`Self::dringend`] mit eigener Laufzeit, für Prüfungen.
    ///
    /// # Panics
    ///
    /// Bei Körnung 0.
    #[must_use]
    #[track_caller]
    pub fn dringend_mit(
        aufgaben: Aufgaben<'static>,
        teilung: (usize, usize),
        zugleich: usize,
        block: impl Fn(Range<usize>) -> T + Send + Sync + 'static,
    ) -> Self {
        Self::bauen(aufgaben, teilung, zugleich, Stufe::Dringend, block)
    }

    /// Wie [`Self::starten`] mit eigener Laufzeit, für Prüfungen.
    ///
    /// # Panics
    ///
    /// Bei Körnung 0.
    #[must_use]
    #[track_caller]
    pub fn mit(
        aufgaben: Aufgaben<'static>,
        teilung: (usize, usize),
        zugleich: usize,
        block: impl Fn(Range<usize>) -> T + Send + Sync + 'static,
    ) -> Self {
        Self::bauen(aufgaben, teilung, zugleich, Stufe::Vorrat, block)
    }

    #[track_caller]
    fn bauen(
        aufgaben: Aufgaben<'static>,
        (anzahl, koernung): (usize, usize),
        zugleich: usize,
        stufe: Stufe,
        block: impl Fn(Range<usize>) -> T + Send + Sync + 'static,
    ) -> Self {
        assert!(koernung > 0, "Körnung 0 ergibt keine Blöcke");
        let zahl = anzahl.div_ceil(koernung);
        let bloecke = Arc::new(Bloecke {
            block: Box::new(move |b| block(b * koernung..anzahl.min((b + 1) * koernung))),
            plaetze: (0..zahl).map(|_| Mutex::new(None)).collect(),
            naechster: AtomicUsize::new(0),
            offen: AtomicUsize::new(zahl),
        });
        let eigene = bloecke.clone();
        let kette = Kette::bauen(aufgaben, zugleich.min(zahl), stufe, move || eigene.einer());
        if zahl > 0 {
            kette.glied.anstellen();
        }
        Self { bloecke, kette }
    }

    /// Ob alles da ist. Wartet nie, ohne Hintergrund rechnet es einen Block.
    #[must_use]
    pub fn fertig(&self) -> bool {
        let da = || self.bloecke.offen.load(SeqCst) == 0;
        da() || {
            self.kette.nachsehen();
            da()
        }
    }

    /// Die Ergebnisse in der Folge der Blöcke. Erst rufen, wenn [`Self::fertig`] wahr ist.
    ///
    /// # Panics
    ///
    /// Wenn noch etwas fehlt, und wenn ein Block abbrach, mit dem Grund des Blocks mit der
    /// kleinsten Nummer.
    #[must_use]
    pub fn nehmen(self) -> Vec<T> {
        assert!(self.fertig(), "Die Reihe rechnet noch");
        let plaetze = self.bloecke.plaetze.iter();
        let alle = plaetze.map(|p| sperren(p).take().expect("jeder Block lief"));
        alle.map(|e| e.unwrap_or_else(|grund| resume_unwind(grund)))
            .collect()
    }
}
