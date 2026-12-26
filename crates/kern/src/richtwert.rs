//! Findet Stücke im Hintergrund, die zu lange am Stück rechnen.
//!
//! Dringendes kommt erst dran, wenn ein laufendes Stück fertig ist. Rechnet eines länger als
//! der Richtwert, merkt sich dieses Modul, wo der Auftrag im Code bestellt wurde, wie oft es
//! vorkam und das längste. Es dient nur zum Finden: Abgebrochen wird nichts, und niemand darf
//! danach entscheiden. Gemessen ist die Uhrzeit, auf einem vollen Rechner zählt also auch, was
//! ein Stück auf einen Kern wartet.

use std::{
    collections::BTreeMap,
    fmt,
    panic::Location,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// Gilt, solange niemand [`einstellen`] ruft.
pub const VORGABE: Duration = Duration::from_millis(10);

static RICHTWERT_NS: AtomicU64 = AtomicU64::new(VORGABE.as_nanos() as u64);

/// Datei und Zeile der Bestellung
type Bestellt = (&'static str, u32);

/// Wie viele Stücke je Bestellung darüber lagen und das längste
static LANGE: Mutex<BTreeMap<Bestellt, (usize, Duration)>> = Mutex::new(BTreeMap::new());

pub fn einstellen(richtwert: Duration) {
    let ns = u64::try_from(richtwert.as_nanos()).unwrap_or(u64::MAX);
    RICHTWERT_NS.store(ns, Relaxed);
}

/// Ein Auftrag, dessen Stücke über dem Richtwert lagen
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lang {
    /// Hier steht im Code, wer ihn bestellte.
    pub datei: &'static str,
    pub zeile: u32,
    pub stuecke: usize,
    pub laengstes: Duration,
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let datei = self.datei.replace('\\', "/");
        let ms = self.laengstes.as_secs_f64() * 1e3;
        let (zeile, n) = (self.zeile, self.stuecke);
        write!(f, "{datei}:{zeile} {n} Stücke, höchstens {ms:.0} ms")
    }
}

/// Was seit der letzten Frage über dem Richtwert lag, das längste zuerst. Fürs Protokoll.
pub fn nehmen() -> Vec<Lang> {
    let alle = std::mem::take(&mut *LANGE.lock().unwrap_or_else(PoisonError::into_inner));
    let mut alle: Vec<Lang> = (alle.into_iter())
        .map(|((datei, zeile), (stuecke, laengstes))| Lang {
            datei,
            zeile,
            stuecke,
            laengstes,
        })
        .collect();
    alle.sort_by_key(|l| std::cmp::Reverse(l.laengstes));
    alle
}

/// Ein Stück dieses Auftrags begann bei `seit` und ist jetzt fertig.
pub(crate) fn fertig(wer: &'static Location<'static>, seit: Instant) {
    let dauer = seit.elapsed();
    if dauer <= Duration::from_nanos(RICHTWERT_NS.load(Relaxed)) {
        return;
    }
    let mut alle = LANGE.lock().unwrap_or_else(PoisonError::into_inner);
    let (stuecke, laengstes) = alle.entry((wer.file(), wer.line())).or_default();
    *stuecke += 1;
    *laengstes = dauer.max(*laengstes);
}
