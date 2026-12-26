//! Kompakte Binärform für Netz und Datei.
//!
//! Ganzzahlen haben veränderliche Länge, alles ist little-endian. Beim Lesen
//! gilt jede Eingabe als fremd: Längen und Wertebereiche werden geprüft, und
//! Speicher wächst nur mit wirklich vorhandenen Bytes.

use std::fmt;

use crate::kennung::{
    BezugId, Epoche, Kennungsblock, Kennungsvorrat, Name, ObjektId, Quelle, SpielerId, StoffId,
    ZoneId,
};
use crate::pruefsumme::Pruefsumme;
use crate::raum::{Bezug, Bezugsart, Drehung, Kreisbahn, Ort, RASTER, Vektor};
use crate::zeit::Schritt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesefehler {
    /// Die Daten enden mitten in einem Wert.
    Ende,
    /// Ein Wert liegt ausserhalb seines Bereichs.
    Ungueltig(&'static str),
    /// Richtig aufgebaut, aber keine mögliche Grösse, etwa NaN. Das liefert auch
    /// eine entgleiste Rechnung.
    Unmoeglich(&'static str),
}

impl fmt::Display for Lesefehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ende => write!(f, "Daten enden zu früh"),
            Self::Ungueltig(was) | Self::Unmoeglich(was) => write!(f, "ungültiger Wert: {was}"),
        }
    }
}

impl std::error::Error for Lesefehler {}

pub type Gelesen<T> = Result<T, Lesefehler>;

/// Schreibt Werte hintereinander in einen Puffer.
#[derive(Clone, Debug, Default)]
pub struct Packer(pub Vec<u8>);

impl Packer {
    pub fn u8(&mut self, w: u8) {
        self.0.push(w);
    }

    pub fn u32(&mut self, w: u32) {
        self.0.extend(w.to_le_bytes());
    }

    pub fn u64(&mut self, w: u64) {
        self.0.extend(w.to_le_bytes());
    }

    pub fn f32(&mut self, w: f32) {
        self.u32(w.to_bits());
    }

    pub fn f64(&mut self, w: f64) {
        self.u64(w.to_bits());
    }

    /// Ganzzahl mit 7 Bit je Byte, kleine Werte bleiben kurz.
    #[expect(clippy::cast_possible_truncation)]
    pub fn zahl(&mut self, mut w: u64) {
        while w >= 0x80 {
            self.0.push(w as u8 | 0x80);
            w >>= 7;
        }
        self.0.push(w as u8);
    }

    /// Wie [`Packer::zahl`], kleine Beträge beider Vorzeichen bleiben kurz.
    pub fn ganz(&mut self, w: i64) {
        self.zahl(zickzack(w));
    }

    /// Länge und Bytes.
    pub fn bytes(&mut self, b: &[u8]) {
        self.zahl(b.len() as u64);
        self.0.extend(b);
    }

    /// Anzahl und Werte.
    pub fn liste<T: Kodiert>(&mut self, l: &[T]) {
        self.zahl(l.len() as u64);
        for w in l {
            w.schreiben(self);
        }
    }
}

/// Liest, was ein [`Packer`] geschrieben hat.
#[derive(Clone, Debug)]
pub struct Entpacker<'a> {
    rest: &'a [u8],
}

impl<'a> Entpacker<'a> {
    #[must_use]
    pub const fn neu(daten: &'a [u8]) -> Self {
        Self { rest: daten }
    }

