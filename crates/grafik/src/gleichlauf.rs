//! Findet die Stelle, an der zwei gleiche Läufe auseinanderlaufen.
//!
//! Ein [`Protokoll`] nimmt nach jedem Schritt oder nach jedem einzelnen
//! Rechendurchlauf eine Prüfsumme aller gemerkten Puffer und Felder. Die Summen
//! rechnet die Karte selbst, gelesen werden sie erst am Ende. Der Vergleich
//! zweier Protokolle nennt Schritt, Durchlauf und Puffer.
//!
//! [`Fremdlast`] beschäftigt die Karte nebenher wie ein zweites Programm. Vieles
//! geht nur dann schief.

use crate::{
    Art, Geraet, Rechenpipeline,
    abbild::{Ding, Merkliste},
};
use std::{
    collections::HashMap,
    fmt::{self, Write as _},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

const WGSL: &str = r"
struct Direkt { platz: u32 }
var<immediate> direkt: Direkt;
@group(0) @binding(0) var<storage, read_write> summen: array<atomic<u32>>;
@group(1) @binding(0) var<storage, read> puffer: array<u32>;
@group(1) @binding(0) var feld: texture_2d<f32>;
var<workgroup> w_a: atomic<u32>;
var<workgroup> w_b: atomic<u32>;

fn mischen(u: u32) -> u32 {
    var x = u * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return (x >> 22u) ^ x;
}
// Eine Summe hängt nicht von der Reihenfolge der Arbeitsgruppen ab.
fn wort(stelle: u32, w: u32) -> vec2u {
    let a = mischen(w ^ mischen(stelle));
    return vec2u(a, mischen(a ^ 0x9e3779b9u));
}
fn abgeben(s: vec2u, li: u32) {
    atomicAdd(&w_a, s.x);
    atomicAdd(&w_b, s.y);
    workgroupBarrier();
    if li == 0u {
        atomicAdd(&summen[direkt.platz], atomicLoad(&w_a));
        atomicAdd(&summen[direkt.platz + 1u], atomicLoad(&w_b));
    }
}
@compute @workgroup_size(64) fn puffer_summe(
    @builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) li: u32) {
    var s = vec2u(0u);
    for (var k = 0u; k < 64u; k++) {
        let i = (g.x * 64u + k) * 64u + li;
        if i < arrayLength(&puffer) { s += wort(i, puffer[i]); }
    }
    abgeben(s, li);
}
@compute @workgroup_size(8, 8) fn feld_summe(
    @builtin(global_invocation_id) p: vec3u, @builtin(local_invocation_index) li: u32) {
    var s = vec2u(0u);
    let n = textureDimensions(feld);
    if all(p.xy < n) {
        let w = bitcast<vec4u>(textureLoad(feld, p.xy, 0));
        let i = (p.y * n.x + p.x) * 4u;
        s = wort(i, w.x) + wort(i + 1u, w.y) + wort(i + 2u, w.z) + wort(i + 3u, w.w);
    }
    abgeben(s, li);
}
";

struct Stueck {
    name: String,
    gruppe: wgpu::BindGroup,
    feld: bool,
    gruppen: [u32; 2],
}

/// Prüfsummen eines Laufs. Belegt acht Bytes je Puffer und Halt.
pub struct Protokoll {
    stuecke: Vec<Stueck>,
    summen: wgpu::Buffer,
    ziel: wgpu::BindGroup,
    kerne: [Rechenpipeline; 2],
    halte: Mutex<Vec<String>>,
    plaetze: usize,
}

/// Erste Stelle, an der zwei Läufe voneinander abweichen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abweichung {
    /// Nummer des Halts.
    pub halt: usize,
    /// Name des Halts und der letzte, an dem noch alles gleich war.
    pub nach: String,
    pub davor: String,
    pub puffer: Vec<String>,
}

impl fmt::Display for Abweichung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Halt {}, nach «{}» (gleich bis «{}»): {}",
            self.halt,
            self.nach,
            self.davor,
            self.puffer.join(", ")
        )
    }
}

