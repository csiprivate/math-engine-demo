//! Hält die feinen Spurseiten, die nicht auf der Karte gebraucht werden. Ein Nebenfaden
//! packt sie und legt sie in eine Auslagerungsdatei, im Arbeitsspeicher bleibt je Seite nur
//! ihr Ort. Rechtzeitig bevor der Spieler zurück ist, holt er sie wieder.
//!
//! Der Inhalt einer [`Kopie`] ändert sich nie, nur sein Ort. Darum gibt es beim Umkehren
//! nichts abzugleichen: Wer eine Seite braucht, während sie noch gepackt wird, nimmt die
//! Punkte, die bis zum Schluss daneben liegen.
//!
//! Die Datei gehört dem laufenden Programm und verschwindet mit ihm, auch nach einem Absturz.
//! Lässt sie sich nicht anlegen oder ist die Platte voll, bleiben die Seiten gepackt im
//! Arbeitsspeicher.

use crate::spurpack;
use grafik::wgpu;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io,
    path::Path,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    thread::JoinHandle,
};

/// Die Datei vergibt Platz in Vielfachen davon, damit frei gewordener wieder passt.
const STUFE: u32 = 1 << 10;
/// Bytes einer offenen Seite.
const JE_SEITE: u64 = 32 << 10;

/// Ein Absturz des Nebenfadens soll keine Spuren kosten. Unter den Schlössern steht nach
/// jeder Anweisung ein gültiger Stand.
fn schloss<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ort in der Auslagerungsdatei.
#[derive(Clone, Copy)]
struct Ort {
    ab: u64,
    laenge: u32,
}

impl Ort {
    fn platz(self) -> u32 {
        self.laenge.next_multiple_of(STUFE)
    }
}

/// Die gepackte Form. Einmal entstanden, gilt sie, solange es die Kopie gibt.
#[derive(Clone)]
enum Fest {
    Speicher(Arc<[u8]>),
    Platte(Ort),
}

/// Die Punkte einer Seite, wie sie sind.
#[derive(Clone)]
enum Offen {
    /// Noch dort, wohin die Karte sie schrieb, ab diesem Byte. Umfüllen soll sie der
    /// Nebenfaden.
    Puffer(wgpu::Buffer, u64),
    Punkte(Arc<[u16]>),
}

impl Offen {
    /// Nur unter dem Schloss der Kopie, denn ein Puffer gibt dieselbe Stelle nicht zweimal
    /// zugleich her.
    fn punkte(&self) -> io::Result<Arc<[u16]>> {
        match self {
            Self::Punkte(p) => Ok(p.clone()),
            Self::Puffer(p, ab) => {
                let sicht = p.slice(*ab..*ab + JE_SEITE).get_mapped_range();
                let sicht = sicht.map_err(|e| io::Error::other(e.to_string()))?;
                Ok(bytemuck::cast_slice(&sicht).into())
            }
        }
    }
}

/// Mindestens eins von beiden ist da.
struct Inhalt {
    punkte: Option<Offen>,
    fest: Option<Fest>,
    /// Die Punkte sollen offen liegen, weil die Karte sie bald braucht.
    bald: bool,
}

impl Inhalt {
    fn bytes(&self) -> u64 {
        let punkte = self.punkte.as_ref().map_or(0, |_| JE_SEITE);
        let fest = match &self.fest {
            Some(Fest::Speicher(b)) => b.len() as u64,
            _ => 0,
        };
        punkte + fest
    }
}

/// Eine Hälfte einer Seite, wie sie von der Karte kam.
pub struct Kopie {
    inhalt: Mutex<Inhalt>,
    ablage: Arc<Innen>,
}

impl Kopie {
    fn neu(ablage: &Arc<Innen>, inhalt: Inhalt) -> Arc<Self> {
        ablage.im_speicher.fetch_add(inhalt.bytes(), Relaxed);
        Arc::new(Self {
            inhalt: Mutex::new(inhalt),
            ablage: ablage.clone(),
        })
    }

    /// Alle Punkte der Seite und ob sie dafür erst zu entpacken waren.
    ///
    /// # Errors
    /// Wenn die Auslagerungsdatei nicht lesbar ist.
    pub fn punkte(&self) -> io::Result<(Arc<[u16]>, bool)> {
        let fest = {
            let i = schloss(&self.inhalt);
            match (&i.punkte, &i.fest) {
                (Some(p), _) => return Ok((p.punkte()?, false)),
                (None, Some(f)) => f.clone(),
                (None, None) => return Err(io::ErrorKind::NotFound.into()),
            }
        };
        Ok((self.ablage.entpacken(&fest)?, true))
    }

    fn aendern(&self, tun: impl FnOnce(&mut Inhalt)) {
        let mut i = schloss(&self.inhalt);
        let vorher = i.bytes();
        tun(&mut i);
        let nachher = i.bytes();
        let z = &self.ablage.im_speicher;
        if nachher > vorher {
            z.fetch_add(nachher - vorher, Relaxed);
        } else {
            z.fetch_sub(vorher - nachher, Relaxed);
        }
    }

