//! Bodenkacheln, die der Bereich hinter sich liess.
//!
//! - **Hinein** kommt nur, was jemand bearbeitet hat. Alles andere entsteht aus der Saat.
//! - **Ein Besitzer:** Jede Weltkachel gehört der Karte oder dem Lager. Unterwegs gehört sie
//!   der Kopie, so lange beginnt kein Schnitt und kein weiterer Umzug.
//! - **Auf das Bit:** Zurück kommt genau, was hinausging. Darum bleiben die Kacheln gepackt im
//!   Arbeitsspeicher, eine Datei könnte unlesbar werden.
//! - **Zeit:** Jede Kachel trägt den Schritt, bis zu dem sie gerechnet ist. Bei der Rückkehr
//!   gilt sie heute unverändert. Wer nachrechnet, was seither geschah, tut es in [`entpacken`].
//!
//! Eine Kachel misst 1,024 m und hat 32 x 32 Zellen des groben Felds.

use crate::{
    grob::{EIGEN_N, Grob},
    umzug::zellen,
};
use grafik::{Geraet, wgpu};
use kern::{
    aufgaben::{Arena, im_spiel},
    kachel::{Kachelinhalt, ZELLEN},
    kennung::{BezugId, Kachelname},
    kodierung::{Entpacker, Gelesen, Lesefehler, Packer},
    nebenbei::Reihe,
};
use spielstand::{Kachelstuecke, Stueck};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ops::Range,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use szene::{
    bereich::{Bereich, Streifen, Umzug},
    felder::BODEN_N,
};

/// Korn, Nässe, Umgegrabenes und Zone.
const FELDER: usize = 4;
/// Dahinter zwei Worte: hinaus die Marke in `eigen`, hinein der Platz und die Marke. Wie
/// `LAGERKACHEL` in grob.wgsl.
const WORTE: usize = FELDER * ZELLEN + 2;
const BYTES: u64 = WORTE as u64 * 4;
const FASSUNG: u8 = 1;

/// So viele Kacheln packt ein Block, das dauert höchstens wenige ms.
const BLOCK: usize = 16;
/// So viele Blöcke rechnen höchstens nebeneinander.
const NEBENHER: usize = 2;

/// Weltkachel, z vor x.
type Ort = [i32; 2];
type Gepackt = Arc<[u8]>;
/// Wie tief in jeder Zelle einer Kachel je gegraben wurde, in m.
type Grube = Box<[f32]>;

/// Flacheres zählt nicht als Grube, in m.
const FLACH: f32 = 0.05;

/// Halbe Gleitkommazahl ohne Vorzeichen, wie `misch_packen` in zone.wgsl sie schreibt.
fn halbe(w: u32) -> f32 {
    let (hoch, rest) = ((w >> 10 & 31) as i32, (w & 1023) as f32);
    if hoch == 0 {
        rest * (-24.0_f32).exp2()
    } else {
        (1024.0 + rest) * ((hoch - 25) as f32).exp2()
    }
}

/// `worte` wie in [`packen`].
fn grube(worte: &[u32]) -> Option<Grube> {
    let misch = &worte[2 * ZELLEN..3 * ZELLEN];
    let tief: Grube = misch.iter().map(|w| halbe(*w)).collect();
    tief.iter().any(|t| *t > FLACH).then_some(tief)
}

fn orte(streifen: &[Streifen]) -> Vec<Ort> {
    let alle = streifen.iter().flat_map(zellen);
    alle.map(|k| [k.y, k.x]).collect()
}

/// Eine Kachel aus dem Lager.
#[derive(Debug)]
struct Kachel {
    /// Bis und mit diesem Schritt ist sie gerechnet.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "steht im Stand, nachgerechnet wird erst später")
    )]
    gilt_bis: u64,
    /// Für die Karte, noch ohne Platz.
    worte: Vec<u32>,
}

