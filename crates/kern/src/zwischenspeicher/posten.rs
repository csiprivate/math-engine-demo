//! Warteposten für die Dateien des Zwischenspeichers (Entscheid 56).
//!
//! Ein Auftrag aus [`crate::aufgaben`] darf nicht auf die Platte warten, sonst hielte er
//! einen Kern auf, der rechnen soll. Darum liest und schreibt ein einziger eigener Faden für
//! alle Pakete. Er prüft dabei, ob eine Datei heil ist, sonst rechnet er nichts: Packen und
//! Entpacken gehören in Aufträge.
//!
//! Zuerst kommt dringendes Lesen dran, dann Lesen auf Vorrat, zuletzt das Schreiben. Was er
//! angefangen hat, bringt er zu Ende. Wollen mehrere dieselbe Datei, liest er sie einmal, und
//! was noch aufs Schreiben wartet, bekommt ein Leser gleich von dort.
//!
//! Er liest auch gewöhnliche Dateien, die neben dem Programm liegen, etwa Texte, siehe
//! [`datei_bestellen`].
//!
//! Niemand wartet auf ihn, auch nicht das endende Programm. Bricht es ihn mitten im Schreiben
//! ab, bleibt eine unfertige Datei unter vorläufigem Namen. Die liest niemand, und ein
//! späteres Ablegen räumt sie weg.

use super::{Zwischenspeicher, nur_lesen};
use crate::{
    pruefsumme::Pruefsumme,
    waechter::{Angabe, Folge, Stelle, Waechter},
};
use std::{
    collections::VecDeque,
    fmt,
    io::{self, Read},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Component, Path, PathBuf},
    sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, mpsc},
};

/// Ab so vielen wartenden Aufträgen steht es im Protokoll. Die Schlange wächst auch weiter.
const LANG: u64 = 64;

/// Wie bald jemand eine Datei braucht.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Eile {
    /// Für später, etwa weil der Spieler darauf zugeht.
    Vorrat,
    /// Sie fehlt jetzt schon.
    Dringend,
}

type Antwort = Option<Vec<u8>>;

struct Lesen {
    speicher: Zwischenspeicher,
    art: &'static str,
    schluessel: Pruefsumme,
    eile: Eile,
    an: Vec<mpsc::Sender<Antwort>>,
}

impl Lesen {
    fn gleich(&self, z: &Zwischenspeicher, art: &str, schluessel: Pruefsumme) -> bool {
        self.schluessel == schluessel
            && self.art == art
            && self.speicher.ordner == z.ordner
            && self.speicher.beilage == z.beilage
    }
}

/// Warum eine Datei nicht kam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dateifehler {
    Fehlt,
    /// Sie ist da, lässt sich aber nicht lesen. Dazu, was das Betriebssystem sagt.
    Unlesbar(String),
    /// Der Name führt aus dem Ordner hinaus.
    Name,
    /// Den Posten gibt es nicht, oder er antwortet nicht mehr.
    KeinPosten,
}

impl fmt::Display for Dateifehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fehlt => write!(f, "die Datei fehlt"),
            Self::Unlesbar(grund) => write!(f, "die Datei lässt sich nicht lesen: {grund}"),
            Self::Name => write!(f, "der Name führt aus dem Ordner hinaus"),
            Self::KeinPosten => write!(f, "der Dateiposten antwortet nicht"),
        }
    }
}

impl std::error::Error for Dateifehler {}

type Dateiantwort = Result<Arc<[u8]>, Dateifehler>;

/// Eine gewöhnliche Datei, ohne Kopf und Prüfsumme.
struct Dateilesen {
    pfad: PathBuf,
    eile: Eile,
    an: Vec<mpsc::Sender<Dateiantwort>>,
}

impl Dateilesen {
    fn ausfuehren(&self) -> Dateiantwort {
        let inhalt = nur_lesen(&self.pfad).and_then(|mut d| {
            let mut inhalt = Vec::new();
            d.read_to_end(&mut inhalt)?;
            Ok(inhalt)
        });
        inhalt.map(Arc::from).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Dateifehler::Fehlt,
            _ => Dateifehler::Unlesbar(e.to_string()),
        })
    }
}

