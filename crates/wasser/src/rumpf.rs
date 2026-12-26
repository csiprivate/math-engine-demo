//! Hohlräume von Schiffen: Dort wird kein Meer gezeichnet, und ein Auge darin richtet sich
//! nach dem Wasser im Rumpf statt nach der See.

use glam::{Vec2, Vec3, Vec4};
use grafik::{Geraet, wgpu};
use kern::raum::Vektor;
use schwimmkoerper::{traeger::Traegerlage, trocken::Trockenraum};
use szene::BildDaten;

/// Das Innere eines Schiffs in diesem Bild.
#[derive(Clone, Copy, Debug)]
pub struct Rumpf<'a> {
    pub raum: &'a Trockenraum,
    pub lage: Traegerlage,
    /// Spiegel darin in den Achsen des Schiffs: Unter Wasser liegt `p` mit
    /// `dot(xyz, p) < w`.
    pub spiegel: Vec4,
    /// So hoch über dem Deck hält das Schanzkleid das Meer ab, in m. 0, wenn das Deck
    /// überflutet ist oder das Schiff keines hat.
    pub bord: f32,
}

/// Wasser am Auge, wie `auge_stand` in `unterwasser.wgsl`: Höhe des Spiegels, seine
/// Neigung in x und z, Grund.
pub(crate) type Augenstand = [f32; 4];

const OHNE_WASSER: Augenstand = [-1000.0, 0.0, 0.0, 0.0];
/// Ein Grund so hoch heisst: Das Auge ist in einem Schiff, siehe `auge_im_schiff`.
const IM_SCHIFF: f32 = 1e6;

/// So klingt das Schwappen ab, in s.
const ABKLINGEN: f32 = 6.0;

/// Ebene und Schwappen eines Schiffs wie `Rumpfspiegel` in rumpfspiegel.wgsl.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spiegelstand {
    /// Weitester Ausschlag am Rand in m, klingt langsam ab.
    ausschlag: f32,
    /// Ausschläge längs und quer in diesem Bild und ihre Wellenzahlen.
    schwapp: [f32; 4],
}

impl Spiegelstand {
    /// Der Flutraum lässt seinen Spiegel der Schwere nachlaufen. So weit er von der
    /// Waagrechten abweicht, so stark schwappt das Wasser hin und her.
    fn folgen(&mut self, r: &Rumpf<'_>, zeit: f32, dt: f32) {
        let zeilen = r.raum.lage(&r.lage, 0).zeilen;
        let s = r.spiegel;
        let quer = |i: usize| zeilen[0][i] * s.x + zeilen[1][i] * s.y + zeilen[2][i] * s.z;
        let schief = quer(0).hypot(quer(2));
        let [lang, breit] = [0, 1].map(|i| {
            #[expect(clippy::cast_precision_loss)]
            let felder = (r.raum.zahl[i] - 1) as f32;
            (felder * r.raum.schritt[i]).max(0.5)
        });
        let neu = (0.25 * schief * breit).min(0.15);
        self.ausschlag = (self.ausschlag * (-dt / ABKLINGEN).exp()).max(neu);
        // Eigenschwingung flachen Wassers von rund 0,5 m Tiefe zwischen zwei Wänden.
        let zahl = [lang, breit].map(|l| std::f32::consts::PI / l);
        let [w0, w1] = zahl.map(|k| (9.81 * k * (0.5 * k).tanh()).sqrt());
        self.schwapp = [
            0.6 * self.ausschlag * (w0 * zeit).cos(),
            self.ausschlag * (w1 * zeit + 1.3).cos(),
            zahl[0],
            zahl[1],
        ];
    }
}

