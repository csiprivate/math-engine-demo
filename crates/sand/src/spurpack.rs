//! Packt die Höhen einer Spurseite für den Spielstand. Gespeichert wird auf 0,1 mm, je
//! Block der Unterschied zum Nachbarn und nur so viele Bits, wie der grösste davon braucht.
//!
//! Für die Auslagerung im laufenden Spiel gibt es dasselbe ohne Runden, siehe
//! [`bitgleich_packen`].

use kern::kodierung::{Entpacker, Gelesen, Packer};

/// Stufe der gespeicherten Höhen in m.
const STUFE: f32 = 1e-4;
/// Kante eines Blocks in Punkten.
const BLOCK: usize = 8;

/// Halbe Kommazahl, wie die Karte sie in `R16Float` hält.
pub fn aus_halb(u: u16) -> f32 {
    let (vorn, e, m) = (u >> 15, i32::from(u >> 10 & 31), f32::from(u & 1023));
    let betrag = if e == 0 {
        m * 2.0_f32.powi(-24)
    } else {
        (1024.0 + m) * 2.0_f32.powi(e - 25)
    };
    if vorn == 0 { betrag } else { -betrag }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn zu_halb(h: f32) -> u16 {
    let betrag = h.abs();
    let vorn = u16::from(h < 0.0) << 15;
    if betrag < 2.0_f32.powi(-14) {
        return vorn | (betrag * 2.0_f32.powi(24)).round() as u16;
    }
    let e = ((betrag.to_bits() >> 23) as i32 - 127).min(15);
    // Rundet die Mantisse auf 1024, trägt der Übertrag von selbst in den Exponenten.
    let m = (betrag * 2.0_f32.powi(10 - e)).round() as u16;
    vorn + (((e + 14) as u16) << 10) + m
}

fn zickzack(d: i32) -> u32 {
    ((d << 1) ^ (d >> 31)).cast_unsigned()
}
fn gerade(u: u32) -> i32 {
    (u >> 1).cast_signed() ^ -(u & 1).cast_signed()
}

/// Vorhersage aus dem linken Nachbarn, am Zeilenanfang aus dem oberen.
fn nachbar(werte: &[i32], k: usize) -> i32 {
    match k {
        0 => 0,
        _ if k.is_multiple_of(BLOCK) => werte[k - BLOCK],
        _ => werte[k - 1],
    }
}

/// `punkte` in Blöcken zu 64.
#[expect(clippy::cast_possible_truncation)]
pub fn packen(punkte: &[u16], p: &mut Packer) {
    let mut bits = Vec::new();
    let (mut rest, mut zahl) = (0_u64, 0);
    let mut legen = |wert: u32, breite: u32, bits: &mut Vec<u8>| {
        rest |= u64::from(wert) << zahl;
        zahl += breite;
        while zahl >= 8 {
            bits.push(rest as u8);
            rest >>= 8;
            zahl -= 8;
        }
    };
    for block in punkte.chunks(BLOCK * BLOCK) {
        let werte: Vec<i32> = (block.iter())
            .map(|h| (aus_halb(*h) / STUFE).round() as i32)
            .collect();
        let weg: Vec<u32> = (0..werte.len())
            .map(|k| zickzack(werte[k] - nachbar(&werte, k)))
            .collect();
        // Der erste Wert steht ganz da, sonst bestimmte er die Breite aller.
        let breite = weg[1..]
            .iter()
            .fold(0, |b, w| b.max(32 - w.leading_zeros()));
        legen(breite, 5, &mut bits);
        legen(weg[0], 18, &mut bits);
        for w in &weg[1..] {
            legen(*w, breite, &mut bits);
        }
    }
    legen(0, 7, &mut bits);
    p.bytes(&bits);
}

/// Liest `bloecke` Blöcke, die [`packen`] schrieb.
#[expect(clippy::cast_precision_loss)]
pub fn lesen(bloecke: usize, e: &mut Entpacker<'_>) -> Gelesen<Vec<u16>> {
    let bytes = e.bytes()?;
    let mut ort = 0_usize;
    // Hinter dem Ende stehen Nullen, eine kurze Datei ergibt so höchstens ebenen Sand.
    let mut holen = |breite: usize| {
        let wert = (0..breite).fold(0_u32, |w, i| {
            let o = ort + i;
            let bit = bytes.get(o / 8).map_or(0, |b| b >> (o % 8) & 1);
            w | u32::from(bit) << i
        });
        ort += breite;
        wert
    };
    let mut punkte = Vec::with_capacity(bloecke * BLOCK * BLOCK);
    for _ in 0..bloecke {
        let breite = holen(5) as usize;
        let mut werte = Vec::with_capacity(BLOCK * BLOCK);
        for k in 0..BLOCK * BLOCK {
            let weg = holen(if k == 0 { 18 } else { breite });
            werte.push(nachbar(&werte, k).wrapping_add(gerade(weg)));
        }
        punkte.extend(werte.iter().map(|w| zu_halb(*w as f32 * STUFE)));
    }
    Ok(punkte)
}

/// Kante einer Seite in Punkten.
const KANTE: usize = 128;

/// Halbe Zahlen als ganze, der Grösse nach geordnet und umkehrbar, auch bei minus null.
fn geordnet(u: u16) -> i32 {
    let betrag = i32::from(u & 0x7fff);
    if u >> 15 == 0 { betrag } else { -1 - betrag }
}
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn ungeordnet(w: i32) -> u16 {
    if w >= 0 {
        w as u16
    } else {
        0x8000 | (-1 - w) as u16
    }
}

/// Die Punkte einer Seite mit einem Rand aus Nullen links und oben.
struct Rand(Vec<i32>);

impl Rand {
    fn neu() -> Self {
        Self(vec![0; (KANTE + 1) * (KANTE + 1)])
    }
    /// Ort des Punkts `k` im Block `b`, in der Seite und hier.
    fn ort(b: usize, k: usize) -> [usize; 2] {
        let je = KANTE / BLOCK;
        let (x, y) = (b % je * BLOCK + k % BLOCK, b / je * BLOCK + k / BLOCK);
        [y * KANTE + x, (y + 1) * (KANTE + 1) + x + 1]
    }
    /// Die Ebene durch die drei Nachbarn, setzt sie fort.
    fn erwartet(&self, o: usize) -> i32 {
        self.0[o - 1] + self.0[o - KANTE - 1] - self.0[o - KANTE - 2]
    }
}

/// Packt eine ganze Seite, ohne ein Bit zu ändern. Vorhergesagt wird die Ebene durch die
/// drei Nachbarn. An echten Spuren bleibt gut die Hälfte übrig, der Rest ist Rauschen
/// weit unter 0,1 mm.
#[expect(clippy::cast_possible_truncation)]
pub fn bitgleich_packen(punkte: &[u16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(20 << 10);
    let (mut rest, mut zahl) = (0_u64, 0);
    let mut rand = Rand::neu();
    for b in 0..(KANTE / BLOCK).pow(2) {
        let (mut weg, mut alle) = ([0; BLOCK * BLOCK], 0);
        for (k, w) in weg.iter_mut().enumerate() {
            let [hier, o] = Rand::ort(b, k);
            rand.0[o] = geordnet(punkte[hier]);
            *w = zickzack(rand.0[o] - rand.erwartet(o));
            alle |= *w;
        }
        let breite = 32 - alle.leading_zeros();
        let kopf = std::iter::once((breite, 5));
        for (wert, breite) in kopf.chain(weg.iter().map(|w| (*w, breite))) {
            rest |= u64::from(wert) << zahl;
            zahl += breite;
            if zahl >= 32 {
                bytes.extend_from_slice(&(rest as u32).to_le_bytes());
                rest >>= 32;
                zahl -= 32;
            }
        }
    }
    bytes.extend_from_slice(&rest.to_le_bytes());
    bytes
}

/// Liest, was [`bitgleich_packen`] schrieb.
pub fn bitgleich_lesen(bytes: &[u8]) -> Vec<u16> {
    let mut punkte = vec![0; KANTE * KANTE];
    let (mut rest, mut zahl) = (0_u64, 0);
    let mut worte = bytes.as_chunks().0.iter();
    let mut holen = |breite: u32| {
        if zahl < breite {
            let w = worte.next().map_or(0, |w| u32::from_le_bytes(*w));
            rest |= u64::from(w) << zahl;
            zahl += 32;
        }
        let wert = (rest & ((1 << breite) - 1)) as u32;
        rest >>= breite;
        zahl -= breite;
        wert
    };
    let mut rand = Rand::neu();
    for b in 0..(KANTE / BLOCK).pow(2) {
        let breite = holen(5);
        for k in 0..BLOCK * BLOCK {
            let [hier, o] = Rand::ort(b, k);
            rand.0[o] = rand.erwartet(o).wrapping_add(gerade(holen(breite)));
            punkte[hier] = ungeordnet(rand.0[o]);
        }
    }
    punkte
}