    #[must_use]
    pub const fn rest(&self) -> &'a [u8] {
        self.rest
    }

    pub fn roh(&mut self, n: usize) -> Gelesen<&'a [u8]> {
        let (a, b) = self.rest.split_at_checked(n).ok_or(Lesefehler::Ende)?;
        self.rest = b;
        Ok(a)
    }

    fn feld<const N: usize>(&mut self) -> Gelesen<[u8; N]> {
        let (a, b) = self.rest.split_first_chunk().ok_or(Lesefehler::Ende)?;
        self.rest = b;
        Ok(*a)
    }

    pub fn u8(&mut self) -> Gelesen<u8> {
        self.feld().map(|[b]| b)
    }

    pub fn u32(&mut self) -> Gelesen<u32> {
        self.feld().map(u32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Gelesen<u64> {
        self.feld().map(u64::from_le_bytes)
    }

    /// Nur endliche Werte sind gültig.
    pub fn f32(&mut self) -> Gelesen<f32> {
        let w = f32::from_bits(self.u32()?);
        w.is_finite()
            .then_some(w)
            .ok_or(Lesefehler::Unmoeglich("f32"))
    }

    /// Nur endliche Werte sind gültig.
    pub fn f64(&mut self) -> Gelesen<f64> {
        let w = f64::from_bits(self.u64()?);
        w.is_finite()
            .then_some(w)
            .ok_or(Lesefehler::Unmoeglich("f64"))
    }

    pub fn zahl(&mut self) -> Gelesen<u64> {
        let mut w = 0;
        for i in 0..10 {
            let b = self.u8()?;
            // Das zehnte Byte darf nur noch das oberste Bit tragen.
            if i == 9 && b > 1 {
                break;
            }
            w |= u64::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(w);
            }
        }
        Err(Lesefehler::Ungueltig("Ganzzahl zu lang"))
    }

    pub fn ganz(&mut self) -> Gelesen<i64> {
        self.zahl().map(zackzick)
    }

    pub fn laenge(&mut self, max: usize) -> Gelesen<usize> {
        usize::try_from(self.zahl()?)
            .ok()
            .filter(|n| *n <= max)
            .ok_or(Lesefehler::Ungueltig("Länge"))
    }

    pub fn bytes(&mut self) -> Gelesen<&'a [u8]> {
        let n = self.laenge(self.rest.len())?;
        self.roh(n)
    }

    pub fn liste<T: Kodiert>(&mut self) -> Gelesen<Vec<T>> {
        // Jeder Eintrag braucht mindestens ein Byte, mehr als der Rest kann
        // eine ehrliche Liste nicht versprechen.
        let n = self.laenge(self.rest.len())?;
        (0..n).map(|_| T::lesen(self)).collect()
    }

    pub fn fertig(&self) -> Gelesen<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(Lesefehler::Ungueltig("überzählige Bytes"))
        }
    }
}

#[expect(clippy::cast_sign_loss)]
const fn zickzack(w: i64) -> u64 {
    (w << 1 ^ w >> 63) as u64
}

#[expect(clippy::cast_possible_wrap)]
const fn zackzick(w: u64) -> i64 {
    (w >> 1) as i64 ^ -((w & 1) as i64)
}

/// Ein Wert mit eindeutiger Binärform: gleiche Werte ergeben gleiche Bytes.
pub trait Kodiert: Sized {
    fn schreiben(&self, p: &mut Packer);
    fn lesen(e: &mut Entpacker) -> Gelesen<Self>;

    fn als_bytes(&self) -> Vec<u8> {
        let mut p = Packer::default();
        self.schreiben(&mut p);
        p.0
    }
}

macro_rules! kodiert_als_zahl {
    ($($name:ident($zahl:ty)),*) => {$(
        impl Kodiert for $name {
            fn schreiben(&self, p: &mut Packer) {
                p.zahl(u64::from(self.0));
            }
            fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
                <$zahl>::try_from(e.zahl()?)
                    .map(Self)
                    .map_err(|_| Lesefehler::Ungueltig(stringify!($name)))
            }
        }
    )*};
}

kodiert_als_zahl!(
    SpielerId(u32),
    BezugId(u32),
    ZoneId(u64),
    StoffId(u16),
    Epoche(u32),
    ObjektId(u64)
);

