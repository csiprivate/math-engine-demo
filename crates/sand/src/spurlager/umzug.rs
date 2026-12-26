//! Der Bereich zieht um, die Spuren bleiben in der Welt.
//!
//! Was hinausfällt, verliert nur seine Stelle in der Tafel und im groben Bild. Feine Seiten
//! hängen an keinem Ort und dürfen auf der Karte liegen bleiben, bis jemand ihren Platz
//! braucht. Das Stück des groben Bilds dagegen überschreibt der neue Streifen. Es kommt
//! darum als Kopie zurück und liegt bei der Seite, bis der Bereich wieder dorthin zieht.
//!
//! Nichts wartet dabei auf die Karte: Solange eine Kopie unterwegs ist, sagt
//! [`Spurlager::bereit`] nein, und der ganze Bereich vertagt seinen Umzug.

use super::{
    GROB, GROB_PUNKTE, GROB_RUECKSTAND, GROB_ZAHL, GROB_ZEILE, JE_GROB, Seite, Spurlager,
    bereichsecke, erste_seite, fensterseiten, gefuellt, gelesen, puffer,
};
use crate::weltseite::{Weltseite, vergroebern};
use grafik::{Geraet, wgpu};
use kern::nebenbei::Reihe;
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use szene::bereich::Bereich;

/// Stücke des groben Bilds auf dem Weg von der Karte.
pub(super) struct Auszug {
    seiten: Vec<Weltseite>,
    inhalt: wgpu::Buffer,
    fehlt: Arc<AtomicBool>,
}

type Stuecke = Vec<(Weltseite, Box<[u16]>)>;

/// Grobe Stücke von Seiten, die aus dem Spielstand kommen und noch keines haben.
pub(super) struct Vorlauf {
    /// Erste Seite des Bereichs, für den gerechnet wird.
    ecke: Weltseite,
    stuecke: Reihe<Stuecke>,
}

/// So viele Seiten mittelt ein Block, das dauert höchstens wenige ms.
const BLOCK: usize = 8;

const UMFANG: wgpu::Extent3d = wgpu::Extent3d {
    width: GROB_PUNKTE,
    height: GROB_PUNKTE,
    depth_or_array_layers: 1,
};

fn im_puffer(buffer: &wgpu::Buffer, nr: usize) -> wgpu::TexelCopyBufferInfo<'_> {
    #[expect(clippy::cast_possible_truncation)]
    wgpu::TexelCopyBufferInfo {
        buffer,
        layout: wgpu::TexelCopyBufferLayout {
            offset: (nr * JE_GROB) as u64,
            bytes_per_row: Some(GROB_ZEILE as u32),
            rows_per_image: None,
        },
    }
}

/// Ohne lesbare Kopie ist nur das grobe Stück verloren, das meldet der Umzug des Nahfelds.
fn aus_kopie(kopien: &[Option<Arc<super::Kopie>>; 2]) -> Box<[u16]> {
    let punkte = |k: &Option<Arc<super::Kopie>>| k.as_ref()?.punkte().ok().map(|p| p.0);
    match (punkte(&kopien[0]), punkte(&kopien[1])) {
        (Some(form), dicke) => vergroebern(&form, dicke.as_deref()),
        (None, _) => vec![0; GROB_ZAHL].into(),
    }
}

