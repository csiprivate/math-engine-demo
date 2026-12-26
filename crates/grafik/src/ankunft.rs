//! Wann eine Rückmeldung der Karte gilt.
//!
//! Rückmeldungen gelten, sobald sie da sind. Wann das ist, hängt vom Rechner ab, und
//! damit auch, was die Welt daraus macht. Wer aus ihnen etwas an der Welt ändert, fragt
//! darum hier, ob sie da sind. So lässt sich aufzeichnen, bei welcher Frage jede ankam,
//! und ein zweiter Lauf mit gleichem Verlauf bekommt sie bei derselben Frage.
//!
//! Gezählt werden Fragen und nicht Schritte: Eine Runde kann mehrere Schritte haben oder
//! keinen, die Folge der Fragen bleibt in einem gleichen Verlauf dieselbe. Jeder Kanal
//! zählt für sich, denn sie fragen aus verschiedenen Fäden. Eine Frage, die von der Uhr
//! oder der Bildrate abhängt, gehört in keinen Kanal, sonst passt die Zählung im zweiten
//! Lauf nicht. [`Ankunft::beenden`] nennt jeden Kanal, der öfter oder seltener fragte.
//!
//! Bekommt ein Teil der Welt seine Rückmeldungen als Meldung, zeichnet auf, wer sie
//! schickt. Der Teil fragt hier nicht mehr.

use crate::kartenweg::pollen;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// So lange wartet das Abspielen auf eine Antwort, die es damals gab.
const GEDULD: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 10_000 });

/// Was ein Kanal gefragt hat und bei welchen Fragen eine Rückmeldung galt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Kanal {
    fragen: u64,
    galt: Vec<u64>,
}

/// Die Ankunft aller Rückmeldungen eines Laufs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aufzeichnung(BTreeMap<String, Kanal>);

#[derive(Default)]
struct Stand {
    lauf: Aufzeichnung,
    /// Woran sich der Lauf hält, beim Aufzeichnen nichts.
    vorlage: Option<Aufzeichnung>,
    /// Um so viele Fragen kommt jede Rückmeldung mindestens zu spät.
    verzug: u64,
}

/// Kopien meinen dasselbe.
#[derive(Clone)]
pub struct Ankunft {
    device: wgpu::Device,
    stand: Arc<Mutex<Stand>>,
    /// Ob aufgezeichnet oder abgespielt wird. Sonst braucht eine Frage kein Schloss.
    zaehlt: Arc<AtomicBool>,
    vorlauf: Arc<AtomicBool>,
}

impl Ankunft {
    pub(crate) fn neu(device: &wgpu::Device) -> Self {
        Self {
            device: device.clone(),
            stand: Arc::default(),
            zaehlt: Arc::default(),
            vorlauf: Arc::default(),
        }
    }

    fn stand(&self) -> MutexGuard<'_, Stand> {
        self.stand.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ob die Rückmeldung gilt. `da` sagt, ob sie angekommen ist. Wer `kanal` benutzt, darf
    /// nur fragen, solange er auf eine wartet.
    #[must_use]
    pub fn gilt(&self, kanal: &str, da: impl Fn() -> bool) -> bool {
        if !self.zaehlt.load(Ordering::Acquire) {
            return da();
        }
        let (nr, soll) = {
            let mut s = self.stand();
            let s = &mut *s;
            let k = s.lauf.0.entry(kanal.to_owned()).or_default();
            let nr = k.fragen;
            k.fragen += 1;
            let soll = match &s.vorlage {
                Some(v) => (v.0.get(kanal)).is_some_and(|v| v.galt.binary_search(&nr).is_ok()),
                None => nr >= k.galt.last().map_or(0, |n| n + 1) + s.verzug && da(),
            };
            (nr, soll)
        };
        if soll && !da() {
            self.warten();
            // Dahinter kann noch der Hintergrund rechnen, etwa eine Kopie packen.
            let bis = Instant::now() + GEDULD;
            while !da() && Instant::now() < bis {
                std::thread::yield_now();
            }
        }
        let gilt = soll && da();
        if gilt && let Some(k) = self.stand().lauf.0.get_mut(kanal) {
            k.galt.push(nr);
        }
        gilt
    }

    /// Wie [`Self::gilt`]. Im Vorlauf wartet die Frage aber auf die Antwort, sonst hinge
    /// die Welt beim ersten Bild davon ab, wie schnell die Karte war.
    #[must_use]
    pub fn gilt_im_vorlauf_sicher(&self, kanal: &str, da: impl Fn() -> bool) -> bool {
        if self.vorlauf.load(Ordering::Acquire) {
            if !da() {
                self.warten();
            }
            return da();
        }
        self.gilt(kanal, da)
    }

