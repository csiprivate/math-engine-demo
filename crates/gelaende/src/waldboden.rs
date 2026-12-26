//! Was im Wald auf dem Boden liegt: wie dick das Laub, wie feucht und wie weit zersetzt.
//!
//! Alle fragen dasselbe Feld, das gemalte Laub im Shader, die Blätter als Körper und wer
//! sonst wissen will, worauf er steht. Es folgt aus Gelände und Bäumen und nicht aus
//! Rauschen: Mulden sammeln Laub und Wasser, Kuppen, Rinnen und Pfade sind blank, vor
//! Stämmen staut es sich. Regeln nach `gestein-boden.md` 2.15, Zahlen geschätzt.
//!
//! Drei Stufen liegen ineinander, jede mit [`N`] mal [`N`] Zellen. Die feinste reicht
//! 64 m weit, dahinter wird es gröber. Zusammen sind das 3 MB.

use crate::{
    gitter::zeilenweise,
    kronen::Kronendach,
    zufall::{lagen, weich},
    zulauf::Zulauf,
};
use glam::{DVec2, Vec2, Vec4};

/// Zellen je Kante einer Stufe
pub const N: usize = 512;
/// Zellweite je Stufe in m
pub const WEITEN: [f64; 3] = [0.25, 2.0, 8.0];
/// Rand in Zellen, damit jede Zelle ihre Umgebung kennt
const RAND: usize = 24;
/// Wie weit Kuppen und Mulden für das Laub reichen, in m: Buckel und Wellen.
const UMGEBUNG: [f64; 2] = [1.5, 5.0];
/// So viel über oder unter der Umgebung gilt als volle Mulde oder Kuppe, in m.
const AUSSCHLAG: [f32; 2] = [0.025, 0.06];
/// Ab hier gehört ein Ort zur nächsten Stufe, als Anteil der halben Kante.
const UEBERGANG: [f32; 2] = [0.75, 0.97];

/// Alle Werte von 0 bis 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lage {
    /// Laub: 0 blank, 0,5 gewöhnliche Streu, 1 dicke Lage in einer Mulde
    pub dicke: f32,
    /// Dauernd feucht, ohne den Regen von heute
    pub feuchte: f32,
    /// Halb zersetztes Laub unter dem frischen
    pub zersetzt: f32,
    pub zweige: f32,
}

impl Lage {
    /// Gilt hinter der gröbsten Stufe.
    pub const FERN: Self = Self {
        dicke: 0.55,
        feuchte: 0.40,
        zersetzt: 0.40,
        zweige: 0.25,
    };

    /// Anteil der gewöhnlichen Blätter, die hier als Körper liegen. Im Shader steht
    /// dieselbe Stufe in `erd_laub`.
    #[must_use]
    pub fn blattdichte(self) -> f32 {
        weich(0.08, 0.62, self.dicke)
    }

    /// Anteil der Zweige, die hier liegen, wie `stoff_moder_auf` ihn malt. Unter Kronen
    /// ohne Hindernis sind es rund 0,3.
    #[must_use]
    pub fn zweigdichte(self) -> f32 {
        (1.15 * self.zweige).min(1.0)
    }

    fn aus(v: Vec4) -> Self {
        let [dicke, feuchte, zersetzt, zweige] = v.to_array();
        Self {
            dicke,
            feuchte,
            zersetzt,
            zweige,
        }
    }

    fn vektor(self) -> Vec4 {
        Vec4::new(self.dicke, self.feuchte, self.zersetzt, self.zweige)
    }
}

/// Woran Laub hängen bleibt und wo keines liegt.
#[derive(Clone, Debug, Default)]
pub struct Hindernisse {
    /// Mitte und Halbmesser der Stammfüsse
    pub fuesse: Vec<(Vec2, f32)>,
    /// Enden und Halbmesser liegender Stämme
    pub liegt: Vec<(Vec2, Vec2, f32)>,
    /// Dasselbe für jedes Stück Wurzel an der Oberfläche. Das dürfen Zehntausende sein.
    pub wurzeln: Vec<(Vec2, Vec2, f32)>,
    /// Rinnen und Pfützen rund um die Mitte. Ohne rechnet jede Stufe den Wasserlauf aus
    /// ihren eigenen Höhen und weiss nicht, was von ausserhalb kommt.
    pub zulauf: Option<Zulauf>,
    /// Begangener Pfad als Linienzug
    pub pfad: Vec<Vec2>,
}

/// Fertig gerechnetes Feld.
pub struct Waldboden {
    mitte: DVec2,
    stufen: Vec<Vec<[u8; 4]>>,
}

