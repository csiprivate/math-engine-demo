//! Wächter über alle festen und wachsenden Plätze (Entscheid 21).
//!
//! Jeder Puffer und jede Liste mit begrenztem Platz bekommt eine [`Stelle`].
//! Dort meldet ihr Besitzer, wie viel belegt ist und was keinen Platz fand. Der
//! [`Waechter`] sammelt das für Protokoll, Übersicht und Prüfungen.
//!
//! ```
//! use kern::waechter::{Angabe, Folge, Waechter};
//!
//! let waechter = Waechter::default();
//! let spuren = waechter.stelle(
//!     Angabe {
//!         name: "sand/spuren",
//!         einheit: "Seiten",
//!         folge: Folge::Verloren,
//!         fest_weil: Some("Schichten einer Textur"),
//!     },
//!     1024,
//!     64 << 20,
//! );
//! spuren.belegt(300);
//! assert!(waechter.mangel(&[]).is_ok());
//! spuren.entgangen(2);
//! assert!(waechter.mangel(&[]).is_err());
//! ```

use std::{
    fmt::Write as _,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// Ab diesem Anteil in Prozent gilt ein Platz als knapp.
const KNAPP: u64 = 75;
/// Solange Einträge entgehen, kommt je Stelle höchstens so oft eine Zeile.
const ABSTAND: Duration = Duration::from_secs(60);

/// Was mit Einträgen geschieht, die keinen Platz finden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folge {
    /// Sie fehlen. In Prüfungen ist das ein Mangel.
    Verloren,
    /// Sie kommen später dran.
    Vertagt,
    /// Sie werden gröber dargestellt oder gerechnet.
    Groeber,
}

impl Folge {
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Verloren => "verloren",
            Self::Vertagt => "vertagt",
            Self::Groeber => "vergröbert",
        }
    }
}

/// Beschreibung einer Stelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Angabe {
    /// Paket und Sache, etwa `sand/spuren`. Eindeutig im ganzen Programm.
    pub name: &'static str,
    pub einheit: &'static str,
    pub folge: Folge,
    /// Warum der Platz fest ist. `None`: Er wächst.
    pub fest_weil: Option<&'static str>,
}

/// Stand einer Stelle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posten {
    pub angabe: Angabe,
    /// 0, wenn die Stelle nur Entgangenes zählt.
    pub platz: u64,
    /// Zuletzt gemeldeter Bedarf, auch über dem Platz.
    pub belegt: u64,
    pub hoechststand: u64,
    pub entgangen: u64,
    pub bytes: u64,
}

impl Posten {
    /// Höchststand in Prozent des Platzes.
    #[must_use]
    pub fn auslastung(&self) -> u64 {
        (self.hoechststand * 100)
            .checked_div(self.platz)
            .unwrap_or(0)
    }
}

#[derive(Debug)]
struct Zaehler {
    angabe: Angabe,
    platz: AtomicU64,
    belegt: AtomicU64,
    hoechststand: AtomicU64,
    entgangen: AtomicU64,
    bytes: AtomicU64,
}

/// Was das Protokoll über eine Stelle schon weiss.
#[derive(Debug)]
struct Eintrag {
    zaehler: Arc<Zaehler>,
    platz: u64,
    knapp: bool,
    entgangen: u64,
    zuletzt: Option<Instant>,
}

/// Griff einer Stelle. Schreibt nur Zahlen und sperrt nichts, darum in jedem
/// Faden benutzbar.
#[derive(Clone, Debug)]
pub struct Stelle(Arc<Zaehler>);

impl Stelle {
    /// Heutiger Bedarf, auch über dem Platz.
    pub fn belegt(&self, n: u64) {
        self.0.belegt.store(n, Relaxed);
        self.0.hoechststand.fetch_max(n, Relaxed);
    }

    /// So viele weitere Einträge fanden keinen Platz.
    pub fn entgangen(&self, n: u64) {
        if n > 0 {
            self.0.entgangen.fetch_add(n, Relaxed);
        }
    }

    /// Bedarf eines Bilds oder Schritts. Was über dem Platz liegt, ist entgangen.
    pub fn bedarf(&self, n: u64) {
        self.belegt(n);
        self.entgangen(n.saturating_sub(self.0.platz.load(Relaxed)));
    }

    /// Neuer Platz nach dem Wachsen.
    pub fn gewachsen(&self, platz: u64, bytes: u64) {
        self.0.platz.store(platz, Relaxed);
        self.0.bytes.store(bytes, Relaxed);
    }
}

/// Sammelstelle aller Stellen. Kopien meinen dieselbe.
#[derive(Clone, Debug, Default)]
pub struct Waechter(Arc<Mutex<Vec<Eintrag>>>);