impl Rumpf<'_> {
    /// Ort und Halbmesser von oben gesehen, in m
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn umkreis(&self) -> (Vec2, f32) {
        let (o, r) = (self.lage.ursprung, self.raum);
        let ecke = Vec2::from(r.ecke);
        let zahl = Vec2::from(r.zahl.map(|n| n as f32));
        let weit = ecke.abs().max((ecke + zahl * Vec2::from(r.schritt)).abs());
        (Vec2::new(o.x as f32, o.z as f32), weit.length())
    }

    /// `None`, wenn das Auge ausserhalb liegt.
    /// `schwapp` wie in [`Spiegelstand`].
    fn am_auge(&self, auge: Vec3, schwapp: [f32; 4]) -> Option<Augenstand> {
        let l = self.raum.lage(&self.lage, 0);
        let zeilen = l.zeilen.map(Vec4::from);
        let q = zeilen.map(|z| z.dot(auge.extend(1.0)));
        let innen = Vektor::neu(q[0].into(), q[1].into(), q[2].into());
        if !self.raum.enthaelt(innen) {
            // An Deck hält das Schanzkleid das Meer ab, auch wenn es daneben höher steht.
            let trocken = self.bord > 0.0 && self.raum.ueber_deck(innen).is_some();
            return trocken.then_some(OHNE_WASSER);
        }
        // Dieselbe Ebene in den Achsen der Szene, die Zeilen sind die Achsen des Schiffs.
        let s = self.spiegel;
        let e = zeilen[0] * s.x + zeilen[1] * s.y + zeilen[2] * s.z;
        // Liegt das Schiff auf der Seite, folgt der Spiegel träge. Steht er fast
        // senkrecht, gibt es über dem Auge keine Höhe mehr.
        if e.y < 0.1 || s.w < -1e8 {
            return Some(OHNE_WASSER);
        }
        // Dasselbe Schwappen wie `rumpf_schwapp` im Bild, sonst laege die Wasserlinie auf
        // der Linse neben der Fläche.
        let n = s.truncate();
        let mitte = [0, 1].map(|i| {
            #[expect(clippy::cast_precision_loss)]
            let felder = (self.raum.zahl[i] - 1) as f32;
            self.raum.ecke[i] + 0.5 * felder * self.raum.schritt[i]
        });
        let ab = Vec3::from_array(q) - Vec3::new(mitte[0], 0.0, mitte[1]);
        let a = (Vec3::X - n * n.x).normalize();
        let b = a.cross(n);
        let [w0, w1] = [schwapp[2] * ab.dot(a), schwapp[3] * ab.dot(b)];
        let hub = schwapp[0] * w0.sin() + schwapp[1] * w1.sin();
        let steil =
            a * (schwapp[0] * schwapp[2] * w0.cos()) + b * (schwapp[1] * schwapp[3] * w1.cos());
        let steil = zeilen[0] * steil.x + zeilen[1] * steil.y + zeilen[2] * steil.z;
        let hoch = (s.w + hub - e.w - e.x * auge.x - e.z * auge.z) / e.y;
        Some([
            hoch,
            (steil.x - e.x) / e.y,
            (steil.z - e.z) / e.y,
            IM_SCHIFF,
        ])
    }
}

/// Eine Lage wie `Trockenlage` in `trocken.wgsl`, als Bits.
type Lage = [[u32; 4]; 5];

/// Höhe des Schanzkleids in mm über dem Bit für gültig, wie `Trockenlage` in `trocken.wgsl`.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn mit_bord([x, z, ab, gilt]: [u32; 4], bord: f32) -> [u32; 4] {
    [x, z, ab, gilt | (((bord.max(0.0) * 1000.0) as u32) << 1)]
}

pub(crate) struct Ruempfe {
    pub lagen: wgpu::Buffer,
    pub grenzen: wgpu::Buffer,
    pub spiegel: wgpu::Buffer,
    /// So viele Plätze vom ersten an muss zeichnen, wer das Wasser darin zeigt.
    pub nasse: u32,
    staende: Vec<Spiegelstand>,
    raeume: Vec<Trockenraum>,
    leer: bool,
    /// Wo jedes Schiff liegt und wie weit es reicht, in m
    orte: Vec<(Vec2, f32)>,
    /// Gesetzt, wenn das Auge in einem Rumpf liegt.
    pub auge: Option<Augenstand>,
}

