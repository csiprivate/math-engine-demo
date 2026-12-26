//! Kennwerte des gerechneten Bachs für den Klang, ohne auf die Grafikkarte zu warten.
//!
//! - **Vom vorigen Schritt:** Wasser und Schaum des Bachstücks, einige Bilder alt.
//! - **Aus dem laufenden:** nichts.
//! - **Gibt frei:** [`Bachton::meldung`]. Sie wirkt nur auf den Klang, nicht auf die Welt.
//! - **Aufträge:** keine.

use crate::rechner::Rechner;
use bytemuck::{Pod, Zeroable};
use glam::{IVec2, Vec2, Vec3};
use grafik::{Art, Geraet, Rueckleser, textur::Textur, wgpu};
use szene::{bereich::UMZUG, felder::BACH_KANTE};

/// Kacheln je Kante eines Bachstücks, rund 2 m breit.
const JE_KANTE: u32 = 16;
/// Kacheln je Umzugsschritt
const JE_UMZUG: i32 = 2;
const ZAHL: usize = (JE_KANTE * JE_KANTE) as usize;
/// Bilder zwischen zwei Messungen, rund ein Zehntel einer Sekunde.
const ABSTAND: u32 = 6;
/// So stark folgt ein Wert der neuen Messung, im Mittel über rund 0,5 s.
const FOLGT: f32 = 0.2;
/// Leisere Kacheln in W entfallen.
const STILL: f32 = 0.05;

/// Was in einer Kachel von rund 2 x 2 m Wasser fliesst.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bachkachel {
    /// Fester Platz in der Welt. Daran erkennt man dieselbe Stelle wieder.
    pub kachel: u32,
    /// Wo es am lautesten ist, auf Höhe des Spiegels, in m.
    pub ort: Vec3,
    /// Verlust an Energiehöhe in W, über rund 0,5 s gemittelt.
    pub leistung: f32,
    /// Fläche mit Weisswasser in m².
    pub weiss: f32,
    /// Benetzte Fläche in m².
    pub nass: f32,
    /// Mittlere Tiefe in m.
    pub tiefe: f32,
    /// Höhe in m, die Wasser hier frei fällt. Der Löser kennt noch keinen Fall, darum 0.
    pub fall: f32,
}

/// Eine Meldung über das ganze Stück. Darin gilt nur sie, auch wenn sie leer ist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bachmeldung {
    /// Kleinste und grösste Ecke `[x, z]` des gerechneten Gebiets in m.
    pub gebiet: [Vec2; 2],
    pub kacheln: Vec<Bachkachel>,
    /// Was unten hinausläuft, in m³/s, und wo.
    pub abfluss: f32,
    pub abfluss_ort: Vec3,
}

/// Entspricht `Messwert` in `bachton.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Messwert {
    ort: Vec3,
    leistung: f32,
    weiss: f32,
    nass: f32,
    tiefe: f32,
    frei: f32,
}

pub struct Bachton {
    /// Gewicht eines Kubikmeters Wasser in N.
    wichte: f32,
    messen: Rechner,
    abfluss: Rechner,
    gruppe: wgpu::BindGroup,
    werte: wgpu::Buffer,
    leser: Rueckleser,
    /// In Umzugsschritten
    ecke: IVec2,
    bild: u32,
    /// Bestellt wurde noch am alten Ort.
    veraltet: bool,
    glatt: Vec<Messwert>,
    pub meldung: Bachmeldung,
}

impl Bachton {
    pub(crate) fn neu(
        g: &Geraet,
        ecke: IVec2,
        schwere: f32,
        wasser: &Textur,
        schaum: &Textur,
    ) -> Self {
        let l = g.layout("Bachton", &[Art::Textur, Art::Textur, Art::Schreiben]);
        let m = g.shader("Bachton", &[include_str!("bachton.wgsl")]);
        let bytes = ((ZAHL + 1) * size_of::<Messwert>()) as u64;
        let werte = g.speicher("Bachton", bytes);
        Self {
            wichte: 1000.0 * schwere,
            messen: Rechner::neu(g, &m, "bach_messen", &[&l]),
            abfluss: Rechner::neu(g, &m, "bach_abfluss", &[&l]),
            gruppe: g.gruppe(
                "Bachton",
                &l,
                &[wasser.into(), schaum.into(), werte.as_entire_binding()],
            ),
            werte,
            leser: Rueckleser::neu(g, "Bachton lesbar", bytes),
            ecke,
            bild: 0,
            veraltet: false,
            glatt: vec![Messwert::default(); ZAHL + 1],
            meldung: Bachmeldung {
                gebiet: gebiet(ecke),
                ..Bachmeldung::default()
            },
        }
    }

