//! Werte unterwegs zur Karte.
//!
//! Wer hochlädt, legt seine Werte in eingeblendete Speicherstücke. Die Kopien von dort an
//! ihr Ziel stehen in einem Vorlauf, der mit der nächsten Abgabe desselben Bands als
//! Erstes hinausgeht. So wirken sie vor allem, was in dieser Abgabe steht, und keine
//! fremde Abgabe nimmt sie mit.
//!
//! Das Band von wgpu bricht das Programm ab, wenn sich ein Stück nicht einblenden lässt.
//! Dieses hier lässt die Werte fallen und meldet es, denn nach einem Ausfall der Karte
//! sichert das Spiel noch.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Bytes eines Stücks. Grösseres bekommt ein eigenes, das danach verschwindet.
const STUECK: u64 = 1 << 20;

/// Eingeblendete Stücke, die wieder frei sind.
type Freie = Arc<Mutex<Vec<wgpu::Buffer>>>;

struct Stueck {
    puffer: wgpu::Buffer,
    belegt: u64,
}

pub(crate) struct Ladeband {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vorlauf: Option<wgpu::CommandEncoder>,
    /// Das letzte hat noch Platz, die anderen sind voll.
    offen: Vec<Stueck>,
    frei: Freie,
}

fn sperren<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ladeband {
    pub fn neu(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            vorlauf: None,
            offen: Vec::new(),
            frei: Freie::default(),
        }
    }

    fn vorlauf(&mut self) -> &mut wgpu::CommandEncoder {
        self.vorlauf.get_or_insert_with(|| {
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Vorlauf"),
                })
        })
    }

    /// Platz für `bytes`, dessen Beginn ein Vielfaches von `stufe` ist. `fuellen` bekommt ihn
    /// zum Schreiben.
    fn ablegen(
        &mut self,
        bytes: u64,
        stufe: u64,
        fuellen: impl FnOnce(wgpu::BufferViewMut),
    ) -> Option<(wgpu::Buffer, u64)> {
        let ab = |s: &Stueck| s.belegt.next_multiple_of(stufe.max(wgpu::MAP_ALIGNMENT));
        let passt = |s: &Stueck| ab(s) + bytes <= s.puffer.size();
        if !self.offen.last().is_some_and(passt) {
            let gebraucht = (bytes <= STUECK)
                .then(|| sperren(&self.frei).pop())
                .flatten();
            let puffer = gebraucht.unwrap_or_else(|| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Ladeband"),
                    size: bytes
                        .max(STUECK)
                        .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_WRITE,
                    mapped_at_creation: true,
                })
            });
            self.offen.push(Stueck { puffer, belegt: 0 });
        }
        let s = self.offen.last_mut()?;
        let ab = ab(s);
        match s.puffer.slice(ab..ab + bytes).get_mapped_range_mut() {
            Ok(sicht) => {
                fuellen(sicht);
                s.belegt = ab + bytes;
                Some((s.puffer.clone(), ab))
            }
            Err(e) => {
                crate::ausfall::melden(format!("Werte kommen nicht auf die Karte: {e}"));
                self.offen.pop();
                None
            }
        }
    }

    pub fn puffer(&mut self, ziel: &wgpu::Buffer, nach: u64, werte: &[u8]) {
        if werte.is_empty() {
            return;
        }
        let laenge = werte.len() as u64;
        let platz = self.ablegen(laenge, wgpu::COPY_BUFFER_ALIGNMENT, |mut sicht| {
            sicht.copy_from_slice(werte);
        });
        if let Some((von, ab)) = platz {
            self.vorlauf()
                .copy_buffer_to_buffer(&von, ab, ziel, nach, laenge);
        }
    }

    pub fn textur(
        &mut self,
        ziel: wgpu::TexelCopyTextureInfo<'_>,
        werte: &[u8],
        lage: wgpu::TexelCopyBufferLayout,
        umfang: wgpu::Extent3d,
    ) {
        let format = ziel.texture.format();
        let Some(punkt) = format.block_copy_size(Some(ziel.aspect)) else {
            crate::ausfall::melden(format!("{format:?} lässt sich nicht hochladen"));
            return;
        };
        let (breit, hoch) = format.block_dimensions();
        let zeile = umfang.width.div_ceil(breit) * punkt;
        let zeilen = umfang.height.div_ceil(hoch);
        let schichten = umfang.depth_or_array_layers;
        if zeile == 0 || zeilen == 0 || schichten == 0 {
            return;
        }
        let von_zeile = lage.bytes_per_row.unwrap_or(zeile) as usize;
        let von_schicht = lage.rows_per_image.unwrap_or(zeilen) as usize * von_zeile;
        let voll = zeile.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(voll) * u64::from(zeilen) * u64::from(schichten);
        #[expect(clippy::cast_possible_truncation)]
        let beginn = lage.offset as usize;
        let platz = self.ablegen(bytes, u64::from(punkt), |mut sicht| {
            for s in 0..schichten as usize {
                for z in 0..zeilen as usize {
                    let nach = (s * zeilen as usize + z) * voll as usize;
                    let von = beginn + s * von_schicht + z * von_zeile;
                    let n = zeile as usize;
                    sicht
                        .slice(nach..nach + n)
                        .copy_from_slice(&werte[von..von + n]);
                }
            }
        });
        if let Some((von, ab)) = platz {
            self.vorlauf().copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &von,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: ab,
                        bytes_per_row: Some(voll),
                        rows_per_image: Some(zeilen),
                    },
                },
                ziel,
                umfang,
            );
        }
    }

    /// Kopiert im Vorlauf, etwa beim Wachsen: nach allem, was bisher geschrieben wurde, und
    /// vor allem, was noch kommt.
    pub fn umkopieren(&mut self, von: &wgpu::Buffer, nach: &wgpu::Buffer, bytes: u64) {
        self.vorlauf().copy_buffer_to_buffer(von, 0, nach, 0, bytes);
    }

    /// Schickt den Vorlauf und danach die Stücke in einer Abgabe hinaus. Wer das Band dabei
    /// gesperrt hält, sorgt dafür, dass kein anderer dazwischen einreicht.
    pub fn einreichen(
        &mut self,
        stuecke: Vec<wgpu::CommandBuffer>,
    ) -> Option<wgpu::SubmissionIndex> {
        let vorlauf = self.vorlauf.take().map(|v| {
            // Es bleiben so viele frei, wie diese Abgabe brauchte. Nach dem Laden
            // schrumpft der Vorrat so von selbst.
            sperren(&self.frei).truncate(self.offen.len());
            for s in self.offen.drain(..) {
                s.puffer.unmap();
                if s.puffer.size() == STUECK {
                    let (frei, puffer) = (self.frei.clone(), s.puffer.clone());
                    v.map_buffer_on_submit(&s.puffer, wgpu::MapMode::Write, .., move |e| {
                        if e.is_ok() {
                            sperren(&frei).push(puffer);
                        }
                    });
                }
            }
            v.finish()
        });
        self.queue.submit(vorlauf.into_iter().chain(stuecke))
    }
}

/// Wer sein Band aufgibt, hat vielleicht noch Werte darin, etwa am Ende des Aufbaus.
impl Drop for Ladeband {
    fn drop(&mut self) {
        // Nach einem Abbruch ist nichts mehr zu retten, und ein zweiter wäre das Ende.
        if self.vorlauf.is_some() && !std::thread::panicking() {
            self.einreichen(Vec::new());
        }
    }
}
