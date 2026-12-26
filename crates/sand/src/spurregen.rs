//! Rechnet, wie Regen gespeicherte Spuren verwischt. Wer wann drankommt, bestimmt
//! [`crate::spurlager`].

use crate::rechnen::Kern;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};

/// Anteil des Unterschieds je Kante und Durchgang, wie in `spurregen.wgsl`.
const STAERKE: f64 = 0.2;
/// So viel Glättung in m² holt ein Durchgang auf dem feinen und auf dem groben Bild nach,
/// bei Punkten von 2 und 8 mm.
pub const FEIN_SCHRITT: f64 = STAERKE * 0.002 * 0.002;
pub const GROB_SCHRITT: f64 = STAERKE * 0.008 * 0.008;
/// Seiten je Aufruf, darauf ist der Zwischenspeicher bemessen. Wer nicht drankommt, folgt
/// im nächsten.
pub const FEIN_JE: usize = 48;
pub const GROB_JE: usize = 256;
/// Bit in der Liste: Das grobe Bild der Seite wird geleert.
pub const LEEREN: u32 = 0x1_0000;

pub struct Spurregen {
    zwischen: wgpu::Buffer,
    hoechst: wgpu::Buffer,
    gemeinsam: wgpu::BindGroupLayout,
    lesen: wgpu::BindGroup,
    nur_grob: wgpu::BindGroup,
    fein: wgpu::BindGroup,
    grob: wgpu::BindGroup,
    leer: wgpu::BindGroup,
    fein_rechnen: Kern,
    fein_schreiben: Kern,
    fein_fuellen: Kern,
    grob_rechnen: Kern,
    grob_schreiben: Kern,
}

impl Spurregen {
    pub fn neu(g: &Geraet, bild: &Textur, grob: &Textur) -> Self {
        let r16 = TextureFormat::R16Float;
        let gemeinsam = g.layout(
            "Spurregen",
            &[Art::Lesen, Art::Lesen, Art::Schreiben, Art::Schreiben],
        );
        let lesen = g.layout("Spurregen liest", &[Art::Textur, Art::Textur]);
        // Beim Füllen wird das feine Bild geschrieben und darf nicht zugleich zum Lesen
        // gebunden sein.
        let nur_grob = g.layout("Spurregen liest grob", &[Art::Textur]);
        let schreiben = g.layout("Spurregen schreibt", &[Art::Feld(r16)]);
        let leer = g.layout("Spurregen leer", &[]);
        let m = g.shader(
            "Spurregen",
            &[
                szene::felder::MASSE_WGSL,
                include_str!("spur.wgsl"),
                include_str!("spurregen.wgsl"),
            ],
        );
        let kern = |name, layouts: &[&wgpu::BindGroupLayout]| Kern::neu(g, &m, name, layouts);
        Self {
            zwischen: g.speicher("Spurregen zwischen", (FEIN_JE << 16) as u64),
            hoechst: g.speicher("Spurregen Reste", GROB_JE as u64 * 4),
            lesen: g.gruppe("Spurregen liest", &lesen, &[grob.into(), bild.into()]),
            nur_grob: g.gruppe("Spurregen liest grob", &nur_grob, &[grob.into()]),
            fein: g.gruppe("Spurregen fein", &schreiben, &[bild.into()]),
            grob: g.gruppe("Spurregen grob", &schreiben, &[grob.into()]),
            leer: g.gruppe("Spurregen leer", &leer, &[]),
            fein_rechnen: kern("fein_rechnen", &[&gemeinsam, &lesen]),
            fein_schreiben: kern("fein_schreiben", &[&gemeinsam, &leer, &schreiben]),
            fein_fuellen: kern("fein_fuellen", &[&gemeinsam, &nur_grob, &schreiben]),
            grob_rechnen: kern("grob_rechnen", &[&gemeinsam, &lesen]),
            grob_schreiben: kern("grob_schreiben", &[&gemeinsam, &leer, &leer, &schreiben]),
            gemeinsam,
        }
    }

    fn gruppe(&self, g: &Geraet, tafel: &wgpu::Buffer, seiten: &[u32]) -> wgpu::BindGroup {
        let liste = g.speicher("Spurregen Seiten", size_of_val(seiten) as u64);
        g.schreiben(&liste, seiten);
        g.gruppe(
            "Spurregen",
            &self.gemeinsam,
            &[
                tafel.as_entire_binding(),
                liste.as_entire_binding(),
                self.zwischen.as_entire_binding(),
                self.hoechst.as_entire_binding(),
            ],
        )
    }

    /// Ein Durchgang auf dem feinen Bild, höchstens [`FEIN_JE`] Seiten.
    #[expect(clippy::cast_possible_truncation)]
    pub fn verwischen_fein(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        tafel: &wgpu::Buffer,
        seiten: &[u32],
        wurf: u32,
    ) {
        if seiten.is_empty() {
            return;
        }
        let gruppe = self.gruppe(g, tafel, seiten);
        let (direkt, zahl) = ([wurf, 0, 0, 0, 0, 0, 0, 0], [256, seiten.len() as u32]);
        let mut d = befehle.begin_compute_pass(&Default::default());
        self.fein_rechnen
            .starten(&mut d, &[&gruppe, &self.lesen], direkt, zahl);
        self.fein_schreiben
            .starten(&mut d, &[&gruppe, &self.leer, &self.fein], direkt, zahl);
    }

    /// Füllt Seiten im feinen Bild aus dem groben. Ihre Plätze stehen schon in der Tafel.
    #[expect(clippy::cast_possible_truncation)]
    pub fn fuellen(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        tafel: &wgpu::Buffer,
        seiten: &[u32],
    ) {
        if seiten.is_empty() {
            return;
        }
        let gruppe = self.gruppe(g, tafel, seiten);
        let mut d = befehle.begin_compute_pass(&Default::default());
        self.fein_fuellen.starten(
            &mut d,
            &[&gruppe, &self.nur_grob, &self.fein],
            [0; 8],
            [256, seiten.len() as u32],
        );
    }

    /// Ein Durchgang auf dem groben Bild, höchstens [`GROB_JE`] Seiten. Liefert den Puffer,
    /// in dem nach dem Einreichen je Seite die grösste Abweichung in 1/10 µm steht.
    #[expect(clippy::cast_possible_truncation)]
    pub fn verwischen_grob(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        tafel: &wgpu::Buffer,
        seiten: &[u32],
        wurf: u32,
    ) -> &wgpu::Buffer {
        let gruppe = self.gruppe(g, tafel, seiten);
        let (direkt, zahl) = ([wurf, 0, 0, 0, 0, 0, 0, 0], [16, seiten.len() as u32]);
        befehle.clear_buffer(&self.hoechst, 0, None);
        let mut d = befehle.begin_compute_pass(&Default::default());
        self.grob_rechnen
            .starten(&mut d, &[&gruppe, &self.lesen], direkt, zahl);
        self.grob_schreiben.starten(
            &mut d,
            &[&gruppe, &self.leer, &self.leer, &self.grob],
            direkt,
            zahl,
        );
        &self.hoechst
    }
}
