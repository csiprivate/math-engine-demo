//! Die einzigen Wege zur Karte: einreichen, anzeigen, nachsehen, warten, hochladen.
//!
//! Im Spiel spricht künftig nur ein eigener Faden mit der Karte, siehe
//! `docs/recherche/ablauf.md`. Darum fasst ausserhalb dieses Pakets niemand
//! [`Geraet::queue`] an, und wer auf die Karte wartet, tut es nur vor dem ersten Bild,
//! nach dem letzten oder in einer Prüfung.

use crate::{Geraet, ladeband::Ladeband};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

impl Geraet {
    /// Schickt Befehle des laufenden Spiels los. Die Nummer fehlt nur nach einem Ausfall der
    /// Karte.
    pub fn einreichen(
        &self,
        stuecke: impl IntoIterator<Item = wgpu::CommandBuffer>,
    ) -> Option<wgpu::SubmissionIndex> {
        self.abgeben(stuecke)
    }

    /// Schickt Befehle beim Laden, beim Aufbau oder in Prüfungen los. Im laufenden Spiel
    /// gehört alles in dessen Paket, siehe [`Self::einreichen`].
    pub fn sofort_einreichen(
        &self,
        stuecke: impl IntoIterator<Item = wgpu::CommandBuffer>,
    ) -> Option<wgpu::SubmissionIndex> {
        let nr = self.abgeben(stuecke);
        if self.band.is_some() {
            // Sonst käme beim Laden kein Speicherstück zurück, denn da fragt niemand nach.
            let _ = pollen(&self.device, wgpu::PollType::Poll);
        }
        nr
    }

    fn abgeben(
        &self,
        stuecke: impl IntoIterator<Item = wgpu::CommandBuffer>,
    ) -> Option<wgpu::SubmissionIndex> {
        // Erst sammeln: Schreibt dabei noch jemand, braucht er das Band selbst.
        let stuecke: Vec<_> = stuecke.into_iter().collect();
        match self.band() {
            Some(mut band) => band.einreichen(stuecke),
            None => self.queue.submit(stuecke),
        }
    }

    fn band(&self) -> Option<MutexGuard<'_, Ladeband>> {
        let band = self.band.as_ref()?;
        Some(band.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Dieselbe Karte mit einem eigenen Paket: Was hierüber geschrieben wird, geht nur mit
    /// den eigenen Abgaben hinaus. Zwei Fäden, die zugleich einreichen, nehmen einander so
    /// nichts mit.
    #[must_use]
    pub fn eigenes_paket(&self) -> Self {
        self.mit_ladeband(self.band.is_some())
    }

    /// Dieselbe Karte mit oder ohne Ladeband. Nur zum Messen, bis das Band immer gilt.
    #[must_use]
    pub fn mit_ladeband(&self, an: bool) -> Self {
        let mut g = self.clone();
        g.band = an.then(|| Arc::new(Mutex::new(Ladeband::neu(&self.device, &self.queue))));
        g
    }

    /// Kopiert den Anfang eines Puffers in seinen grösseren Nachfolger. Alles bisher
    /// Geschriebene ist dabei, danach gehört jeder Schreibzugriff an den neuen.
    pub fn umziehen(&self, von: &wgpu::Buffer, nach: &wgpu::Buffer) {
        if let Some(mut band) = self.band() {
            band.umkopieren(von, nach, von.size());
            return;
        }
        let mut b = self.device.create_command_encoder(&Default::default());
        b.copy_buffer_to_buffer(von, 0, nach, 0, von.size());
        self.queue.submit([b.finish()]);
    }

    /// Zeigt ein fertiges Bild im Fenster.
    pub fn anzeigen(&self, bild: wgpu::SurfaceTexture) {
        self.queue.present(bild);
    }

    /// Stellt zu, was die Karte seit dem letzten Mal fertig hat, ohne zu warten.
    ///
    /// # Errors
    /// Wenn die Karte nicht antwortet.
    pub fn nachsehen(&self) -> Result<(), String> {
        pollen(&self.device, wgpu::PollType::Poll)
    }

    /// Wartet auf alles, was eingereicht ist. Nie im laufenden Spiel.
    ///
    /// # Errors
    /// Wenn die Karte nicht antwortet.
    pub fn abwarten(&self) -> Result<(), String> {
        pollen(&self.device, wgpu::PollType::wait_indefinitely())
    }

    /// Wartet bis zu dieser Abgabe, ohne Angabe bis zur letzten. Nie im laufenden Spiel.
    ///
    /// # Errors
    /// Wenn die Karte nicht antwortet.
    pub fn abwarten_bis(&self, nr: Option<wgpu::SubmissionIndex>) -> Result<(), String> {
        pollen(
            &self.device,
            wgpu::PollType::Wait {
                submission_index: nr,
                timeout: None,
            },
        )
    }

    /// Schreibt Werte an den Anfang eines Puffers. Sie wirken vor allem, was im selben
    /// Paket steht.
    pub fn schreiben<T: bytemuck::NoUninit>(&self, puffer: &wgpu::Buffer, werte: &[T]) {
        self.schreiben_ab(puffer, 0, werte);
    }

    /// Wie [`Self::schreiben`], ab diesem Byte.
    pub fn schreiben_ab<T: bytemuck::NoUninit>(&self, puffer: &wgpu::Buffer, ab: u64, werte: &[T]) {
        let bytes = bytemuck::cast_slice(werte);
        match self.band() {
            Some(mut band) => band.puffer(puffer, ab, bytes),
            None => self.queue.write_buffer(puffer, ab, bytes),
        }
    }

    /// Schreibt Bildpunkte in eine Textur. Sie wirken wie bei [`Self::schreiben`].
    pub fn textur_schreiben(
        &self,
        ziel: wgpu::TexelCopyTextureInfo<'_>,
        bytes: &[u8],
        lage: wgpu::TexelCopyBufferLayout,
        umfang: wgpu::Extent3d,
    ) {
        match self.band() {
            Some(mut band) => band.textur(ziel, bytes, lage, umfang),
            None => self.queue.write_texture(ziel, bytes, lage, umfang),
        }
    }

    /// Nanosekunden je Takt einer Zeitmarke.
    #[must_use]
    pub fn takt(&self) -> f64 {
        f64::from(self.queue.get_timestamp_period())
    }
}

/// Die einzige Stelle, die bei der Karte nachfragt. Wer sie über [`Geraet::nachsehen`] oder
/// [`Geraet::abwarten`] benutzt, steht selbst auf der Verbotsliste.
#[expect(
    clippy::disallowed_methods,
    reason = "Warteposten: fragt bei der Karte nach"
)]
pub(crate) fn pollen(device: &wgpu::Device, wie: wgpu::PollType) -> Result<(), String> {
    device
        .poll(wie)
        .map(drop)
        .map_err(|e| format!("Grafikkarte antwortet nicht: {e}"))
}
