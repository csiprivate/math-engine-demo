//! Prüfsumme über Bytes.
//!
//! Sie erkennt Übertragungs- und Speicherfehler. Gegen absichtliche Fälschung
//! schützt sie nicht, dafür rechnet der Server die Bilanzen selbst nach.

use std::fmt;

/// 128 Bit, zwei unabhängig gemischte Hälften.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pruefsumme(pub u128);

impl fmt::Display for Pruefsumme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

const A: u64 = 0x9e37_79b9_7f4a_7c15;
const B: u64 = 0xc2b2_ae3d_27d4_eb4f;
const C: u64 = 0x1656_67b1_9e37_79f9;
const D: u64 = 0xd6e8_feb8_6659_fd93;

/// Volles Produkt, obere auf untere Hälfte gefaltet.
#[expect(clippy::cast_possible_truncation)]
fn falten(a: u64, b: u64) -> u64 {
    let p = u128::from(a) * u128::from(b);
    (p >> 64) as u64 ^ p as u64
}

impl Pruefsumme {
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub fn von(saat: u64, daten: &[u8]) -> Self {
        let laenge = daten.len() as u64;
        let mut x = falten(saat ^ A, laenge ^ B);
        let mut y = falten(saat ^ C, laenge ^ D);
        let mut mischen = |s: &[u8; 16]| {
            let w = u128::from_le_bytes(*s);
            let (a, b) = (w as u64, (w >> 64) as u64);
            // Der Vorwert geht ausserhalb des Produkts ein. Ein Faktor, der
            // zufällig null wird, löscht damit die Vorgeschichte nicht.
            x = falten(a ^ A, b ^ x) ^ x.rotate_left(29);
            y = falten(a ^ y, b ^ C) ^ y.rotate_left(31);
        };
        let (stuecke, rest) = daten.as_chunks();
        stuecke.iter().for_each(&mut mischen);
        if !rest.is_empty() {
            let mut puffer = [0; 16];
            puffer[..rest.len()].copy_from_slice(rest);
            mischen(&puffer);
        }
        let hoch = falten(x ^ B, y.rotate_left(32) ^ A);
        let tief = falten(y ^ D, x.rotate_left(32) ^ C);
        Self(u128::from(hoch) << 64 | u128::from(tief))
    }

    /// Kurze Form für Netzpakete und Protokolleinträge.
    #[must_use]
    #[expect(clippy::cast_possible_truncation)]
    pub const fn kurz(self) -> u64 {
        self.0 as u64
    }
}

/// Fassungen der fremden Pakete und von Rust, für den Schlüssel von allem Gerechneten: Eine
/// andere Fassung, etwa von glam, rundet womöglich anders.
///
/// `pakete` ist der Text der `Cargo.lock`. Ganz gehört sie nicht in den Schlüssel, denn jeder
/// neue Verweis zwischen eigenen Paketen ändert sie. Am 24. und 25. Dezember 2026 waren das
/// 21 Übernahmen, und jede machte Höhen und Felsen grundlos ungültig.
#[must_use]
pub fn rechenwerk(pakete: &str, rust: &str) -> Vec<u8> {
    let mut alles = String::new();
    for paket in pakete.split("[[package]]").skip(1) {
        let wert = |name: &str| {
            let mut zeilen = paket.lines().map(str::trim);
            zeilen.find_map(|z| z.strip_prefix(name)?.trim_start().strip_prefix('='))
        };
        // Eigene Pakete haben keine Quelle, ihre Regeln stehen als Quelltext im Schlüssel.
        if wert("source").is_some() {
            for name in ["name", "version", "checksum"] {
                alles.extend([wert(name).unwrap_or_default().trim(), " "]);
            }
        }
    }
    let rust = rust.lines().map(str::trim);
    alles.extend(rust.filter(|z| z.starts_with("channel")));
    alles.into_bytes()
}
