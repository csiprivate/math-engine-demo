//! Zwischenspeicher auf der Platte für Erzeugtes, das lange rechnet.
//!
//! Der Inhalt ist jederzeit entbehrlich: Fehlt eine Datei, ist sie veraltet
//! oder beschädigt, liefert [`Zwischenspeicher::holen`] nichts, und der Aufrufer
//! erzeugt neu. Der Schlüssel muss alles enthalten, wovon das Ergebnis abhängt,
//! auch die Fassung des Erzeugers.
//!
//! Mehrere Programme dürfen denselben Ordner benutzen. Jede Datei entsteht unter
//! einem eigenen Namen und bekommt erst fertig ihren endgültigen.
//!
//! Eine Vorschau darf ihren Inhalt mitbringen: Liegt neben dem Programm ein Ordner
//! [`BEILAGE`], liest [`Zwischenspeicher::holen`] auch dort, ändert darin aber nie etwas.

mod posten;

pub use posten::{Bestellung, Dateibestellung, Dateifehler, Eile, datei_bestellen, ueberwachen};

use crate::pruefsumme::Pruefsumme;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

/// Ordner für alle Zwischenspeicher. «aus» schaltet sie ab.
pub const UMGEBUNG: &str = "MATH_ENGINE_CACHE";

/// Grenze für den ganzen Ordner in MiB, für Rechner, auf denen viele Fassungen nebeneinander
/// arbeiten. Dann gilt nur sie: Je Art bleibt so viel liegen, wie insgesamt hineinpasst,
/// denn dort arbeiten viele Stände nebeneinander. Bei 0 kommt nichts Neues dazu, und
/// nichts wird gelöscht. Die Dateien liegen dann im Unterordner [`STAENDE`]: Programme von
/// vor dem 24. Dezember 2026 kennen die Grenze nicht und räumten sonst alles bis auf 2 GB weg.
pub const GRENZE: &str = "ENGINE_V3_VORRAT_GRENZE";

const STAENDE: &str = "staende";

/// Mitgelieferter Vorrat neben dem Programm, siehe `werkzeuge/beilage.py`.
pub const BEILAGE: &str = "Vorrat";

const KENNUNG: [u8; 8] = *b"V3VORR01";
const KOPF: usize = 8 + 16 + 16 + 8;
const ENDUNG: &str = "vorrat";
/// Alles zusammen ohne [`GRENZE`], älteste Dateien gehen zuerst. Ein Weltstand braucht rund
/// 250 MB, Platz ist also für etwa sechs Programme nebeneinander.
const HOECHSTENS: u64 = 2 << 30;
/// Unfertige Dateien abgebrochener Programme.
const UNFERTIG_BIS: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug)]
pub struct Zwischenspeicher {
    ordner: PathBuf,
    hoechstens: u64,
    /// Ob [`Self::ablegen_statt_alter`] je Art nur wenige Dateien behält.
    je_art: bool,
    beilage: Option<PathBuf>,
}

impl Zwischenspeicher {
    /// Der gemeinsame Ordner des Benutzers, `None` wenn es keinen gibt oder der
    /// Speicher abgeschaltet ist.
    #[must_use]
    pub fn oeffnen() -> Option<Self> {
        let ordner = match std::env::var_os(UMGEBUNG) {
            Some(w) if w == "aus" => return None,
            Some(w) if !w.is_empty() => PathBuf::from(w),
            _ => {
                let heim = std::env::var_os("LOCALAPPDATA")
                    .or_else(|| std::env::var_os("XDG_CACHE_HOME"))?;
                PathBuf::from(heim).join("MathEngineDemo").join("Cache")
            }
        };
        let beilage = std::env::current_exe()
            .ok()
            .and_then(|p| Some(p.parent()?.join(BEILAGE)))
            .filter(|b| b.is_dir());
        let grenze = std::env::var(GRENZE).ok().and_then(|g| grenze(&g));
        let ordner = if grenze.is_some() {
            ordner.join(STAENDE)
        } else {
            ordner
        };
        Some(Self {
            beilage,
            je_art: grenze.is_none(),
            ..Self::in_ordner(ordner, grenze.unwrap_or(HOECHSTENS))
        })
    }

    #[must_use]
    pub fn in_ordner(ordner: PathBuf, hoechstens: u64) -> Self {
        Self {
            ordner,
            hoechstens,
            je_art: true,
            beilage: None,
        }
    }

    fn pfad(&self, art: &str, schluessel: Pruefsumme) -> PathBuf {
        self.ordner.join(dateiname(art, schluessel))
    }

