//! Ketten von Runden ohne eigenen Faden, Schritt K im Entwurf (`docs/recherche/ablauf.md`).
//!
//! Welt und Bild rechnen Runde um Runde als Jobs. Angestossen werden sie von einem
//! Warteposten, aufgerufen von niemandem. Bricht eine Runde ab, gäbe es darum keinen, der es
//! merkt. [`Rundenkette`] fängt jeden Abbruch, merkt sich Runde, Job und Grund und nimmt
//! danach keine Runde mehr an. Gesichert wird dann der zuletzt freigegebene Stand, den hält
//! sie ebenfalls.
//!
//! [`Wache`] sagt dem Fenster, ob eine Kette stillsteht.

use crate::aufgaben::Aufgaben;
use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

fn sperren<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Warum eine Kette endete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abbruch {
    pub kette: &'static str,
    pub runde: u64,
    /// Der Job, der zuletzt begann, siehe [`Runde::job`].
    pub job: &'static str,
    pub grund: String,
}

#[derive(Debug)]
enum Lage {
    /// Wartet auf den nächsten Anstoss.
    Ruht,
    Laeuft {
        runde: u64,
        job: &'static str,
        seit: Instant,
    },
    Abgebrochen(Abbruch),
}

struct Innen<S> {
    name: &'static str,
    lage: Mutex<Lage>,
    stand: Mutex<Option<Arc<S>>>,
    /// Weckt den Warteposten, wenn eine Runde endet, gut oder schlecht.
    wecken: Box<dyn Fn() + Send + Sync>,
}

/// Rechnet eine Runde nach der anderen. `S` ist der Stand, den eine Runde freigibt.
pub struct Rundenkette<S> {
    innen: Arc<Innen<S>>,
    aufgaben: Aufgaben<'static>,
}

/// Was eine laufende Runde von ihrer Kette sieht.
pub struct Runde<'a, S> {
    innen: &'a Innen<S>,
    pub nr: u64,
    pub aufgaben: Aufgaben<'static>,
}

impl<S> Runde<'_, S> {
    /// Nennt, was jetzt beginnt. Hängt oder bricht es ab, steht dieser Name im Protokoll.
    pub fn job(&self, name: &'static str) {
        if let Lage::Laeuft { job, .. } = &mut *sperren(&self.innen.lage) {
            *job = name;
        }
    }
}

/// Meldet das Ende der Runde auch dann, wenn die Arbeit ungerechnet wegfällt.
struct Ende<S> {
    innen: Arc<Innen<S>>,
    offen: bool,
}

impl<S> Ende<S> {
    fn gut(mut self, stand: Option<S>) {
        self.offen = false;
        if let Some(s) = stand {
            *sperren(&self.innen.stand) = Some(Arc::new(s));
        }
        *sperren(&self.innen.lage) = Lage::Ruht;
        (self.innen.wecken)();
    }

    fn abbrechen(&mut self, grund: String) {
        self.offen = false;
        let mut lage = sperren(&self.innen.lage);
        if let Lage::Laeuft { runde, job, .. } = *lage {
            *lage = Lage::Abgebrochen(Abbruch {
                kette: self.innen.name,
                runde,
                job,
                grund,
            });
        }
        drop(lage);
        (self.innen.wecken)();
    }
}

impl<S> Drop for Ende<S> {
    fn drop(&mut self) {
        if self.offen {
            self.abbrechen("niemand nahm die Runde an".into());
        }
    }
}

fn text(grund: &(dyn Any + Send)) -> String {
    (grund.downcast_ref::<String>().cloned())
        .or_else(|| grund.downcast_ref::<&str>().map(|t| (*t).into()))
        .unwrap_or_else(|| "ohne Text".into())
}