/// Nichts, wenn hier niemand etwas verändert hat.
fn packen(worte: &[u32], gilt_bis: u64) -> Option<Gepackt> {
    let (felder, eigen) = (&worte[..FELDER * ZELLEN], worte[FELDER * ZELLEN]);
    let umgegraben = felder[2 * ZELLEN..3 * ZELLEN].iter().any(|m| *m != 0);
    if eigen == 0 && !umgegraben {
        return None;
    }
    let mut p = Packer::default();
    p.u8(FASSUNG);
    p.zahl(gilt_bis);
    p.u8(u8::from(eigen != 0));
    for feld in felder.as_chunks::<ZELLEN>().0 {
        Kachelinhalt::neu(*feld).schreiben_gegen(None, &mut p);
    }
    Some(p.0.into())
}

fn lesen(bytes: &[u8]) -> Gelesen<Kachel> {
    let mut e = Entpacker::neu(bytes);
    if e.u8()? != FASSUNG {
        return Err(Lesefehler::Ungueltig("Fassung einer Bodenkachel"));
    }
    let gilt_bis = e.zahl()?;
    let eigen = e.u8()?;
    let mut worte = Vec::with_capacity(WORTE);
    for _ in 0..FELDER {
        worte.extend(Kachelinhalt::lesen_gegen(None, &mut e)?.mengen());
    }
    e.fertig()?;
    worte.extend([0, eigen.into()]);
    Ok(Kachel { gilt_bis, worte })
}

type Ausgezogen = (Ort, Gepackt, Option<Grube>);

/// Kacheln auf dem Weg von der Karte.
struct Auszug {
    orte: Arc<[Ort]>,
    inhalt: wgpu::Buffer,
    gilt_bis: u64,
    da: Arc<AtomicBool>,
    /// Beginnt, sobald die Kopie da ist.
    gepackt: OnceLock<Reihe<Vec<Ausgezogen>>>,
}

fn aus_kopie(
    orte: &[Ort],
    inhalt: &wgpu::Buffer,
    gilt_bis: u64,
    teil: Range<usize>,
) -> Vec<Ausgezogen> {
    let kachel = |k: usize| {
        let ab = k as u64 * BYTES;
        let sicht = inhalt.slice(ab..ab + BYTES).get_mapped_range().ok()?;
        let worte = bytemuck::cast_slice(&sicht);
        Some((orte[k], packen(worte, gilt_bis)?, grube(worte)))
    };
    teil.filter_map(kachel).collect()
}

impl Auszug {
    fn fertig(&self) -> bool {
        self.da.load(Ordering::Acquire) && self.packt().fertig()
    }

    fn packt(&self) -> &Reihe<Vec<Ausgezogen>> {
        self.gepackt.get_or_init(|| {
            let (orte, inhalt) = (self.orte.clone(), self.inhalt.clone());
            let (zahl, gilt_bis) = (orte.len(), self.gilt_bis);
            Reihe::starten(zahl, BLOCK, NEBENHER, move |r| {
                aus_kopie(&orte, &inhalt, gilt_bis, r)
            })
        })
    }
}

/// Kacheln, die der angekündigte Umzug zurückholt.
struct Eingang {
    ziel: [glam::IVec2; 2],
    orte: Vec<Ort>,
    worte: Reihe<Vec<u32>>,
}

fn entpacken(alle: &[(Ort, Gepackt)], teil: Range<usize>) -> Vec<u32> {
    let kachel = |(ort, bytes): &(Ort, Gepackt)| {
        let mut worte = lesen(bytes).map(|k| k.worte).unwrap_or_else(|e| {
            // Vom Datenträger kommt nur, was seine Prüfsumme bestand.
            eprintln!("Bodenkachel {ort:?} ist unlesbar und beginnt neu: {e}");
            vec![0; WORTE]
        });
        let [z, x] = ort.map(|o| o.cast_unsigned() % EIGEN_N);
        worte[FELDER * ZELLEN] = z << 16 | x;
        worte
    };
    alle[teil].iter().flat_map(kachel).collect()
}

pub struct Bodenlager {
    /// Auf diesem Blatt liegen alle Kacheln.
    blatt: BezugId,
    kacheln: BTreeMap<Ort, Gepackt>,
    /// Zu denen davon, in denen jemand grub. Pflanzen fragen danach, siehe [`Self::tief`].
    gruben: HashMap<Ort, Grube>,
    auszug: Option<Auszug>,
    eingang: Option<Eingang>,
    /// Seit dem letzten Schnitt gekommen oder gegangen.
    geaendert: BTreeSet<Ort>,
    im_stand: Kachelstuecke,
}

