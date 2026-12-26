//! Kielwasser fahrender Schiffe. Aus ihrer Bahn entsteht je Bild ein Fenster mit
//! Wellen, geglättetem Wasser und Schaum, siehe `kielwasser.wgsl`.
//!
//! Das Fenster folgt dem Schiff, das der Kamera am nächsten ist. Andere Schiffe
//! stehen darin, soweit sie hineinfahren. Einen eigenen Zustand auf der Karte
//! gibt es nicht: Gleiche Bahn, gleiches Bild.

use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};

use kern::zeit::Schritt;

use crate::{
    gischt::{Gischt, TROPFENPLATZ_WGSL},
    rechner::Rechner,
};

/// Zellen je Kante und Kante des Fensters in m.
const N: u32 = 384;
pub const KANTE: f32 = 96.0;
/// So lange merkt sich das Wasser ein Schiff, in s.
const DAUER: f32 = 40.0;
/// Abstand der Punkte einer Bahn in s.
const TAKT: f32 = 1.0;
/// Das Schiff selbst, dazu ein Punkt je [`TAKT`] und der älteste.
const PUNKTE: usize = 42;
/// Mehr Schiffe zeichnen kein Kielwasser.
const SCHIFFE: usize = 4;

/// Ein Schiff in diesem Schritt, Ort und Richtung als `[x, z]` der Szene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fahrt {
    /// Mitte der Wasserlinie.
    pub ort: Vec2,
    pub voraus: Vec2,
    /// Fahrt voraus durchs Wasser in m/s.
    pub tempo: f32,
    /// Länge und Breite in der Wasserlinie und Tiefgang in m.
    pub masse: [f32; 3],
    /// Halbe Breite der Wasserlinie in m, gleichmässig vom Bug zum Heck. Daran
    /// legen sich Bugwelle und Schaum an.
    pub umriss: Umriss,
    /// Höhe des Wassers am Steven in m und wie schnell er eintaucht, in m/s. Beim
    /// Auftauchen negativ. Daraus entsteht das Spritzwasser am Bug.
    pub bug: [f32; 2],
}

pub type Umriss = [f32; 8];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Punkt {
    ort: [f32; 2],
    voraus: [f32; 2],
    alter: f32,
    tempo: f32,
    frei: [f32; 2],
}

/// Weg eines Schiffs in den letzten Sekunden. Wer das Schiff rechnet, führt sie.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bahn {
    masse: [f32; 3],
    umriss: Umriss,
    bug: [f32; 2],
    /// Der jüngste Punkt zuerst, er fährt mit dem Schiff mit.
    punkte: Vec<Punkt>,
}

impl Bahn {
    pub fn schritt(&mut self, f: &Fahrt, dt: f32) {
        self.masse = f.masse;
        self.umriss = f.umriss;
        self.bug = f.bug;
        let voraus = f.voraus.normalize_or(Vec2::X);
        let neu = |tempo| Punkt {
            ort: f.ort.into(),
            voraus: voraus.into(),
            tempo,
            ..Punkt::default()
        };
        let Some(jetzt) = self.punkte.first().copied() else {
            self.punkte = vec![neu(f.tempo.max(0.0)); 2];
            return;
        };
        // Versetzt oder geladen: Die alte Bahn führt nicht hierher.
        if Vec2::from(jetzt.ort).distance(f.ort) > 5.0 {
            self.punkte.clear();
            return self.schritt(f, dt);
        }
        for p in &mut self.punkte[1..] {
            p.alter += dt;
        }
        // Wellen wippen am Schiff, das Kielwasser folgt der mittleren Fahrt.
        let tempo = jetzt.tempo + (f.tempo.max(0.0) - jetzt.tempo) * (dt / 0.8).min(1.0);
        self.punkte[0] = neu(tempo);
        if self.punkte[1].alter >= TAKT {
            self.punkte.insert(1, neu(tempo));
        }
        // Der letzte Punkt bleibt, bis auch sein Vorgänger zu alt ist.
        while self.punkte.len() > PUNKTE || self.punkte.len() > 2 && self.vorletzter() > DAUER {
            self.punkte.pop();
        }
    }

