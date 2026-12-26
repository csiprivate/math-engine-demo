//! Beschreibt, wo ein Feld auf der Grafikkarte liegt und was davon zählt.

use bytemuck::{Pod, Zeroable};
use grafik::{textur::Textur, wgpu, wgpu::TextureFormat};
use kern::kachel::KANTE;

/// Zellen je Kachel, jede ist ein Wort zu 32 Bit.
pub(crate) const ZELLEN: u32 = kern::kachel::ZELLEN as u32;
const K: u32 = KANTE as u32;

/// Ein Wort je Block von `kante` × `kante` Zellen des Felds. Der Besitzer des
/// Felds schreibt sie, der Spielstand liest nur.
#[derive(Clone, Copy)]
pub struct Maske<'a> {
    pub puffer: &'a wgpu::Buffer,
    /// Erstes Wort der Maske.
    pub ab: u32,
    /// Zellen je Kante eines Blocks, ein Teiler von 32.
    pub kante: u32,
}

#[derive(Clone, Copy)]
enum Ort<'a> {
    Puffer(&'a wgpu::Buffer),
    Textur(&'a Textur),
}

/// Ein Feld, das den Spielstand mitbestimmt.
///
/// `kennung` und `fassung` stehen in der Datei. Wer die Bedeutung der Wörter
/// ändert, erhöht die Fassung, dann weist das Laden alte Stände klar ab.
#[derive(Clone, Copy)]
pub struct Quelle<'a> {
    pub(crate) kennung: u16,
    pub(crate) fassung: u16,
    pub(crate) name: &'static str,
    ort: Ort<'a>,
    /// Zellen je Zeile und Zahl der Zellen.
    breite: u32,
    pub(crate) zellen: u32,
    ab: u32,
    /// Wörter von Satz zu Satz, erstes gesichertes Wort und Wörter je Satz.
    satz: [u32; 3],
    wandel: Option<Maske<'a>>,
    gilt: Option<Maske<'a>>,
    seiten: Option<(Maske<'a>, u32)>,
    /// Siehe [`Quelle::verfeinert`]
    pub(crate) verfeinert: bool,
}

impl<'a> Quelle<'a> {
    fn neu(name: &'static str, kennung: u16, ort: Ort<'a>, breite: u32, zellen: u32) -> Self {
        assert!(
            (1..crate::stand::BLOCK_AB).contains(&kennung),
            "Kennung von {name}"
        );
        Self {
            kennung,
            fassung: 1,
            name,
            ort,
            breite,
            zellen,
            ab: 0,
            satz: [1, 0, 1],
            wandel: None,
            gilt: None,
            seiten: None,
            verfeinert: false,
        }
    }

    /// Raster mit einem Wort je Zelle, zeilenweise ab Wort `ab`. Beide Kanten
    /// sind Vielfache von 32.
    #[must_use]
    pub fn raster(
        name: &'static str,
        kennung: u16,
        puffer: &'a wgpu::Buffer,
        ab: u32,
        [breite, hoehe]: [u32; 2],
    ) -> Self {
        assert!(
            breite.is_multiple_of(K) && hoehe.is_multiple_of(K),
            "Mass von {name}"
        );
        let q = Self::neu(name, kennung, Ort::Puffer(puffer), breite, breite * hoehe);
        Self { ab, ..q }
    }

    /// Textur mit 32 Bit je Zelle: `R32Float`, `Rgba8Unorm` oder `Rg16Float`.
    #[must_use]
    pub fn textur(name: &'static str, kennung: u16, t: &'a Textur) -> Self {
        let (b, h) = (t.textur.width(), t.textur.height());
        assert!(
            b.is_multiple_of(K) && h.is_multiple_of(K),
            "Mass von {name}"
        );
        assert!(
            format_nr(t.textur.format()) != 0,
            "Format von {name} ist nicht vorgesehen"
        );
        Self::neu(name, kennung, Ort::Textur(t), b, b * h)
    }

    /// `anzahl` Sätze, von denen jeweils `worte` ab `versatz` zählen. Der
    /// nächste Satz beginnt `schritt` Wörter später.
    #[must_use]
    pub fn reihe(
        name: &'static str,
        kennung: u16,
        puffer: &'a wgpu::Buffer,
        anzahl: u32,
        schritt: u32,
        versatz: u32,
        worte: u32,
    ) -> Self {
        assert!(worte > 0 && versatz + worte <= schritt, "Satz von {name}");
        let q = Self::neu(name, kennung, Ort::Puffer(puffer), K, anzahl * worte);
        Self {
            satz: [schritt, versatz, worte],
            ..q
        }
    }

    /// Verfeinert nur, was andere Felder schon tragen. Fehlt es in einem älteren Stand, geht
    /// nichts verloren, und der Spieler erfährt davon nichts.
    #[must_use]
    pub const fn verfeinert(self) -> Self {
        Self {
            verfeinert: true,
            ..self
        }
    }

    #[must_use]
    pub const fn fassung(self, fassung: u16) -> Self {
        Self { fassung, ..self }
    }

    /// Je Block die Nummer des letzten Schritts, der dort geschrieben hat. Ohne
    /// diese Angabe vergleicht der Schnitt das ganze Feld.
    #[must_use]
    pub fn mit_wandel(self, m: Maske<'a>) -> Self {
        self.pruefen(m);
        Self {
            wandel: Some(m),
            ..self
        }
    }

    /// Nur Kacheln mit einem Wert ungleich 0 gehören zum Stand. Den Rest stellt
    /// der Besitzer beim Laden selbst her.
    #[must_use]
    pub fn mit_geltung(self, m: Maske<'a>) -> Self {
        self.pruefen(m);
        Self {
            gilt: Some(m),
            ..self
        }
    }

    /// Das Feld liegt in mehreren Fassungen im Abstand `weite` Wörter, die
    /// Maske nennt je Block die gültige. Geladen wird immer nach Fassung 0.
    #[must_use]
    pub fn mit_seiten(self, m: Maske<'a>, weite: u32) -> Self {
        self.pruefen(m);
        Self {
            seiten: Some((m, weite)),
            ..self
        }
    }

    fn pruefen(&self, m: Maske<'_>) {
        assert!(
            m.kante > 0 && K.is_multiple_of(m.kante),
            "Maske von {}",
            self.name
        );
        assert!(
            matches!(self.ort, Ort::Puffer(_)) && self.satz == [1, 0, 1]
                || matches!(self.ort, Ort::Textur(_)),
            "{}: Masken gibt es nur für Raster",
            self.name
        );
    }

    pub(crate) fn kacheln(&self) -> u32 {
        self.zellen.div_ceil(ZELLEN)
    }

    /// Spalte und Zeile einer Kachel.
    pub(crate) fn koord(&self, kachel: u32) -> [i32; 3] {
        let n = self.breite / K;
        [(kachel % n).cast_signed(), 0, (kachel / n).cast_signed()]
    }

    pub(crate) fn kachel([x, _, z]: [i32; 3], breite: u32, zellen: u32) -> Option<u32> {
        let n = breite / K;
        let (x, z) = (u32::try_from(x).ok()?, u32::try_from(z).ok()?);
        let k = z.checked_mul(n)?.checked_add(x)?;
        (x < n && k < zellen.div_ceil(ZELLEN)).then_some(k)
    }

    pub(crate) fn breite(&self) -> u32 {
        self.breite
    }

    pub(crate) fn hat_geltung(&self) -> bool {
        self.gilt.is_some()
    }

    pub(crate) fn puffer(&self) -> Option<&'a wgpu::Buffer> {
        match self.ort {
            Ort::Puffer(p) => Some(p),
            Ort::Textur(_) => None,
        }
    }

    pub(crate) fn bild(&self) -> Option<&'a Textur> {
        match self.ort {
            Ort::Puffer(_) => None,
            Ort::Textur(t) => Some(t),
        }
    }

    /// Puffer für Wandel, Geltung und Seiten, soweit vorhanden.
    pub(crate) fn masken(&self) -> [Option<&'a wgpu::Buffer>; 3] {
        [self.wandel, self.gilt, self.seiten.map(|s| s.0)].map(|m| m.map(|m| m.puffer))
    }

    pub(crate) fn werte(&self, nr: u32, kachel_ab: u32) -> Werte {
        let maske = |m: Option<Maske<'_>>| {
            m.map_or([0, K, 1, 0], |m| [m.ab, m.kante, self.breite / m.kante, 1])
        };
        let [satz, satz_ab, satz_worte] = self.satz;
        Werte {
            breite: self.breite,
            zellen: self.zellen,
            ab: self.ab,
            format: self.bild().map_or(0, |t| format_nr(t.textur.format())),
            satz,
            satz_ab,
            satz_worte,
            seiten_weite: self.seiten.map_or(0, |s| s.1),
            kachel_ab,
            nr,
            frei: [0; 2],
            wandel: maske(self.wandel),
            gilt: maske(self.gilt),
            seiten: maske(self.seiten.map(|s| s.0)),
        }
    }
}

const fn format_nr(f: TextureFormat) -> u32 {
    match f {
        TextureFormat::R32Float => 1,
        TextureFormat::Rgba8Unorm => 2,
        TextureFormat::Rg16Float => 3,
        _ => 0,
    }
}

/// Entspricht `Quelle` in `abzug.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Werte {
    breite: u32,
    zellen: u32,
    ab: u32,
    format: u32,
    satz: u32,
    satz_ab: u32,
    satz_worte: u32,
    seiten_weite: u32,
    pub kachel_ab: u32,
    nr: u32,
    frei: [u32; 2],
    wandel: [u32; 4],
    gilt: [u32; 4],
    seiten: [u32; 4],
}