impl<S: Send + Sync + 'static> Rundenkette<S> {
    /// `wecken` ruft die Kette nach jeder Runde auf, auf dem Faden, der sie beendete. Es darf
    /// nicht warten und nicht abbrechen.
    pub fn neu(
        name: &'static str,
        aufgaben: Aufgaben<'static>,
        wecken: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            innen: Arc::new(Innen {
                name,
                lage: Mutex::new(Lage::Ruht),
                stand: Mutex::new(None),
                wecken: Box::new(wecken),
            }),
            aufgaben,
        }
    }

    /// Reiht eine Runde ein und kehrt sofort zurück. Falsch, wenn die vorige noch rechnet
    /// oder die Kette abgebrochen ist.
    ///
    /// Gibt die Runde einen Stand zurück, gilt er ab dann als freigegeben. Bei einem einzigen
    /// Teilnehmer nimmt niemand Eingereihtes an, dort rechnet der Aufrufer selbst.
    pub fn anstossen(
        &self,
        nr: u64,
        arbeit: impl FnOnce(&Runde<'_, S>) -> Option<S> + Send + 'static,
    ) -> bool {
        {
            let mut lage = sperren(&self.innen.lage);
            if !matches!(*lage, Lage::Ruht) {
                return false;
            }
            *lage = Lage::Laeuft {
                runde: nr,
                job: "eingereiht",
                seit: Instant::now(),
            };
        }
        let aufgaben = self.aufgaben;
        let mut ende = Ende {
            innen: self.innen.clone(),
            offen: true,
        };
        let rechnen = move || {
            let innen = ende.innen.clone();
            let runde = Runde {
                innen: &innen,
                nr,
                aufgaben,
            };
            runde.job("Beginn");
            match catch_unwind(AssertUnwindSafe(|| arbeit(&runde))) {
                Ok(stand) => ende.gut(stand),
                Err(grund) => ende.abbrechen(text(&*grund)),
            }
        };
        aufgaben.nur_einreihen(Box::new(rechnen));
        true
    }

    /// Der zuletzt freigegebene Stand. Eine abgebrochene Runde ändert ihn nie.
    #[must_use]
    pub fn stand(&self) -> Option<Arc<S>> {
        sperren(&self.innen.stand).clone()
    }

    #[must_use]
    pub fn ruht(&self) -> bool {
        matches!(*sperren(&self.innen.lage), Lage::Ruht)
    }

    #[must_use]
    pub fn abbruch(&self) -> Option<Abbruch> {
        match &*sperren(&self.innen.lage) {
            Lage::Abgebrochen(a) => Some(a.clone()),
            _ => None,
        }
    }

    /// Runde, Job und wie lange sie schon rechnet. `None`, wenn sie nichts zu tun hat.
    #[must_use]
    pub fn laeuft(&self, jetzt: Instant) -> Option<Laufend> {
        match *sperren(&self.innen.lage) {
            Lage::Laeuft { runde, job, seit } => Some(Laufend {
                kette: self.innen.name,
                runde,
                job,
                dauer: jetzt.saturating_duration_since(seit),
            }),
            _ => None,
        }
    }
}

/// Eine Runde, die gerade rechnet, oder ein Aufruf, der auf den Treiber wartet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Laufend {
    pub kette: &'static str,
    pub runde: u64,
    pub job: &'static str,
    pub dauer: Duration,
}

/// Was das Fenster zu tun hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urteil {
    /// Eine Zeile ins Protokoll, einmal je Runde.
    Melden(Laufend),
    /// Den letzten freigegebenen Stand sichern und enden.
    Enden(Laufend),
}

/// Sieht nach, ob etwas stillsteht. Wer nichts zu tun hat, fällt nie auf.
#[derive(Debug)]
pub struct Wache {
    pub melden_nach: Duration,
    pub enden_nach: Duration,
    gemeldet: Vec<(&'static str, u64)>,
}

impl Default for Wache {
    /// Startwerte. Windows setzt eine hängende Karte nach wenigen Sekunden zurück, so lange
    /// soll das Spiel es überstehen.
    fn default() -> Self {
        Self {
            melden_nach: Duration::from_secs(2),
            enden_nach: Duration::from_secs(30),
            gemeldet: Vec::new(),
        }
    }
}

impl Wache {
    /// Vom Zeitgeber des Fensters aufzurufen, mit allem, was gerade läuft.
    pub fn nachsehen(&mut self, laufend: impl IntoIterator<Item = Laufend>) -> Option<Urteil> {
        let laengste = laufend.into_iter().max_by_key(|l| l.dauer)?;
        if laengste.dauer >= self.enden_nach {
            return Some(Urteil::Enden(laengste));
        }
        let wer = (laengste.kette, laengste.runde);
        if laengste.dauer < self.melden_nach || self.gemeldet.contains(&wer) {
            return None;
        }
        self.gemeldet.retain(|(k, _)| *k != laengste.kette);
        self.gemeldet.push(wer);
        Some(Urteil::Melden(laengste))
    }
}
