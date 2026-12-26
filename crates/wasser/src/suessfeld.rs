//! Süsswasser im gemeinsamen Feld, wenn der Bereich nicht über der Bucht liegt.
//!
//! Dort rechnet der Löser des Meers nicht. Sand, Nässe, Kiesel, Physik, Gras und Tastung
//! lesen aber alle `Felder::wasser`. Also steht dort der gerechnete Bach und ringsum der
//! Spiegel der Landkarte, und niemand muss den Bach eigens kennen.
//!
//! - **Vom vorigen Schritt:** Boden und Steine des Bereichs.
//! - **Aus dem laufenden:** `Felder::bach`.
//! - **Gibt frei:** `Felder::wasser`.
//! - **Aufträge:** keine.

use crate::{naht, rechner::Rechner};
use glam::IVec2;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::Schritt;
use szene::{
    FELDER_WGSL, GEMEINSAM_WGSL, Szene,
    bereich::Bereich,
    felder::{BACH_N, GEBIET, WASSER_N, WASSER_ZELLE},
};

/// So oft entsteht das Feld ringsum neu. Es ändert sich nur, wenn jemand gräbt.
const ALLE: u64 = 64;

pub struct Suessfeld {
    fuellen: Rechner,
    gruppe: wgpu::BindGroup,
    ringsum: Textur,
    einsetzen: Rechner,
    bach_gruppe: wgpu::BindGroup,
    /// Bach und Meer an seiner Mündung
    bach: Textur,
    /// Für diese Ecke des Bereichs steht das Feld ringsum da.
    gefuellt: Option<(IVec2, bool)>,
}

impl Suessfeld {
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        let voll = TextureFormat::Rgba32Float;
        let ringsum = Textur::feld(g, "Süsswasser ringsum", WASSER_N, WASSER_N, voll);
        let bach = Textur::feld(g, "Bach mit Mündung", BACH_N, BACH_N, voll);
        let l = g.layout("Süsswasser ringsum", &[Art::Feld(voll)]);
        let m = g.shader(
            "Süsswasser ringsum",
            &[GEMEINSAM_WGSL, FELDER_WGSL, include_str!("suessfeld.wgsl")],
        );
        let layouts = [&szene.bild_layout, &szene.felder.layout, &l];
        Self {
            fuellen: Rechner::neu(g, &m, "ringsum_fuellen", &layouts),
            gruppe: g.gruppe("Süsswasser ringsum", &l, &[(&ringsum).into()]),
            ringsum,
            einsetzen: Rechner::neu(g, &m, "bach_einsetzen", &layouts),
            bach_gruppe: g.gruppe("Bach mit Mündung", &l, &[(&bach).into()]),
            bach,
            gefuellt: None,
        }
    }

    /// Ob das gemeinsame Feld dem Süsswasser gehört.
    #[must_use]
    pub fn gilt(szene: &Szene) -> bool {
        !szene.bucht.alte_bucht()
    }

    /// Das Meer gab einen Streifen frei. Ringsum entsteht im nächsten Schritt neu, sonst bliebe
    /// dort sein letztes Wasser stehen.
    pub fn auffrischen(&mut self) {
        self.gefuellt = None;
    }

    /// Einmal je Schritt nach dem Bach. Ohne `mit_bach` läuft der erst ein, dann steht hier
    /// auch an seiner Stelle das Wasser der Landkarte.
    pub fn schritt(
        &mut self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
        mit_bach: bool,
    ) {
        let f = &szene.felder;
        let ecke = szene.bereich.ecke();
        let jetzt = Some((ecke, mit_bach));
        if nr.0 % ALLE < 2 || self.gefuellt != jetzt {
            self.gefuellt = jetzt;
            let gruppen = [&szene.bild_gruppe, &f.gruppe, &self.gruppe];
            let direkt = [ecke.x.cast_unsigned(), ecke.y.cast_unsigned(), 0, 0];
            let n = WASSER_N / 8;
            self.fuellen.starten(
                &mut befehle.begin_compute_pass(&Default::default()),
                &gruppen,
                direkt,
                [n, n, 1],
            );
            befehle.copy_texture_to_texture(
                self.ringsum.textur.as_image_copy(),
                f.wasser.textur.as_image_copy(),
                self.ringsum.textur.size(),
            );
        }
        let Some(bach) = f.bachecke.filter(|_| mit_bach) else {
            return;
        };
        let halb = 0.5 * WASSER_ZELLE;
        let erste = Bereich::zelle(bach + halb, WASSER_N);
        let ab = erste - Bereich::zelle(szene.bereich.mitte() - 0.5 * GEBIET + halb, WASSER_N);
        if ab.min_element() >= 0 && ab.max_element() <= (WASSER_N - BACH_N).cast_signed() {
            let gruppen = [&szene.bild_gruppe, &f.gruppe, &self.bach_gruppe];
            let n = BACH_N / 8;
            self.einsetzen.starten(
                &mut befehle.begin_compute_pass(&Default::default()),
                &gruppen,
                [0; 4],
                [n, n, 1],
            );
            naht::kopieren(befehle, &self.bach, &f.wasser, erste, true);
        }
    }
}