impl Spurlager {
    fn stelle_im_groben(&self, stelle: u32) -> wgpu::TexelCopyTextureInfo<'_> {
        let je_zeile = GROB / GROB_PUNKTE;
        wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d {
                x: stelle % je_zeile * GROB_PUNKTE,
                y: stelle / je_zeile * GROB_PUNKTE,
                z: 0,
            },
            ..self.grob.textur.as_image_copy()
        }
    }

    /// Einmal je Schritt: beginnt, was der angekündigte Umzug des Bereichs nach `nach` braucht.
    pub fn vorlaufen(&mut self, nach: &Bereich) {
        let ecke = bereichsecke(nach);
        if self.vorlauf.as_ref().is_none_or(|v| v.ecke != ecke) {
            let alle: Vec<_> = (self.ohne_stueck(ecke))
                .filter_map(|(nr, s)| Some((nr, s.kopie.clone()?)))
                .collect();
            let zahl = alle.len();
            let stueck = |(nr, k): &(Weltseite, _)| (*nr, aus_kopie(k));
            let rechnen = move |b: Range<usize>| alle[b].iter().map(stueck).collect();
            self.vorlauf = Some(Vorlauf {
                ecke,
                stuecke: Reihe::starten(zahl, BLOCK, 1, rechnen),
            });
        }
    }

    /// Seiten, die nach dem Umzug auf der Karte liegen, dort jetzt fehlen und kein grobes
    /// Stück haben.
    fn ohne_stueck(&self, neu: Weltseite) -> impl Iterator<Item = (Weltseite, &Seite)> {
        let alt = self.ecke;
        // Was noch unterwegs ist, bekommt seines beim Umzug.
        let kommt = |nr| (self.auszug.iter()).any(|a| a.seiten.binary_search(&nr).is_ok());
        (self.seiten.iter())
            .map(|(nr, s)| (*nr, s))
            .filter(move |(nr, s)| {
                nr.im_bereich(neu) && !nr.im_bereich(alt) && s.grobbild.is_none() && !kommt(*nr)
            })
    }

    /// Ob der angekündigte Umzug des Bereichs jetzt geht. Nein, solange Kopien unterwegs sind.
    /// Die Antwort hängt an der Uhr, der Aufrufer zeichnet sie auf.
    pub fn bereit(&self) -> bool {
        let da = |fehlt: Option<&Arc<AtomicBool>>| fehlt.is_none_or(|f| !f.load(Ordering::Acquire));
        let gerechnet = |v: &Vorlauf| v.stuecke.fertig();
        self.vorlauf.as_ref().is_some_and(gerechnet)
            && da(self.bestellung.as_ref().map(|b| &b.fehlt))
            && da(self.auszug.as_ref().map(|a| &a.fehlt))
    }

    /// Bevor das Nahfeld an der Ecke `alt` verschwindet, weil der Bereich weit springt. Danach
    /// legt es seine Form ab wie vor einem Umzug.
    pub fn vor_dem_einziehen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nr: u32,
        alt: [i32; 2],
    ) {
        self.uebernehmen();
        self.bereitstellen(g, befehle, nr, [alt, alt]);
    }

    /// Vor dem Umzug des Bereichs, im selben Befehlspuffer. `eingezogen` ist die Ecke des
    /// Nahfelds, wenn es eben verschwand.
    pub fn vor_umzug(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nach: &Bereich,
        eingezogen: Option<[i32; 2]>,
    ) {
        if eingezogen.is_none() {
            self.uebernehmen();
        }
        self.auszug_uebernehmen();
        let (alt, neu) = (self.ecke, bereichsecke(nach));
        let faellt = |nr: &Weltseite| !nr.im_bereich(neu);
        let mut seiten: Vec<_> = self.im_bereich().map(|(nr, _)| nr).filter(faellt).collect();
        // Welche Seiten das Nahfeld eben neu anlegte, weiss erst die Karte.
        let fenster = eingezogen.into_iter().map(erste_seite);
        let fenster = fenster.flat_map(fensterseiten);
        seiten.extend(fenster.filter(|nr| nr.im_bereich(alt) && faellt(nr)));
        seiten.sort_unstable();
        seiten.dedup();
        if seiten.is_empty() {
            return;
        }
        let inhalt = puffer(g, seiten.len() * JE_GROB, true);
        for (k, nr) in seiten.iter().enumerate() {
            befehle.copy_texture_to_buffer(
                self.stelle_im_groben(nr.stelle()),
                im_puffer(&inhalt, k),
                UMFANG,
            );
        }
        let fehlt = Arc::new(AtomicBool::new(true));
        let melder = fehlt.clone();
        befehle.map_buffer_on_submit(&inhalt, wgpu::MapMode::Read, .., move |_| {
            melder.store(false, Ordering::Release);
        });
        self.auszug = Some(Auszug {
            seiten,
            inhalt,
            fehlt,
        });
    }

    /// Der Auszug des vorigen Umzugs muss da sein.
    fn auszug_uebernehmen(&mut self) {
        let Some(a) = self.auszug.take() else { return };
        let punkte = gelesen::<u16>(&a.inhalt);
        for (nr, stueck) in a.seiten.iter().zip(punkte.chunks(JE_GROB / 2)) {
            if let Some(s) = self.seiten.get_mut(nr) {
                let zeilen = stueck.chunks(GROB_ZEILE / 2);
                let zeilen = zeilen.flat_map(|z| &z[..GROB_PUNKTE as usize]);
                s.grobbild = Some(zeilen.copied().collect());
            }
        }
    }

    /// Nach dem Umzug des Bereichs, im selben Befehlspuffer. Danach gilt die Tafel für `nach`.
    /// Liefert die Stellen neuer Seiten mit Sand auf Steinen.
    pub fn nach_umzug(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        nach: &Bereich,
    ) -> Vec<u32> {
        let (alt, neu) = (self.ecke, bereichsecke(nach));
        let vorlauf = self.vorlauf.take().filter(|v| v.ecke == neu);
        let vorlauf = vorlauf.filter(|v| v.stuecke.fertig());
        let gerechnet = vorlauf.into_iter().flat_map(|v| v.stuecke.nehmen());
        for (nr, stueck) in gerechnet.flatten() {
            if let Some(s) = self.seiten.get_mut(&nr) {
                s.grobbild.get_or_insert(stueck);
            }
        }
        // Beim Abspielen einer Aufzeichnung kann der Vorlauf noch rechnen, dann geschieht es hier.
        let fehlen: Vec<_> = (self.ohne_stueck(neu))
            .map(|(nr, s)| (nr, s.kopie.as_ref().map(aus_kopie)))
            .collect();
        for (nr, stueck) in fehlen {
            if let Some(s) = self.seiten.get_mut(&nr) {
                s.grobbild = stueck;
            }
        }

        // Was hinausfiel, hinterlässt eine Null, was kommt, bringt sein Stück mit.
        let leeren = (self.auszug.iter()).flat_map(|a| a.seiten.iter().map(|nr| nr.stelle()));
        let mut stellen: Vec<(u32, Option<Box<[u16]>>)> = leeren.map(|k| (k, None)).collect();
        stellen.sort_unstable_by_key(|s| s.0);
        let mut auf_stein = Vec::new();
        let kommt = |nr: &Weltseite| nr.im_bereich(neu) && !nr.im_bereich(alt);
        for (nr, s) in self.seiten.iter_mut().filter(|(nr, _)| kommt(nr)) {
            let stelle = nr.stelle();
            let stueck = s.grobbild.take();
            match stellen.binary_search_by_key(&stelle, |s| s.0) {
                Ok(k) => stellen[k].1 = stueck,
                Err(k) => stellen.insert(k, (stelle, stueck)),
            }
            // Nach langem Regen hielte sie sonst alle anderen auf.
            s.grob = s.grob.max(self.regen - GROB_RUECKSTAND);
            if s.auf_stein() {
                auf_stein.push(stelle);
            }
        }
        // Es hat inzwischen vielleicht geregnet, auch wenn hier noch nichts fällig war.
        self.faellig = 0.0;
        self.ecke = neu;
        if !stellen.is_empty() {
            let mut roh = vec![0_u16; stellen.len() * JE_GROB / 2];
            for ((_, stueck), ziel) in stellen.iter().zip(roh.chunks_mut(JE_GROB / 2)) {
                let zeilen = stueck.iter().flat_map(|s| s.chunks(GROB_PUNKTE as usize));
                for (von, nach) in zeilen.zip(ziel.chunks_mut(GROB_ZEILE / 2)) {
                    nach[..von.len()].copy_from_slice(von);
                }
            }
            let quelle = gefuellt(g, bytemuck::cast_slice(&roh));
            for (k, (stelle, _)) in stellen.iter().enumerate() {
                befehle.copy_buffer_to_texture(
                    im_puffer(&quelle, k),
                    self.stelle_im_groben(*stelle),
                    UMFANG,
                );
            }
        }
        let tafel = gefuellt(g, bytemuck::cast_slice(&self.worte()));
        befehle.copy_buffer_to_buffer(&tafel, 0, &self.tafel, 0, tafel.size());
        self.melden();
        auf_stein
    }

    /// Bevor ohne Vorgänger ein Nahfeld an der Ecke `neu` entsteht, etwa nach einem Sprung.
    /// Falsch, solange Kopien unterwegs sind.
    pub fn neu_beginnen(
        &mut self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        neu: [i32; 2],
    ) -> bool {
        if !self.abholen(g) {
            return false;
        }
        let erste = erste_seite(neu);
        self.platz_machen(erste, erste);
        self.fenster_laden(g, befehle, neu);
        true
    }
}