    /// Der abgelegte Inhalt, geprüft gegen Schlüssel, Länge und Prüfsumme. Fehlt er im
    /// Ordner des Benutzers, gilt die Beilage.
    #[must_use]
    pub fn holen(&self, art: &str, schluessel: Pruefsumme) -> Option<Vec<u8>> {
        self.eigener(art, schluessel).or_else(|| {
            let pfad = self.beilage.as_ref()?.join(dateiname(art, schluessel));
            lesen(&mut nur_lesen(&pfad).ok()?, schluessel)
        })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: Dateien des Zwischenspeichers"
    )]
    fn eigener(&self, art: &str, schluessel: Pruefsumme) -> Option<Vec<u8>> {
        let pfad = self.pfad(art, schluessel);
        // Vor dem Lesen, damit ein anderes Programm sie beim Aufräumen für benutzt hält.
        if let Ok(d) = File::options().write(true).open(&pfad) {
            let _ = d.set_modified(SystemTime::now());
        }
        let mut datei = File::open(&pfad).ok()?;
        let inhalt = lesen(&mut datei, schluessel);
        drop(datei);
        if inhalt.is_none() {
            let _ = fs::remove_file(&pfad);
        }
        inhalt
    }

    /// Legt `inhalt` ab und räumt auf. Ein Fehler schadet nur dem nächsten Start.
    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: Dateien des Zwischenspeichers"
    )]
    pub fn ablegen(&self, art: &str, schluessel: Pruefsumme, inhalt: &[u8]) -> io::Result<()> {
        static NUMMER: AtomicU32 = AtomicU32::new(0);
        if self.hoechstens == 0 {
            return Ok(());
        }
        fs::create_dir_all(&self.ordner)?;
        let nr = NUMMER.fetch_add(1, Ordering::Relaxed);
        let vorlaeufig = self.ordner.join(format!("{}-{nr}.neu", std::process::id()));
        let geschrieben = (|| {
            let mut d = File::create(&vorlaeufig)?;
            d.write_all(&KENNUNG)?;
            d.write_all(&schluessel.0.to_le_bytes())?;
            d.write_all(&Pruefsumme::von(0, inhalt).0.to_le_bytes())?;
            d.write_all(&(inhalt.len() as u64).to_le_bytes())?;
            d.write_all(inhalt)?;
            drop(d);
            fs::rename(&vorlaeufig, self.pfad(art, schluessel))
        })();
        if geschrieben.is_err() {
            let _ = fs::remove_file(&vorlaeufig);
        }
        self.aufraeumen();
        geschrieben
    }

    /// Wie [`Self::ablegen`] für grosse Dateien, von denen jede neue Fassung eine eigene
    /// anlegt: Von dieser Art bleiben nur die `behalten` zuletzt benutzten.
    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: Dateien des Zwischenspeichers"
    )]
    pub fn ablegen_statt_alter(
        &self,
        art: &str,
        schluessel: Pruefsumme,
        inhalt: &[u8],
        behalten: usize,
    ) -> io::Result<()> {
        self.ablegen(art, schluessel, inhalt)?;
        if !self.je_art {
            return Ok(());
        }
        let mut eigene: Vec<_> = fs::read_dir(&self.ordner)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().and_then(|n| n.to_str());
                // Hinter der Art folgt nur der Schlüssel, «land» trifft «landwind» nicht.
                name.and_then(|n| n.strip_prefix(art)?.strip_prefix('-'))
                    .is_some_and(|n| n.ends_with(ENDUNG) && !n.contains('-'))
            })
            .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
            .collect();
        eigene.sort();
        eigene.reverse();
        for (zeit, alt) in eigene.into_iter().skip(behalten) {
            weglegen(&alt, zeit);
        }
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: Dateien des Zwischenspeichers"
    )]
    fn aufraeumen(&self) {
        let Ok(eintraege) = fs::read_dir(&self.ordner) else {
            return;
        };
        let jetzt = SystemTime::now();
        let mut fertige = Vec::new();
        for e in eintraege.flatten() {
            let (pfad, Ok(m)) = (e.path(), e.metadata()) else {
                continue;
            };
            let zeit = m.modified().unwrap_or(jetzt);
            match pfad.extension().and_then(|e| e.to_str()) {
                Some(ENDUNG) => fertige.push((zeit, m.len(), pfad)),
                Some("neu") if jetzt.duration_since(zeit).is_ok_and(|d| d > UNFERTIG_BIS) => {
                    let _ = fs::remove_file(pfad);
                }
                _ => {}
            }
        }
        fertige.sort();
        let mut summe: u64 = fertige.iter().map(|f| f.1).sum();
        for (zeit, laenge, pfad) in fertige {
            if summe <= self.hoechstens {
                break;
            }
            if weglegen(&pfad, zeit) {
                summe -= laenge;
            }
        }
    }
}

