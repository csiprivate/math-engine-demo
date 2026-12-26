//! Schliesst die Befehle eines Bilds nebenher ab.
//!
//! `finish()` übersetzt alle Befehle für den Treiber, im Wald rund die Hälfte der Zeit am
//! Prozessor. Wer ein Bild aufzeichnet, gibt darum fertige Stücke ab, während er am
//! nächsten schreibt. Alle Stücke gehen in ihrer Reihenfolge in einer einzigen Abgabe
//! hinaus, für die Karte ist es dasselbe Bild.
//!
//! Jedes Stück kostet etwas zusätzlich. Ohne Helfer, also auf wenigen Kernen, bleibt es
//! darum bei einem.

use crate::Geraet;
use kern::aufgaben::{Arena, Auftrag, im_spiel};
use std::time::Instant;

/// Ab so vielen Teilnehmern lohnt es sich zu teilen.
const GENUG: usize = 4;

/// Die Stücke eines Bilds, die schon abgegeben sind.
#[derive(Default)]
pub struct Abgabe {
    an: bool,
    stuecke: Vec<Auftrag<wgpu::CommandBuffer>>,
    /// Dauer der letzten Abgabe in ms: das letzte Stück abschliessen, auf die übrigen
    /// warten, alles dem Treiber geben.
    pub zeiten: [f64; 3],
}

impl Abgabe {
    /// Teilt ab jetzt. Dann muss jedes Bild über [`Self::einreichen`] hinausgehen, sonst
    /// fehlten der Karte seine ersten Stücke.
    pub fn teilen(&mut self) {
        self.an = im_spiel(Arena::Bild).teilnehmer() >= GENUG;
    }

    /// Bis hierher ist das Bild fertig aufgezeichnet. `befehle` beginnt danach neu.
    pub fn stueck(&mut self, g: &Geraet, befehle: &mut wgpu::CommandEncoder) {
        if !self.an {
            return;
        }
        let neu = g.device.create_command_encoder(&Default::default());
        let fertig = std::mem::replace(befehle, neu);
        self.stuecke
            .push(im_spiel(Arena::Bild).starten(move || fertig.finish()));
    }

    /// Schliesst den Rest ab und schickt alle Stücke zusammen los.
    pub fn einreichen(
        &mut self,
        g: &Geraet,
        rest: wgpu::CommandEncoder,
    ) -> Option<wgpu::SubmissionIndex> {
        let mut uhr = Instant::now();
        let mut runde = || {
            let ms = uhr.elapsed().as_secs_f64() * 1e3;
            uhr = Instant::now();
            ms
        };
        let rest = rest.finish();
        let abschliessen = runde();
        let alle: Vec<_> = (self.stuecke.drain(..).map(Auftrag::holen))
            .chain([rest])
            .collect();
        let warten = runde();
        let nr = g.einreichen(alle);
        self.zeiten = [abschliessen, warten, runde()];
        nr
    }

    /// Nach einem Abbruch mitten im Bild: schickt los, was schon abgegeben ist. Falsch, wenn
    /// es nichts gibt.
    pub fn nachreichen(&mut self, g: &Geraet) -> bool {
        let alle: Vec<_> = self.stuecke.drain(..).map(Auftrag::holen).collect();
        if alle.is_empty() {
            return false;
        }
        g.queue.submit(alle);
        true
    }

    /// Ob ein Stück wartet, das noch nicht hinausging.
    #[must_use]
    pub fn offen(&self) -> bool {
        !self.stuecke.is_empty()
    }
}