    /// Das Stück ist um `schritt` umgezogen. Jede Kachel behält ihren Klang. Werte, die noch
    /// unterwegs sind, gehören zum alten Ort und verfallen.
    pub(crate) fn versetzen(&mut self, ecke: IVec2, schritt: IVec2) {
        let alt = std::mem::replace(&mut self.glatt, vec![Messwert::default(); ZAHL + 1]);
        let kante = IVec2::splat(JE_KANTE.cast_signed());
        for (i, neu) in self.glatt[..ZAHL].iter_mut().enumerate() {
            let q = stelle(i) + schritt * JE_UMZUG;
            if q.cmpge(IVec2::ZERO).all() && q.cmplt(kante).all() {
                *neu = alt[(q.y * kante.x + q.x) as usize];
            }
        }
        self.glatt[ZAHL] = alt[ZAHL];
        self.ecke = ecke;
        self.meldung.gebiet = gebiet(ecke);
        self.veraltet = true;
    }

    /// Holt fertige Werte ab und bestellt von Zeit zu Zeit neue. Einmal je Bild.
    pub(crate) fn bestellen(&mut self, befehle: &mut wgpu::CommandEncoder) {
        let (glatt, meldung) = (&mut self.glatt, &mut self.meldung);
        let erste = self.ecke * JE_UMZUG;
        let veraltet = &mut self.veraltet;
        self.leser.abholen(|w: &[Messwert], _| {
            if std::mem::take(veraltet) {
                return;
            }
            for (alt, neu) in glatt.iter_mut().zip(w) {
                let folgt = |a: f32, b: f32| a + FOLGT * (b - a);
                *alt = Messwert {
                    // Der Ort springt sonst zwischen zwei Steinen hin und her.
                    ort: if alt.nass > 0.0 || alt.ort != Vec3::ZERO {
                        alt.ort
                            .lerp(neu.ort, if neu.ort == Vec3::ZERO { 0.0 } else { FOLGT })
                    } else {
                        neu.ort
                    },
                    leistung: folgt(alt.leistung, neu.leistung),
                    weiss: folgt(alt.weiss, neu.weiss),
                    nass: folgt(alt.nass, neu.nass),
                    tiefe: folgt(alt.tiefe, neu.tiefe),
                    frei: 0.0,
                };
            }
            meldung.kacheln = (glatt[..ZAHL].iter().enumerate())
                .filter(|(_, m)| m.leistung > STILL)
                .map(|(i, m)| Bachkachel {
                    kachel: kennung(erste + stelle(i)),
                    ort: m.ort,
                    leistung: m.leistung,
                    weiss: m.weiss,
                    nass: m.nass,
                    tiefe: m.tiefe,
                    fall: 0.0,
                })
                .collect();
            meldung.abfluss = glatt[ZAHL].leistung.max(0.0);
            meldung.abfluss_ort = glatt[ZAHL].ort;
        });
        self.bild += 1;
        if !self.bild.is_multiple_of(ABSTAND) {
            return;
        }
        let mut d = befehle.begin_compute_pass(&Default::default());
        let [ab, _] = gebiet(self.ecke);
        let ecke = [ab.x.to_bits(), ab.y.to_bits(), self.wichte.to_bits(), 0];
        self.messen
            .starten(&mut d, &[&self.gruppe], ecke, [JE_KANTE, JE_KANTE, 1]);
        self.abfluss
            .starten(&mut d, &[&self.gruppe], ecke, [1, 1, 1]);
        drop(d);
        self.leser.bestellen(befehle, &self.werte);
    }
}

fn gebiet(ecke: IVec2) -> [Vec2; 2] {
    let ab = ecke.as_vec2() * UMZUG;
    [ab, ab + BACH_KANTE]
}

/// Kachel im Stück aus ihrer Nummer
fn stelle(i: usize) -> IVec2 {
    let (i, n) = (i as i32, JE_KANTE.cast_signed());
    IVec2::new(i % n, i / n)
}

/// Nummer einer Kachel in der Welt. Sie bleibt, wenn das Stück umzieht.
fn kennung(k: IVec2) -> u32 {
    (k.y.cast_unsigned() << 16) | (k.x.cast_unsigned() & 0xffff)
}