impl Waldboden {
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "Laden: Waldboden der Welt")]
    pub fn neu(
        hoehe: &(dyn Fn(DVec2) -> f64 + Sync),
        dach: Option<&dyn Kronendach>,
        hier: &Hindernisse,
        mitte: DVec2,
    ) -> Self {
        // Das Ordnen nach Höhe läuft auf einem Kern, darum alle Stufen zugleich.
        let stufen = std::thread::scope(|s| {
            let stufe = |weite| s.spawn(move || stufe(hoehe, dach, hier, mitte, weite));
            WEITEN
                .map(stufe)
                .map(|f| f.join().expect("Waldboden rechnet durch"))
                .into()
        });
        Self { mitte, stufen }
    }

    #[must_use]
    pub fn mitte(&self) -> DVec2 {
        self.mitte
    }

    /// Dicke, Feuchte, Zersetzung und Zweige je Zelle, je Stufe zeilenweise.
    #[must_use]
    pub fn stufen(&self) -> &[Vec<[u8; 4]>] {
        &self.stufen
    }

    /// Dieselbe Rechnung wie `waldboden_bei` im Shader.
    #[must_use]
    pub fn bei(&self, p: DVec2) -> Lage {
        let (mut summe, mut rest) = (Vec4::ZERO, 1.0);
        for (werte, weite) in self.stufen.iter().zip(WEITEN) {
            let q = ((p - self.mitte) / (0.5 * N as f64 * weite)).as_vec2();
            let weit = q.abs().max_element();
            let t = rest * (1.0 - weich(UEBERGANG[0], UEBERGANG[1], weit));
            if t > 0.0 {
                summe += t * mischen(werte, q);
                rest -= t;
            }
        }
        Lage::aus(summe + rest * Lage::FERN.vektor())
    }
}

/// Zwischen vier Zellmitten gemischt, `q` von -1 bis 1.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn mischen(werte: &[[u8; 4]], q: Vec2) -> Vec4 {
    let z = (0.5 * (q + 1.0) * N as f32 - 0.5).clamp(Vec2::ZERO, Vec2::splat(N as f32 - 1.001));
    let (i, f) = (z.floor(), z.fract());
    let bei = |x: usize, y: usize| {
        Vec4::from(werte[(i.y as usize + y) * N + i.x as usize + x].map(f32::from)) / 255.0
    };
    let zeile = |y| bei(0, y).lerp(bei(1, y), f.x);
    zeile(0).lerp(zeile(1), f.y)
}

/// Höhen einer Stufe samt Rand.
struct Hoehen {
    werte: Vec<f32>,
    weite: f64,
}

const BREIT: usize = N + 2 * RAND;

impl Hoehen {
    fn bei(&self, i: usize, j: usize) -> f32 {
        self.werte[j * BREIT + i]
    }

    /// Wie tief der Ort unter seiner Umgebung liegt, -1 Kuppe bis 1 Mulde.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn mulde(&self, i: usize, j: usize) -> f32 {
        let teil = |umgebung: f64, ausschlag: f32| {
            let s = ((umgebung / self.weite).round() as usize).clamp(1, RAND);
            // Schräg liegen die Nachbarn etwas näher, damit der Kreis rund bleibt.
            let k = ((0.7 * s as f64).round() as usize).max(1);
            let ringsum = self.bei(i + s, j)
                + self.bei(i - s, j)
                + self.bei(i, j + s)
                + self.bei(i, j - s)
                + self.bei(i + k, j + k)
                + self.bei(i - k, j + k)
                + self.bei(i + k, j - k)
                + self.bei(i - k, j - k);
            // In groben Stufen reicht der Vergleich weiter, dort zählt mehr als volle Mulde.
            let mehr = (s as f64 * self.weite / umgebung) as f32;
            ((0.125 * ringsum - self.bei(i, j)) / (ausschlag * mehr * mehr)).clamp(-1.0, 1.0)
        };
        0.4 * teil(UMGEBUNG[0], AUSSCHLAG[0]) + 0.6 * teil(UMGEBUNG[1], AUSSCHLAG[1])
    }

    /// Gefälle bergauf, m je m
    #[expect(clippy::cast_possible_truncation)]
    fn bergauf(&self, i: usize, j: usize) -> Vec2 {
        let s = ((0.5 / self.weite).round() as usize).max(1);
        let quer = |a: f32, b: f32| (a - b) / (2.0 * s as f64 * self.weite) as f32;
        Vec2::new(
            quer(self.bei(i + s, j), self.bei(i - s, j)),
            quer(self.bei(i, j + s), self.bei(i, j - s)),
        )
    }

    /// Fläche in m², deren Regen durch jede Zelle läuft. Jede Zelle gibt an alle tieferen
    /// Nachbarn ab, dem steileren mehr. Nur einer bekäme Rinnen in acht Richtungen.
    #[expect(clippy::cast_possible_truncation)]
    fn zusammenlauf(&self) -> Vec<f32> {
        let mut folge: Vec<u32> = (0..self.werte.len() as u32).collect();
        folge.sort_unstable_by(|a, b| self.werte[*b as usize].total_cmp(&self.werte[*a as usize]));
        let mut flaeche = vec![(self.weite * self.weite) as f32; self.werte.len()];
        for k in folge {
            let (i, j) = (k as usize % BREIT, k as usize / BREIT);
            if i == 0 || j == 0 || i + 1 == BREIT || j + 1 == BREIT {
                continue;
            }
            let hier = self.bei(i, j);
            let mut ab = [0.0_f32; 9];
            for (n, a) in ab.iter_mut().enumerate() {
                let fall = hier - self.bei(i + n % 3 - 1, j + n / 3 - 1);
                if fall > 0.0 {
                    let schraeg = n % 2 == 0;
                    *a = (fall * if schraeg { 0.707 } else { 1.0 }).powf(1.5);
                }
            }
            let summe: f32 = ab.iter().sum();
            if summe <= 0.0 {
                continue;
            }
            for (n, a) in ab.iter().enumerate().filter(|(_, a)| **a > 0.0) {
                flaeche[(j + n / 3 - 1) * BREIT + i + n % 3 - 1] += flaeche[k as usize] * a / summe;
            }
        }
        flaeche
    }
}

