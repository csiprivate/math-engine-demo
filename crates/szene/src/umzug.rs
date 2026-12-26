//! Trägt den Boden der Streifen ein, die bei einem Umzug des Bereichs dazukommen. Gerechnet
//! wird er in [`crate::bodenvorrat`]. [`Szene::folgen`] kündigt an, [`Szene::umziehen`]
//! trägt ein.

use crate::Szene;
use crate::bereich::{Streifen, Umzug};
use crate::bodenvorrat::{Bodenstreifen, Bodenvorrat};
use crate::felder::BODEN_N;
use glam::Vec2;
use grafik::{Geraet, textur::Textur, wgpu};

/// So viele Zellen Vorrat hat [`Leer`]. Grösseres wird in Teilen kopiert.
const LEER: u32 = BODEN_N * BODEN_N / 16;

/// Werte für «kein Stein», gleich für jeden Umzug.
pub(crate) struct Leer {
    hindernis: wgpu::Buffer,
    sohle: wgpu::Buffer,
}

fn puffer(g: &Geraet, name: &str, werte: &[f32]) -> wgpu::Buffer {
    let p = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(name),
        size: size_of_val(werte) as u64,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    g.schreiben(&p, werte);
    p
}

/// Kopiert die Zeilen eines Streifens an ihren Platz. `vorrat` Zeilen stehen im Puffer,
/// danach beginnt er von vorn.
fn eintragen(
    befehle: &mut wgpu::CommandEncoder,
    von: &wgpu::Buffer,
    nach: &Textur,
    s: &Streifen,
    bytes: u32,
    vorrat: u32,
) {
    // Streifen sind immer ganze Umzugsschritte breit, die Zeilen darum schon ausgerichtet.
    let je_zeile = s.groesse.x * bytes;
    debug_assert!(je_zeile.is_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
    for ab in (0..s.groesse.y).step_by(vorrat as usize) {
        befehle.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: von,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(je_zeile),
                    rows_per_image: None,
                },
            },
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: s.platz.x,
                    y: s.platz.y + ab,
                    z: 0,
                },
                ..nach.textur.as_image_copy()
            },
            wgpu::Extent3d {
                width: s.groesse.x,
                height: vorrat.min(s.groesse.y - ab),
                depth_or_array_layers: 1,
            },
        );
    }
}

impl Szene {
    /// Vor jedem Schritt `nr`: Lässt den Bereich dem Spieler folgen, siehe
    /// [`Bereich::folgen`]. Kommt ein Umzug zurück, gehört [`Self::umziehen`] sofort danach,
    /// vor alles andere in diesem Schritt. In einer Welt, die nicht mitwandert, geschieht
    /// nichts.
    ///
    /// `bereit` erfährt, ob der Ausgangsboden fertig ist, und entscheidet. Das hängt an der
    /// Uhr, darum zeichnet der Aufrufer die Antwort auf.
    pub fn folgen(
        &mut self,
        spieler: Vec2,
        darf: bool,
        nr: u64,
        bereit: impl FnOnce(&Umzug, bool) -> bool,
    ) -> Option<Umzug> {
        if !self.bucht.wandert() {
            return None;
        }
        let da = self.neuer_boden().is_some();
        let umzug = (self.bereich).folgen(spieler, darf, nr, |u| bereit(u, da));
        if umzug.is_none() {
            let vorrat = (self.vorrat).get_or_insert_with(|| Bodenvorrat::neu(&self.bucht));
            vorrat.fuehren(&self.bereich, spieler);
        }
        umzug
    }

    /// Der Ausgangsboden des angekündigten Umzugs, sobald er gerechnet ist.
    pub fn neuer_boden(&mut self) -> Option<&[Bodenstreifen]> {
        let umzug = self.bereich.angekuendigt()?;
        self.vorrat.as_mut()?.boden(&umzug)
    }

    /// Setzt Ecke, Grund und Ausgangssand an dieser Stelle der Befehle. In den neuen Zellen
    /// steht noch kein Stein.
    pub fn umziehen(&mut self, g: &Geraet, befehle: &mut wgpu::CommandEncoder, umzug: &Umzug) {
        let vorrat = (self.vorrat).get_or_insert_with(|| Bodenvorrat::neu(&self.bucht));
        let boden = vorrat.holen(umzug);
        self.bereich_schreiben(g, befehle);
        let leer = self.leer.get_or_insert_with(|| Leer {
            hindernis: puffer(g, "Kein Hindernis", &vec![-1000.0; LEER as usize]),
            sohle: puffer(g, "Keine Sohle", &[-1000.0, 1000.0].repeat(LEER as usize)),
        });
        let f = &self.felder;
        for b in &boden {
            let s = &b.streifen;
            let zeilen = LEER / s.groesse.x;
            for (name, ziel, werte) in [
                ("Neuer Grund", &f.grund, &b.grund),
                ("Neuer Sand", &f.sand, &b.sand),
            ] {
                eintragen(befehle, &puffer(g, name, werte), ziel, s, 4, s.groesse.y);
            }
            eintragen(befehle, &leer.hindernis, &f.hindernis, s, 4, zeilen);
            eintragen(befehle, &leer.sohle, &f.sohle, s, 8, zeilen);
        }
    }
}