    /// Im Nebenfaden: packt, legt ab und gibt die Punkte frei, falls sie dann noch niemand will.
    fn weglegen(&self) {
        let (punkte, fest) = {
            let i = schloss(&self.inhalt);
            if i.bald {
                return;
            }
            // Liegt die gepackte Form schon in der Datei, ist nichts umzufüllen.
            let punkte = i.punkte.as_ref().filter(|_| i.fest.is_none());
            (punkte.and_then(|p| p.punkte().ok()), i.fest.clone())
        };
        let bytes = match (fest, punkte) {
            (Some(Fest::Speicher(b)), _) => Some(b),
            (None, Some(p)) => Some(spurpack::bitgleich_packen(&p).into()),
            _ => None,
        };
        if let Some(b) = bytes {
            let fest = match self.ablage.schreiben(&b) {
                Some(ort) => Fest::Platte(ort),
                None => Fest::Speicher(b),
            };
            self.aendern(|i| i.fest = Some(fest));
        }
        self.aendern(|i| {
            if !i.bald && i.fest.is_some() {
                i.punkte = None;
            }
        });
    }

    /// Im Nebenfaden: legt die Punkte wieder offen.
    fn holen(&self) {
        // Misslingt es, versucht es der Umzug selbst noch einmal und meldet das.
        if let Ok((punkte, true)) = self.punkte() {
            self.aendern(|i| {
                if i.bald {
                    i.punkte = Some(Offen::Punkte(punkte));
                }
            });
        }
    }
}

impl Drop for Kopie {
    fn drop(&mut self) {
        let i = schloss(&self.inhalt);
        self.ablage.im_speicher.fetch_sub(i.bytes(), Relaxed);
        if let Some(Fest::Platte(ort)) = i.fest {
            self.ablage.freigeben(ort);
        }
    }
}

#[derive(Default)]
struct Auftraege {
    /// Geht vor, darauf wartet bald ein Umzug.
    holen: VecDeque<Weak<Kopie>>,
    weg: VecDeque<Weak<Kopie>>,
    /// Der Nebenfaden arbeitet gerade an einem davon.
    laeuft: bool,
    ende: bool,
}

#[derive(Default)]
struct Platz {
    frei: BTreeMap<u32, Vec<u64>>,
    ende: u64,
}

struct Innen {
    auftraege: Mutex<Auftraege>,
    ruf: Condvar,
    /// `None`, wenn sich keine anlegen liess.
    datei: OnceLock<Option<File>>,
    platz: Mutex<Platz>,
    im_speicher: AtomicU64,
}

impl Innen {
    fn schreiben(&self, bytes: &[u8]) -> Option<Ort> {
        let datei = self
            .datei
            .get_or_init(|| datei_anlegen(&std::env::temp_dir()).ok())
            .as_ref()?;
        let mut ort = Ort {
            ab: 0,
            laenge: u32::try_from(bytes.len()).ok()?,
        };
        {
            let mut p = schloss(&self.platz);
            let frei = p.frei.get_mut(&ort.platz()).and_then(Vec::pop);
            ort.ab = frei.unwrap_or_else(|| {
                let ab = p.ende;
                p.ende += u64::from(ort.platz());
                ab
            });
        }
        if schreiben_bei(datei, bytes, ort.ab).is_err() {
            self.freigeben(ort);
            return None;
        }
        Some(ort)
    }

    fn freigeben(&self, ort: Ort) {
        let mut p = schloss(&self.platz);
        p.frei.entry(ort.platz()).or_default().push(ort.ab);
    }

    fn entpacken(&self, fest: &Fest) -> io::Result<Arc<[u16]>> {
        let punkte = match fest {
            Fest::Speicher(b) => spurpack::bitgleich_lesen(b),
            Fest::Platte(ort) => {
                let datei = self.datei.get().and_then(Option::as_ref);
                let datei = datei.ok_or(io::ErrorKind::NotFound)?;
                let mut b = vec![0; ort.laenge as usize];
                lesen_bei(datei, &mut b, ort.ab)?;
                spurpack::bitgleich_lesen(&b)
            }
        };
        Ok(punkte.into())
    }

    #[expect(clippy::disallowed_methods, reason = "Warteposten: Dateien der Spuren")]
    fn arbeiten(&self) {
        let mut a = schloss(&self.auftraege);
        loop {
            a.laeuft = false;
            if a.ende {
                return;
            }
            let (kopie, holen) = if let Some(k) = a.holen.pop_front() {
                (k, true)
            } else if let Some(k) = a.weg.pop_front() {
                (k, false)
            } else {
                a = self.ruf.wait(a).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            a.laeuft = true;
            drop(a);
            // Inzwischen überschriebene Seiten gibt es nicht mehr.
            if let Some(k) = kopie.upgrade() {
                if holen { k.holen() } else { k.weglegen() }
            }
            a = schloss(&self.auftraege);
        }
    }
}

/// Der Nebenfaden mit seiner Datei.
pub struct Ablage {
    innen: Arc<Innen>,
    faden: Option<JoinHandle<()>>,
}

impl Ablage {
    #[expect(clippy::disallowed_methods, reason = "Warteposten: Dateien der Spuren")]
    pub fn neu() -> Self {
        let innen = Arc::new(Innen {
            auftraege: Mutex::default(),
            ruf: Condvar::new(),
            datei: OnceLock::new(),
            platz: Mutex::default(),
            im_speicher: AtomicU64::new(0),
        });
        let dort = innen.clone();
        // Ohne Faden bleiben die Seiten offen liegen, das kostet nur Speicher.
        let faden = std::thread::Builder::new()
            .name("Spurseiten".into())
            .spawn(move || dort.arbeiten())
            .ok();
        Self { innen, faden }
    }

