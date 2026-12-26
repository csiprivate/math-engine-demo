//! Holt kleine Puffer von der Grafikkarte, ohne je auf sie zu warten. Die Werte
//! sind zwei bis drei Bilder alt.

use crate::{Geraet, ankunft::Ankunft};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const FREI: u8 = 0;
const UNTERWEGS: u8 = 1;
const LESBAR: u8 = 2;

struct Platz {
    puffer: wgpu::Buffer,
    zustand: Arc<AtomicU8>,
    nr: u64,
}

pub struct Rueckleser {
    name: String,
    ankunft: Ankunft,
    plaetze: Vec<Platz>,
    nr: u64,
    neuester: u64,
}

impl Rueckleser {
    #[must_use]
    pub fn neu(g: &Geraet, name: &str, bytes: u64) -> Self {
        Self {
            name: name.to_owned(),
            ankunft: g.ankunft.clone(),
            // Mehr als drei Bilder sind nie zugleich unterwegs.
            plaetze: (0..4)
                .map(|_| Platz {
                    puffer: g.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some(name),
                        size: bytes,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    }),
                    zustand: Arc::new(AtomicU8::new(FREI)),
                    nr: 0,
                })
                .collect(),
            nr: 0,
            neuester: 0,
        }
    }

    /// Reicht jeden fertigen Stand weiter, älteste zuerst, mit der Zahl der
    /// Bestellungen seit dem letzten.
    pub fn abholen<T: bytemuck::Pod>(&mut self, mut nimm: impl FnMut(&[T], u32)) {
        self.plaetze.sort_by_key(|p| p.nr);
        for p in &self.plaetze {
            let da = || p.zustand.load(Ordering::Acquire) == LESBAR;
            if p.zustand.load(Ordering::Acquire) == FREI || !self.ankunft.gilt(&self.name, da) {
                continue;
            }
            if let Ok(sicht) = p.puffer.slice(..).get_mapped_range()
                && p.nr > self.neuester
            {
                let werte: Vec<T> = bytemuck::pod_collect_to_vec(&sicht);
                let seit = u32::try_from(p.nr - self.neuester).unwrap_or(1);
                self.neuester = p.nr;
                nimm(&werte, seit);
            }
            p.puffer.unmap();
            p.zustand.store(FREI, Ordering::Release);
        }
    }

    /// Bestellt den Inhalt von `quelle`. Ohne freien Platz fällt ein Bild aus und
    /// es kommt `false` zurück.
    pub fn bestellen(&mut self, befehle: &mut wgpu::CommandEncoder, quelle: &wgpu::Buffer) -> bool {
        self.bestellen_mit(befehle, |b, ziel| {
            b.copy_buffer_to_buffer(quelle, 0, ziel, 0, ziel.size());
        })
    }

    /// Wie [`Self::bestellen`], aber `kopieren` füllt den Zielpuffer selbst.
    pub fn bestellen_mit(
        &mut self,
        befehle: &mut wgpu::CommandEncoder,
        kopieren: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Buffer),
    ) -> bool {
        let frei = |p: &&mut Platz| p.zustand.load(Ordering::Acquire) == FREI;
        let Some(p) = self.plaetze.iter_mut().find(frei) else {
            return false;
        };
        self.nr += 1;
        p.nr = self.nr;
        p.zustand.store(UNTERWEGS, Ordering::Release);
        kopieren(befehle, &p.puffer);
        let zustand = Arc::clone(&p.zustand);
        befehle.map_buffer_on_submit(&p.puffer, wgpu::MapMode::Read, .., move |e| {
            zustand.store(if e.is_ok() { LESBAR } else { FREI }, Ordering::Release);
        });
        true
    }
}
