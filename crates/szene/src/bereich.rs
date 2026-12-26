//! Lage des Bereichs, in dem Boden, Kiesel und Körper gerechnet werden.
//!
//! Er folgt dem Spieler in Schritten von [`UMZUG`]. Eine Weltzelle liegt immer am selben
//! Platz der Felder, darum schreibt ein Umzug nur den neuen Streifen. Der Vertrag dazu
//! steht in `docs/Schnittstellen.md`, «Wandernder Bereich».

use crate::felder::GEBIET;
use glam::{IVec2, IVec4, UVec2, Vec2};

/// Ein Umzugsschritt in m, ein Sechzehntel des Gebiets.
pub const UMZUG: f32 = GEBIET / 16.0;
/// Lage um den Nullpunkt, in Umzugsschritten.
pub const MITTIG: IVec2 = IVec2::splat(-8);
/// So weit darf der Spieler von der Mitte weg, bevor der Bereich nachzieht, in m. Danach
/// muss er gut zwei Umzugsschritte zurück, bis es wieder geschieht.
pub(crate) const SPIEL: f32 = 1.5 * UMZUG;
/// So viele Schritte vorher steht ein Umzug fest.
pub const VORLAUF: u64 = 64;
/// So lange nach einem Umzug beginnt keiner. In dieser Zeit kommt der alte Streifen von
/// der Karte zurück.
pub const PAUSE: u64 = 16;
/// Fehlt dem Umzug noch etwas, wird er vertagt. Nach so vielen Schritten ist das ein Mangel.
/// Bis dahin bleiben dem Rennenden noch gut zehn Meter bis zum Rand.
pub const VERTAGT_HOECHSTENS: u64 = 240;
/// Liegt der Spieler weiter neben der Mitte, in m, wird der Bereich in einem Mal zu ihm
/// versetzt.
const SPRUNG: f32 = 40.0;
/// So viele Bodenzellen vor dem Rand endet der Bereich. Dahinter liegt auf der Karte die
/// Naht, dort grenzen Zellen aneinander, die in der Welt ein Gebiet weit auseinander sind.
const RAND: f32 = 2.0 * GEBIET / 2048.0;
/// Umgezogen wird nur bei Schritten, die durch so viele teilbar sind. Dann ist im Sand
/// kein Fluss offen.
pub const TAKT: u64 = 4;

/// Ein angekündigter Umzug. Ecken in Umzugsschritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Umzug {
    /// Vor diesem Schritt wechselt die Ecke.
    pub ab_schritt: u64,
    pub von: IVec2,
    pub nach: IVec2,
}

/// Neue Zellen eines Umzugs, ein Rechteck, das auf der Karte an einem Stück liegt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Streifen {
    /// Erster Platz im Feld.
    pub platz: UVec2,
    /// Weltzelle an diesem Platz, die übrigen folgen ohne Sprung.
    pub zelle: IVec2,
    pub groesse: UVec2,
}

impl Umzug {
    /// Was in einem Feld mit `n` Zellen je Kante neu dazukommt, ohne Überschneidung. `n` ist
    /// durch 16 teilbar und eine Zweierpotenz.
    #[must_use]
    pub fn streifen(&self, n: u32) -> Vec<Streifen> {
        self.unterschied(self.von, self.nach, n)
    }

    /// Was wegfällt, an den Plätzen, die danach [`Self::streifen`] nennt.
    #[must_use]
    pub fn wegfallend(&self, n: u32) -> Vec<Streifen> {
        self.unterschied(self.nach, self.von, n)
    }