/// Angabe aus [`GRENZE`] in Byte.
fn grenze(mib: &str) -> Option<u64> {
    mib.trim().parse::<u64>().ok()?.checked_mul(1 << 20)
}

/// Löscht eine Datei, ausser jemand hat sie seit `zeit` benutzt. Wahr, wenn sie danach
/// fehlt. Räumen zwei Programme zugleich auf, zählt so jedes auch, was das andere gelöscht
/// hat, und keines löscht mehr als nötig. Wer eine Datei schon offen hat, liest sie zu Ende.
#[expect(
    clippy::disallowed_methods,
    reason = "Laden: Dateien des Zwischenspeichers"
)]
fn weglegen(pfad: &Path, zeit: SystemTime) -> bool {
    match fs::metadata(pfad).and_then(|m| m.modified()) {
        Ok(jetzt) if jetzt == zeit => {
            fs::remove_file(pfad).map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |()| true)
        }
        Ok(_) => false,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

fn dateiname(art: &str, schluessel: Pruefsumme) -> String {
    format!("{art}-{schluessel}.{ENDUNG}")
}

/// Öffnet etwas Mitgeliefertes, daran ändert das Programm nie etwas.
#[expect(
    clippy::disallowed_methods,
    reason = "Laden: Dateien, die neben dem Programm liegen"
)]
fn nur_lesen(pfad: &Path) -> io::Result<File> {
    File::open(pfad)
}