fn sperren<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Protokoll {
    /// `nehmen` wählt die Stücke nach ihrem Namen «Bereich/Name/Nummer», `halte`
    /// begrenzt die Zahl der Aufnahmen.
    #[must_use]
    pub fn neu(
        g: &Geraet,
        liste: &Merkliste,
        halte: usize,
        nehmen: impl Fn(&str) -> bool,
    ) -> Arc<Self> {
        let ziel_layout = g.layout("Prüfsummen", &[Art::Schreiben]);
        let layouts = [Art::Lesen, Art::Textur].map(|a| g.layout("Geprüftes", &[a]));
        let modul = g.shader("Gleichlauf", &[WGSL]);
        let kern = |name, layout| {
            let layout = g
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(name),
                    bind_group_layouts: &[Some(&ziel_layout), Some(layout)],
                    immediate_size: 4,
                });
            g.rechenpipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                module: &modul,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let kerne = [
            kern("puffer_summe", &layouts[0]),
            kern("feld_summe", &layouts[1]),
        ];
        let stuecke: Vec<_> = liste
            .inhalt()
            .filter(|(name, _)| nehmen(name))
            .map(|(name, ding)| {
                let (feld, gruppe, gruppen) = match ding {
                    Ding::Puffer(p) => (
                        false,
                        g.gruppe(name, &layouts[0], &[p.as_entire_binding()]),
                        [u32::try_from(p.size().div_ceil(4 * 4096)).unwrap_or(0), 1],
                    ),
                    Ding::Textur(t) => (
                        true,
                        g.gruppe(
                            name,
                            &layouts[1],
                            &[wgpu::BindingResource::TextureView(
                                &t.create_view(&Default::default()),
                            )],
                        ),
                        [t.width().div_ceil(8), t.height().div_ceil(8)],
                    ),
                };
                Stueck {
                    name: name.to_owned(),
                    gruppe,
                    feld,
                    gruppen,
                }
            })
            .collect();
        // Nicht über `speicher`: Das Protokoll gehört nicht zur geprüften Welt.
        let summen = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Prüfsummen"),
            size: (halte * stuecke.len() * 8).max(8) as u64,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Arc::new(Self {
            ziel: g.gruppe("Prüfsummen", &ziel_layout, &[summen.as_entire_binding()]),
            stuecke,
            summen,
            kerne,
            halte: Mutex::default(),
            plaetze: halte,
        })
    }

    /// Beginnt von vorn.
    fn leeren(&self, g: &Geraet) {
        sperren(&self.halte).clear();
        let mut b = g.device.create_command_encoder(&Default::default());
        b.clear_buffer(&self.summen, 0, None);
        g.sofort_einreichen([b.finish()]);
    }

    /// Nimmt den Stand nach allem, was `d` bisher rechnet. Pipeline, Gruppen und
    /// Direktwerte sind danach neu zu setzen. Ohne freien Platz geschieht nichts.
    pub fn halt(&self, d: &mut wgpu::ComputePass<'_>, name: &str) {
        let nr = {
            let mut halte = sperren(&self.halte);
            if halte.len() == self.plaetze {
                return;
            }
            halte.push(name.to_owned());
            halte.len() - 1
        };
        for (i, s) in self.stuecke.iter().enumerate() {
            d.set_pipeline(&self.kerne[usize::from(s.feld)]);
            d.set_bind_group(0, &self.ziel, &[]);
            d.set_bind_group(1, &s.gruppe, &[]);
            #[expect(clippy::cast_possible_truncation)]
            let platz = ((nr * self.stuecke.len() + i) * 2) as u32;
            d.set_immediates(0, &platz.to_le_bytes());
            d.dispatch_workgroups(s.gruppen[0], s.gruppen[1], 1);
        }
    }

    /// Vergleicht zwei Läufe mit demselben Ablauf. Halte zählen je Name, weil
    /// Bausteine nebeneinander aufnehmen. Wartet auf die Karte.
    pub fn vergleichen(&self, g: &Geraet, andere: &Self) -> Result<Option<Abweichung>, String> {
        let a: Vec<[u32; 2]> = g.zuruecklesen(&self.summen)?;
        let b: Vec<[u32; 2]> = g.zuruecklesen(&andere.summen)?;
        let schluessel = |halte: &[String]| -> Vec<(String, u32)> {
            let mut zahl = HashMap::<String, u32>::new();
            halte
                .iter()
                .map(|h| {
                    let n = zahl.entry(h.clone()).or_default();
                    *n += 1;
                    (h.clone(), *n)
                })
                .collect()
        };
        let ha = schluessel(&sperren(&self.halte));
        let hb: HashMap<_, _> = schluessel(&sperren(&andere.halte))
            .into_iter()
            .zip(0_usize..)
            .collect();
        if ha.len() != hb.len() || self.stuecke.len() != andere.stuecke.len() {
            return Err("Die beiden Läufe haben verschiedene Abläufe".to_owned());
        }
        let n = self.stuecke.len();
        for (i, h) in ha.iter().enumerate() {
            let j = *hb.get(h).ok_or("Ein Halt fehlt im anderen Lauf")?;
            let puffer: Vec<_> = (0..n)
                .filter(|k| a[i * n + k] != b[j * n + k])
                .map(|k| self.stuecke[k].name.clone())
                .collect();
            if !puffer.is_empty() {
                return Ok(Some(Abweichung {
                    halt: i,
                    nach: h.0.clone(),
                    davor: if i == 0 {
                        "Beginn".to_owned()
                    } else {
                        ha[i - 1].0.clone()
                    },
                    puffer,
                }));
            }
        }
        Ok(None)
    }
}

