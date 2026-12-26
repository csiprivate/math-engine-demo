//! Was der Klang vom Sand wissen muss: geschüttete Menge und Rutschungen.
//!
//! Die Grafikkarte zählt mit, die CPU liest den Stand einige Bilder später und
//! wartet nie darauf.

use glam::Vec3;
use grafik::{Geraet, wgpu};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use szene::felder::NAH;

/// Höchstzahl gemeldeter Rutschungen.
pub const RUTSCHUNGEN: usize = 4;

/// Felder je Kante, in denen gezählt wird, zu 0,32 m.
const FELDER: usize = 8;
/// Zahlen je Feld: Umsatz und damit gewogen Feuchte, Höhe, x und z.
const ZAHLEN: usize = 5;
/// Danach Schüttmenge, Ecke des Felds, Schritt, dann Tempo, Kraft und Feuchte von
/// Brett oder Stock.
const KOPF: usize = FELDER * FELDER * ZAHLEN;
const WORTE: usize = KOPF + 7;
pub const GROESSE: u64 = WORTE as u64 * 4;
/// Weg, auf den die Menge einer Rutschung bezogen ist.
const WEG: f32 = 0.1;
/// Leiser rieselt es unhörbar.
const LEISE: f32 = 0.004;

/// Sand, der von selbst rutscht.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rutschung {
    /// Bleibt gleich, solange es an derselben Stelle rutscht.
    pub kennung: u32,
    pub ort: Vec3,
    /// Masse in kg/s, die 10 cm weit rutscht. 0 heisst unbenutzt.
    pub menge: f32,
    /// Porenfeuchte 0..1.
    pub feuchte: f32,
}

/// Brett oder Stock im Sand. Tempo 0, wenn keines arbeitet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gezogen {
    /// In m/s.
    pub tempo: f32,
    /// Widerstand in N.
    pub kraft: f32,
    /// Porenfeuchte 0..1.
    pub feuchte: f32,
}

/// Verzögerter Stand, meist zwei bis vier Bilder alt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sandklang {
    /// Aus der Hand geschüttete Menge in kg/s.
    pub geschuettet: f32,
    /// Die stärksten zuerst.
    pub rutschungen: [Rutschung; RUTSCHUNGEN],
    pub gezogen: Gezogen,
}

const FREI: u8 = 0;
const UNTERWEGS: u8 = 1;
const BEREIT: u8 = 2;

pub struct Melder {
    plaetze: Vec<(wgpu::Buffer, Arc<AtomicU8>)>,
    letzter: Option<Vec<u32>>,
    pub stand: Sandklang,
}

impl Melder {
    pub fn neu(g: &Geraet) -> Self {
        let puffer = || {
            g.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Sandklang lesbar"),
                size: GROESSE,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        };
        Self {
            plaetze: (0..4)
                .map(|_| (puffer(), Arc::new(AtomicU8::new(FREI))))
                .collect(),
            letzter: None,
            stand: Sandklang::default(),
        }
    }

    /// Merkt eine Kopie vor. Sind alle Plätze unterwegs, fällt sie aus.
    pub fn vormerken(&self, befehle: &mut wgpu::CommandEncoder, konten: &wgpu::Buffer, ab: u64) {
        let frei = |p: &&(wgpu::Buffer, Arc<AtomicU8>)| p.1.load(Ordering::Acquire) == FREI;
        let Some((puffer, zustand)) = self.plaetze.iter().find(frei) else {
            return;
        };
        befehle.copy_buffer_to_buffer(konten, ab, puffer, 0, GROESSE);
        zustand.store(UNTERWEGS, Ordering::Release);
        let zustand = zustand.clone();
        befehle.map_buffer_on_submit(puffer, wgpu::MapMode::Read, .., move |e| {
            zustand.store(if e.is_ok() { BEREIT } else { FREI }, Ordering::Release);
        });
    }

    /// Übernimmt angekommene Stände.
    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 3d: nur der Warteposten der Karte fragt nach"
    )]
    pub fn abholen(&mut self, g: &Geraet) {
        let _ = g.nachsehen();
        let mut neu: Vec<Vec<u32>> = Vec::new();
        for (puffer, zustand) in &self.plaetze {
            if zustand.load(Ordering::Acquire) != BEREIT {
                continue;
            }
            if let Ok(sicht) = puffer.slice(..).get_mapped_range() {
                neu.push(bytemuck::pod_collect_to_vec(&sicht));
            }
            puffer.unmap();
            zustand.store(FREI, Ordering::Release);
        }
        neu.sort_by_key(|s| s[KOPF + 3]);
        for s in neu {
            if let Some(alt) = &self.letzter
                && let Some(stand) = auswerten(alt, &s)
            {
                self.stand = stand;
            }
            self.letzter = Some(s);
        }
    }
}

/// Raten aus zwei Zählerständen. `None`, wenn dazwischen das Feld umzog.
#[expect(clippy::cast_precision_loss)]
fn auswerten(alt: &[u32], neu: &[u32]) -> Option<Sandklang> {
    let kopf = KOPF;
    let schritte = neu[kopf + 3].wrapping_sub(alt[kopf + 3]);
    if alt[kopf + 1..kopf + 3] != neu[kopf + 1..kopf + 3] || schritte == 0 || schritte > 60 {
        return None;
    }
    let dt = schritte as f32 / 120.0;
    let ecke = [neu[kopf + 1], neu[kopf + 2]].map(|e| e.cast_signed() as f32 * 0.001);
    let mehr = |k: usize| neu[k].wrapping_sub(alt[k]) as f32;
    let mut alle: Vec<Rutschung> = (0..FELDER * FELDER)
        .filter_map(|f| {
            let umsatz = mehr(f * ZAHLEN);
            // Einheit: 2^14 nm · mm² · mm.
            let menge = umsatz * 16_384.0 * 1e-18 * crate::sanddichte() / (WEG * dt);
            let mittel = |k: usize| mehr(f * ZAHLEN + k) / (umsatz / 256.0);
            (menge > LEISE).then(|| Rutschung {
                kennung: kennung(ecke, f),
                ort: Vec3::new(
                    ecke[0] + mittel(3) / 160.0 * NAH,
                    mittel(2) / 16.0 - 6.0,
                    ecke[1] + mittel(4) / 160.0 * NAH,
                ),
                menge,
                feuchte: (mittel(1) / 256.0).min(1.0),
            })
        })
        .collect();
    alle.sort_by(|a, b| b.menge.total_cmp(&a.menge));
    let mut rutschungen = [Rutschung::default(); RUTSCHUNGEN];
    for (ziel, r) in rutschungen.iter_mut().zip(alle) {
        *ziel = r;
    }
    Some(Sandklang {
        // Einheit: 2^10 nm · mm².
        geschuettet: mehr(kopf) * 1024.0 * 1e-15 * crate::sanddichte() / dt,
        rutschungen,
        gezogen: Gezogen {
            tempo: neu[kopf + 4] as f32 * 0.001,
            kraft: neu[kopf + 5] as f32 * 0.01,
            feuchte: neu[kopf + 6] as f32 * 0.001,
        },
    })
}

/// Nummer der Stelle in der Welt, auf 0,32 m gerundet.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn kennung(ecke: [f32; 2], feld: usize) -> u32 {
    let kante = NAH / FELDER as f32;
    let nr = |e: f32, i: usize| ((e + (i as f32 + 0.5) * kante + 64.0) / kante) as u32;
    nr(ecke[1], feld / FELDER) * 1024 + nr(ecke[0], feld % FELDER)
}