impl Bodenlager {
    pub fn neu(blatt: BezugId) -> Self {
        Self {
            blatt,
            kacheln: BTreeMap::new(),
            gruben: HashMap::new(),
            auszug: None,
            eingang: None,
            geaendert: BTreeSet::new(),
            im_stand: Kachelstuecke::default(),
        }
    }

    /// Einmal je Schritt. `umzug` ist der angekündigte.
    pub fn fuehren(&mut self, umzug: Option<Umzug>) {
        if self.auszug.as_ref().is_some_and(Auszug::fertig) {
            self.uebernehmen();
        }
        let Some(u) = umzug.filter(|_| self.auszug.is_none()) else {
            return;
        };
        let ziel = [u.von, u.nach];
        if self.eingang.as_ref().is_none_or(|e| e.ziel != ziel) {
            let alle = self.betroffen(&u);
            self.eingang = Some(Eingang {
                ziel,
                orte: alle.iter().map(|k| k.0).collect(),
                worte: Reihe::starten(alle.len(), BLOCK, NEBENHER, move |r| entpacken(&alle, r)),
            });
        }
    }

    fn betroffen(&self, umzug: &Umzug) -> Vec<(Ort, Gepackt)> {
        let alle = orte(&umzug.streifen(EIGEN_N)).into_iter();
        alle.filter_map(|o| Some((o, self.kacheln.get(&o)?.clone())))
            .collect()
    }

    fn uebernehmen(&mut self) {
        let Some(a) = self.auszug.take() else { return };
        if !a.fertig() {
            // Nur wer umzieht, ohne vorher `darf_umziehen` zu fragen.
            eprintln!("{} Bodenkacheln gingen unterwegs verloren", a.orte.len());
            return;
        }
        let gepackt = a.gepackt.into_inner().into_iter();
        for (ort, bytes, grube) in gepackt.flat_map(Reihe::nehmen).flatten() {
            self.kacheln.insert(ort, bytes);
            if let Some(grube) = grube {
                self.gruben.insert(ort, grube);
            }
            self.geaendert.insert(ort);
        }
    }

    /// Ob der Bereich jetzt umziehen darf. Die Antwort hängt an der Uhr, der Aufrufer zeichnet
    /// sie auf.
    pub fn bereit(&self) -> bool {
        self.auszug.as_ref().is_none_or(Auszug::fertig)
            && self.eingang.as_ref().is_none_or(|e| e.worte.fertig())
    }

    /// Ob jede Kachel einen Besitzer hat, der sie in den Spielstand gibt.
    pub fn ruht(&self) -> bool {
        self.auszug.is_none()
    }

