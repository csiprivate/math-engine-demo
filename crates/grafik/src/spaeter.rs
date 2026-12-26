//! Pipelines entstehen nebenher.
//!
//! Beim ersten Start braucht der Treiber für einzelne Shader Sekunden. Darum
//! übersetzen Helfer sie auf allen Kernen, während der Aufbau weitergeht.
//! Gewartet wird erst bei der ersten Benutzung einer Pipeline.

use crate::start;
use std::{
    borrow::Cow,
    cell::Cell,
    collections::VecDeque,
    ops::Deref,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

type Arbeit<T> = Box<dyn FnOnce() -> T + Send>;

/// Ein Wert, den ein Helfer rechnet. Der erste Zugriff wartet auf ihn oder
/// rechnet selbst, falls noch kein Helfer dazu kam. Kopien meinen denselben Wert.
pub struct Spaeter<T>(Arc<Innen<T>>);

impl<T> Clone for Spaeter<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

struct Innen<T> {
    /// Für [`wartezeiten`], bei Pipelines gesetzt.
    name: Option<String>,
    wert: OnceLock<T>,
    arbeit: Arc<Mutex<Option<Arbeit<T>>>>,
    ankunft: Mutex<mpsc::Receiver<T>>,
    bereit: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq)]
enum Rang {
    Eilig,
    Normal,
    Nebenbei,
}

thread_local! {
    static RANG: Cell<Rang> = const { Cell::new(Rang::Normal) };
}

fn mit_rang<R>(rang: Rang, arbeit: impl FnOnce() -> R) -> R {
    let vorher = RANG.replace(rang);
    let r = arbeit();
    RANG.set(vorher);
    r
}

/// Pipelines, die `arbeit` in diesem Faden bestellt, kommen vor allen wartenden
/// dran.
pub fn eilig<R>(arbeit: impl FnOnce() -> R) -> R {
    mit_rang(Rang::Eilig, arbeit)
}

/// Was `arbeit` in diesem Faden bestellt, kommt erst dran, wenn sonst nichts wartet,
/// und nur eines nach dem anderen. [`offen`] zählt es nicht mit. Vor der Benutzung
/// ist darum [`Spaeter::bereit`] zu fragen, sonst wartet das Bild.
pub fn nebenbei<R>(arbeit: impl FnOnce() -> R) -> R {
    mit_rang(Rang::Nebenbei, arbeit)
}

pub type Rechenpipeline = Spaeter<wgpu::ComputePipeline>;
pub type Zeichenpipeline = Spaeter<wgpu::RenderPipeline>;

type Auftrag = Box<dyn FnOnce() + Send>;

struct Schlange {
    offen: VecDeque<Auftrag>,
    nebenbei: VecDeque<Auftrag>,
    helfer: usize,
    /// Einer der Helfer arbeitet an etwas aus `nebenbei`.
    nebenher: bool,
}

static SCHLANGE: Mutex<Schlange> = Mutex::new(Schlange {
    offen: VecDeque::new(),
    nebenbei: VecDeque::new(),
    helfer: 0,
    nebenher: false,
});

fn sperren<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Arbeitet die Schlange ab und endet mit ihr.
fn helfen() {
    loop {
        let (auftrag, nebenbei) = {
            let mut s = sperren(&SCHLANGE);
            if let Some(a) = s.offen.pop_front() {
                (a, false)
            } else if !s.nebenher
                && let Some(a) = s.nebenbei.pop_front()
            {
                s.nebenher = true;
                (a, true)
            } else {
                s.helfer -= 1;
                return;
            }
        };
        // Ein Abbruch trifft den, der auf den Wert wartet, nicht den Helfer.
        // Was ein Auftrag selbst bestellt, bleibt in seinem Rang.
        let rang = if nebenbei {
            Rang::Nebenbei
        } else {
            Rang::Normal
        };
        let auftrag = std::panic::AssertUnwindSafe(|| mit_rang(rang, auftrag));
        if std::panic::catch_unwind(auftrag).is_err() {
            RANG.set(Rang::Normal);
        }
        if nebenbei {
            sperren(&SCHLANGE).nebenher = false;
        }
    }
}