    fn vorletzter(&self) -> f32 {
        self.punkte[self.punkte.len() - 2].alter
    }

    /// Hat das Schiff in dieser Zeit Fahrt gemacht?
    fn sichtbar(&self) -> bool {
        self.punkte.iter().any(|p| p.tempo > 0.35)
    }

    /// Mitte des Fensters. Das meiste liegt hinter dem Schiff.
    fn mitte(&self) -> Vec2 {
        let p = self.punkte[0];
        Vec2::from(p.ort) - Vec2::from(p.voraus) * (0.5 * KANTE - 18.0)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Schiffsdaten {
    mass: [f32; 4],
    umriss: Umriss,
    bug: [f32; 4],
    punkte: [Punkt; PUNKTE],
}

/// Entspricht `Fenster` in `kielwasser.wgsl` und `kielwasser_lesen.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Fenster {
    mitte: [f32; 2],
    kante: f32,
    /// 0, solange kein Schiff fährt. Dann liest auch niemand das Feld.
    schiffe: u32,
    /// Ort und Länge jedes Schiffs, damit nur Strahlen in seiner Nähe es suchen.
    orte: [[f32; 4]; SCHIFFE],
    /// Ort und Länge der nächsten Schiffe, auch derer vor Anker. Sie nehmen dem Wasser
    /// den Wind.
    lee: [[f32; 4]; SCHIFFE],
}

pub struct Kielwasser {
    /// Trübung durch Luftblasen und die brechende Welle am Bug, je 0 bis 1.
    pub luft: Textur,
    rechner: Rechner,
    gruppe: wgpu::BindGroup,
    pub feld: Textur,
    pub fenster: wgpu::Buffer,
    schiffe: wgpu::Buffer,
    stand: Fenster,
    spritzer: Rechner,
    spritzgruppe: wgpu::BindGroup,
}

fn spritzquelle() -> String {
    quelle() + TROPFENPLATZ_WGSL + include_str!("bugspritzer.wgsl")
}

fn quelle() -> String {
    format!(
        "const PUNKTE = {PUNKTE};\nconst DAUER = {DAUER:?};\n{}",
        include_str!("kielwasser.wgsl")
    )
}

fn schiffsdaten(b: &Bahn) -> Schiffsdaten {
    let mut punkte = [Punkt::default(); PUNKTE];
    let zahl = b.punkte.len().min(PUNKTE);
    punkte[..zahl].copy_from_slice(&b.punkte[..zahl]);
    let [l, w, t] = b.masse;
    #[expect(clippy::cast_precision_loss)]
    let mass = [l, w, t, zahl as f32];
    Schiffsdaten {
        mass,
        umriss: b.umriss,
        bug: [b.bug[0], b.bug[1], 0.0, 0.0],
        punkte,
    }
}

/// Fenster um das Schiff, das der Kamera am nächsten ist, und die Reihenfolge
/// der Schiffe darin.
#[expect(clippy::cast_possible_truncation)]
fn ausrichten<'a>(bahnen: &[&'a Bahn], auge: Vec2) -> (Fenster, Vec<&'a Bahn>) {
    let mut liste: Vec<_> = bahnen
        .iter()
        .copied()
        .filter(|b| !b.punkte.is_empty())
        .collect();
    let weit = |b: &Bahn| Vec2::from(b.punkte[0].ort).distance(auge);
    liste.sort_by(|a, b| weit(a).total_cmp(&weit(b)));
    let orte = |liste: &[&Bahn]| {
        let mut orte = [[0.0; 4]; SCHIFFE];
        for (o, b) in orte.iter_mut().zip(liste) {
            let [x, z] = b.punkte[0].ort;
            *o = [x, z, b.masse[0], 0.0];
        }
        orte
    };
    let lee = orte(&liste);
    liste.retain(|b| b.sichtbar());
    liste.truncate(SCHIFFE);
    let Some(erstes) = liste.first() else {
        let fenster = Fenster {
            lee,
            ..Fenster::default()
        };
        return (fenster, liste);
    };
    // Auf ganze Zellen gerastet, sonst flimmert der Schaum beim Mitfahren.
    #[expect(clippy::cast_precision_loss)]
    let zelle = KANTE / N as f32;
    let fenster = Fenster {
        mitte: ((erstes.mitte() / zelle).round() * zelle).into(),
        kante: KANTE,
        schiffe: liste.len() as u32,
        orte: orte(&liste),
        lee,
    };
    (fenster, liste)
}