impl Waechter {
    fn liste(&self) -> MutexGuard<'_, Vec<Eintrag>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Meldet eine Stelle an. Unter einem bekannten Namen kommt dieselbe zurück,
    /// so zählen mehrere Welten in einem Programm gemeinsam.
    #[must_use]
    pub fn stelle(&self, angabe: Angabe, platz: u64, bytes: u64) -> Stelle {
        let mut liste = self.liste();
        if let Some(e) = liste
            .iter_mut()
            .find(|e| e.zaehler.angabe.name == angabe.name)
        {
            let s = Stelle(e.zaehler.clone());
            s.gewachsen(platz, bytes);
            // Eine neue Welt mit anderem Platz ist nicht gewachsen.
            e.platz = platz;
            return s;
        }
        let zaehler = Arc::new(Zaehler {
            angabe,
            platz: platz.into(),
            belegt: 0.into(),
            hoechststand: 0.into(),
            entgangen: 0.into(),
            bytes: bytes.into(),
        });
        liste.push(Eintrag {
            zaehler: zaehler.clone(),
            platz,
            knapp: false,
            entgangen: 0,
            zuletzt: None,
        });
        Stelle(zaehler)
    }

    /// Alle Stellen, zuerst Verluste, dann nach Auslastung.
    #[must_use]
    pub fn stand(&self) -> Vec<Posten> {
        let mut alle: Vec<_> = self.liste().iter().map(|e| posten(&e.zaehler)).collect();
        alle.sort_by_key(|p| {
            let verlust = p.angabe.folge == Folge::Verloren && p.entgangen > 0;
            std::cmp::Reverse((verlust, p.auslastung(), p.entgangen))
        });
        alle
    }

    /// Zeilen fürs Protokoll: wenn ein Platz erstmals knapp wird, wenn er wächst
    /// und wenn etwas entgeht, danach höchstens eine Zeile je Minute und Stelle.
    #[must_use]
    pub fn auffaelliges(&self) -> Vec<String> {
        self.auffaelliges_um(Instant::now())
    }

    fn auffaelliges_um(&self, jetzt: Instant) -> Vec<String> {
        let mut zeilen = Vec::new();
        for e in self.liste().iter_mut() {
            let p = posten(&e.zaehler);
            let name = p.angabe.name;
            if p.platz != e.platz {
                zeilen.push(format!(
                    "{name}: Platz für {} statt {} {}, {} KiB",
                    p.platz,
                    e.platz,
                    p.angabe.einheit,
                    p.bytes / 1024
                ));
                e.platz = p.platz;
                e.knapp = false;
            }
            let ruht = e
                .zuletzt
                .is_some_and(|z| jetzt.saturating_duration_since(z) < ABSTAND);
            if p.entgangen > e.entgangen && !ruht {
                zeilen.push(zeile(&p));
                e.entgangen = p.entgangen;
                e.zuletzt = Some(jetzt);
                e.knapp = true;
            } else if !e.knapp && p.entgangen == 0 && p.auslastung() >= KNAPP {
                zeilen.push(zeile(&p));
                e.knapp = true;
            }
        }
        zeilen
    }

    /// Für Prüfungen: ein Fehler, sobald irgendwo etwas verloren ging. Wer einen
    /// Verlust absichtlich auslöst, nennt die Stelle in `erwartet`.
    ///
    /// # Errors
    /// Nennt jede Stelle mit Verlust.
    pub fn mangel(&self, erwartet: &[&str]) -> Result<(), String> {
        let zeilen: Vec<_> = self
            .stand()
            .iter()
            .filter(|p| p.angabe.folge == Folge::Verloren && p.entgangen > 0)
            .filter(|p| !erwartet.contains(&p.angabe.name))
            .map(zeile)
            .collect();
        if zeilen.is_empty() {
            Ok(())
        } else {
            Err(zeilen.join("\n"))
        }
    }

    /// Alle Stellen als Tabelle mit Strichpunkten.
    #[must_use]
    pub fn csv(&self) -> String {
        let mut t = String::from(
            "stelle;einheit;platz;belegt;höchststand;auslastung %;entgangen;folge;bytes;fest weil\n",
        );
        for p in self.stand() {
            let a = p.angabe;
            let _ = writeln!(
                t,
                "{};{};{};{};{};{};{};{};{};{}",
                a.name,
                a.einheit,
                p.platz,
                p.belegt,
                p.hoechststand,
                p.auslastung(),
                p.entgangen,
                a.folge.wort(),
                p.bytes,
                a.fest_weil.unwrap_or("wächst")
            );
        }
        t
    }
}

fn posten(z: &Zaehler) -> Posten {
    Posten {
        angabe: z.angabe,
        platz: z.platz.load(Relaxed),
        belegt: z.belegt.load(Relaxed),
        hoechststand: z.hoechststand.load(Relaxed),
        entgangen: z.entgangen.load(Relaxed),
        bytes: z.bytes.load(Relaxed),
    }
}

fn zeile(p: &Posten) -> String {
    let a = p.angabe;
    let mut t = format!("{}: ", a.name);
    if p.platz > 0 {
        let _ = write!(
            t,
            "höchstens {} von {} {}",
            p.hoechststand, p.platz, a.einheit
        );
        if p.entgangen > 0 {
            let _ = write!(t, ", {} {}", p.entgangen, a.folge.wort());
        }
    } else {
        let _ = write!(t, "{} {} {}", p.entgangen, a.einheit, a.folge.wort());
    }
    t
}
