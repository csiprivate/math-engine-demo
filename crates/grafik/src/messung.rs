//! GPU-Zeiten je benanntem Abschnitt, ohne auf die Grafikkarte zu warten.

use crate::{Geraet, abgabe::Abgabe, teile};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use std::time::Instant;

const ABSCHNITTE: u32 = 64;
const PLAETZE: usize = 4;
/// Die feinen Marken stehen im selben Puffer dahinter.
const FEIN_AB: u64 = ABSCHNITTE as u64 * 2 * 8;

const FREI: u8 = 0;
const UNTERWEGS: u8 = 1;
const BEREIT: u8 = 2;

struct Platz {
    fragen: wgpu::QuerySet,
    aufgeloest: wgpu::Buffer,
    lesbar: wgpu::Buffer,
    zustand: Arc<AtomicU8>,
    namen: Vec<&'static str>,
    /// Marken in den Durchläufen, siehe [`GpuMessung::fein_messen`].
    fein: Option<wgpu::QuerySet>,
    feine_namen: Vec<&'static str>,
    /// Bild, dessen Zeiten hier stehen.
    bild: u64,
}

/// Misst je Bild bis zu 64 Abschnitte. Ist noch kein Platz frei, wird das Bild
/// ausgelassen und in [`Self::ausgelassen`] gezählt.
pub struct GpuMessung {
    plaetze: Vec<Platz>,
    aktiv: Option<usize>,
    ns_je_takt: f64,
    pub ausgelassen: u64,
    /// Nummer des laufenden Bilds, ab 1.
    pub bild: u64,
    /// Nummern der Bilder, die das letzte [`Self::abholen`] lieferte.
    pub geholt: Vec<u64>,
    /// Die Teile der Durchläufe aus jenen dieser Bilder, die fein gemessen wurden. Sie
    /// stecken schon in den Abschnitten.
    pub feine: Vec<Vec<(&'static str, f64)>>,
    /// Teile, für die kein Platz mehr war.
    pub zu_viele: u64,
    /// Jedes wievielte Bild fein gemessen wird, 0 für keines.
    fein_takt: u64,
    fein_laeuft: bool,
    /// Millisekunden vom ersten bis zum letzten Abschnitt des zuletzt abgeholten Bilds.
    /// Was über deren Summe liegt, tat die Karte zwischen den Abschnitten.
    pub spanne: f64,
    /// Was der Prozessor im laufenden Bild je Abschnitt aufzeichnete, in ms.
    pub aufgezeichnet: Vec<(&'static str, f64)>,
    /// Summe davon in ms, ohne was andere darin noch einmal feiner eintragen.
    benannt: f64,
    /// Nimmt fertige Stücke des Bilds an, siehe [`Self::stueck`].
    pub abgabe: Abgabe,
}

impl GpuMessung {
    #[must_use]
    pub fn neu(g: &Geraet) -> Self {
        let bytes = FEIN_AB + u64::from(teile::TEILE_IM_SPIEL) * 2 * 8;
        let plaetze = (0..PLAETZE)
            .map(|_| Platz {
                fragen: g.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("Zeitmarken"),
                    ty: wgpu::QueryType::Timestamp,
                    count: ABSCHNITTE * 2,
                }),
                aufgeloest: g.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Zeitmarken aufgelöst"),
                    size: bytes,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                lesbar: g.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Zeitmarken lesbar"),
                    size: bytes,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                zustand: Arc::new(AtomicU8::new(FREI)),
                namen: Vec::new(),
                fein: None,
                feine_namen: Vec::new(),
                bild: 0,
            })
            .collect();
        Self {
            plaetze,
            aktiv: None,
            ns_je_takt: f64::from(g.queue.get_timestamp_period()),
            ausgelassen: 0,
            bild: 0,
            geholt: Vec::new(),
            feine: Vec::new(),
            zu_viele: 0,
            fein_takt: 0,
            fein_laeuft: false,
            spanne: 0.0,
            aufgezeichnet: Vec::new(),
            benannt: 0.0,
            abgabe: Abgabe::default(),
        }
    }