    /// Die `nr`-te Seite in einem Puffer, den die Karte gefüllt hat und der offen steht. Sie
    /// bleibt dort liegen, bis [`Self::weglegen`] kommt.
    pub fn aus_puffer(&self, puffer: &wgpu::Buffer, nr: usize) -> Arc<Kopie> {
        self.offen(Offen::Puffer(puffer.clone(), nr as u64 * JE_SEITE))
    }

    fn offen(&self, punkte: Offen) -> Arc<Kopie> {
        let inhalt = Inhalt {
            punkte: Some(punkte),
            fest: None,
            bald: false,
        };
        Kopie::neu(&self.innen, inhalt)
    }

    /// Eine Seite aus dem Spielstand, gleich gepackt, denn davon kommen Tausende auf einmal.
    pub fn gepackt(&self, punkte: &[u16]) -> Arc<Kopie> {
        let inhalt = Inhalt {
            punkte: None,
            fest: Some(Fest::Speicher(spurpack::bitgleich_packen(punkte).into())),
            bald: false,
        };
        Kopie::neu(&self.innen, inhalt)
    }

    /// Die Karte braucht diese Seiten vorerst nicht.
    pub fn weglegen<'a>(&self, alle: impl IntoIterator<Item = &'a Arc<Kopie>>) {
        let neu = alle.into_iter().map(|k| {
            schloss(&k.inhalt).bald = false;
            Arc::downgrade(k)
        });
        self.beauftragen(neu.collect(), false);
    }

    /// Die Karte braucht diese Seiten bald.
    pub fn holen<'a>(&self, alle: impl IntoIterator<Item = &'a Arc<Kopie>>) {
        let neu = alle.into_iter().filter_map(|k| {
            let mut i = schloss(&k.inhalt);
            i.bald = true;
            i.punkte.is_none().then(|| Arc::downgrade(k))
        });
        self.beauftragen(neu.collect(), true);
    }

    fn beauftragen(&self, neu: Vec<Weak<Kopie>>, holen: bool) {
        if neu.is_empty() {
            return;
        }
        let mut a = schloss(&self.innen.auftraege);
        if holen {
            a.holen.extend(neu);
        } else {
            a.weg.extend(neu);
        }
        drop(a);
        self.innen.ruf.notify_one();
    }

    /// Bytes aller Kopien im Arbeitsspeicher.
    pub fn im_speicher(&self) -> u64 {
        self.innen.im_speicher.load(Relaxed)
    }

}

impl Drop for Ablage {
    #[expect(clippy::disallowed_methods, reason = "Warteposten: Dateien der Spuren")]
    fn drop(&mut self) {
        schloss(&self.innen.auftraege).ende = true;
        self.innen.ruf.notify_all();
        if let Some(f) = self.faden.take() {
            let _ = f.join();
        }
    }
}

#[cfg(windows)]
#[expect(clippy::disallowed_methods, reason = "Warteposten: Dateien der Spuren")]
fn datei_anlegen(ordner: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    /// Bleibt möglichst im Dateipuffer des Systems.
    const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .attributes(FILE_ATTRIBUTE_TEMPORARY)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(ordner.join(dateiname()))
}

/// Ohne Namen lebt die Datei, bis das Programm sie schliesst.
#[cfg(not(windows))]
fn datei_anlegen(ordner: &Path) -> io::Result<File> {
    let pfad = ordner.join(dateiname());
    let datei = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&pfad)?;
    std::fs::remove_file(&pfad)?;
    Ok(datei)
}

fn dateiname() -> String {
    static NUMMER: AtomicU64 = AtomicU64::new(0);
    let zeit = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let zeit = zeit.map_or(0, |z| z.as_nanos());
    let nr = NUMMER.fetch_add(1, Relaxed);
    format!("engine-v3-spuren-{}-{nr}-{zeit:x}.tmp", std::process::id())
}

#[cfg(windows)]
fn schreiben_bei(d: &File, mut bytes: &[u8], mut ab: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let n = d.seek_write(bytes, ab)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[n..];
        ab += n as u64;
    }
    Ok(())
}

#[cfg(windows)]
fn lesen_bei(d: &File, mut bytes: &mut [u8], mut ab: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let n = d.seek_read(bytes, ab)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        bytes = &mut bytes[n..];
        ab += n as u64;
    }
    Ok(())
}

#[cfg(not(windows))]
fn schreiben_bei(d: &File, bytes: &[u8], ab: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(d, bytes, ab)
}

#[cfg(not(windows))]
fn lesen_bei(d: &File, bytes: &mut [u8], ab: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(d, bytes, ab)
}