struct Schreiben {
    speicher: Zwischenspeicher,
    art: &'static str,
    schluessel: Pruefsumme,
    inhalt: Arc<Vec<u8>>,
    behalten: Option<usize>,
}

impl Schreiben {
    fn pfad(&self) -> PathBuf {
        self.speicher.pfad(self.art, self.schluessel)
    }

    fn ausfuehren(&self) {
        let Self {
            speicher: z,
            art,
            schluessel,
            inhalt,
            ..
        } = self;
        let ergebnis = match self.behalten {
            Some(n) => z.ablegen_statt_alter(art, *schluessel, inhalt, n),
            None => z.ablegen(art, *schluessel, inhalt),
        };
        if let Err(e) = ergebnis {
            eprintln!("«{art}» bleibt nicht gespeichert: {e}");
        }
    }
}

#[derive(Default)]
struct Schlangen {
    lesen: VecDeque<Lesen>,
    dateien: VecDeque<Dateilesen>,
    schreiben: VecDeque<Schreiben>,
    /// Wird gerade gelesen. Wer dieselbe Datei will, hängt sich noch an.
    liest: Option<Lesen>,
    stelle: Option<Stelle>,
}

impl Schlangen {
    fn leer(&self) -> bool {
        self.lesen.is_empty() && self.dateien.is_empty() && self.schreiben.is_empty()
    }

    /// Die nächste gewöhnliche Datei, falls nichts anderes eiliger ist.
    fn naechste_datei(&mut self) -> Option<Dateilesen> {
        let eile = self.dateien.iter().map(|d| d.eile).max()?;
        if self.lesen.iter().any(|l| l.eile > eile) {
            return None;
        }
        let platz = self.dateien.iter().position(|d| d.eile == eile)?;
        self.dateien.remove(platz)
    }

    fn melden(&self, neu: bool) {
        if let Some(s) = &self.stelle {
            let n = (self.lesen.len() + self.dateien.len() + self.schreiben.len()) as u64;
            s.belegt(n);
            s.entgangen(u64::from(neu && n > LANG));
        }
    }
}

#[derive(Default)]
struct Posten {
    schlangen: Mutex<Schlangen>,
    wecker: Condvar,
}

impl Posten {
    fn oeffnen(&self) -> MutexGuard<'_, Schlangen> {
        self.schlangen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lesen(&self, neu: Lesen) {
        let mut s = self.oeffnen();
        let gleich = |l: &&mut Lesen| l.gleich(&neu.speicher, neu.art, neu.schluessel);
        let Schlangen { liest, lesen, .. } = &mut *s;
        if let Some(da) = liest.iter_mut().chain(lesen).find(gleich) {
            da.eile = da.eile.max(neu.eile);
            da.an.extend(neu.an);
            return;
        }
        s.lesen.push_back(neu);
        s.melden(true);
        drop(s);
        self.wecker.notify_one();
    }

    fn datei_lesen(&self, neu: Dateilesen) {
        let mut s = self.oeffnen();
        if let Some(da) = s.dateien.iter_mut().find(|d| d.pfad == neu.pfad) {
            da.eile = da.eile.max(neu.eile);
            da.an.extend(neu.an);
            return;
        }
        s.dateien.push_back(neu);
        s.melden(true);
        drop(s);
        self.wecker.notify_one();
    }

    fn schreiben(&self, neu: Schreiben) {
        let mut s = self.oeffnen();
        let pfad = neu.pfad();
        if let Some(da) = s.schreiben.iter_mut().find(|a| a.pfad() == pfad) {
            *da = neu;
            return;
        }
        s.schreiben.push_back(neu);
        s.melden(true);
        drop(s);
        self.wecker.notify_one();
    }