    fn warten(&self) {
        // Antwortet die Karte nicht, bleibt die Rückmeldung aus, und das sieht der Aufrufer.
        let _ = pollen(&self.device, wgpu::PollType::wait_indefinitely());
    }

    /// Vor und nach einem Vorlauf, in dem kein Bild auf jemanden wartet.
    pub fn im_vorlauf(&self, an: bool) {
        self.vorlauf.store(an, Ordering::Release);
    }

    /// Zeichnet ab jetzt auf. Mit `verzug` gilt jede Rückmeldung frühestens nach so vielen
    /// vergeblichen Fragen, als wäre die Karte langsam. Im Spiel ist er null.
    pub fn aufzeichnen(&self, verzug: u64) {
        self.beginnen(None, verzug);
    }

    /// Spielt ab jetzt diese Aufzeichnung ab.
    pub fn abspielen(&self, vorlage: Aufzeichnung) {
        self.beginnen(Some(vorlage), 0);
    }

    fn beginnen(&self, vorlage: Option<Aufzeichnung>, verzug: u64) {
        *self.stand() = Stand {
            lauf: Aufzeichnung::default(),
            vorlage,
            verzug,
        };
        self.zaehlt.store(true, Ordering::Release);
    }

    /// Beendet Aufzeichnen oder Abspielen und liefert, was in diesem Lauf geschah. Nach dem
    /// Abspielen steht dahinter jeder Kanal, der anders fragte als damals oder dessen
    /// Rückmeldung ausblieb. Dann war der Verlauf ein anderer.
    pub fn beenden(&self) -> (Aufzeichnung, Vec<String>) {
        self.zaehlt.store(false, Ordering::Release);
        let s = std::mem::take(&mut *self.stand());
        let Some(vorlage) = s.vorlage else {
            return (s.lauf, Vec::new());
        };
        let namen: BTreeSet<_> = vorlage.0.keys().chain(s.lauf.0.keys()).collect();
        let anders = namen
            .into_iter()
            .filter(|n| vorlage.0.get(*n) != s.lauf.0.get(*n))
            .cloned()
            .collect();
        (s.lauf, anders)
    }
}

#[cfg(all(test, feature = "leerlauf"))]
mod tests {
    use crate::Geraet;

    /// Beim Abspielen gilt eine Rückmeldung bei derselben Frage, auch wenn sie viel früher
    /// ankommt. Was verlangt wird und nie kommt, wird gezählt.
    #[test]
    fn abspielen_wiederholt_die_ankunft() {
        let (g, _) = Geraet::ohne_karte().unwrap();
        let a = &g.ankunft;
        let lauf = |ab: [u64; 2]| -> Vec<bool> {
            (0..8)
                .flat_map(|i| {
                    ["eins", "zwei"]
                        .into_iter()
                        .zip(ab)
                        .map(move |(k, ab)| (k, i >= ab))
                })
                .map(|(kanal, da)| a.gilt(kanal, || da))
                .collect()
        };
        a.aufzeichnen(0);
        let langsam = lauf([5, 2]);
        let (aufzeichnung, _) = a.beenden();
        a.abspielen(aufzeichnung.clone());
        assert_eq!(lauf([0, 0]), langsam);
        assert_eq!(a.beenden(), (aufzeichnung.clone(), vec![]));

        a.abspielen(aufzeichnung.clone());
        assert_ne!(lauf([0, 4]), langsam);
        assert_eq!(a.beenden().1, ["zwei"]);

        // Ein Lauf, der einmal öfter fragt, war ein anderer.
        a.abspielen(aufzeichnung);
        lauf([0, 0]);
        assert!(!a.gilt("eins", || true));
        assert_eq!(a.beenden().1, ["eins"]);
        assert!(lauf([0, 0]).iter().all(|da| *da));
    }

    #[test]
    fn verzug_haelt_jede_rueckmeldung_auf() {
        let (g, _) = Geraet::ohne_karte().unwrap();
        g.ankunft.aufzeichnen(2);
        let da: Vec<_> = (0..6).map(|_| g.ankunft.gilt("k", || true)).collect();
        assert_eq!(da, [false, false, true, false, false, true]);
    }

    /// Im Vorlauf zählt nur, ob die Rückmeldung da ist, nicht wie schnell sie kam.
    #[test]
    fn vorlauf_wartet() {
        let (g, _) = Geraet::ohne_karte().unwrap();
        let fragen = std::cell::Cell::new(0);
        let da = || {
            fragen.set(fragen.get() + 1);
            fragen.get() > 1
        };
        assert!(!g.ankunft.gilt_im_vorlauf_sicher("k", da));
        fragen.set(0);
        g.ankunft.im_vorlauf(true);
        assert!(g.ankunft.gilt_im_vorlauf_sicher("k", da));
    }
}