impl Kielwasser {
    #[must_use]
    pub fn neu(g: &Geraet, gischt: &Gischt) -> Self {
        let halb = TextureFormat::Rgba16Float;
        let feld = Textur::feld(g, "Kielwasser", N, N, halb);
        let paar = TextureFormat::Rg16Float;
        let luft = Textur::feld(g, "Kielwasser Luft", N, N, paar);
        let fenster = g.uniform::<Fenster>("Kielwasser");
        g.schreiben(&fenster, &[Fenster::default()]);
        let schiffe = g.speicher(
            "Schiffsbahnen",
            (SCHIFFE * size_of::<Schiffsdaten>()) as u64,
        );
        let l = g.layout(
            "Kielwasser",
            &[Art::Uniform, Art::Lesen, Art::Feld(halb), Art::Feld(paar)],
        );
        let m = g.shader("Kielwasser", &[&quelle()]);
        let sl = g.layout(
            "Bugspritzer",
            &[
                Art::Uniform,
                Art::Lesen,
                Art::Feld(halb),
                Art::Feld(paar),
                Art::Schreiben,
                Art::Schreiben,
            ],
        );
        let sm = g.shader("Bugspritzer", &[&spritzquelle()]);
        Self {
            spritzer: Rechner::neu(g, &sm, "spritzen", &[&sl]),
            spritzgruppe: g.gruppe(
                "Bugspritzer",
                &sl,
                &[
                    fenster.as_entire_binding(),
                    schiffe.as_entire_binding(),
                    (&feld).into(),
                    (&luft).into(),
                    gischt.tropfen.as_entire_binding(),
                    gischt.kopf.as_entire_binding(),
                ],
            ),
            rechner: Rechner::neu(g, &m, "kielwasser_rechnen", &[&l]),
            gruppe: g.gruppe(
                "Kielwasser",
                &l,
                &[
                    fenster.as_entire_binding(),
                    schiffe.as_entire_binding(),
                    (&feld).into(),
                    (&luft).into(),
                ],
            ),
            feld,
            luft,
            fenster,
            schiffe,
            stand: Fenster::default(),
        }
    }

    /// Einmal je Bild. Ohne fahrendes Schiff kostet es nichts.
    pub fn setzen(&mut self, g: &Geraet, bahnen: &[&Bahn], auge: Vec2) {
        let (fenster, liste) = ausrichten(bahnen, auge);
        if fenster != self.stand {
            g.schreiben(&self.fenster, &[fenster]);
            self.stand = fenster;
        }
        if !liste.is_empty() {
            let daten: Vec<_> = liste.into_iter().map(schiffsdaten).collect();
            g.schreiben(&self.schiffe, &daten);
        }
    }

    /// Wirft das Spritzwasser von 1/60 s in die Gischt.
    #[expect(clippy::cast_possible_truncation)]
    pub fn spritzen(&self, d: &mut wgpu::ComputePass<'_>, nr: Schritt) {
        if self.stand.schiffe > 0 {
            let saat = [nr.0 as u32, 0, 0, 0];
            self.spritzer
                .starten(d, &[&self.spritzgruppe], saat, [1, 1, self.stand.schiffe]);
        }
    }

    pub fn rechnen(&self, d: &mut wgpu::ComputePass<'_>) {
        if self.stand.schiffe > 0 {
            let n = N / 8;
            self.rechner.starten(d, &[&self.gruppe], [0; 4], [n, n, 1]);
        }
    }
}