    /// Erledigt den nächsten Auftrag. Falsch, wenn keiner da ist.
    fn schritt(&self) -> bool {
        let mut s = self.oeffnen();
        if let Some(d) = s.naechste_datei() {
            s.melden(false);
            drop(s);
            let fund = catch_unwind(AssertUnwindSafe(|| d.ausfuehren()))
                .unwrap_or(Err(Dateifehler::KeinPosten));
            // Wer nicht mehr wartet, hat den Empfänger verworfen.
            for a in d.an {
                let _ = a.send(fund.clone());
            }
            return true;
        }
        let dringend = s.lesen.iter().position(|l| l.eile == Eile::Dringend);
        if let Some(l) = s.lesen.remove(dringend.unwrap_or(0)) {
            let (z, art, schluessel) = (l.speicher.clone(), l.art, l.schluessel);
            let pfad = z.pfad(art, schluessel);
            let wartet = s.schreiben.iter().find(|a| a.pfad() == pfad);
            let wartet = wartet.map(|a| a.inhalt.clone());
            s.liest = Some(l);
            s.melden(false);
            drop(s);
            let fund = match wartet {
                Some(inhalt) => Some(inhalt.to_vec()),
                None => catch_unwind(AssertUnwindSafe(|| z.holen(art, schluessel))).unwrap_or(None),
            };
            let mut an = self.oeffnen().liest.take().map_or(Vec::new(), |l| l.an);
            let letzter = an.pop();
            // Wer nicht mehr wartet, hat den Empfänger verworfen.
            for a in an {
                let _ = a.send(fund.clone());
            }
            if let Some(a) = letzter {
                let _ = a.send(fund);
            }
        } else if let Some(a) = s.schreiben.pop_front() {
            s.melden(false);
            drop(s);
            let _ = catch_unwind(AssertUnwindSafe(|| a.ausfuehren()));
        } else {
            return false;
        }
        true
    }
}

static POSTEN: LazyLock<Posten> = LazyLock::new(Posten::default);

/// Startet den Faden beim ersten Mal. Falsch, wenn es ihn nicht gibt.
#[expect(
    clippy::disallowed_methods,
    reason = "Warteposten: Dateien des Zwischenspeichers"
)]
fn besetzt() -> bool {
    static DA: OnceLock<bool> = OnceLock::new();
    *DA.get_or_init(|| {
        let faden = std::thread::Builder::new().name("dateien".into());
        let faden = faden.spawn(|| {
            loop {
                while POSTEN.schritt() {}
                let s = POSTEN.oeffnen();
                if s.leer() {
                    drop(POSTEN.wecker.wait(s));
                }
            }
        });
        faden.is_ok()
    })
}

/// Meldet die Länge der Schlange bei diesem Wächter. Wird sie lang, steht es im Protokoll.
pub fn ueberwachen(waechter: &Waechter) {
    let angabe = Angabe {
        name: "kern/dateiposten",
        einheit: "Aufträge",
        folge: Folge::Vertagt,
        fest_weil: Some("ab hier gilt die Schlange als lang, sie wächst weiter"),
    };
    let s = &mut *POSTEN.oeffnen();
    s.stelle = Some(waechter.stelle(angabe, LANG, 0));
    s.melden(false);
}

/// Eine Datei, die der Posten liest.
#[derive(Debug)]
pub struct Bestellung(mpsc::Receiver<Antwort>);