/// Last aus der Umgebung: `GLEICHLAUF_LAST` nennt die GB, die sie belegt.
///
/// # Errors
/// Wenn sich die Karte kein zweites Mal öffnen lässt.
pub fn last_nach_wunsch() -> Result<Option<Fremdlast>, String> {
    match std::env::var("GLEICHLAUF_LAST") {
        Ok(w) => Fremdlast::starten(w.parse().map_err(|_| "GLEICHLAUF_LAST in GB")?).map(Some),
        Err(_) => Ok(None),
    }
}

static AN: AtomicBool = AtomicBool::new(false);
static JEDER: Mutex<Option<Arc<Protokoll>>> = Mutex::new(None);

/// Ab jetzt hält das Protokoll nach jedem Rechendurchlauf, der [`nach`] ruft.
/// `None` beendet das.
pub fn jeden_durchlauf(p: Option<Arc<Protokoll>>) {
    AN.store(p.is_some(), Ordering::Release);
    *sperren(&JEDER) = p;
}

/// Ruft jeder Rechendurchlauf nach dem Start. Kostet sonst nur eine Abfrage.
#[inline]
pub fn nach(d: &mut wgpu::ComputePass<'_>, name: &str) {
    if AN.load(Ordering::Relaxed)
        && let Some(p) = &*sperren(&JEDER)
    {
        p.halt(d, name);
    }
}

/// Zwei gleich gebaute Welten, die abwechselnd rechnen.
pub struct Wechsel<'a> {
    listen: [&'a Merkliste; 2],
    protokolle: [Arc<Protokoll>; 2],
}