impl Ruempfe {
    pub fn neu(g: &Geraet) -> Self {
        let lagen = g.speicher("Rümpfe", size_of::<Lage>() as u64);
        g.schreiben(&lagen, &[Lage::default()]);
        Self {
            lagen,
            grenzen: g.speicher("Rümpfe Tafel", 8),
            spiegel: g.speicher("Rümpfe Spiegel", 32),
            nasse: 0,
            staende: Vec::new(),
            raeume: Vec::new(),
            leer: true,
            orte: Vec::new(),
            auge: None,
        }
    }

    /// Ob ein Schiff dem Quadrat um `mitte` näher kommt als `abstand`, in m
    pub fn nahe(&self, mitte: Vec2, halb: f32, abstand: f32) -> bool {
        self.orte.iter().any(|(ort, r)| {
            let weg = ((*ort - mitte).abs() - halb).max(Vec2::ZERO);
            weg.length() < r + abstand
        })
    }

    pub fn setzen(&mut self, g: &Geraet, ruempfe: &[Rumpf<'_>], bild: &BildDaten) {
        let (auge, zeit) = (bild.auge_zeit.truncate(), bild.auge_zeit.w);
        self.nasse = 0;
        self.auge = None;
        self.orte.clear();
        self.orte.extend(ruempfe.iter().map(Rumpf::umkreis));
        if ruempfe.is_empty() && self.leer {
            return;
        }
        self.leer = ruempfe.is_empty();
        if !ruempfe.iter().map(|r| r.raum).eq(&self.raeume) {
            self.raeume = ruempfe.iter().map(|r| r.raum.clone()).collect();
            let tafel: Vec<[f32; 2]> = (self.raeume.iter())
                .flat_map(|r| {
                    let steht: Vec<_> = r.steht.iter().map(|s| [*s, 0.0]).collect();
                    [&r.grenzen[..], &r.deck[..], &steht[..]].concat()
                })
                .collect();
            self.grenzen = g.speicher("Rümpfe Tafel", (size_of_val(&tafel[..]) as u64).max(8));
            g.schreiben(&self.grenzen, &tafel);
            // Hinter dem letzten Schiff endet die Liste mit einem leeren Platz.
            let platz = (ruempfe.len() + 1) * size_of::<Lage>();
            self.lagen = g.speicher("Rümpfe", platz as u64);
            self.spiegel = g.speicher("Rümpfe Spiegel", 32 * ruempfe.len().max(1) as u64);
            self.staende = vec![Spiegelstand::default(); ruempfe.len()];
        }
        let mut ab = 0;
        let mut lagen: Vec<Lage> = Vec::with_capacity(ruempfe.len() + 1);
        for r in ruempfe {
            let l = r.raum.lage(&r.lage, ab);
            let [a, b, c] = l.zeilen;
            lagen.push([
                a.map(f32::to_bits),
                b.map(f32::to_bits),
                c.map(f32::to_bits),
                l.ecke_je.map(f32::to_bits),
                mit_bord(l.zahl_ab, r.bord),
            ]);
            ab += 3 * r.raum.zahl[0] * r.raum.zahl[1];
        }
        lagen.push(Lage::default());
        g.schreiben(&self.lagen, &lagen);
        let nass = |r: &Rumpf<'_>| r.spiegel.w > -1e8;
        for (r, stand) in ruempfe.iter().zip(&mut self.staende) {
            if nass(r) {
                stand.folgen(r, zeit, bild.sonne_dt.w);
            }
        }
        self.auge = (ruempfe.iter().zip(&self.staende))
            .find_map(|(r, stand)| r.am_auge(auge, stand.schwapp));
        let Some(letztes) = ruempfe.iter().rposition(nass) else {
            return;
        };
        self.nasse = u32::try_from(letztes + 1).unwrap_or(0);
        let mut spiegel: Vec<[[f32; 4]; 2]> = Vec::with_capacity(ruempfe.len());
        for (r, stand) in ruempfe.iter().zip(&self.staende) {
            spiegel.push([r.spiegel.to_array(), stand.schwapp]);
        }
        g.schreiben(&self.spiegel, &spiegel);
    }
}
