//! Was wgpu und der Treiber zu einem Ausfall der Karte sagen.
//!
//! wgpu kennt nur drei Ausfälle: voller Speicher, Gerät verloren und «Unexpected error
//! variant». Den wahren Fehler von Vulkan schreibt es allein in sein Logbuch, und ohne
//! Abnehmer geht er verloren. Hier landet er auf stderr und für das Protokoll in einer Liste.

use std::sync::{
    Mutex, Once, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// Mehr verschiedene Meldungen sagen nichts Neues, nach einem Ausfall folgen Hunderte.
const HOECHSTENS: usize = 40;

static MELDUNGEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
static AUSGEFALLEN: AtomicBool = AtomicBool::new(false);
static VOLL: AtomicBool = AtomicBool::new(false);

struct Logbuch;

/// Nur Fehler, und nur von der Grafik.
fn wichtig(m: &log::Metadata<'_>) -> bool {
    let von = |paket| m.target().starts_with(paket);
    m.level() <= log::Level::Error && (von("wgpu") || von("gpu_allocator") || von("naga"))
}

impl log::Log for Logbuch {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        wichtig(m)
    }
    fn log(&self, r: &log::Record<'_>) {
        if wichtig(r.metadata()) {
            melden(format!("grafik/treiber: {}: {}", r.target(), r.args()));
        }
    }
    fn flush(&self) {}
}

/// Fängt ab jetzt die Fehler von wgpu auf. Weitere Aufrufe tun nichts.
pub(crate) fn mithoeren() {
    static EINMAL: Once = Once::new();
    EINMAL.call_once(|| {
        // Hat das Programm schon ein eigenes Logbuch, bleibt es dabei.
        if log::set_logger(&Logbuch).is_ok() {
            log::set_max_level(log::LevelFilter::Error);
        }
    });
}

pub(crate) fn melden(text: String) {
    // Eine vergiftete Liste ist nach einem Ausfall zu erwarten und gültig.
    let mut m = MELDUNGEN.lock().unwrap_or_else(PoisonError::into_inner);
    if m.len() < HOECHSTENS && !m.contains(&text) {
        eprintln!("{text}");
        m.push(text);
    }
}

/// Die Karte nimmt keine Arbeit mehr an.
pub(crate) fn verloren(text: &str) {
    // Geht er beim Schreiben oder Einreichen aus, sagt wgpu es nur hier.
    if text.eq_ignore_ascii_case("out of memory") {
        VOLL.store(true, Ordering::Release);
    }
    AUSGEFALLEN.store(true, Ordering::Release);
    melden(format!("Die Grafikkarte ist ausgefallen: {text}"));
}

/// Ob ein Gerät dieses Programms ausgefallen ist. Es kommt nicht wieder.
#[must_use]
pub fn ausgefallen() -> bool {
    AUSGEFALLEN.load(Ordering::Acquire)
}

/// Etwas fand auf der Karte keinen Platz. Sie selbst arbeitet weiter.
pub(crate) fn speicher_voll(text: &str) {
    VOLL.store(true, Ordering::Release);
    melden(format!("Der Speicher der Grafikkarte ist voll: {text}"));
}

/// Ob diesem Programm der Speicher der Karte ausging.
#[must_use]
pub fn war_voll() -> bool {
    VOLL.load(Ordering::Acquire)
}

/// Alle Meldungen bisher, in ihrer Reihenfolge.
#[must_use]
pub fn meldungen() -> Vec<String> {
    let m = MELDUNGEN.lock().unwrap_or_else(PoisonError::into_inner);
    m.clone()
}

/// Tut so, als fiele die Karte aus, für die Probe des neuen Starts.
pub fn vortaeuschen() {
    log::error!(target: "wgpu_hal::vulkan", "Unexpected Vulkan error: PROBE");
    verloren("nur vorgetäuscht");
}