fn stufe(
    hoehe: &(dyn Fn(DVec2) -> f64 + Sync),
    dach: Option<&dyn Kronendach>,
    hier: &Hindernisse,
    mitte: DVec2,
    weite: f64,
) -> Vec<[u8; 4]> {
    let ort = |i: usize, j: usize| {
        mitte + (DVec2::new(i as f64, j as f64) + 0.5 - 0.5 * BREIT as f64) * weite
    };
    let mut werte = vec![0.0; BREIT * BREIT];
    zeilenweise(&mut werte, BREIT, |j, zeile| {
        for (i, w) in zeile.iter_mut().enumerate() {
            #[expect(clippy::cast_possible_truncation)]
            let h = hoehe(ort(i, j)) as f32;
            *w = h;
        }
    });
    let hoehen = Hoehen { werte, weite };
    let wasser = hoehen.zusammenlauf();
    // Nur die feinste Stufe liegt ganz im Fenster.
    let genau = hier.zulauf.as_ref().filter(|_| weite <= WEITEN[0]);
    let kacheln = Kacheln::neu(hier);
    let mut aus = vec![[0; 4]; N * N];
    zeilenweise(&mut aus, N, |j, zeile| {
        for (i, w) in zeile.iter_mut().enumerate() {
            let (a, b) = (i + RAND, j + RAND);
            let p = ort(a, b);
            let umfeld = Umfeld {
                mulde: hoehen.mulde(a, b),
                bergauf: hoehen.bergauf(a, b),
                wasser: genau.map_or(wasser[b * BREIT + a], |z| z.flaeche.linear(p)),
                pfuetze: genau.map_or(0.0, |z| z.pfuetze.linear(p)),
                krone: dach.map_or(1.0, |d| d.deckung(p)),
            };
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            *w = regel(p, &umfeld, &kacheln).vektor().to_array().map(byte);
        }
    });
    aus
}

struct Umfeld {
    mulde: f32,
    bergauf: Vec2,
    wasser: f32,
    /// So tief steht hier nach starkem Regen das Wasser, in m.
    pfuetze: f32,
    krone: f32,
}

/// Aus Gelände und Bäumen, was am Ort liegt.
fn regel(p: DVec2, u: &Umfeld, hier: &Kacheln) -> Lage {
    let q = p.as_vec2();
    let steil = u.bergauf.length();
    let nahe = hier.bei(q, u.bergauf);
    // Nur der Rand der Flecken franst aus, wo sie liegen, sagt das Gelände.
    let zacken = lagen(p, 1.1, 2, 0xd1);
    let mulde = (u.mulde + 0.25 * zacken).clamp(-1.0, 1.0);
    // In der Rinne nimmt das Wasser alles mit, an ihrem Rand bleibt es liegen.
    let rinne = weich(3.2, 5.0, u.wasser.max(0.01).ln() + 0.5 * zacken) * weich(0.02, 0.06, steil);
    // Der Pfad ist nicht überall gleich breit, Blätter wehen hinein.
    let pfad = weich(0.15, 0.75, nahe.pfad + 0.45 * lagen(p, 1.7, 2, 0xd2));
    let blank = 1.0 - (1.0 - rinne) * (1.0 - 0.9 * pfad);
    let rutscht = weich(0.6, 1.2, steil);
    let dicke = u.krone.max(0.25)
        * (0.50 + 0.42 * mulde + 0.45 * nahe.stau)
        * (1.0 - 0.92 * blank)
        * (1.0 - 0.8 * rutscht);
    // Wo Wasser steht, bleibt es am längsten nass.
    let steht = weich(0.004, 0.05, u.pfuetze);
    let feuchte = 0.30 + 0.40 * steht + 0.45 * mulde + 0.12 * u.krone + 0.35 * rinne + 0.15 * nahe.stau
        // Festgetreten trocknet der Boden langsamer.
        + 0.15 * pfad
        - 0.25 * weich(0.2, 0.7, steil);
    let dicke = dicke.clamp(0.0, 1.0);
    let feuchte = feuchte.clamp(0.0, 1.0);
    Lage {
        dicke,
        feuchte,
        // Zerfall braucht beides, Wasser und eine Lage, die es hält.
        zersetzt: (1.5 * feuchte * (0.25 + dicke)).min(1.0) * (1.0 - 0.7 * blank),
        zweige: u.krone * (0.18 + 0.20 * dicke + 0.6 * nahe.stau) * (1.0 - 0.8 * blank),
    }
}

