//! Abbild aller Felder und Speicherpuffer, etwa um einen langen Vorlauf nur
//! einmal zu rechnen.
//!
//! Zwischen [`Geraet::merken`] und [`Geraet::gemerkt`] trägt das Gerät jedes
//! Feld ([`crate::textur::Textur::feld`]) und jeden Speicherpuffer
//! ([`Geraet::speicher`]) in eine [`Merkliste`] ein. Ein Vergleich zweier
//! Aufnahmen findet die Stellen, die sich dazwischen geändert haben. So muss kein
//! Baustein melden, was er beschreibt.
//!
//! Nicht erfasst sind Puffer und Texturen, die jemand unmittelbar über
//! `Geraet::device` anlegt. Wer dort Bewegtes ablegt, ruft [`Geraet::eintragen`].

use crate::Geraet;
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

thread_local! {
    static BEREICH: Cell<&'static str> = const { Cell::new("") };
}

/// Alles, was `arbeit` in diesem Faden anlegt, gehört zu diesem Bereich. Damit
/// bleiben die Namen gleich, auch wenn Bausteine nebeneinander entstehen.
pub fn bereich<R>(name: &'static str, arbeit: impl FnOnce() -> R) -> R {
    let vorher = BEREICH.replace(name);
    let r = arbeit();
    BEREICH.set(vorher);
    r
}

/// Kleinste verglichene Einheit in Bytes, bei Texturen auf ganze Zeilen gerundet.
const BLOCK: usize = 1 << 16;

pub(crate) enum Ding {
    Puffer(wgpu::Buffer),
    Textur(wgpu::Texture),
}

struct Stueck {
    name: String,
    ding: Ding,
}

impl Stueck {
    /// Bytes je Zeile im Puffer und Zeilen, bei Puffern eine Zeile.
    fn mass(&self) -> [u64; 2] {
        match &self.ding {
            Ding::Puffer(p) => [p.size(), 1],
            Ding::Textur(t) => {
                let punkt = t.format().block_copy_size(None).unwrap_or(0);
                let zeile =
                    (t.width() * punkt).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
                [zeile.into(), t.height().into()]
            }
        }
    }

    fn laenge(&self) -> u64 {
        let [zeile, zeilen] = self.mass();
        zeile * zeilen
    }

    fn block(&self) -> usize {
        match &self.ding {
            Ding::Puffer(_) => BLOCK,
            #[expect(clippy::cast_possible_truncation)]
            Ding::Textur(_) => BLOCK.next_multiple_of(self.mass()[0] as usize),
        }
    }
}

#[derive(Default)]
pub struct Merkliste {
    stuecke: Vec<Stueck>,
    anzahl: HashMap<String, u32>,
}

/// Kopie aller gemerkten Stücke zu einem Zeitpunkt, liegt im Arbeitsspeicher der
/// CPU.
pub struct Aufnahme {
    kopien: Vec<wgpu::Buffer>,
    /// Kopien, die noch nicht lesbar sind.
    offen: Arc<AtomicUsize>,
}