impl Kodiert for Schritt {
    fn schreiben(&self, p: &mut Packer) {
        p.zahl(self.0);
    }
    /// Lehnt Zeiten ab, bei denen Rechnungen überliefen.
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let s = Self(e.zahl()?);
        if s > Self::SPAETESTER {
            return Err(Lesefehler::Ungueltig("Schritt"));
        }
        Ok(s)
    }
}

impl Kodiert for u64 {
    fn schreiben(&self, p: &mut Packer) {
        p.zahl(*self);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        e.zahl()
    }
}

impl Kodiert for i128 {
    fn schreiben(&self, p: &mut Packer) {
        p.0.extend(self.to_le_bytes());
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        e.feld().map(Self::from_le_bytes)
    }
}

impl Kodiert for bool {
    fn schreiben(&self, p: &mut Packer) {
        p.u8(u8::from(*self));
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        match e.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Lesefehler::Ungueltig("Wahrheitswert")),
        }
    }
}

impl<T: Kodiert> Kodiert for Option<T> {
    fn schreiben(&self, p: &mut Packer) {
        self.is_some().schreiben(p);
        if let Some(w) = self {
            w.schreiben(p);
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        bool::lesen(e)?.then(|| T::lesen(e)).transpose()
    }
}

impl<A: Kodiert, B: Kodiert> Kodiert for (A, B) {
    fn schreiben(&self, p: &mut Packer) {
        self.0.schreiben(p);
        self.1.schreiben(p);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok((A::lesen(e)?, B::lesen(e)?))
    }
}

impl<A: Kodiert, B: Kodiert, C: Kodiert> Kodiert for (A, B, C) {
    fn schreiben(&self, p: &mut Packer) {
        self.0.schreiben(p);
        self.1.schreiben(p);
        self.2.schreiben(p);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok((A::lesen(e)?, B::lesen(e)?, C::lesen(e)?))
    }
}

impl Kodiert for Pruefsumme {
    fn schreiben(&self, p: &mut Packer) {
        p.0.extend(self.0.to_le_bytes());
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        e.feld().map(|b| Self(u128::from_le_bytes(b)))
    }
}

impl Kodiert for Kennungsblock {
    fn schreiben(&self, p: &mut Packer) {
        p.zahl(self.naechste);
        p.zahl(self.ende);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok(Self {
            naechste: e.zahl()?,
            ende: e.zahl()?,
        })
    }
}

impl Kodiert for Kennungsvorrat {
    fn schreiben(&self, p: &mut Packer) {
        self.jetzt.schreiben(p);
        self.danach.schreiben(p);
        p.zahl(self.danach_ab);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok(Self {
            jetzt: Kennungsblock::lesen(e)?,
            danach: Kennungsblock::lesen(e)?,
            danach_ab: e.zahl()?,
        })
    }
}

impl Kodiert for Name {
    /// Die Quelle steht vorn, Entstandenes hat dort eine 0. Keine Quelle heisst so.
    fn schreiben(&self, p: &mut Packer) {
        match *self {
            Self::Entstanden(id) => {
                p.zahl(0);
                id.schreiben(p);
            }
            Self::Erzeugt {
                blatt,
                quelle,
                kachel,
                nummer,
            } => {
                p.zahl(quelle.0.into());
                blatt.schreiben(p);
                kachel.into_iter().for_each(|k| p.ganz(k.into()));
                p.zahl(nummer);
            }
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let quelle = u16::try_from(e.zahl()?).map_err(|_| Lesefehler::Ungueltig("Quelle"))?;
        if quelle == 0 {
            return ObjektId::lesen(e).map(Self::Entstanden);
        }
        let blatt = BezugId::lesen(e)?;
        let mut kachel = [0; 2];
        for k in &mut kachel {
            *k = i32::try_from(e.ganz()?).map_err(|_| Lesefehler::Ungueltig("Kachelort"))?;
        }
        Ok(Self::Erzeugt {
            blatt,
            quelle: Quelle(quelle),
            kachel,
            nummer: e.zahl()?,
        })
    }
}

impl Kodiert for Vektor {
    fn schreiben(&self, p: &mut Packer) {
        for w in self.feld() {
            p.f64(w);
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok(Self::neu(e.f64()?, e.f64()?, e.f64()?))
    }
}

impl Kodiert for Drehung {
    fn schreiben(&self, p: &mut Packer) {
        for w in [self.x, self.y, self.z, self.w] {
            p.f64(w);
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let d = Self {
            x: e.f64()?,
            y: e.f64()?,
            z: e.f64()?,
            w: e.f64()?,
        };
        if (d.betrag() - 1.0).abs() > 1e-6 {
            return Err(Lesefehler::Ungueltig("Drehung ohne Einheitslänge"));
        }
        Ok(d)
    }
}

impl Kodiert for Ort {
    /// Orte auf dem Raster brauchen drei statt acht Byte je Achse.
    fn schreiben(&self, p: &mut Packer) {
        let v = self.versatz.feld();
        let raster = v.map(|w| w / RASTER);
        let grob = raster
            .iter()
            .zip(v)
            .all(|(w, v)| w.fract() == 0.0 && !(v == 0.0 && v.is_sign_negative()));
        p.zahl(u64::from(self.bezug.0) << 1 | u64::from(grob));
        for z in self.zelle {
            p.ganz(z);
        }
        if grob {
            for w in raster {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let w = (w + 8_388_608.0) as u32;
                p.0.extend(&w.to_le_bytes()[..3]);
            }
        } else {
            self.versatz.schreiben(p);
        }
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        let kopf = e.zahl()?;
        let bezug = u32::try_from(kopf >> 1).map_err(|_| Lesefehler::Ungueltig("Bezug"))?;
        let zelle = [e.ganz()?, e.ganz()?, e.ganz()?];
        let versatz = if kopf & 1 == 1 {
            let mut v = [0.0; 3];
            for v in &mut v {
                let [a, b, c] = e.feld()?;
                *v = (f64::from(u32::from_le_bytes([a, b, c, 0])) - 8_388_608.0) * RASTER;
            }
            v.into()
        } else {
            Vektor::lesen(e)?
        };
        let ort = Self {
            bezug: BezugId(bezug),
            zelle,
            versatz,
        };
        ort.gueltig()
            .then_some(ort)
            .ok_or(Lesefehler::Unmoeglich("Ort"))
    }
}

impl Kodiert for Bezug {
    fn schreiben(&self, p: &mut Packer) {
        p.u8(self.art as u8);
        self.ort.schreiben(p);
        self.drehung.schreiben(p);
        self.v.schreiben(p);
        self.omega.schreiben(p);
        self.bahn.is_some().schreiben(p);
        if let Some(b) = self.bahn {
            p.f64(b.radius);
            b.lage.schreiben(p);
            p.f64(b.tempo);
            p.f64(b.anfang);
        }
        self.gueltig_ab.schreiben(p);
    }
    fn lesen(e: &mut Entpacker) -> Gelesen<Self> {
        Ok(Self {
            art: match e.u8()? {
                0 => Bezugsart::System,
                1 => Bezugsart::Planet,
                2 => Bezugsart::Oberflaeche,
                3 => Bezugsart::Schiff,
                _ => return Err(Lesefehler::Ungueltig("Bezugsart")),
            },
            ort: Ort::lesen(e)?,
            drehung: Drehung::lesen(e)?,
            v: Vektor::lesen(e)?,
            omega: Vektor::lesen(e)?,
            bahn: if bool::lesen(e)? {
                Some(Kreisbahn {
                    radius: e.f64()?,
                    lage: Drehung::lesen(e)?,
                    tempo: e.f64()?,
                    anfang: e.f64()?,
                })
            } else {
                None
            },
            gueltig_ab: Schritt::lesen(e)?,
        })
    }
}