impl Bestellung {
    /// Der Inhalt, sobald er da ist, wie von [`Zwischenspeicher::holen`]. Vorher `None`.
    /// Wartet nie. Nach der Antwort meldet jedes weitere Nachsehen, dass nichts da ist.
    #[must_use]
    pub fn nachsehen(&self) -> Option<Option<Vec<u8>>> {
        match self.0.try_recv() {
            Ok(fund) => Some(fund),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Eine gewöhnliche Datei, die der Posten liest.
#[derive(Debug)]
pub struct Dateibestellung(mpsc::Receiver<Dateiantwort>);

impl Dateibestellung {
    /// Der Inhalt oder warum er nicht kam, vorher `None`. Wartet nie. Die Antwort gibt es
    /// einmal, danach heisst es [`Dateifehler::KeinPosten`].
    #[must_use]
    pub fn nachsehen(&self) -> Option<Result<Arc<[u8]>, Dateifehler>> {
        match self.0.try_recv() {
            Ok(fund) => Some(fund),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Dateifehler::KeinPosten)),
        }
    }
}

/// Bestellt `name` aus `ordner`, etwa `texte/de.toml` aus dem Ordner des Programms. Kehrt
/// sofort zurück.
///
/// Der Name darf nicht aus dem Ordner hinausführen. Er kommt trotzdem nur aus dem Programm oder
/// aus einer Liste daneben, nie aus Spielstand oder Netz. Der Posten bringt jede Datei zu Ende,
/// bevor er die nächste nimmt, Grosses hält also andere auf.
#[must_use]
pub fn datei_bestellen(ordner: &Path, name: &str, eile: Eile) -> Dateibestellung {
    let (senden, empfangen) = mpsc::channel();
    let innen = (Path::new(name).components()).all(|c| matches!(c, Component::Normal(_)));
    if name.is_empty() || !innen {
        let _ = senden.send(Err(Dateifehler::Name));
    } else if besetzt() {
        POSTEN.datei_lesen(Dateilesen {
            pfad: ordner.join(name),
            eile,
            an: vec![senden],
        });
    }
    Dateibestellung(empfangen)
}

impl Zwischenspeicher {
    /// Wie [`Self::holen`], aber der Posten liest. Kehrt sofort zurück.
    ///
    /// Was gelesen und noch nicht abgeholt ist, liegt im Speicher. Wer viele Dateien will,
    /// bestellt darum nur wenige auf einmal. Wird eine Datei auf Vorrat doch dringend, genügt
    /// es, sie noch einmal zu bestellen.
    #[must_use]
    pub fn bestellen(&self, art: &'static str, schluessel: Pruefsumme, eile: Eile) -> Bestellung {
        let (senden, empfangen) = mpsc::channel();
        if besetzt() {
            POSTEN.lesen(Lesen {
                speicher: self.clone(),
                art,
                schluessel,
                eile,
                an: vec![senden],
            });
        }
        Bestellung(empfangen)
    }

