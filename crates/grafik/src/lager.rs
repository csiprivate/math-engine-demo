//! Puffer, die mitwachsen und deren Stücke einzeln vergeben werden.

use std::collections::BTreeMap;

use bytemuck::Pod;
use kern::waechter::{Angabe, Folge, Stelle};

use crate::Geraet;

/// Vergebene Bereiche eines Puffers. Zurückgegebene werden wieder benutzt.
#[derive(Default)]
pub struct Bereiche {
    /// Anfang und Länge der Lücken, nie zwei nebeneinander.
    luecken: BTreeMap<u32, u32>,
    ende: u32,
}

impl Bereiche {
    /// Alles vor `ende` ist schon vergeben.
    #[must_use]
    pub fn ab(ende: u32) -> Self {
        Self {
            ende,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn ende(&self) -> u32 {
        self.ende
    }

    pub fn nehmen(&mut self, n: u32) -> u32 {
        // Die knappste Lücke, damit grosse für grosse Stücke bleiben.
        let passend = self.luecken.iter().filter(|(_, l)| **l >= n);
        if let Some((ab, laenge)) = passend.min_by_key(|(_, l)| **l).map(|(a, l)| (*a, *l)) {
            self.luecken.remove(&ab);
            if laenge > n {
                self.luecken.insert(ab + n, laenge - n);
            }
            return ab;
        }
        let ab = self.ende;
        self.ende += n;
        ab
    }

    /// Wie [`Self::nehmen`], aber nie über `grenze` hinaus.
    pub fn nehmen_bis(&mut self, n: u32, grenze: u32) -> Option<u32> {
        let passt = u64::from(self.ende) + u64::from(n) <= u64::from(grenze);
        (passt || self.luecken.values().any(|l| *l >= n)).then(|| self.nehmen(n))
    }

    pub fn geben(&mut self, mut ab: u32, mut n: u32) {
        if let Some((davor, l)) = self.luecken.range(..ab).next_back().map(|(a, l)| (*a, *l))
            && davor + l == ab
        {
            self.luecken.remove(&davor);
            (ab, n) = (davor, n + l);
        }
        if let Some(danach) = self.luecken.remove(&(ab + n)) {
            n += danach;
        }
        if ab + n == self.ende {
            self.ende = ab;
        } else {
            self.luecken.insert(ab, n);
        }
    }
}

/// Puffer auf der Karte, aus dem Stücke genommen und zurückgegeben werden. Reicht der Platz
/// nicht, zieht der Inhalt in einen grösseren um. Danach ist neu zu binden.
pub struct Wachsend {
    puffer: wgpu::Buffer,
    name: &'static str,
    /// Bytes je Eintrag.
    je: u64,
    bereiche: Bereiche,
    stelle: Stelle,
    /// Die Karte liest daraus auch Indizes.
    indizes: bool,
}

impl Wachsend {
    /// `namen` sind der Name des Puffers und der seiner Stelle beim Wächter. `folge` sagt, was
    /// geschieht, wenn die Karte nichts mehr fasst.
    #[must_use]
    #[track_caller]
    pub fn neu<T: Pod>(
        g: &Geraet,
        namen: [&'static str; 2],
        einheit: &'static str,
        folge: Folge,
        start: &[T],
    ) -> Self {
        let neu = Self::leer(
            g,
            namen,
            einheit,
            folge,
            (size_of::<T>(), start.len()),
            false,
        );
        neu.schreiben(g, 0, start);
        neu
    }

    /// Wie [`Self::neu`] ohne Inhalt, für Indizes zu 32 Bit.
    #[must_use]
    #[track_caller]
    pub fn neu_fuer_indizes(g: &Geraet, namen: [&'static str; 2], folge: Folge) -> Self {
        Self::leer(g, namen, "Indizes", folge, (size_of::<u32>(), 0), true)
    }

    #[track_caller]
    fn leer(
        g: &Geraet,
        namen: [&'static str; 2],
        einheit: &'static str,
        folge: Folge,
        (je, zahl): (usize, usize),
        indizes: bool,
    ) -> Self {
        let je = je as u64;
        // Etwas Luft, damit nicht schon der erste Bruch alles umkopiert.
        let platz = (zahl as u64 * 9 / 8).max(1);
        let [name, stelle] = namen;
        let puffer = anlegen(g, name, platz * je, indizes);
        let angabe = Angabe {
            name: stelle,
            einheit,
            folge,
            fest_weil: None,
        };
        let stelle = g.waechter.stelle(angabe, platz, platz * je);
        stelle.belegt(zahl as u64);
        Self {
            puffer,
            name,
            je,
            bereiche: Bereiche::ab(zahl as u32),
            stelle,
            indizes,
        }
    }

    #[must_use]
    pub fn puffer(&self) -> &wgpu::Buffer {
        &self.puffer
    }

    /// Alle vergebenen Stücke liegen davor.
    #[must_use]
    pub fn ende(&self) -> u32 {
        self.bereiche.ende()
    }

    /// Vergibt `n` Einträge. Vor dem Schreiben gehört [`Self::wachsen`] dazu.
    pub fn nehmen(&mut self, n: u32) -> u32 {
        self.bereiche.nehmen(n)
    }

    /// Gibt Einträge zurück. Danach darf nichts mehr auf sie zeigen.
    pub fn geben(&mut self, ab: u32, n: u32) {
        self.bereiche.geben(ab, n);
    }

    /// Nimmt Platz und schreibt hinein. `None`: Die Karte fasst es nicht, oder es läge jenseits
    /// von `hoechstens` Einträgen.
    #[track_caller]
    pub fn ablegen<T: Pod>(&mut self, g: &Geraet, werte: &[T], hoechstens: u64) -> Option<u32> {
        if !self.passt(g, werte.len(), hoechstens) {
            return None;
        }
        let ab = self.nehmen(werte.len() as u32);
        self.wachsen(g);
        self.schreiben(g, ab, werte);
        Some(ab)
    }

    /// Ersetzt den ganzen Inhalt. `false`: Die Karte fasst ihn nicht, dann bleibt der alte.
    #[track_caller]
    pub fn ersetzen<T: Pod>(&mut self, g: &Geraet, werte: &[T]) -> bool {
        let passt = werte.len() as u64 <= grenze(g) / self.je;
        self.stelle.entgangen(u64::from(!passt));
        if passt {
            self.bereiche = Bereiche::ab(werte.len() as u32);
            self.wachsen(g);
            self.schreiben(g, 0, werte);
        }
        passt
    }

    /// Schafft Platz bis [`Bereiche::ende`].
    ///
    /// Die Kopie geht vor dem nächsten Paket ab. Was danach in den Puffer geschrieben
    /// wird, kommt sicher später an. Das gilt nur, weil die Karte hier nie schreibt.
    #[track_caller]
    pub fn wachsen(&mut self, g: &Geraet) {
        let bedarf = u64::from(self.bereiche.ende);
        self.stelle.belegt(bedarf);
        if bedarf * self.je <= self.puffer.size() {
            return;
        }
        let platz = (bedarf * 5 / 4).min(grenze(g) / self.je);
        let neu = anlegen(g, self.name, platz * self.je, self.indizes);
        g.umziehen(&self.puffer, &neu);
        self.puffer = neu;
        self.stelle.gewachsen(platz, platz * self.je);
    }

    /// Passen `n` weitere Einträge auch dann, wenn keine Lücke taugt?
    #[must_use]
    pub fn passt(&self, g: &Geraet, n: usize, hoechstens: u64) -> bool {
        let ende = u64::from(self.bereiche.ende) + n as u64;
        let passt = ende <= hoechstens.min(grenze(g) / self.je);
        self.stelle.entgangen(u64::from(!passt));
        passt
    }

    pub fn schreiben<T: Pod>(&self, g: &Geraet, ab: u32, werte: &[T]) {
        if !werte.is_empty() {
            g.schreiben_ab(&self.puffer, u64::from(ab) * self.je, werte);
        }
    }
}

#[track_caller]
fn anlegen(g: &Geraet, name: &str, bytes: u64, indizes: bool) -> wgpu::Buffer {
    if indizes {
        g.indexspeicher(name, bytes)
    } else {
        g.speicher(name, bytes)
    }
}

fn grenze(g: &Geraet) -> u64 {
    let l = g.device.limits();
    l.max_storage_buffer_binding_size.min(l.max_buffer_size)
}