    /// Zellen des Bereichs an der Ecke `neu`, die nicht zu dem an der Ecke `alt` gehören.
    fn unterschied(self, alt: IVec2, neu: IVec2, n: u32) -> Vec<Streifen> {
        let je = (n / 16).cast_signed();
        let kante = n.cast_signed();
        let [alt, neu] = [alt, neu].map(|e| (e - MITTIG) * je);
        // Je Achse: was in beiden liegt und was nur im neuen.
        let teilen = |alt: i32, neu: i32| {
            let gemeinsam = (alt.max(neu), (alt.min(neu) + kante).max(alt.max(neu)));
            let frisch = if (alt - neu).abs() >= kante {
                (neu, neu + kante)
            } else if neu < alt {
                (neu, alt)
            } else {
                (alt + kante, neu + kante)
            };
            (gemeinsam, frisch)
        };
        let ((gx0, gx1), fx) = teilen(alt.x, neu.x);
        let (_, fz) = teilen(alt.y, neu.y);
        // Quer über die ganze Breite, dann die Seite nur neben dem, was bleibt.
        let bleibt_z = teilen(alt.y, neu.y).0;
        let gemeinsam_leer = gx1 <= gx0;
        let mut rechtecke = Vec::new();
        if gemeinsam_leer {
            rechtecke.push((fx, (neu.y, neu.y + kante)));
        } else {
            rechtecke.push(((neu.x, neu.x + kante), fz));
            rechtecke.push((fx, bleibt_z));
        }
        // An der Naht teilen.
        let stuecke = |(von, bis): (i32, i32)| {
            let naht = (von.div_euclid(kante) + 1) * kante;
            [(von, bis.min(naht)), (naht.min(bis), bis)]
                .into_iter()
                .filter(|(a, b)| a < b)
        };
        rechtecke
            .into_iter()
            .flat_map(|(x, z)| stuecke(x).flat_map(move |x| stuecke(z).map(move |z| (x, z))))
            .map(|((x0, x1), (z0, z1))| {
                let zelle = IVec2::new(x0, z0);
                Streifen {
                    platz: Bereich::platz(zelle, n).as_uvec2(),
                    zelle,
                    groesse: IVec2::new(x1 - x0, z1 - z0).as_uvec2(),
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct Bereich {
    ecke: IVec2,
    geplant: Option<Umzug>,
    zuletzt: Option<u64>,
    /// So viele Schritte ist der geplante Umzug schon überfällig.
    vertagt: u64,
}

impl Default for Bereich {
    fn default() -> Self {
        Self::bei(MITTIG)
    }
}

impl Bereich {
    #[must_use]
    pub fn bei(ecke: IVec2) -> Self {
        Self {
            ecke,
            geplant: None,
            zuletzt: None,
            vertagt: 0,
        }
    }

    /// Ecke mit den kleinsten Koordinaten in Umzugsschritten, gültig für den nächsten
    /// Schritt.
    #[must_use]
    pub fn ecke(&self) -> IVec2 {
        self.ecke
    }

    /// Mitte in m.
    #[must_use]
    pub fn mitte(&self) -> Vec2 {
        (self.ecke - MITTIG).as_vec2() * UMZUG
    }

    /// Ob dort gerechnet wird. Entspricht `im_gebiet` im Shader.
    #[must_use]
    pub fn enthaelt(&self, xz: Vec2) -> bool {
        (xz - self.mitte())
            .abs()
            .cmplt(Vec2::splat(0.5 * GEBIET - RAND))
            .all()
    }

    /// Weltort der Mitte einer Zelle. Entspricht `ort_im_bereich` im Shader und hängt nicht
    /// von der Ecke ab.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn zellort(zelle: IVec2, n: u32) -> Vec2 {
        ((zelle.as_vec2() + 0.5) / n as f32 - 0.5) * GEBIET
    }

    /// Weltzelle eines Orts in einem Feld mit `n` Zellen je Kante. Sie zählt ab
    /// -32,768 m, wie die Felder um den Nullpunkt.
    #[must_use]
    pub fn zelle(xz: Vec2, n: u32) -> IVec2 {
        ((xz / GEBIET + 0.5) * n as f32).floor().as_ivec2()
    }

    /// Platz einer Weltzelle im Feld. `n` ist eine Zweierpotenz.
    #[must_use]
    pub fn platz(zelle: IVec2, n: u32) -> IVec2 {
        debug_assert!(n.is_power_of_two());
        zelle & (n.cast_signed() - 1)
    }

    /// Weltzelle, die gerade an diesem Platz liegt. Entspricht `feld_zelle` im Shader.
    #[must_use]
    pub fn zelle_am_platz(&self, platz: IVec2, n: u32) -> IVec2 {
        let ab = (self.ecke - MITTIG) * (n / 16).cast_signed();
        ab + Self::platz(platz - ab, n)
    }

    /// Für [`crate::BildDaten::bereich`].
    #[must_use]
    pub fn daten(&self) -> IVec4 {
        self.ecke.extend(0).extend(0)
    }

    #[must_use]
    pub fn angekuendigt(&self) -> Option<Umzug> {
        self.geplant
    }

    /// So viele Schritte ist der angekündigte Umzug überfällig.
    #[must_use]
    pub fn vertagt(&self) -> u64 {
        self.vertagt
    }

    /// Beim Laden eines Spielstands: Vor Schritt `nr` liegt der Bereich sofort an dieser Ecke,
    /// ein angekündigter Umzug entfällt. Nennt den Umzug, wenn sich etwas ändert.
    pub fn versetzen(&mut self, nach: IVec2, nr: u64) -> Option<Umzug> {
        self.geplant = None;
        self.vertagt = 0;
        if nach == self.ecke {
            return None;
        }
        self.zuletzt = Some(nr);
        Some(Umzug {
            ab_schritt: nr,
            von: std::mem::replace(&mut self.ecke, nach),
            nach,
        })
    }

    /// Vor jedem Schritt `nr`. Vollzieht einen fälligen Umzug und nennt ihn, sonst kündigt
    /// es den nächsten an, wenn der Spieler weit genug gegangen ist. Ohne `darf` kündigt es
    /// nichts an, etwa auf tiefer See.
    ///
    /// `bereit` wird nur bei einem fälligen Umzug gefragt. Sagt es nein, wird er um [`TAKT`]
    /// vertagt, Ziel und Streifen bleiben. Sonst hängt alles nur von Ort und Schritt ab, wer
    /// die Antworten von `bereit` aufzeichnet, bekommt denselben Lauf wieder.
    pub fn folgen(
        &mut self,
        spieler: Vec2,
        darf: bool,
        nr: u64,
        bereit: impl FnOnce(&Umzug) -> bool,
    ) -> Option<Umzug> {
        if let Some(u) = &mut self.geplant {
            if nr < u.ab_schritt {
                return None;
            }
            if !bereit(u) {
                u.ab_schritt = (nr + 1).next_multiple_of(TAKT);
                self.vertagt += u.ab_schritt - nr;
                return None;
            }
            let u = *u;
            self.vertagt = 0;
            self.geplant = None;
            self.zuletzt = Some(nr);
            self.ecke = u.nach;
            return Some(u);
        }
        if !darf || self.zuletzt.is_some_and(|z| nr < z + PAUSE) {
            return None;
        }
        let weg = spieler - self.mitte();
        let schritt = if weg.abs().max_element() > SPRUNG {
            (weg / UMZUG).round().as_ivec2()
        } else {
            IVec2::new(seite(weg.x), seite(weg.y))
        };
        if schritt != IVec2::ZERO {
            self.geplant = Some(Umzug {
                ab_schritt: (nr + VORLAUF).next_multiple_of(TAKT),
                von: self.ecke,
                nach: self.ecke + schritt,
            });
        }
        None
    }
}

fn seite(weg: f32) -> i32 {
    i32::from(weg > SPIEL) - i32::from(weg < -SPIEL)
}