    /// Wie [`Self::ablegen`], mit `behalten` wie [`Self::ablegen_statt_alter`], aber der
    /// Posten schreibt. Kehrt sofort zurück. Endet das Programm vorher oder mittendrin, fehlt nur
    /// die Datei, der nächste Start rechnet sie neu.
    pub fn nebenher_ablegen(
        &self,
        art: &'static str,
        schluessel: Pruefsumme,
        inhalt: Vec<u8>,
        behalten: Option<usize>,
    ) {
        if besetzt() {
            POSTEN.schreiben(Schreiben {
                speicher: self.clone(),
                art,
                schluessel,
                inhalt: Arc::new(inhalt),
                behalten,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn speicher(name: &str) -> Zwischenspeicher {
        let ordner = std::env::temp_dir().join(format!("v3-posten-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ordner);
        Zwischenspeicher::in_ordner(ordner, 1 << 20)
    }

    fn s(n: u64) -> Pruefsumme {
        Pruefsumme::von(n, b"")
    }

    fn bestellen(p: &Posten, z: &Zwischenspeicher, n: u64, eile: Eile) -> Bestellung {
        let (senden, empfangen) = mpsc::channel();
        p.lesen(Lesen {
            speicher: z.clone(),
            art: "probe",
            schluessel: s(n),
            eile,
            an: vec![senden],
        });
        Bestellung(empfangen)
    }

    fn ablegen(p: &Posten, z: &Zwischenspeicher, n: u64, inhalt: &[u8]) {
        p.schreiben(Schreiben {
            speicher: z.clone(),
            art: "probe",
            schluessel: s(n),
            inhalt: Arc::new(inhalt.to_vec()),
            behalten: None,
        });
    }

    #[test]
    fn dringendes_geht_vor_vorrat_und_schreiben_kommt_zuletzt() {
        let (p, z) = (Posten::default(), speicher("folge"));
        ablegen(&p, &z, 9, b"neu");
        let alle = [
            (1, Eile::Vorrat),
            (2, Eile::Dringend),
            (3, Eile::Vorrat),
            (4, Eile::Dringend),
        ]
        .map(|(n, e)| bestellen(&p, &z, n, e));
        // Was doch dringend wird, rückt vor.
        let noch = bestellen(&p, &z, 3, Eile::Dringend);
        let mut folge = Vec::new();
        while p.schritt() {
            let da = |b: &Bestellung| matches!(b.0.try_recv(), Ok(None));
            folge.extend((1..).zip(&alle).filter(|(_, b)| da(b)).map(|(n, _)| n));
            if z.pfad("probe", s(9)).exists() {
                folge.push(9);
            }
        }
        assert_eq!(folge, [2, 3, 4, 1, 9]);
        assert_eq!(noch.nachsehen(), Some(None));
        std::fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn dieselbe_datei_wird_einmal_gelesen_und_einmal_geschrieben() {
        let (p, z) = (Posten::default(), speicher("gleich"));
        ablegen(&p, &z, 1, b"alt");
        ablegen(&p, &z, 1, b"Inhalt");
        let zwei = [Eile::Vorrat, Eile::Vorrat].map(|e| bestellen(&p, &z, 1, e));
        // Einmal lesen, noch bevor sie auf der Platte steht, einmal schreiben
        assert!(p.schritt());
        assert!(!z.pfad("probe", s(1)).exists());
        for b in &zwei {
            assert_eq!(b.nachsehen(), Some(Some(b"Inhalt".to_vec())));
        }
        assert!(p.schritt() && !p.schritt());
        assert_eq!(z.holen("probe", s(1)).as_deref(), Some(&b"Inhalt"[..]));
        std::fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn eine_lange_schlange_steht_im_protokoll() {
        let (p, z, w) = (Posten::default(), speicher("lang"), Waechter::default());
        let angabe = Angabe {
            name: "probe",
            einheit: "Aufträge",
            folge: Folge::Vertagt,
            fest_weil: None,
        };
        p.oeffnen().stelle = Some(w.stelle(angabe, LANG, 0));
        let mut alle = vec![bestellen(&p, &z, 0, Eile::Vorrat)];
        assert!(w.auffaelliges().is_empty());
        alle.extend((1..=LANG).map(|n| bestellen(&p, &z, n, Eile::Vorrat)));
        assert_eq!(w.auffaelliges().len(), 1);
        while p.schritt() {}
        assert!(alle.iter().all(|b| b.nachsehen() == Some(None)));
        assert_eq!(w.stand()[0].belegt, 0);
    }

    const KIND: &str = "V3_POSTEN_KIND";

    /// Läuft nur als zweites Programm für die Prüfung darunter: schreibt grosse Dateien, bis
    /// es jemand abbricht.
    #[test]
    fn kind_schreibt_bis_zum_abbruch() {
        let Some(ordner) = std::env::var_os(KIND) else {
            return;
        };
        let z = Zwischenspeicher::in_ordner(ordner.into(), u64::MAX);
        let ab = Instant::now();
        while ab.elapsed() < Duration::from_secs(60) {
            z.nebenher_ablegen("probe", s(1), vec![7; 64 << 20], None);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn abbruch_mitten_im_schreiben_schadet_nicht() {
        let z = speicher("abbruch");
        let unfertige = || -> Vec<PathBuf> {
            let eintraege = std::fs::read_dir(&z.ordner).into_iter().flatten();
            let pfade = eintraege.flatten().map(|e| e.path());
            pfade
                .filter(|p| p.extension().is_some_and(|e| e == "neu"))
                .collect()
        };
        let ab = Instant::now();
        // Der Abbruch kann genau zwischen zwei Dateien fallen, dann noch einmal.
        while unfertige().is_empty() {
            assert!(ab.elapsed() < Duration::from_secs(60), "nie getroffen");
            let _ = std::fs::remove_dir_all(&z.ordner);
            let mut kind = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "zwischenspeicher::posten::tests::kind_schreibt_bis_zum_abbruch",
                ])
                .env(KIND, &z.ordner)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let gross = |p: &PathBuf| std::fs::metadata(p).is_ok_and(|m| m.len() > 1 << 20);
            while !unfertige().iter().any(gross) && ab.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(1));
            }
            kind.kill().unwrap();
            kind.wait().unwrap();
        }
        // Der nächste Start findet nichts oder eine heile Datei früherer Runden, legt neu ab
        // und liest es wieder.
        let fund = z.holen("probe", s(1));
        assert!(fund.is_none_or(|f| f == vec![7; 64 << 20]));
        assert_eq!(z.holen("probe", s(2)), None);
        z.ablegen("probe", s(1), b"neu gerechnet").unwrap();
        assert_eq!(
            z.holen("probe", s(1)).as_deref(),
            Some(&b"neu gerechnet"[..])
        );
        // Junges könnte ein anderes Programm noch schreiben, es bleibt. Altes geht.
        let alte = unfertige();
        assert!(!alte.is_empty());
        for p in &alte {
            let d = std::fs::File::options().write(true).open(p).unwrap();
            d.set_modified(std::time::SystemTime::now() - 2 * super::super::UNFERTIG_BIS)
                .unwrap();
        }
        z.ablegen("probe", s(2), b"x").unwrap();
        assert!(unfertige().is_empty(), "Unfertiges bleibt liegen");
        std::fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn der_faden_schreibt_und_liest() {
        let z = speicher("faden");
        z.nebenher_ablegen("probe", s(3), vec![3; 1000], None);
        let b = z.bestellen("probe", s(3), Eile::Dringend);
        let ab = Instant::now();
        let fund = loop {
            if let Some(f) = b.nachsehen() {
                break f;
            }
            assert!(ab.elapsed() < Duration::from_secs(60), "keine Antwort");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(fund, Some(vec![3; 1000]));
        while !z.pfad("probe", s(3)).exists() {
            assert!(ab.elapsed() < Duration::from_secs(60), "nichts geschrieben");
            std::thread::sleep(Duration::from_millis(1));
        }
        let _ = std::fs::remove_dir_all(&z.ordner);
    }

    #[test]
    fn gewoehnliche_dateien_nennen_den_grund_wenn_sie_nicht_kommen() {
        let ordner = speicher("dateien").ordner;
        std::fs::create_dir_all(ordner.join("texte")).unwrap();
        std::fs::write(ordner.join("texte/de.toml"), b"a = 'b'").unwrap();
        let holen = |name: &str| {
            let b = datei_bestellen(&ordner, name, Eile::Dringend);
            let seit = Instant::now();
            loop {
                if let Some(fund) = b.nachsehen() {
                    return fund;
                }
                assert!(seit.elapsed() < Duration::from_secs(10), "keine Antwort");
                std::thread::yield_now();
            }
        };
        assert_eq!(holen("texte/de.toml").as_deref(), Ok(&b"a = 'b'"[..]));
        assert_eq!(holen("texte/fr.toml"), Err(Dateifehler::Fehlt));
        // Ein Ordner ist da, aber keine Datei.
        assert!(matches!(holen("texte"), Err(Dateifehler::Unlesbar(_))));
        for name in ["../de.toml", "", "C:/de.toml", "/de.toml", "texte/../../x"] {
            assert_eq!(holen(name), Err(Dateifehler::Name), "{name}");
        }
        std::fs::remove_dir_all(&ordner).unwrap();
    }

    #[test]
    fn dringendes_geht_vor_und_dieselbe_datei_wird_einmal_gelesen() {
        let p = Posten::default();
        let z = speicher("dateifolge");
        let datei = |name: &str, eile| {
            let (senden, empfangen) = mpsc::channel();
            p.datei_lesen(Dateilesen {
                pfad: z.ordner.join(name),
                eile,
                an: vec![senden],
            });
            empfangen
        };
        let (a, b) = (datei("a", Eile::Vorrat), datei("b", Eile::Vorrat));
        let (senden, vorrat) = mpsc::channel();
        p.lesen(Lesen {
            speicher: z.clone(),
            art: "probe",
            schluessel: s(9),
            eile: Eile::Dringend,
            an: vec![senden],
        });
        // Aus dem Zwischenspeicher eilt es, danach kommt b, denn es wurde dringend.
        assert!(p.schritt());
        assert_eq!(vorrat.try_recv(), Ok(None));
        let nochmals = datei("b", Eile::Dringend);
        assert!(p.schritt());
        assert_eq!(b.try_recv(), Ok(Err(Dateifehler::Fehlt)));
        assert_eq!(nochmals.try_recv(), Ok(Err(Dateifehler::Fehlt)));
        assert_eq!(a.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(p.schritt());
        assert_eq!(a.try_recv(), Ok(Err(Dateifehler::Fehlt)));
        assert!(!p.schritt());
    }
}