impl<T: Send + 'static> Spaeter<T> {
    pub fn rechnen(arbeit: impl FnOnce() -> T + Send + 'static) -> Self {
        Self::benannt(None, arbeit)
    }

    /// Wie [`Self::rechnen`], der Name erscheint in [`wartezeiten`].
    #[expect(clippy::disallowed_methods, reason = "Laden: Shader übersetzen")]
    pub fn benannt(name: Option<&str>, arbeit: impl FnOnce() -> T + Send + 'static) -> Self {
        let (senden, ankunft) = mpsc::channel();
        let bereit = Arc::new(AtomicBool::new(false));
        let fertig = bereit.clone();
        let arbeit: Arc<Mutex<Option<Arbeit<T>>>> = Arc::new(Mutex::new(Some(Box::new(arbeit))));
        let offen = arbeit.clone();
        let kerne = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        let neuer_helfer = {
            let mut s = sperren(&SCHLANGE);
            let auftrag = Box::new(move || {
                let Some(a) = sperren(&offen).take() else {
                    return;
                };
                // Wer den Wert nicht mehr will, hat den Empfänger verworfen.
                let _ = senden.send(a());
                fertig.store(true, Ordering::Release);
            });
            match RANG.get() {
                Rang::Eilig => s.offen.push_front(auftrag),
                Rang::Normal => s.offen.push_back(auftrag),
                Rang::Nebenbei => s.nebenbei.push_back(auftrag),
            }
            let neu = s.helfer < kerne;
            s.helfer += usize::from(neu);
            neu
        };
        if neuer_helfer {
            std::thread::spawn(helfen);
        }
        Self(Arc::new(Innen {
            name: name.map(str::to_owned),
            wert: OnceLock::new(),
            arbeit,
            ankunft: Mutex::new(ankunft),
            bereit,
        }))
    }

    /// Ob ein Zugriff ohne Warten auskommt.
    pub fn bereit(&self) -> bool {
        self.0.wert.get().is_some() || self.0.bereit.load(Ordering::Acquire)
    }
}

impl<T> Deref for Spaeter<T> {
    type Target = T;

    /// # Panics
    /// Wenn die Arbeit abgebrochen ist, etwa an einem fehlerhaften Shader. Der
    /// Grund steht in der Ausgabe des Helfers.
    #[expect(clippy::disallowed_methods, reason = "Laden: Shader übersetzen")]
    fn deref(&self) -> &T {
        self.0.wert.get_or_init(|| {
            let beginn = Instant::now();
            let selbst = sperren(&self.0.arbeit).take();
            let wert = selbst.map_or_else(
                || {
                    sperren(&self.0.ankunft)
                        .recv()
                        .expect("Pipeline liess sich nicht übersetzen")
                },
                |arbeit| arbeit(),
            );
            if let Some(name) = &self.0.name
                && beginn.elapsed() > SPUERBAR
            {
                sperren(&GEWARTET).push((name.clone(), beginn.elapsed()));
                start::seit_einzeln("Auf Pipelines warten", name, beginn);
            }
            wert
        })
    }
}

/// Ob noch Pipelines entstehen, ausser jenen aus [`nebenbei`]. Zugleich falsch heisst:
/// Kein Zugriff auf die übrigen wartet mehr.
#[must_use]
pub fn offen() -> bool {
    let s = sperren(&SCHLANGE);
    !s.offen.is_empty() || s.helfer > usize::from(s.nebenher)
}

/// Kürzeres Warten geht im Bild unter.
const SPUERBAR: Duration = Duration::from_millis(1);

static GEWARTET: Mutex<Vec<(String, Duration)>> = Mutex::new(Vec::new());

/// Pipelines, auf die seit der letzten Frage jemand warten musste, und wie lange. Nach
/// dem ersten Bild sollte hier nichts mehr stehen.
#[must_use]
pub fn wartezeiten() -> Vec<(String, Duration)> {
    std::mem::take(&mut *sperren(&GEWARTET))
}