    /// Misst in jedem `takt`-ten Bild auch die Teile in den Durchläufen, siehe
    /// [`teile::teil`]. Nicht in jedem, denn Marken im Durchlauf können ihn bremsen. Ohne
    /// Wirkung, wenn die Karte das nicht kann.
    pub fn fein_messen(&mut self, g: &Geraet, takt: u64) {
        if !g.device.features().contains(teile::NOETIG) {
            return;
        }
        self.fein_takt = takt;
        for p in &mut self.plaetze {
            p.fein = Some(g.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Feine Zeitmarken"),
                ty: wgpu::QueryType::Timestamp,
                count: teile::TEILE_IM_SPIEL * 2,
            }));
        }
    }

    /// Zu Beginn jedes Bildes aufrufen.
    ///
    /// # Panics
    ///
    /// Wenn vom letzten Bild Stücke liegen blieben, weil es nicht über
    /// [`Self::einreichen`] hinausging.
    pub fn bild_beginnen(&mut self) {
        assert!(!self.abgabe.offen(), "Stücke des letzten Bilds fehlen");
        self.aufgezeichnet.clear();
        self.benannt = 0.0;
        self.bild += 1;
        self.aktiv = self
            .plaetze
            .iter()
            .position(|p| p.zustand.load(Ordering::Acquire) == FREI);
        match self.aktiv {
            Some(i) => {
                self.plaetze[i].namen.clear();
                self.plaetze[i].bild = self.bild;
                self.plaetze[i].feine_namen.clear();
                let dran = self.fein_takt > 0 && self.bild.is_multiple_of(self.fein_takt);
                let fein = self.plaetze[i].fein.as_ref().filter(|_| dran);
                self.fein_laeuft = fein.is_some_and(teile::einsetzen);
            }
            None => self.ausgelassen += 1,
        }
    }

    /// Misst alles, was `arbeit` in `befehle` aufzeichnet.
    pub fn abschnitt<R>(
        &mut self,
        befehle: &mut wgpu::CommandEncoder,
        name: &'static str,
        arbeit: impl FnOnce(&mut wgpu::CommandEncoder) -> R,
    ) -> R {
        let Some(i) = self.aktiv else {
            return arbeit(befehle);
        };
        let nr = u32::try_from(self.plaetze[i].namen.len()).unwrap_or(ABSCHNITTE);
        if nr >= ABSCHNITTE {
            return arbeit(befehle);
        }
        self.plaetze[i].namen.push(name);
        befehle.write_timestamp(&self.plaetze[i].fragen, nr * 2);
        let ergebnis = self.nebenbei(name, || arbeit(befehle));
        befehle.write_timestamp(&self.plaetze[i].fragen, nr * 2 + 1);
        ergebnis
    }

    /// Misst nur den Prozessor, für Arbeit ohne eigene Zeit auf der Karte.
    pub fn nebenbei<R>(&mut self, name: &'static str, arbeit: impl FnOnce() -> R) -> R {
        let uhr = Instant::now();
        let r = arbeit();
        let ms = uhr.elapsed().as_secs_f64() * 1e3;
        self.eintragen(name, ms);
        r
    }

    fn eintragen(&mut self, name: &'static str, ms: f64) {
        self.aufgezeichnet.push((name, ms));
        self.benannt += ms;
    }

    /// Beginnt eine Strecke, die [`Self::rest`] beendet.
    #[must_use]
    pub fn strecke(&self) -> (Instant, f64) {
        (Instant::now(), self.benannt)
    }

    /// Trägt unter `name` ein, was seit [`Self::strecke`] in keinem Abschnitt steckte.
    /// So fällt auf, wenn etwas Teures keinen Namen hat.
    pub fn rest(&mut self, name: &'static str, (seit, benannt): (Instant, f64)) {
        let ganz = seit.elapsed().as_secs_f64() * 1e3;
        let rest = (ganz - (self.benannt - benannt)).max(0.0);
        self.eintragen(name, rest);
    }

    /// Letzter Schritt vor `finish()` des Bildes.
    pub fn bild_abschliessen(&mut self, befehle: &mut wgpu::CommandEncoder) {
        let Some(i) = self.aktiv else { return };
        if std::mem::take(&mut self.fein_laeuft) {
            let fein = teile::entnehmen();
            self.zu_viele += fein.zu_viele;
            self.plaetze[i].feine_namen = fein.namen;
        }
        let p = &self.plaetze[i];
        if p.namen.is_empty() {
            self.aktiv = None;
            return;
        }
        let marken = u32::try_from(p.namen.len()).unwrap_or(0) * 2;
        befehle.resolve_query_set(&p.fragen, 0..marken, &p.aufgeloest, 0);
        befehle.copy_buffer_to_buffer(&p.aufgeloest, 0, &p.lesbar, 0, u64::from(marken) * 8);
        if let Some(fein) = &p.fein
            && let marken @ 1.. = u32::try_from(p.feine_namen.len()).unwrap_or(0) * 2
        {
            befehle.resolve_query_set(fein, 0..marken, &p.aufgeloest, FEIN_AB);
            let bytes = u64::from(marken) * 8;
            befehle.copy_buffer_to_buffer(&p.aufgeloest, FEIN_AB, &p.lesbar, FEIN_AB, bytes);
        }
    }

    /// Bis hierher ist das Bild aufgezeichnet und lässt sich nebenher abschliessen.
    pub fn stueck(&mut self, g: &Geraet, befehle: &mut wgpu::CommandEncoder) {
        let uhr = Instant::now();
        self.abgabe.stueck(g, befehle);
        let ms = uhr.elapsed().as_secs_f64() * 1e3;
        self.eintragen("stücke abgeben", ms);
    }

    /// Schickt das Bild los, als letzten Schritt nach [`Self::bild_abschliessen`].
    pub fn einreichen(
        &mut self,
        g: &Geraet,
        befehle: wgpu::CommandEncoder,
    ) -> Option<wgpu::SubmissionIndex> {
        let uhr = Instant::now();
        let nr = self.abgabe.einreichen(g, befehle);
        let ms = uhr.elapsed().as_secs_f64() * 1e3;
        self.eintragen("einreichen", ms);
        // Teile davon, sie zählen für [`Self::rest`] nicht noch einmal.
        let namen = ["e abschliessen", "e warten", "e absenden"];
        self.aufgezeichnet
            .extend(namen.into_iter().zip(self.abgabe.zeiten));
        self.eingereicht();
        nr
    }

    /// Nach dem Einreichen des Bildes aufrufen.
    pub fn eingereicht(&mut self) {
        let Some(i) = self.aktiv.take() else { return };
        let zustand = self.plaetze[i].zustand.clone();
        zustand.store(UNTERWEGS, Ordering::Release);
        self.plaetze[i]
            .lesbar
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |e| {
                zustand.store(if e.is_ok() { BEREIT } else { FREI }, Ordering::Release);
            });
    }

    /// Holt fertige Messungen ab: je Bild die Abschnitte mit Millisekunden.
    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 3d: nur der Warteposten der Karte fragt nach"
    )]
    pub fn abholen(&mut self, g: &Geraet) -> Vec<Vec<(&'static str, f64)>> {
        let _ = g.device.poll(wgpu::PollType::Poll);
        let mut bilder = Vec::new();
        self.geholt.clear();
        self.feine.clear();
        for p in &self.plaetze {
            if p.zustand.load(Ordering::Acquire) != BEREIT {
                continue;
            }
            if let Ok(sicht) = p.lesbar.slice(..).get_mapped_range() {
                let marken: Vec<u64> = bytemuck::pod_collect_to_vec(&sicht);
                let gueltig = &marken[..p.namen.len() * 2];
                let von = gueltig.iter().min().copied().unwrap_or(0);
                let bis = gueltig.iter().max().copied().unwrap_or(0);
                #[expect(clippy::cast_precision_loss)]
                let takte = (bis - von) as f64;
                self.spanne = takte * self.ns_je_takt / 1e6;
                self.geholt.push(p.bild);
                let zeiten = |namen: &[&'static str], marken: &[u64]| -> Vec<_> {
                    (namen.iter().zip(marken.as_chunks::<2>().0))
                        .map(|(n, m)| {
                            #[expect(clippy::cast_precision_loss)]
                            let takte = m[1].saturating_sub(m[0]) as f64;
                            (*n, takte * self.ns_je_takt / 1e6)
                        })
                        .collect()
                };
                bilder.push(zeiten(&p.namen, &marken));
                if !p.feine_namen.is_empty() {
                    let ab = ABSCHNITTE as usize * 2;
                    self.feine.push(zeiten(&p.feine_namen, &marken[ab..]));
                }
            }
            p.lesbar.unmap();
            p.zustand.store(FREI, Ordering::Release);
        }
        if !bilder.is_empty() {
            crate::sperre::angelaufen();
        }
        bilder
    }
}
