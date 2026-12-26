//! Zugang zur Grafikkarte.

use crate::{
    Rechenpipeline, Zeichenpipeline, abbild::Merkliste, ankunft::Ankunft, ladeband::Ladeband,
    sperre::Platz, zaehler::Zaehlerleser,
};
use kern::waechter::Waechter;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};
use wgpu::{Features, Limits};

/// Eine geöffnete Grafikkarte mit ihrer Warteschlange. Kopien meinen dieselbe
/// Karte.
#[derive(Clone)]
pub struct Geraet {
    pub instanz: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Sammelt, wie voll alle Plätze sind, siehe [`crate::zaehler`].
    pub waechter: Waechter,
    /// Wann Rückmeldungen gelten, siehe [`crate::ankunft`].
    pub ankunft: Ankunft,
    /// Werte unterwegs zur Karte. Fehlt es, gehen sie über die Warteschlange.
    pub(crate) band: Option<Arc<Mutex<Ladeband>>>,
    merkliste: Arc<Mutex<Option<Merkliste>>>,
    herkunft: Arc<Mutex<HashMap<String, &'static str>>>,
    /// Je Art ein Fach, siehe [`Self::teilen`].
    geteilt: Arc<Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>>,
    pub(crate) zaehlerleser: Arc<Mutex<Zaehlerleser>>,
    #[cfg(feature = "leerlauf")]
    leerlauf: Option<Leerlauf>,
    /// Nur in Prüfprogrammen belegt, siehe [`crate::sperre`].
    _platz: Option<Arc<Platz>>,
}

/// Was [`Geraet::ohne_karte`] gesehen hat.
#[cfg(feature = "leerlauf")]
#[derive(Clone, Default)]
pub struct Leerlauf {
    fehler: Arc<Mutex<Vec<String>>>,
    quellen: Arc<Mutex<Vec<String>>>,
}

#[cfg(feature = "leerlauf")]
impl Leerlauf {
    fn liste(l: &Mutex<Vec<String>>) -> std::sync::MutexGuard<'_, Vec<String>> {
        l.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[must_use]
    pub fn fehler(&self) -> Vec<String> {
        Self::liste(&self.fehler).clone()
    }

    /// Höchster Anteil der Zeilen dieses Textes in einem einzigen Shader. Unter 1
    /// bleibt er, wo das Zusammensetzen Platzhalter füllt.
    #[must_use]
    pub fn anteil(&self, quelle: &str) -> f32 {
        let zeilen: Vec<_> = quelle
            .lines()
            .map(str::trim)
            .filter(|z| z.len() > 3)
            .collect();
        let hoechstens = Self::liste(&self.quellen)
            .iter()
            .map(|q| {
                let hat: std::collections::HashSet<_> = q.lines().map(str::trim).collect();
                zeilen.iter().filter(|z| hat.contains(**z)).count()
            })
            .max()
            .unwrap_or(0);
        #[expect(clippy::cast_precision_loss)]
        let anteil = hoechstens as f32 / zeilen.len().max(1) as f32;
        anteil
    }

    /// Nennt zu jedem Fehler im Shader die Zeile selbst. wgpu meldet nur, dass es
    /// einen gab.
    #[expect(
        clippy::disallowed_methods,
        reason = "Prüfwerkzeug: nennt Fehler in Shadern"
    )]
    fn ansehen(&self, name: &str, quelle: String, modul: &wgpu::ShaderModule) {
        for m in pollster::block_on(modul.get_compilation_info()).messages {
            let nr = m.location.map_or(0, |l| l.line_number as usize);
            let zeile = quelle.lines().nth(nr.wrapping_sub(1)).unwrap_or("");
            Self::liste(&self.fehler).push(format!("{name}: {}\n    {}", m.message, zeile.trim()));
        }
        Self::liste(&self.quellen).push(quelle);
    }
}