    /// Vor dem Umzug, sobald im wegfallenden Streifen alles gebucht ist.
    #[expect(clippy::cast_possible_truncation)]
    pub fn vor_umzug(
        &mut self,
        g: &Geraet,
        grob: &Grob,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        self.uebernehmen();
        let streifen = umzug.wegfallend(EIGEN_N);
        let orte = orte(&streifen);
        let puffer = |name, usage| {
            g.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(name),
                size: orte.len() as u64 * BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as B;
        let sammeln = puffer("Bodenkacheln hinaus", B::STORAGE | B::COPY_SRC);
        let inhalt = puffer("Bodenkacheln unterwegs", B::COPY_DST | B::MAP_READ);
        let mut ab = 0;
        let teile = streifen.iter().map(|s| {
            let vorher = ab;
            ab += s.groesse.element_product();
            (vorher, *s)
        });
        grob.auslagern(g, befehle, &sammeln, teile);
        befehle.copy_buffer_to_buffer(&sammeln, 0, &inhalt, 0, inhalt.size());
        let da = Arc::new(AtomicBool::new(false));
        let melder = da.clone();
        befehle.map_buffer_on_submit(&inhalt, wgpu::MapMode::Read, .., move |_| {
            melder.store(true, Ordering::Release);
        });
        debug_assert_eq!(ab, orte.len() as u32);
        self.auszug = Some(Auszug {
            orte: orte.into(),
            inhalt,
            // Umgezogen wird vor diesem Schritt.
            gilt_bis: umzug.ab_schritt.saturating_sub(1),
            da,
            gepackt: OnceLock::new(),
        });
    }

    /// Nach dem Umzug, sobald der neue Streifen aus der Saat dasteht.
    pub fn nach_umzug(
        &mut self,
        g: &Geraet,
        grob: &Grob,
        befehle: &mut wgpu::CommandEncoder,
        umzug: &Umzug,
    ) {
        let ziel = [umzug.von, umzug.nach];
        let vorher = self.eingang.take();
        let vorher = vorher.filter(|e| e.ziel == ziel && e.worte.fertig());
        // Beim Laden und beim Abspielen einer Aufzeichnung kann er fehlen, dann rechnet er hier.
        let (orte, worte) = vorher.map_or_else(
            || {
                let alle = self.betroffen(umzug);
                let worte =
                    im_spiel(Arena::Welt).sammeln(alle.len(), BLOCK, |r| entpacken(&alle, r));
                (alle.into_iter().map(|k| k.0).collect(), worte)
            },
            |e| (e.orte, e.worte.nehmen()),
        );
        if orte.is_empty() {
            return;
        }
        let puffer = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Bodenkacheln hinein"),
            size: orte.len() as u64 * BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        });
        if let Ok(mut sicht) = puffer.slice(..).get_mapped_range_mut() {
            sicht.copy_from_slice(bytemuck::cast_slice(&worte.concat()));
        }
        puffer.unmap();
        grob.einlagern(g, befehle, &puffer, orte.len(), umzug.nach);
        for ort in orte {
            self.kacheln.remove(&ort);
            self.gruben.remove(&ort);
            self.geaendert.insert(ort);
        }
    }

    /// Was sich seit dem letzten Schnitt änderte, für den Spielstand.
    pub fn stuecke(&mut self, kennung: u16) -> Vec<Stueck> {
        let geaendert = std::mem::take(&mut self.geaendert).into_iter();
        let (blatt, kacheln, im_stand) = (self.blatt, &self.kacheln, &mut self.im_stand);
        let name = |[z, x]: Ort| Kachelname { blatt, z, x };
        geaendert
            .filter_map(|ort| im_stand.stueck(kennung, name(ort), kacheln.get(&ort).cloned()))
            .collect()
    }

    /// Ersetzt alles durch den Inhalt eines Spielstands. Nennt die Zahl der unlesbaren.
    pub fn laden(&mut self, stuecke: &[(u32, Vec<u8>)]) -> usize {
        let (im_stand, alle, _) = Kachelstuecke::laden(stuecke);
        let mut neu = Self {
            im_stand,
            ..Self::neu(self.blatt)
        };
        for (n, b) in alle.into_iter().filter(|(n, _)| n.blatt == self.blatt) {
            let Ok(kachel) = lesen(&b) else { continue };
            let ort = [n.z, n.x];
            if let Some(grube) = grube(&kachel.worte) {
                neu.gruben.insert(ort, grube);
            }
            neu.kacheln.insert(ort, b.into());
        }
        *self = neu;
        stuecke.len() - self.kacheln.len()
    }

    /// Ob hinter dem Bereich irgendwo eine Grube liegt.
    pub fn hat_gruben(&self) -> bool {
        !self.gruben.is_empty()
    }

    /// So tief wurde hier je gegraben, in m. 0, wo nichts im Lager liegt.
    #[expect(clippy::cast_sign_loss)]
    pub fn tief(&self, p: glam::Vec2) -> f32 {
        let zelle = Bereich::zelle(p, BODEN_N);
        let n = (BODEN_N / EIGEN_N) as i32;
        let (kachel, innen) = (
            zelle.div_euclid(glam::IVec2::splat(n)),
            zelle.rem_euclid(glam::IVec2::splat(n)),
        );
        self.gruben
            .get(&[kachel.y, kachel.x])
            .map_or(0.0, |g| g[(innen.y * n + innen.x) as usize])
    }

}

const _: () = assert!(BODEN_N / EIGEN_N == 32 && ZELLEN == 32 * 32);
