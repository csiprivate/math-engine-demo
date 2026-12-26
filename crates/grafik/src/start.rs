//! Zeiten des Programmstarts je Abschnitt.
//!
//! Die Messung beginnt mit [`beginnen`] und endet mit [`beenden`]. Davor und
//! danach führen [`abschnitt`] und [`einzeln`] ihre Arbeit nur aus. Abschnitte
//! dürfen ineinander und nebeneinander in mehreren Fäden laufen, darum stehen
//! Beginn und Ende dabei und nicht nur die Dauer.

use std::{
    fmt::Write as _,
    sync::Mutex,
    thread::ThreadId,
    time::{Duration, Instant},
};

struct Eintrag {
    name: &'static str,
    von: Duration,
    bis: Duration,
    faden: ThreadId,
    /// Bei vielen gleichartigen Teilen, etwa Pipelines, der Name des Teils.
    teil: Option<String>,
}

struct Messung {
    beginn: Instant,
    eintraege: Vec<Eintrag>,
}

static LAUFEND: Mutex<Option<Messung>> = Mutex::new(None);

fn laufend() -> std::sync::MutexGuard<'static, Option<Messung>> {
    // Ein abgebrochener Faden lässt die Liste gültig zurück.
    LAUFEND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Zeitpunkt 0 der Messung. Am besten die erste Zeile des Programms.
pub fn beginnen() {
    *laufend() = Some(Messung {
        beginn: Instant::now(),
        eintraege: Vec::new(),
    });
}

fn messen<R>(name: &'static str, teil: Option<String>, arbeit: impl FnOnce() -> R) -> R {
    let von = laufend().as_ref().map(|m| m.beginn.elapsed());
    let r = arbeit();
    if let (Some(von), Some(m)) = (von, laufend().as_mut()) {
        m.eintraege.push(Eintrag {
            name,
            von,
            bis: m.beginn.elapsed(),
            faden: std::thread::current().id(),
            teil,
        });
    }
    r
}

/// Führt `arbeit` aus und hält sie als eigenen Abschnitt fest.
pub fn abschnitt<R>(name: &'static str, arbeit: impl FnOnce() -> R) -> R {
    messen(name, None, arbeit)
}

/// Eines von vielen gleichartigen Teilen. Der Bericht fasst sie zusammen und
/// nennt den längsten.
pub fn einzeln<R>(name: &'static str, teil: Option<&str>, arbeit: impl FnOnce() -> R) -> R {
    messen(name, Some(teil.unwrap_or("ohne Namen").to_owned()), arbeit)
}

/// Hält als einzelnen Teil fest, was seit `beginn` verging.
pub fn seit(name: &'static str, beginn: Instant) {
    seit_einzeln(name, "", beginn);
}

/// Wie [`seit`], der Bericht nennt den längsten Teil mit Namen.
pub fn seit_einzeln(name: &'static str, teil: &str, beginn: Instant) {
    if let Some(m) = laufend().as_mut() {
        let bis = m.beginn.elapsed();
        m.eintraege.push(Eintrag {
            name,
            von: bis.saturating_sub(beginn.elapsed()),
            bis,
            faden: std::thread::current().id(),
            teil: Some(teil.to_owned()),
        });
    }
}

/// Beendet die Messung. Je Zeile Abschnitt, Beginn, Ende und Dauer in ms, Zahl
/// der Teile, ihre Summe über alle Fäden und der längste Teil. `None` ohne laufende Messung.
pub fn beenden() -> Option<String> {
    let m = laufend().take()?;
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let mut text = "abschnitt;von;bis;dauer;teile;summe;fäden;längster;name\n".to_owned();
    let mut zeile = |teile: &[&Eintrag]| {
        let von = teile.iter().map(|e| e.von).min().unwrap_or_default();
        let bis = teile.iter().map(|e| e.bis).max().unwrap_or_default();
        let summe: Duration = teile.iter().map(|e| e.bis - e.von).sum();
        let mut faeden: Vec<_> = teile.iter().map(|e| e.faden).collect();
        faeden.sort_by_key(|f| format!("{f:?}"));
        faeden.dedup();
        let Some(lang) = teile.iter().max_by_key(|e| e.bis - e.von) else {
            return;
        };
        let _ = writeln!(
            text,
            "{};{:.1};{:.1};{:.1};{};{:.1};{};{:.1};{}",
            teile[0].name,
            ms(von),
            ms(bis),
            ms(bis - von),
            teile.len(),
            ms(summe),
            faeden.len(),
            ms(lang.bis - lang.von),
            lang.teil.as_deref().unwrap_or("")
        );
    };
    let (mut viele, mut ganze): (Vec<_>, Vec<_>) =
        m.eintraege.iter().partition(|e| e.teil.is_some());
    ganze.sort_by_key(|e| e.von);
    for e in ganze {
        zeile(&[e]);
    }
    viele.sort_by_key(|e| e.name);
    for teile in viele.chunk_by(|a, b| a.name == b.name) {
        zeile(teile);
    }
    let _ = writeln!(
        text,
        "gesamt;0;{0:.1};{0:.1};1;{0:.1};1;{0:.1};",
        ms(m.beginn.elapsed())
    );
    Some(text)
}