impl Geraet {
    /// Ohne diese Funktionen läuft die Engine nicht.
    pub const PFLICHT: Features = Features::TIMESTAMP_QUERY
        .union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        .union(Features::FLOAT32_FILTERABLE)
        .union(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        .union(Features::IMMEDIATES)
        // Regen gibt Farbe und Deckung getrennt aus.
        .union(Features::DUAL_SOURCE_BLENDING)
        // Dreiecksnummer im Bildshader, für den Kennungspuffer.
        .union(Features::PRIMITIVE_INDEX)
        // Die erste Instanz trägt den Platz in der Zeichenliste.
        .union(Features::INDIRECT_FIRST_INSTANCE);

    /// Speicherpuffer, die ein Shader zugleich binden darf. WebGPU sichert nur acht zu,
    /// der Eckenshader der Pflanzen braucht neun. Unter Windows melden rund 99 % der
    /// Einträge auf vulkan.gpuinfo.org mindestens 16 (Dezember 2026), eine RTX 5080
    /// über eine Million.
    pub const SPEICHER_JE_SHADER: u32 = 16;

    /// So viele Texturen muss jede Karte in einem Shader binden können. Im Spiel gilt, was
    /// sie wirklich kann. [`Self::ohne_karte`] kennt nur diese Zahl, damit eine Prüfung
    /// merkt, was nicht auf jeder Karte läuft.
    pub const TEXTUREN_JE_SHADER: u32 = 128;

    /// Öffnet die schnellste Grafikkarte. Einen Ersatz auf der CPU gibt es
    /// nicht, stattdessen kommt eine Fehlermeldung zurück.
    ///
    /// Für Programme ohne Fenster, die anderen nehmen [`Self::oeffnen_mit`].
    pub fn oeffnen() -> Result<Self, String> {
        let platz = Platz::nehmen()?.map(Arc::new);
        let mut g = Self::wiederholen(|| {
            let instanz = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::VULKAN,
                memory_budget_thresholds: crate::vorrat::grenzen(),
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            Self::oeffnen_mit(instanz, None)
        })?;
        g._platz = platz;
        Ok(g)
    }

    /// Rechnet nichts und braucht keine Karte, prüft aber jeden Shader so, wie er
    /// zusammengesetzt wird, samt Bindungen, Pipelines und Befehlen. Fehler brechen
    /// nicht ab, sie sammeln sich in der Liste.
    ///
    /// Der Leerlauf kennt nur die Texturformate, die WebGPU zusichert. Wo ein Feld
    /// ein anderes braucht, etwa `R16Float` zum Schreiben, bleibt der Shader geprüft,
    /// seine Bindungen aber nicht.
    ///
    /// # Errors
    /// Wenn sich der Leerlauf nicht öffnen lässt.
    #[cfg(feature = "leerlauf")]
    pub fn ohne_karte() -> Result<(Self, Leerlauf), String> {
        let instanz = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::NOOP,
            backend_options: wgpu::BackendOptions {
                noop: wgpu::NoopBackendOptions::enabled(),
                ..Default::default()
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let mut g = Self::oeffnen_mit(instanz, None)?;
        let leerlauf = Leerlauf::default();
        g.leerlauf = Some(leerlauf.clone());
        let liste = leerlauf.fehler.clone();
        g.device
            .on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                let text = e.to_string();
                // Formate, die nur die Karte kann, und was darauf aufbaut. Ein echter
                // Fehler steht immer auch selbst in der Liste.
                let nur_karte = text.contains("access to storage textures with format")
                    || text.contains("STORAGE_BINDING) are not allowed on a texture of type");
                if !nur_karte && !text.trim_end().ends_with("is invalid") {
                    Leerlauf::liste(&liste).push(text);
                }
            }));
        Ok((g, leerlauf))
    }

    /// Öffnen viele Programme zugleich die Karte, lädt der Treiber manchmal nicht,
    /// kurz darauf klappt es. `oeffnen` legt jedes Mal eine neue Instanz an. Nach
    /// fünf Versuchen in 4 s gilt der Fehler.
    #[expect(clippy::disallowed_methods, reason = "Laden: öffnet die Karte")]
    pub fn wiederholen<T>(mut oeffnen: impl FnMut() -> Result<T, String>) -> Result<T, String> {
        for versuch in 1..5 {
            match oeffnen() {
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(400 * versuch)),
                gut => return gut,
            }
        }
        oeffnen()
    }

    /// Wie [`Self::oeffnen`], aber passend zu einer Fensterfläche.
    #[expect(clippy::disallowed_methods, reason = "Laden: öffnet die Karte")]
    pub fn oeffnen_mit(
        instanz: wgpu::Instance,
        flaeche: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        crate::ausfall::mithoeren();
        let adapter = pollster::block_on(instanz.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: flaeche,
            ..Default::default()
        }))
        .map_err(|e| format!("Keine Grafikkarte mit Vulkan gefunden: {e}"))?;

        let info = adapter.get_info();
        // Der Leerlauf für Prüfungen meldet sich auch als CPU, rechnet aber gar nicht.
        if info.device_type == wgpu::DeviceType::Cpu && info.backend != wgpu::Backend::Noop {
            return Err(format!("«{}» rechnet auf der CPU", info.name));
        }
        let fehlend = Self::PFLICHT - adapter.features();
        if !fehlend.is_empty() {
            return Err(format!("«{}» unterstützt {fehlend:?} nicht", info.name));
        }

        // Der Leerlauf nennt für kein Format etwas, dort gilt die Tabelle von WebGPU.
        let pflicht = if info.backend == wgpu::Backend::Noop {
            Self::PFLICHT - Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        } else {
            Self::PFLICHT
        };
        let moeglich = adapter.limits();
        if moeglich.max_storage_buffers_per_shader_stage < Self::SPEICHER_JE_SHADER {
            return Err(format!(
                "«{}» bindet je Shader nur {} Speicherpuffer, nötig sind {}",
                info.name,
                moeglich.max_storage_buffers_per_shader_stage,
                Self::SPEICHER_JE_SHADER
            ));
        }
        if moeglich.max_sampled_textures_per_shader_stage < Self::TEXTUREN_JE_SHADER {
            return Err(format!(
                "«{}» bindet je Shader nur {} Texturen, nötig sind {}",
                info.name,
                moeglich.max_sampled_textures_per_shader_stage,
                Self::TEXTUREN_JE_SHADER
            ));
        }
        let texturen = if info.backend == wgpu::Backend::Noop {
            Self::TEXTUREN_JE_SHADER
        } else {
            moeglich.max_sampled_textures_per_shader_stage
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Engine V3"),
            // Zählungen für Messungen, im Spiel ohne Wirkung.
            required_features: pflicht | (adapter.features() & crate::teile::NOETIG),
            required_limits: Limits {
                max_immediate_size: 128,
                max_storage_textures_per_shader_stage: 8,
                max_sampled_textures_per_shader_stage: texturen,
                max_storage_buffers_per_shader_stage: Self::SPEICHER_JE_SHADER,
                max_buffer_size: moeglich.max_buffer_size,
                max_storage_buffer_binding_size: moeglich.max_storage_buffer_binding_size,
                ..Limits::default()
            },
            ..Default::default()
        }))
        .map_err(|e| format!("«{}» lässt sich nicht öffnen: {e}", info.name))?;
        device.on_uncaptured_error(Arc::new(|e: wgpu::Error| crate::vorrat::abnehmer(&e)));
        // wgpu meldet danach nur noch ungültige Puffer. Der häufigste Grund ist voller
        // Speicher, weil andere Programme die Karte mitbenutzen.
        device.set_device_lost_callback(|grund, text| {
            if grund != wgpu::DeviceLostReason::Destroyed {
                crate::ausfall::verloren(&text);
            }
        });

        let ankunft = Ankunft::neu(&device);
        // Vorläufig, bis gemessen ist, was das Band kostet.
        let band = std::env::var_os("LADEBAND")
            .map(|_| Arc::new(Mutex::new(Ladeband::neu(&device, &queue))));
        Ok(Self {
            instanz,
            adapter,
            device,
            queue,
            waechter: Waechter::default(),
            ankunft,
            band,
            merkliste: Arc::default(),
            herkunft: Arc::default(),
            geteilt: Arc::default(),
            zaehlerleser: Arc::default(),
            #[cfg(feature = "leerlauf")]
            leerlauf: None,
            _platz: None,
        })
    }

    fn merkliste(&self) -> std::sync::MutexGuard<'_, Option<Merkliste>> {
        self.merkliste
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Ab jetzt kommen neue Felder und Speicherpuffer in eine Liste, siehe
    /// [`crate::abbild`].
    pub fn merken(&self) {
        *self.merkliste() = Some(Merkliste::default());
    }

    /// Beendet das Merken und gibt die Liste heraus.
    #[must_use]
    pub fn gemerkt(&self) -> Merkliste {
        let mut liste = self.merkliste().take().unwrap_or_default();
        liste.ordnen();
        liste
    }

    /// Für Puffer, die nicht über [`Self::speicher`] entstehen. Sie brauchen
    /// `COPY_SRC` und `COPY_DST`.
    pub fn eintragen(&self, name: &str, puffer: &wgpu::Buffer) {
        if let Some(m) = self.merkliste().as_mut() {
            m.puffer(name, puffer);
        }
    }

    /// Merkt sich, welche Datei etwas unter diesem Namen anlegt. So lässt sich der
    /// Speicher der Karte aufteilen, ohne dass jemand eine Liste führt.
    #[track_caller]
    pub(crate) fn herkunft_merken(&self, name: &str) {
        let datei = std::panic::Location::caller().file();
        let mut h = (self.herkunft.lock()).unwrap_or_else(std::sync::PoisonError::into_inner);
        if h.get(name) != Some(&datei) {
            h.insert(name.to_owned(), datei);
        }
    }

    /// Datei, die zuletzt etwas unter diesem Namen anlegte. `None` bei allem, was
    /// unmittelbar über `device` entstand.
    #[must_use]
    pub fn herkunft(&self, name: &str) -> Option<&'static str> {
        let h = (self.herkunft.lock()).unwrap_or_else(std::sync::PoisonError::into_inner);
        h.get(name).copied()
    }

    /// Was auf dieser Karte einmal genügt, etwa ein gebackenes Muster. Der erste Aufruf legt
    /// es an, alle weiteren bekommen dasselbe. Es bleibt, solange es das Gerät gibt, und darf
    /// darum selbst keines enthalten.
    pub fn teilen<T: Any + Send + Sync>(&self, anlegen: impl FnOnce() -> T) -> Arc<T> {
        // Nur das Fach entsteht unter dem Schloss, denn eine Art darf beim Anlegen nach einer
        // anderen fragen.
        let fach = {
            let mut alle = self.geteilt.lock().unwrap_or_else(PoisonError::into_inner);
            let neu = || Arc::new(OnceLock::<Arc<T>>::new()) as Arc<dyn Any + Send + Sync>;
            alle.entry(TypeId::of::<T>()).or_insert_with(neu).clone()
        };
        let Ok(fach) = fach.downcast::<OnceLock<Arc<T>>>() else {
            unreachable!("das Fach gehört zu dieser Art");
        };
        fach.get_or_init(|| Arc::new(anlegen())).clone()
    }

    pub(crate) fn feld_eintragen(&self, name: &str, textur: &wgpu::Texture) {
        if let Some(m) = self.merkliste().as_mut() {
            m.textur(name, textur);
        }
    }

    /// Name und Treiber für Messberichte.
    #[must_use]
    pub fn bezeichnung(&self) -> String {
        let i = self.adapter.get_info();
        format!("{} ({} {})", i.name, i.driver, i.driver_info)
    }

    /// Setzt einen Shader aus mehreren Quelltexten zusammen.
    #[must_use]
    pub fn shader(&self, name: &str, quellen: &[&str]) -> wgpu::ShaderModule {
        let quelle = quellen.join("\n");
        let modul = crate::start::einzeln("Shader lesen und prüfen", Some(name), || {
            self.device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(name),
                    source: wgpu::ShaderSource::Wgsl(quelle.as_str().into()),
                })
        });
        #[cfg(feature = "leerlauf")]
        if let Some(l) = &self.leerlauf {
            l.ansehen(name, quelle, &modul);
        }
        modul
    }

    /// Übersetzt einen Rechendurchlauf nebenher, siehe [`crate::spaeter`].
    #[must_use]
    pub fn rechenpipeline(&self, angaben: &wgpu::ComputePipelineDescriptor<'_>) -> Rechenpipeline {
        crate::spaeter::rechenpipeline(&self.device, angaben)
    }

    /// Übersetzt einen Zeichendurchlauf nebenher, siehe [`crate::spaeter`].
    #[must_use]
    pub fn zeichenpipeline(&self, angaben: &wgpu::RenderPipelineDescriptor<'_>) -> Zeichenpipeline {
        crate::spaeter::zeichenpipeline(&self.device, angaben)
    }

    /// Uniform-Puffer in der Grösse von `T`, gefüllt über [`Self::schreiben`].
    #[must_use]
    #[track_caller]
    pub fn uniform<T: bytemuck::Pod>(&self, name: &str) -> wgpu::Buffer {
        self.herkunft_merken(name);
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: size_of::<T>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Speicherpuffer, den Shader lesen und beschreiben können.
    #[must_use]
    #[track_caller]
    pub fn speicher(&self, name: &str, bytes: u64) -> wgpu::Buffer {
        self.kopierbar(name, bytes, wgpu::BufferUsages::INDIRECT)
    }

    /// Wie [`Self::speicher`] für Indizes.
    #[must_use]
    #[track_caller]
    pub fn indexspeicher(&self, name: &str, bytes: u64) -> wgpu::Buffer {
        self.kopierbar(name, bytes, wgpu::BufferUsages::INDEX)
    }

    /// Wer wächst, kopiert seinen alten Puffer ganz. Das geht nur in Schritten von vier
    /// Bytes, darum hat hier keiner eine andere Grösse.
    #[track_caller]
    fn kopierbar(&self, name: &str, bytes: u64, dazu: wgpu::BufferUsages) -> wgpu::Buffer {
        self.herkunft_merken(name);
        let puffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: bytes.next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC
                | dazu,
            mapped_at_creation: false,
        });
        self.eintragen(name, &puffer);
        puffer
    }

    /// Puffer mit fertigem Inhalt, aus dem spätere Befehle kopieren. Danach wird er
    /// weggeworfen, darum zählt ihn auch die Merkliste nicht.
    #[must_use]
    #[track_caller]
    pub fn speicher_einmal(&self, name: &str, bytes: &[u8]) -> wgpu::Buffer {
        self.herkunft_merken(name);
        let puffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.schreiben(&puffer, bytes);
        puffer
    }

    /// Schreibt an dieser Stelle der Befehle. [`Self::schreiben`] wirkt dagegen vor
    /// allem, was im selben Paket steht, auch vor früheren Schritten. Die Länge muss
    /// durch vier teilbar sein.
    pub fn im_ablauf_schreiben(
        &self,
        befehle: &mut wgpu::CommandEncoder,
        ziel: &wgpu::Buffer,
        ab: u64,
        bytes: &[u8],
    ) {
        let kopie = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Im Ablauf"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.schreiben(&kopie, bytes);
        befehle.copy_buffer_to_buffer(&kopie, 0, ziel, ab, bytes.len() as u64);
    }

    /// Liest einen Puffer zurück und wartet darauf. Nur für Prüfungen und
    /// Werkzeuge gedacht, im laufenden Bild würde das ruckeln.
    pub fn zuruecklesen<T: bytemuck::Pod>(&self, puffer: &wgpu::Buffer) -> Result<Vec<T>, String> {
        let kopie = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Rücklesen"),
            size: puffer.size(),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut befehle = self.device.create_command_encoder(&Default::default());
        befehle.copy_buffer_to_buffer(puffer, 0, &kopie, 0, puffer.size());
        self.sofort_einreichen([befehle.finish()]);
        self.abbilden(&kopie)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Prüfwerkzeug: liest zurück und wartet"
    )]
    pub(crate) fn abbilden<T: bytemuck::Pod>(
        &self,
        kopie: &wgpu::Buffer,
    ) -> Result<Vec<T>, String> {
        let (senden, empfangen) = std::sync::mpsc::channel();
        kopie.slice(..).map_async(wgpu::MapMode::Read, move |e| {
            let _ = senden.send(e);
        });
        self.abwarten()?;
        empfangen
            .recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("Puffer lässt sich nicht lesen: {e}"))?;
        let sicht = kopie
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        crate::sperre::ergebnis();
        Ok(bytemuck::pod_collect_to_vec(&sicht))
    }
}