impl Aufnahme {
    /// Wartet, ohne andere Fäden am Einreichen zu hindern.
    #[expect(
        clippy::disallowed_methods,
        reason = "Laden: wartet auf Abbilder von der Karte"
    )]
    fn abwarten(&self, g: &Geraet) -> Result<(), String> {
        while self.offen.load(Ordering::Acquire) > 0 {
            g.nachsehen()?;
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

/// Worin sich ein Stück zweier gleich gebauter Welten unterscheidet.
pub struct Unterschied {
    pub name: String,
    /// Zahl der ungleichen Worte zu vier Bytes.
    pub zahl: usize,
    /// Nummer des Worts und sein Inhalt in beiden Welten.
    pub stellen: Vec<(usize, u32, u32)>,
}

/// Eine geänderte Stelle: Nummer des Stücks, Beginn und Inhalt.
struct Stelle<'a> {
    stueck: usize,
    ab: u64,
    inhalt: &'a [u8],
}

impl Merkliste {
    fn dazu(&mut self, name: &str, ding: Ding) {
        let name = format!("{}/{name}", BEREICH.get());
        let nr = self.anzahl.entry(name.clone()).or_default();
        self.stuecke.push(Stueck {
            name: format!("{name}/{nr}"),
            ding,
        });
        *nr += 1;
    }

    /// Bausteine entstehen nebeneinander und tragen sich in wechselnder Folge ein.
    pub(crate) fn ordnen(&mut self) {
        self.stuecke.sort_by(|a, b| a.name.cmp(&b.name));
    }

    pub(crate) fn puffer(&mut self, name: &str, p: &wgpu::Buffer) {
        self.dazu(name, Ding::Puffer(p.clone()));
    }

    pub(crate) fn textur(&mut self, name: &str, t: &wgpu::Texture) {
        self.dazu(name, Ding::Textur(t.clone()));
    }

    pub(crate) fn inhalt(&self) -> impl Iterator<Item = (&str, &Ding)> {
        self.stuecke.iter().map(|s| (s.name.as_str(), &s.ding))
    }

    pub fn namen(&self) -> impl Iterator<Item = &str> {
        self.stuecke.iter().map(|s| s.name.as_str())
    }

    /// Bytes aller Stücke.
    #[must_use]
    pub fn umfang(&self) -> u64 {
        self.stuecke.iter().map(Stueck::laenge).sum()
    }

    /// Kopiert den heutigen Stand, ohne auf die Karte zu warten.
    #[must_use]
    pub fn aufnehmen(&self, g: &Geraet) -> Aufnahme {
        let mut befehle = g.device.create_command_encoder(&Default::default());
        let offen = Arc::new(AtomicUsize::new(self.stuecke.len()));
        let kopien = self
            .stuecke
            .iter()
            .map(|s| {
                let kopie = g.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Abbild"),
                    size: s.laenge(),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                match &s.ding {
                    Ding::Puffer(p) => {
                        befehle.copy_buffer_to_buffer(p, 0, &kopie, 0, p.size());
                    }
                    Ding::Textur(t) => befehle.copy_texture_to_buffer(
                        t.as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer: &kopie,
                            layout: anordnung(s),
                        },
                        t.size(),
                    ),
                }
                let offen = offen.clone();
                befehle.map_buffer_on_submit(&kopie, wgpu::MapMode::Read, .., move |_| {
                    offen.fetch_sub(1, Ordering::Release);
                });
                kopie
            })
            .collect();
        g.sofort_einreichen([befehle.finish()]);
        Aufnahme { kopien, offen }
    }

    /// Alles, was sich zwischen zwei Aufnahmen geändert hat, für
    /// [`Self::einspielen`]. Dazu kommt ganz, was laut `immer` schon vor der ersten
    /// nicht bei jedem Start gleich ist. Der Name eines Stücks lautet
    /// «Bereich/Name/Nummer». Wartet auf die Karte und rechnet eine Weile, gehört
    /// also in einen eigenen Faden.
    pub fn unterschied(
        &self,
        g: &Geraet,
        vorher: &Aufnahme,
        nachher: &Aufnahme,
        immer: impl Fn(&str) -> bool,
    ) -> Result<Vec<u8>, String> {
        vorher.abwarten(g)?;
        nachher.abwarten(g)?;
        let mut aus = Vec::new();
        let zahl = |aus: &mut Vec<u8>, n: u64| aus.extend_from_slice(&n.to_le_bytes());
        for ((s, a), b) in self.stuecke.iter().zip(&vorher.kopien).zip(&nachher.kopien) {
            let lesen =
                |p: &wgpu::Buffer| p.slice(..).get_mapped_range().map_err(|e| e.to_string());
            let (a, b) = (lesen(a)?, lesen(b)?);
            let (a, b): (&[u8], &[u8]) = (&a, &b);
            let block = s.block();
            let ganz = immer(&s.name);
            let anders: Vec<bool> = a
                .chunks(block)
                .zip(b.chunks(block))
                .map(|(a, b)| ganz || a != b)
                .collect();
            let mut i = 0;
            while i < anders.len() {
                if !anders[i] {
                    i += 1;
                    continue;
                }
                let von = i;
                while i < anders.len() && anders[i] {
                    i += 1;
                }
                let (ab, bis) = (von * block, (i * block).min(b.len()));
                zahl(&mut aus, s.name.len() as u64);
                aus.extend_from_slice(s.name.as_bytes());
                zahl(&mut aus, s.laenge());
                zahl(&mut aus, ab as u64);
                zahl(&mut aus, (bis - ab) as u64);
                aus.extend_from_slice(&b[ab..bis]);
            }
        }
        Ok(aus)
    }

    /// Alle Stücke, die sich von denen einer gleich gebauten Welt unterscheiden, mit
    /// den ersten `hoechstens` Stellen.
    /// Wartet auf die Karte, nur für Prüfungen.
    #[must_use]
    pub fn ungleiche_worte(
        &self,
        g: &Geraet,
        andere: &Self,
        hoechstens: usize,
    ) -> Vec<Unterschied> {
        let (a, b) = (self.aufnehmen(g), andere.aufnehmen(g));
        if a.abwarten(g).and(b.abwarten(g)).is_err() {
            return Vec::new();
        }
        let lesen = |p: &wgpu::Buffer| -> Vec<u32> {
            p.slice(..)
                .get_mapped_range()
                .map_or_else(|_| Vec::new(), |s| bytemuck::pod_collect_to_vec(&s))
        };
        let mut aus = Vec::new();
        for ((s, a), b) in self.stuecke.iter().zip(&a.kopien).zip(&b.kopien) {
            let (a, b) = (lesen(a), lesen(b));
            let anders = || (0..a.len()).filter(|i| a[*i] != b[*i]);
            let zahl = anders().count();
            if zahl > 0 {
                let stellen = anders().take(hoechstens).map(|i| (i, a[i], b[i]));
                aus.push(Unterschied {
                    name: s.name.clone(),
                    zahl,
                    stellen: stellen.collect(),
                });
            }
        }
        aus
    }

    fn lesen<'a>(&self, mut rest: &'a [u8]) -> Option<Vec<Stelle<'a>>> {
        let nummern: HashMap<&[u8], usize> = (self.stuecke.iter().map(|s| s.name.as_bytes()))
            .zip(0..)
            .collect();
        let mut stellen = Vec::new();
        while !rest.is_empty() {
            let mut nehmen = |n: u64| {
                let (vorn, hinten) = rest.split_at_checked(usize::try_from(n).ok()?)?;
                rest = hinten;
                Some(vorn)
            };
            let mut zahl = || Some(u64::from_le_bytes(nehmen(8)?.try_into().ok()?));
            let n = zahl()?;
            let stueck = *nummern.get(nehmen(n)?)?;
            let mut zahl = || Some(u64::from_le_bytes(nehmen(8)?.try_into().ok()?));
            let (laenge, ab, umfang) = (zahl()?, zahl()?, zahl()?);
            let s = &self.stuecke[stueck];
            let ganz = |n: u64| match s.ding {
                Ding::Puffer(_) => n.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
                Ding::Textur(_) => n.is_multiple_of(s.mass()[0]),
            };
            if laenge != s.laenge()
                || ab.checked_add(umfang)? > laenge
                || !ganz(ab)
                || !ganz(umfang)
            {
                return None;
            }
            stellen.push(Stelle {
                stueck,
                ab,
                inhalt: nehmen(umfang)?,
            });
        }
        Some(stellen)
    }

    /// Name, Beginn und Länge der Stellen aus [`Self::unterschied`], für Prüfungen.
    #[must_use]
    pub fn stellen(&self, bytes: &[u8]) -> Vec<(String, u64, usize)> {
        let name = |s: Stelle| (self.stuecke[s.stueck].name.clone(), s.ab, s.inhalt.len());
        (self.lesen(bytes).into_iter().flatten().map(name)).collect()
    }

    /// Schreibt die Stellen aus [`Self::unterschied`] zurück. Die Stücke müssen
    /// so angelegt sein wie damals vor der ersten Aufnahme. Passt etwas nicht,
    /// bleibt alles, wie es ist, und das Ergebnis ist falsch.
    #[must_use]
    pub fn einspielen(&self, g: &Geraet, bytes: &[u8]) -> bool {
        let Some(stellen) = self.lesen(bytes) else {
            return false;
        };
        for Stelle { stueck, ab, inhalt } in stellen {
            let s = &self.stuecke[stueck];
            match &s.ding {
                Ding::Puffer(p) => g.schreiben_ab(p, ab, inhalt),
                Ding::Textur(t) => {
                    let zeile = s.mass()[0];
                    #[expect(clippy::cast_possible_truncation)]
                    let zeilen = |n: u64| (n / zeile) as u32;
                    g.textur_schreiben(
                        wgpu::TexelCopyTextureInfo {
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: zeilen(ab),
                                z: 0,
                            },
                            ..t.as_image_copy()
                        },
                        inhalt,
                        anordnung(s),
                        wgpu::Extent3d {
                            height: zeilen(inhalt.len() as u64),
                            ..t.size()
                        },
                    );
                }
            }
        }
        true
    }
}

fn anordnung(s: &Stueck) -> wgpu::TexelCopyBufferLayout {
    wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: u32::try_from(s.mass()[0]).ok(),
        rows_per_image: None,
    }
}