impl<'a> Wechsel<'a> {
    /// `halte` ist die höchste Zahl der Durchläufe je Abschnitt, siehe
    /// [`Protokoll::neu`].
    #[must_use]
    pub fn neu(
        g: &Geraet,
        listen: [&'a Merkliste; 2],
        halte: usize,
        nehmen: impl Fn(&str) -> bool,
    ) -> Self {
        Self {
            listen,
            protokolle: listen.map(|l| Protokoll::neu(g, l, halte, &nehmen)),
        }
    }

    /// Lässt erst Welt 0, dann Welt 1 rechnen und einreichen. Weichen sie danach
    /// voneinander ab, steht im Ergebnis, wo. Mit `GLEICHLAUF_FEIN` zählt jeder
    /// einzelne Durchlauf, das dauert rund zehnmal so lang.
    pub fn vergleichen(
        &self,
        g: &Geraet,
        mut rechnen: impl FnMut(usize),
    ) -> Result<Option<String>, String> {
        let fein = std::env::var_os("GLEICHLAUF_FEIN").is_some();
        for (i, p) in self.protokolle.iter().enumerate() {
            p.leeren(g);
            jeden_durchlauf(fein.then(|| p.clone()));
            rechnen(i);
            jeden_durchlauf(None);
            let mut b = g.device.create_command_encoder(&Default::default());
            p.halt(&mut b.begin_compute_pass(&Default::default()), "Ende");
            g.sofort_einreichen([b.finish()]);
        }
        let [a, b] = &self.protokolle;
        let Some(fund) = a.vergleichen(g, b)? else {
            return Ok(None);
        };
        let mut text = fund.to_string();
        let [a, b] = self.listen;
        for u in a.ungleiche_worte(g, b, 16) {
            let _ = write!(text, "\n{}: {} Worte", u.name, u.zahl);
            for (ort, a, b) in u.stellen {
                let _ = write!(text, "\n  {ort}: {a:08x} {b:08x}");
            }
        }
        Ok(Some(text))
    }
}

/// Rechnet in einem eigenen Faden auf einem eigenen Gerät, bis der Wert fällt.
pub struct Fremdlast {
    ende: Arc<AtomicBool>,
    faden: Option<JoinHandle<()>>,
}

const LAST_WGSL: &str = r"
@group(0) @binding(0) var<storage, read_write> werte: array<u32>;
@compute @workgroup_size(64) fn last(@builtin(global_invocation_id) i: vec3u) {
    var x = werte[i.x] + i.x;
    for (var k = 0u; k < 600u; k++) { x = x * 747796405u + (werte[(x >> 8u) & 0x3fffffu] | 1u); }
    werte[i.x] = x;
}
";

impl Fremdlast {
    /// Öffnet die Karte ein zweites Mal und belegt dort zusätzlich so viele GB.
    #[expect(
        clippy::disallowed_methods,
        reason = "Prüfwerkzeug: lastet die Karte für den Gleichlauf aus"
    )]
    pub fn starten(speicher: u32) -> Result<Self, String> {
        let g = Geraet::oeffnen()?;
        let ende = Arc::new(AtomicBool::new(false));
        let schluss = ende.clone();
        let faden = std::thread::spawn(move || {
            let werte = g.speicher("Last", 4 << 22);
            let layout = g.layout("Last", &[Art::Schreiben]);
            let gruppe = g.gruppe("Last", &layout, &[werte.as_entire_binding()]);
            let fuellung: Vec<_> = (0..speicher)
                .map(|_| {
                    let puffer = g.speicher("Füllung", 1 << 30);
                    g.gruppe("Last", &layout, &[puffer.as_entire_binding()])
                })
                .collect();
            let modul = g.shader("Last", &[LAST_WGSL]);
            let kern = crate::Rechnung::neu(&g, &modul, "last", &[&layout]);
            while !schluss.load(Ordering::Acquire) {
                let mut b = g.device.create_command_encoder(&Default::default());
                {
                    // Nicht über `starten`, sonst hielte ein Protokoll auch hier.
                    let mut d = b.begin_compute_pass(&Default::default());
                    d.set_pipeline(&kern.pipeline);
                    d.set_bind_group(0, &gruppe, &[]);
                    d.dispatch_workgroups(65_535, 1, 1);
                    for t in &fuellung {
                        d.set_bind_group(0, t, &[]);
                        d.dispatch_workgroups(1024, 1, 1);
                    }
                }
                g.sofort_einreichen([b.finish()]);
                if g.abwarten().is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            ende,
            faden: Some(faden),
        })
    }
}

impl Drop for Fremdlast {
    #[expect(
        clippy::disallowed_methods,
        reason = "Prüfwerkzeug: lastet die Karte für den Gleichlauf aus"
    )]
    fn drop(&mut self) {
        self.ende.store(true, Ordering::Release);
        if let Some(f) = self.faden.take() {
            let _ = f.join();
        }
    }
}