/// Hält an, bis [`offen`] falsch ist.
#[expect(clippy::disallowed_methods, reason = "Laden: Shader übersetzen")]
pub fn abwarten() {
    while offen() {
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn eigen(o: &wgpu::PipelineCompilationOptions<'_>) -> (Vec<(String, f64)>, bool) {
    let konstanten = o.constants.iter().map(|(n, w)| ((*n).to_owned(), *w));
    (konstanten.collect(), o.zero_initialize_workgroup_memory)
}

fn geliehen(konstanten: &[(String, f64)]) -> Vec<(&str, f64)> {
    konstanten.iter().map(|(n, w)| (n.as_str(), *w)).collect()
}

/// Einsprungpunkt eines Shaders, unabhängig von der Lebensdauer der Angaben.
struct Stufe {
    modul: wgpu::ShaderModule,
    einsprung: Option<String>,
    konstanten: Vec<(String, f64)>,
    nullen: bool,
}

impl Stufe {
    fn neu(
        modul: &wgpu::ShaderModule,
        einsprung: Option<&str>,
        o: &wgpu::PipelineCompilationOptions<'_>,
    ) -> Self {
        let (konstanten, nullen) = eigen(o);
        Self {
            modul: modul.clone(),
            einsprung: einsprung.map(str::to_owned),
            konstanten,
            nullen,
        }
    }
}

pub fn rechenpipeline(
    device: &wgpu::Device,
    a: &wgpu::ComputePipelineDescriptor<'_>,
) -> Rechenpipeline {
    let device = device.clone();
    let name = a.label.map(str::to_owned);
    let layout = a.layout.cloned();
    let stufe = Stufe::neu(a.module, a.entry_point, &a.compilation_options);
    Spaeter::benannt(a.label, move || {
        start::einzeln("Pipelines übersetzen", name.as_deref(), || {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: name.as_deref(),
                layout: layout.as_ref(),
                module: &stufe.modul,
                entry_point: stufe.einsprung.as_deref(),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &geliehen(&stufe.konstanten),
                    zero_initialize_workgroup_memory: stufe.nullen,
                },
                cache: None,
            })
        })
    })
}

/// # Panics
/// Bei Eckenpuffern. Die Engine liest Ecken aus Speicherpuffern.
pub fn zeichenpipeline(
    device: &wgpu::Device,
    a: &wgpu::RenderPipelineDescriptor<'_>,
) -> Zeichenpipeline {
    assert!(
        a.vertex.buffers.is_empty(),
        "Eckenpuffer sind hier nicht vorgesehen"
    );
    let device = device.clone();
    let name = a.label.map(str::to_owned);
    let layout = a.layout.cloned();
    let ecken = Stufe::neu(
        a.vertex.module,
        a.vertex.entry_point,
        &a.vertex.compilation_options,
    );
    let punkte = a.fragment.as_ref().map(|f| {
        let stufe = Stufe::neu(f.module, f.entry_point, &f.compilation_options);
        (stufe, f.targets.to_vec())
    });
    let (primitive, depth_stencil, multisample, multiview_mask) = (
        a.primitive,
        a.depth_stencil.clone(),
        a.multisample,
        a.multiview_mask,
    );
    let einsprung = a.fragment.as_ref().and_then(|f| f.entry_point);
    Spaeter::benannt(einsprung.or(a.label), move || {
        // Beide Teile heissen in den Messungen nach dem Bildteil, sofern es ihn gibt.
        let bildteil = punkte.as_ref().and_then(|(s, _)| s.einsprung.as_deref());
        let anzeigename = bildteil
            .map(Cow::Borrowed)
            .or(name.as_deref().map(Cow::Borrowed));
        start::einzeln("Pipelines übersetzen", anzeigename.as_deref(), || {
            let konstanten = punkte.as_ref().map(|(s, _)| geliehen(&s.konstanten));
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: name.as_deref(),
                layout: layout.as_ref(),
                vertex: wgpu::VertexState {
                    module: &ecken.modul,
                    entry_point: ecken.einsprung.as_deref(),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &geliehen(&ecken.konstanten),
                        zero_initialize_workgroup_memory: ecken.nullen,
                    },
                    buffers: &[],
                },
                primitive,
                depth_stencil,
                multisample,
                fragment: punkte.as_ref().map(|(s, ziele)| wgpu::FragmentState {
                    module: &s.modul,
                    entry_point: s.einsprung.as_deref(),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: konstanten.as_deref().unwrap_or_default(),
                        zero_initialize_workgroup_memory: s.nullen,
                    },
                    targets: ziele,
                }),
                multiview_mask,
                cache: None,
            })
        })
    })
}