/// Kantenlänge einer Kachel für die Suche in m, grösser als jede Reichweite.
const KACHEL: f32 = 4.0;
/// So weit bergauf staut sich Laub an einem Hindernis, in m.
const STAU: f32 = 0.9;
/// So weit neben einer Wurzel bleibt Laub liegen, in m.
const TASCHE: f32 = 0.45;

struct Nahes {
    stau: f32,
    pfad: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Was {
    Stamm,
    Wurzel,
    Pfad,
}

/// Hindernisse als Strecken mit Halbmesser, nach Kacheln geordnet.
struct Kacheln {
    strecken: Vec<(Vec2, Vec2, f32, Was)>,
    felder: std::collections::HashMap<(i32, i32), Vec<u32>>,
}

impl Kacheln {
    fn neu(h: &Hindernisse) -> Self {
        let fuesse = h.fuesse.iter().map(|&(m, r)| (m, m, r, Was::Stamm));
        let liegt = h.liegt.iter().map(|&(a, b, r)| (a, b, r, Was::Stamm));
        let pfad = h.pfad.windows(2).map(|w| (w[0], w[1], 0.0, Was::Pfad));
        let wurzeln = h.wurzeln.iter().map(|&(a, b, r)| (a, b, r, Was::Wurzel));
        let strecken: Vec<_> = fuesse.chain(liegt).chain(pfad).chain(wurzeln).collect();
        let mut felder: std::collections::HashMap<_, Vec<u32>> = Default::default();
        for (nr, (a, b, r, was)) in (0..).zip(&strecken) {
            let weit = r + if *was == Was::Wurzel { TASCHE } else { 1.5 };
            let von = ((a.min(*b) - weit) / KACHEL).floor().as_ivec2();
            let bis = ((a.max(*b) + weit) / KACHEL).floor().as_ivec2();
            for y in von.y..=bis.y {
                for x in von.x..=bis.x {
                    felder.entry((x, y)).or_default().push(nr);
                }
            }
        }
        Self { strecken, felder }
    }

    fn bei(&self, p: Vec2, bergauf: Vec2) -> Nahes {
        let mut n = Nahes {
            stau: 0.0,
            pfad: 0.0,
        };
        let k = (p / KACHEL).floor().as_ivec2();
        let steil = weich(0.02, 0.15, bergauf.length());
        let mut taschen = 0.0;
        for &nr in self.felder.get(&(k.x, k.y)).into_iter().flatten() {
            let (a, b, r, was) = self.strecken[nr as usize];
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let weg = p - (a + t * ab);
            let d = weg.length() - r;
            if was == Was::Wurzel {
                // Zwischen Wurzeln bilden sich Taschen, je höher und dichter sie stehen,
                // desto mehr bleibt darin liegen.
                taschen += (7.0 * r).min(0.6) * (1.0 - weich(0.0, TASCHE, d));
            } else if was == Was::Pfad {
                n.pfad = n.pfad.max(1.0 - weich(0.05, 0.95, d));
                // Was die Tritte wegschieben, liegt daneben.
                n.stau = n
                    .stau
                    .max(0.35 * weich(0.5, 0.9, d) * (1.0 - weich(0.9, 1.4, d)));
            } else {
                // Bergauf staut es sich, talwärts liegt weniger. In der Ebene ringsum wenig.
                let seite = weg.normalize_or_zero().dot(bergauf.normalize_or_zero());
                let menge = 0.45 + steil * 0.75 * seite;
                n.stau = n.stau.max(menge.max(0.0) * (1.0 - weich(0.0, STAU, d)));
            }
        }
        n.stau = n.stau.max(0.8 * (1.0 - (-taschen).exp()));
        n
    }
}