fn lesen(datei: &mut File, schluessel: Pruefsumme) -> Option<Vec<u8>> {
    let mut kopf = [0; KOPF];
    datei.read_exact(&mut kopf).ok()?;
    let zahl = |ab: usize| u128::from_le_bytes(kopf[ab..ab + 16].try_into().unwrap_or_default());
    let laenge = u64::from_le_bytes(kopf[40..].try_into().ok()?);
    // Vor dem Lesen, damit eine falsche Länge keinen Speicher belegt.
    if kopf[..8] != KENNUNG
        || zahl(8) != schluessel.0
        || datei.metadata().ok()?.len() != laenge.checked_add(KOPF as u64)?
    {
        return None;
    }
    let mut inhalt = Vec::with_capacity(usize::try_from(laenge).ok()?);
    datei.read_to_end(&mut inhalt).ok()?;
    (Pruefsumme::von(0, &inhalt).0 == zahl(24)).then_some(inhalt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leer(name: &str, hoechstens: u64) -> Zwischenspeicher {
        let ordner = std::env::temp_dir().join(format!("v3-vorrat-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&ordner);
        Zwischenspeicher::in_ordner(ordner, hoechstens)
    }

    #[test]
    fn beschaedigtes_und_fremdes_gilt_als_fehlend() {
        let z = leer("schaden", 1 << 20);
        let (a, b) = (Pruefsumme::von(1, b"a"), Pruefsumme::von(2, b"b"));
        assert_eq!(z.holen("probe", a), None);
        z.ablegen("probe", a, b"Inhalt").unwrap();
        assert_eq!(z.holen("probe", a).as_deref(), Some(&b"Inhalt"[..]));
        assert_eq!(z.holen("probe", b), None);
        let pfad = z.pfad("probe", a);
        let gut = fs::read(&pfad).unwrap();
        // Jedes gekippte Byte und jede Kürzung fällt auf.
        for i in 0..gut.len() {
            let mut kaputt = gut.clone();
            kaputt[i] ^= 0x10;
            fs::write(&pfad, &kaputt).unwrap();
            assert_eq!(z.holen("probe", a), None, "Byte {i}");
            fs::write(&pfad, &gut[..i]).unwrap();
            assert_eq!(z.holen("probe", a), None, "Länge {i}");
        }
        assert!(!pfad.exists(), "Unbrauchbares bleibt nicht liegen");
        fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn beilage_ergaenzt_und_bleibt_unveraendert() {
        let (eigen, bei) = (leer("eigen", 1 << 20), leer("beilage", 1 << 20));
        let s = |n: u64| Pruefsumme::von(n, b"");
        bei.ablegen("probe", s(1), b"mitgebracht").unwrap();
        bei.ablegen("probe", s(2), b"alt").unwrap();
        fs::write(bei.pfad("probe", s(3)), b"kaputt").unwrap();
        let z = Zwischenspeicher {
            beilage: Some(bei.ordner.clone()),
            ..eigen
        };
        z.ablegen("probe", s(2), b"eigen").unwrap();
        let holen = |n| z.holen("probe", s(n));
        assert_eq!(holen(1).as_deref(), Some(&b"mitgebracht"[..]));
        assert_eq!(holen(2).as_deref(), Some(&b"eigen"[..]));
        assert_eq!(holen(3), None);
        assert!(bei.pfad("probe", s(3)).exists(), "Dort löscht niemand");
        for o in [&z.ordner, &bei.ordner] {
            fs::remove_dir_all(o).unwrap();
        }
    }

    #[test]
    fn neue_fassung_raeumt_nur_die_eigenen_alten_weg() {
        let z = leer("statt", 1 << 20);
        let s = |n: u64| Pruefsumme::von(n, b"");
        z.ablegen("landwind", s(9), b"fremd").unwrap();
        for n in 0..4 {
            z.ablegen_statt_alter("land", s(n), b"eigen", 2).unwrap();
            let d = File::options().write(true).open(z.pfad("land", s(n)));
            let vor = Duration::from_secs(100 - n);
            d.unwrap().set_modified(SystemTime::now() - vor).unwrap();
        }
        let da = [0, 1, 2, 3].map(|n| z.pfad("land", s(n)).exists());
        assert_eq!(da, [false, false, true, true]);
        assert!(z.pfad("landwind", s(9)).exists(), "Fremdes bleibt");
        fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn eigene_grenze_laesst_viele_staende_nebeneinander() {
        assert_eq!(grenze(" 40960\r"), Some(40 << 30));
        assert_eq!([grenze(""), grenze("viel")], [None, None]);
        let s = |n: u64| Pruefsumme::von(n, b"");
        let mut z = leer("staende", 1 << 20);
        z.je_art = false;
        for n in 0..5 {
            z.ablegen_statt_alter("karte", s(n), b"Insel", 2).unwrap();
        }
        assert!((0..5).all(|n| z.holen("karte", s(n)).is_some()));
        // Ohne Platz bleibt alles, wie es ist.
        z.hoechstens = 0;
        z.ablegen("karte", s(5), b"Insel").unwrap();
        let da = (0..6).filter(|n| z.pfad("karte", s(*n)).exists()).count();
        assert_eq!(da, 5);
        fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn aufraeumen_verschont_was_ein_anderer_eben_liest() {
        let z = leer("zugleich", 1 << 20);
        let s = Pruefsumme::von(1, b"");
        z.ablegen("probe", s, b"Inhalt").unwrap();
        let pfad = z.pfad("probe", s);
        let alt = SystemTime::now() - Duration::from_secs(100);
        let d = File::options().write(true).open(&pfad);
        d.unwrap().set_modified(alt).unwrap();
        let gesehen = fs::metadata(&pfad).unwrap().modified().unwrap();
        // Zwischen Zählen und Löschen benutzt sie ein anderes Programm.
        assert!(z.holen("probe", s).is_some());
        assert!(!weglegen(&pfad, gesehen) && pfad.exists());
        let gesehen = fs::metadata(&pfad).unwrap().modified().unwrap();
        // Wer sie offen hat, liest weiter, auch wenn sie jetzt verschwindet.
        let mut offen = File::open(&pfad).unwrap();
        assert!(weglegen(&pfad, gesehen) && weglegen(&pfad, gesehen));
        assert_eq!(lesen(&mut offen, s).as_deref(), Some(&b"Inhalt"[..]));
        fs::remove_dir_all(&z.ordner).unwrap();
    }

    #[test]
    fn aelteste_dateien_weichen_zuerst() {
        let z = leer("grenze", 3 * (1000 + KOPF as u64));
        let s = |n: u64| Pruefsumme::von(n, b"");
        for n in 0..3 {
            z.ablegen("probe", s(n), &[0; 1000]).unwrap();
            let d = File::options().write(true).open(z.pfad("probe", s(n)));
            let vor = Duration::from_secs(100 - n);
            d.unwrap().set_modified(SystemTime::now() - vor).unwrap();
        }
        // Die älteste wird benutzt und damit zur jüngsten.
        assert!(z.holen("probe", s(0)).is_some());
        z.ablegen("probe", s(3), &[0; 1000]).unwrap();
        let da = [0, 1, 2, 3].map(|n| z.pfad("probe", s(n)).exists());
        assert_eq!(da, [true, false, true, true]);
        fs::remove_dir_all(&z.ordner).unwrap();
    }
}
