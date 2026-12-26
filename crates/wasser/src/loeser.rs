//! Flachwasserlöser auf versetztem Raster, siehe `loeser.wgsl`.

use crate::{
    rechner::Rechner,
    seegang::{SEEGANG_WGSL, Seegang, TAKTE_PRO_SEKUNDE, UMLAUF},
};
use bytemuck::{Pod, Zeroable};
use glam::{IVec2, Vec2};
use grafik::{Art, Geraet, Zaehlart, Zaehlung, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::waechter::{Angabe, Folge};

/// Teilschritte je Schritt von 1/120 s. Damit gilt mit 64-mm-Zellen die
/// Grenze √(g h) + |u| ≤ 10,6 m/s, das Doppelte dessen, was bei der Vorgabe des Winds
/// in der Bucht vorkommt. Bei schwerer See sind es doppelt so viele, siehe [`FEIN`].
pub const TEILSCHRITTE: u32 = 2;
/// Bit im Wort von [`crate::lange::Randwellen::folgen`], das den Zeitschritt halbiert.
/// Es folgt allein aus dem Seestand, damit überall gleich gerechnet wird.
pub const FEIN: u32 = 1 << 31;

/// Zellen, die verdrängtes Wasser je Schritt weit kommt.
const WEITE: u32 = 6;
/// Schritte zu Beginn, in denen auftauchende Steine Wasser ersetzen statt
/// verdrängen. Fels schreibt sein Hindernisfeld erst im zweiten Schritt.
const ANLAUF: u32 = 12;

/// Entspricht `Werte` in `loeser.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Werte {
    n: u32,
    dx: f32,
    dt: f32,
    manning: f32,
    sickern: f32,
    seegang: u32,
    randtiefe: f32,
    zufluss: u32,
    mitte: Vec2,
    wandert: u32,
    hoehe: f32,
}

/// Felder, die der Löser liest. Alle decken dasselbe Quadrat ab und haben
/// doppelt so viele Zellen je Kante wie das Wasser.
pub struct Untergrund<'a> {
    pub grund: &'a Textur,
    pub sand: &'a Textur,
    /// Oberkante des aufliegenden Steins und Unterkante darüber, wie
    /// `Felder::sohle`.
    pub hindernis: &'a Textur,
    pub feuchte: &'a Textur,
}

pub struct Einstellung<'a> {
    /// Kantenlänge des Gebiets in m.
    pub gebiet: f32,
    /// Rauheit nach Manning in s/m^(1/3).
    pub manning: f32,
    /// Versickerung in trockenen Sand in m/s.
    pub sickern: f32,
    /// Ohne Seegang sind alle vier Ränder Wände.
    pub seegang: bool,
    /// Takte je Teilschritt. Doppelt so grosse Zellen erlauben 2.
    pub takte: u32,
    /// Für ein Bachstück je Wasserzelle: Zufluss in m/s, Spiegel, auf dem sie gehalten wird,
    /// und Spiegel zu Beginn, beide in m und ohne Angabe -1000.
    pub zufluss: Option<&'a Textur>,
    /// Für ein Bachstück je Wasserzelle die Steine über dem Bett, siehe `ueberhang.wgsl`
    pub ueberhang: Option<&'a Textur>,
    pub kacheln: Option<Kachelpuffer<'a>>,
}

/// Wassermenge und Betriebsgrenzen, aus der Grafikkarte zurückgelesen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bilanz {
    /// Wasser im Gebiet in m³, samt dem gerade verdrängten.
    pub bestand: f64,
    /// Zufluss vom Meer minus Versickerung seit Beginn in m³.
    pub quellen: f64,
    /// Grösstes √(g h) + |u| seit Beginn in m/s.
    pub hoechstes_tempo: f32,
    /// Wie oft eine Kante auf die Höchstgeschwindigkeit begrenzt wurde.
    pub begrenzt: u32,
}

pub struct Loeser {
    n: u32,
    dx: f32,
    werte: wgpu::Buffer,
    stand: [Textur; 2],
    quelle: Textur,
    meldung: wgpu::Buffer,
    _begrenzt: Zaehlung,
    schritt: Rechner,
    beginnen: Rechner,
    umziehen: Rechner,
    /// `eigen[i]` liest `stand[i]` und schreibt den anderen.
    eigen: [wgpu::BindGroup; 2],
    fremd: wgpu::BindGroup,
    /// Verdrängtes Wasser, das noch keinen Platz gefunden hat.
    verdraengt: wgpu::Buffer,
    gestiegen: wgpu::Buffer,
    auftrag: wgpu::Buffer,
    wandern: Rechner,
    aufnehmen: Rechner,
    nachhalten: Rechner,
    wandern_gruppen: [wgpu::BindGroup; 2],
    auftrag_gruppe: wgpu::BindGroup,
    leer: wgpu::BindGroup,
    aktuell: usize,
    takt: u32,
    takte: u32,
    anlauf: u32,
    begonnen: bool,
    /// Nur im Bach: rechnet allein die nassen Kacheln.
    auswahl: Option<Auswahl>,
}

/// Nasse Kacheln eines Bachstücks, siehe `kacheln.wgsl`.
struct Auswahl {
    leeren: Rechner,
    waehlen: Rechner,
    einteilen: Rechner,
    schritt: Rechner,
    gruppe: wgpu::BindGroup,
    auftrag: wgpu::Buffer,
    /// Aufrufe seit Beginn
    seit: u32,
}

/// Puffer eines Bachstücks, die auch das Bild liest.
pub struct Kachelpuffer<'a> {
    /// Zähler je Kachel, dahinter die Liste der gerechneten
    pub liste: &'a wgpu::Buffer,
    /// Arbeitsgruppen für den Löser, ab Byte 16 der Auftrag zum Zeichnen
    pub auftrag: &'a wgpu::Buffer,
}
/// Alle so vielen Aufrufe rechnen alle Kacheln. Sonst sähe trockenes Land nie, dass jemand
/// dort gräbt.
const ALLE: u32 = 16;
/// Höchste Zahl der Teilschritte im Bach, wie in `kacheln.wgsl`. Damit darf Wasser 13 m/s
/// schnell werden, das reicht für einen Fall aus 9 m.
const TEILE_MAX: u32 = 8;

impl Loeser {
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn neu(
        g: &Geraet,
        unten: &Untergrund<'_>,
        seegang: &Seegang,
        feld: &Textur,
        e: &Einstellung<'_>,
    ) -> Self {
        let n = feld.textur.width();
        let voll = TextureFormat::Rgba32Float;
        let einzel = TextureFormat::R32Float;
        let dx = e.gebiet / n as f32;
        let werte = g.uniform::<Werte>("Löser");
        g.schreiben(
            &werte,
            &[Werte {
                n,
                dx,
                dt: e.takte as f32 / TAKTE_PRO_SEKUNDE as f32,
                manning: e.manning,
                sickern: e.sickern,
                // Liegt der Rand an Land, steht dort eine Wand.
                seegang: (e.seegang && seegang.rand > 0.0).into(),
                randtiefe: seegang.rand,
                zufluss: e.zufluss.is_some().into(),
                mitte: Vec2::ZERO,
                wandert: 0,
                hoehe: Seegang::HOEHE,
            }],
        );
        let stand =
            ["Wasserstand A", "Wasserstand B"].map(|name| Textur::feld(g, name, n, n, voll));
        let quelle = Textur::feld(g, "Wasserquellen", n, n, einzel);
        let menge = |name| g.speicher(name, u64::from(n) * u64::from(n) * 8);
        let verdraengt = menge("Verdrängtes Wasser");
        let unterwegs = menge("Verdrängtes Wasser unterwegs");
        let gestiegen = g.speicher("Boden gestiegen", u64::from(n) * u64::from(n) * 4);
        let auftrag = g.speicher("Verdrängen Auftrag", 12);
        let offen = g.speicher("Verdrängen offen", 4);
        let meldung = g.speicher("Löser Meldung", 8);
        let eigen_l = g.layout(
            "Löser",
            &[
                Art::Uniform,
                Art::Textur,
                Art::Feld(voll),
                Art::Feld(voll),
                Art::FeldBeides(einzel),
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
                Art::Schreiben,
            ],
        );
        let ohne_liste;
        let liste = if let Some(k) = &e.kacheln {
            k.liste
        } else {
            ohne_liste = g.speicher("Ohne Kacheln", 16);
            &ohne_liste
        };
        let fremd_l = g.layout(
            "Löser Umgebung",
            &[
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Filter,
                Art::Lesen,
                Art::Lesen,
                Art::Textur,
                Art::Textur,
            ],
        );
        let ohne = Textur::feld(g, "Ohne Zufluss", 1, 1, voll);
        let eigen = [0, 1].map(|i: usize| {
            g.gruppe(
                "Löser",
                &eigen_l,
                &[
                    werte.as_entire_binding(),
                    (&stand[i]).into(),
                    (&stand[1 - i]).into(),
                    feld.into(),
                    (&quelle).into(),
                    meldung.as_entire_binding(),
                    verdraengt.as_entire_binding(),
                    auftrag.as_entire_binding(),
                    gestiegen.as_entire_binding(),
                    liste.as_entire_binding(),
                ],
            )
        });
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Löser"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let fremd = g.gruppe(
            "Löser Umgebung",
            &fremd_l,
            &[
                unten.grund.into(),
                unten.sand.into(),
                unten.hindernis.into(),
                unten.feuchte.into(),
                wgpu::BindingResource::Sampler(&filter),
                seegang.puffer.as_entire_binding(),
                seegang.lange.as_entire_binding(),
                e.zufluss.unwrap_or(&ohne).into(),
                e.ueberhang.unwrap_or(&ohne).into(),
            ],
        );
        let m = g.shader("Löser", &[SEEGANG_WGSL, include_str!("loeser.wgsl")]);
        let l = [&eigen_l, &fremd_l];
        let mv = g.shader("Verdrängen", &[include_str!("verdraengen.wgsl")]);
        let wandern_l = g.layout(
            "Verdrängen",
            &[
                Art::FeldBeides(voll),
                Art::Lesen,
                Art::Schreiben,
                Art::Schreiben,
                Art::Lesen,
            ],
        );
        let auswahl = e.kacheln.as_ref().map(|k| {
            let kl = g.layout("Bachkacheln", &[Art::Schreiben, Art::Schreiben]);
            let mk = g.shader("Bachkacheln", &[include_str!("kacheln.wgsl")]);
            Auswahl {
                leeren: Rechner::neu(g, &mk, "leeren", &[&kl]),
                waehlen: Rechner::neu(g, &mk, "waehlen", &[&kl]),
                einteilen: Rechner::neu(g, &mk, "einteilen", &[&kl]),
                schritt: Rechner::neu(g, &m, "schritt_liste", &l),
                gruppe: g.gruppe(
                    "Bachkacheln",
                    &kl,
                    &[k.liste.as_entire_binding(), k.auftrag.as_entire_binding()],
                ),
                auftrag: k.auftrag.clone(),
                seit: 0,
            }
        });
        let auftrag_l = g.layout("Verdrängen Auftrag", &[Art::Schreiben, Art::Schreiben]);
        let leer_l = g.layout("Leer", &[]);
        // Nach einer geraden Zahl Teilschritte liegt der Stand immer in Feld A.
        const { assert!(TEILSCHRITTE.is_multiple_of(2)) };
        let wandern_gruppen =
            [(&verdraengt, &unterwegs), (&unterwegs, &verdraengt)].map(|(a, b)| {
                g.gruppe(
                    "Verdrängen",
                    &wandern_l,
                    &[
                        (&stand[0]).into(),
                        a.as_entire_binding(),
                        b.as_entire_binding(),
                        offen.as_entire_binding(),
                        gestiegen.as_entire_binding(),
                    ],
                )
            });
        Self {
            n,
            dx,
            werte,
            stand,
            quelle,
            _begrenzt: g.zaehlstelle(
                Angabe {
                    name: "wasser/tempo",
                    einheit: "Zellkanten auf Höchsttempo",
                    folge: Folge::Groeber,
                    fest_weil: Some("Zeitschritt des Lösers"),
                },
                [0, 0],
                &meldung,
                4,
                Zaehlart::Fortlaufend,
            ),
            meldung,
            schritt: Rechner::neu(g, &m, "schritt", &l),
            beginnen: Rechner::neu(g, &m, "beginnen", &l),
            umziehen: Rechner::neu(g, &m, "umziehen", &l),
            eigen,
            fremd,
            wandern: Rechner::neu(g, &mv, "verdraengen", &[&wandern_l]),
            aufnehmen: Rechner::neu(g, &mv, "aufnehmen", &[&wandern_l]),
            nachhalten: Rechner::neu(g, &mv, "nachhalten", &[&leer_l, &auftrag_l]),
            wandern_gruppen,
            auftrag_gruppe: g.gruppe(
                "Verdrängen Auftrag",
                &auftrag_l,
                &[auftrag.as_entire_binding(), offen.as_entire_binding()],
            ),
            leer: g.gruppe("Leer", &leer_l, &[]),
            verdraengt,
            gestiegen,
            auftrag,
            aktuell: 0,
            takt: 0,
            takte: e.takte,
            anlauf: 0,
            begonnen: false,
            auswahl,
        }
    }

    /// Ab hier in den Befehlen liegt das Feld um `mitte` und kann am Ufer entlang wandern: Es
    /// trägt an seinem Seerand jede Tiefe und lässt an den Seiten Wasser hinaus. `rand` ist die
    /// Ruhetiefe, für die die Dünung in voller Höhe gilt.
    pub(crate) fn lage_setzen(
        &self,
        g: &Geraet,
        befehle: &mut wgpu::CommandEncoder,
        mitte: Vec2,
        rand: f32,
    ) {
        let ab = |feld: usize| feld as u64;
        // Seegang bis Randtiefe liegen hintereinander, ebenso Mitte und Schalter.
        let see: [u32; 2] = [1, rand.to_bits()];
        let vorn = ab(std::mem::offset_of!(Werte, seegang));
        g.im_ablauf_schreiben(befehle, &self.werte, vorn, bytemuck::bytes_of(&see));
        let lage = [mitte.x.to_bits(), mitte.y.to_bits(), 1];
        let hinten = ab(std::mem::offset_of!(Werte, mitte));
        g.im_ablauf_schreiben(befehle, &self.werte, hinten, bytemuck::bytes_of(&lage));
    }

    /// Das Feld ist um `weg` Zellen weitergezogen, nach [`Self::lage_setzen`]. Der Boden liegt
    /// schon am neuen Ort.
    pub(crate) fn umziehen(&mut self, befehle: &mut wgpu::CommandEncoder, weg: IVec2) {
        let gruppen = [self.n.div_ceil(16), self.n.div_ceil(16), 1];
        let b = [&self.eigen[self.aktuell], &self.fremd];
        let direkt = [self.takt, weg.x.cast_unsigned(), 0, weg.y.cast_unsigned()];
        self.umziehen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &b,
            direkt,
            gruppen,
        );
        let [alt, neu] = [self.aktuell, 1 - self.aktuell].map(|i| &self.stand[i].textur);
        befehle.copy_texture_to_texture(neu.as_image_copy(), alt.as_image_copy(), alt.size());
        self.versetzt(befehle);
    }

    /// Beginnt ganz von vorn, nach [`Self::lage_setzen`] und mit dem Boden von jetzt. Danach
    /// steht das Wasser schon da, auch für die Körper, die vor dem nächsten Schritt eintauchen.
    pub(crate) fn neu_beginnen(&mut self, befehle: &mut wgpu::CommandEncoder) {
        let [alt, neu] = [self.aktuell, 1 - self.aktuell];
        let gruppen = [self.n.div_ceil(16), self.n.div_ceil(16), 1];
        self.beginnen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&self.eigen[alt], &self.fremd],
            [self.takt, 1, 0, 0],
            gruppen,
        );
        let [alt, neu] = [alt, neu].map(|i| &self.stand[i].textur);
        befehle.copy_texture_to_texture(neu.as_image_copy(), alt.as_image_copy(), alt.size());
        self.versetzt(befehle);
    }

    /// Der Boden wechselt gleich auf einmal. Was dabei steigt, ersetzt Wasser, statt es als
    /// Welle wegzuschieben.
    pub fn boden_springt(&mut self) {
        self.anlauf = ANLAUF;
    }

    /// Laufende Nummer des Teilschritts, zählt für die Phase der Dünung.
    #[must_use]
    pub fn takt(&self) -> u32 {
        self.takt
    }

    /// Springt auf einen gespeicherten Takt. Die Dünung am Rand springt mit, das Wasser
    /// im Gebiet holt sie in den nächsten Sekunden ein.
    pub(crate) fn takt_stellen(&mut self, takt: u32) {
        self.takt = takt % UMLAUF;
    }

    /// Tiefe, Tempo West- und Südkante, Boden je Zelle zwischen zwei Schritten.
    #[must_use]
    pub fn stand(&self) -> &Textur {
        &self.stand[0]
    }

    /// Beide Fassungen des Stands. Zwischen zwei Schritten gilt im Bach die erste.
    pub(crate) fn staende(&self) -> &[Textur; 2] {
        &self.stand
    }

    /// Der Aufrufer hat beide Fassungen des Stands an einen anderen Ort geschrieben. Was noch
    /// vom alten zählt, verfällt.
    pub(crate) fn versetzt(&mut self, befehle: &mut wgpu::CommandEncoder) {
        for p in [&self.verdraengt, &self.gestiegen, &self.auftrag] {
            befehle.clear_buffer(p, 0, None);
        }
        self.begonnen = true;
        self.anlauf = ANLAUF;
        if let Some(a) = &mut self.auswahl {
            a.seit = 0;
        }
    }

    /// Beginnt im Bach neu, mit dem Boden von jetzt. Der frische Stand liegt danach in der
    /// zweiten Fassung, der Aufrufer schreibt die erste.
    pub(crate) fn von_vorn(&mut self, d: &mut wgpu::ComputePass<'_>) {
        let gruppen = [self.n.div_ceil(16), self.n.div_ceil(16), 1];
        let b = [&self.eigen[0], &self.fremd];
        self.beginnen.starten(d, &b, [self.takt, 1, 0, 0], gruppen);
        self.begonnen = true;
        self.anlauf = ANLAUF;
        if let Some(a) = &mut self.auswahl {
            a.seit = 0;
        }
    }

    /// Wie [`Self::rechnen`], wenn der Stand danach schon auf der Karte liegt.
    pub fn nachzaehlen(&mut self) {
        if !self.begonnen {
            self.begonnen = true;
            self.anlauf = ANLAUF;
        }
        self.anlauf = self.anlauf.saturating_sub(1);
        // Die gerade Zahl der Teilschritte lässt `aktuell`, wie es ist.
        for _ in 0..TEILSCHRITTE {
            self.takt = (self.takt + self.takte) % UMLAUF;
        }
    }

    /// Rechnet 1/120 s und legt den Stand im gemeinsamen Feld ab.
    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>) {
        self.rechnen_mit(d, 0);
    }

    /// Dasselbe mit langen Wellen am Seerand, `lange` nennt
    /// [`crate::lange::Randwellen::folgen`].
    pub fn rechnen_mit(&mut self, d: &mut wgpu::ComputePass<'_>, lange: u32) {
        let gruppen = [self.n.div_ceil(16), self.n.div_ceil(16), 1];
        if !self.begonnen {
            let b = [&self.eigen[1 - self.aktuell], &self.fremd];
            self.beginnen.starten(d, &b, [self.takt, 1, 0, 0], gruppen);
            self.begonnen = true;
            self.anlauf = ANLAUF;
        }
        let anlauf = u32::from(self.anlauf > 0);
        self.anlauf = self.anlauf.saturating_sub(1);
        let fein = u32::from(lange & FEIN != 0);
        let teile = TEILSCHRITTE << fein;
        if let Some(a) = &mut self.auswahl {
            let kante = self.n / 16;
            // Zu Beginn kennt noch niemand die nassen, und beide Felder brauchen den Boden.
            let alle = u32::from(a.seit < 4 || a.seit.is_multiple_of(ALLE));
            a.seit = a.seit.wrapping_add(1).max(4 * u32::from(a.seit >= 4));
            let direkt = [kante, alle, 0, 0];
            a.leeren.starten(d, &[&a.gruppe], direkt, [1, 1, 1]);
            let gruppen = [(kante * kante).div_ceil(64), 1, 1];
            a.waehlen.starten(d, &[&a.gruppe], direkt, gruppen);
            a.einteilen.starten(d, &[&a.gruppe], direkt, [1, 1, 1]);
            self.takt = (self.takt + TEILSCHRITTE * self.takte) % UMLAUF;
            // Wie viele davon etwas zu tun haben, steht im Auftrag, immer eine gerade Zahl.
            for i in 0..TEILE_MAX {
                let b = [&self.eigen[i as usize % 2], &self.fremd];
                a.schritt.starten_ab(
                    d,
                    &b,
                    [self.takt, i, anlauf, lange],
                    &a.auftrag,
                    32 + 12 * i,
                );
            }
            self.verdraengen(d);
            return;
        }
        for i in 0..teile {
            // Zwei halbe Teilschritte teilen sich einen Takt des Seegangs.
            if i & fein == 0 {
                self.takt = (self.takt + self.takte) % UMLAUF;
            }
            let art = u32::from(i + 1 == teile) | fein << 1;
            let b = [&self.eigen[self.aktuell], &self.fremd];
            self.schritt
                .starten(d, &b, [self.takt, art, anlauf, lange & !FEIN], gruppen);
            self.aktuell = 1 - self.aktuell;
        }
        self.verdraengen(d);
    }

    /// Schiebt verdrängtes Wasser auf freie Zellen daneben.
    fn verdraengen(&self, d: &mut wgpu::ComputePass<'_>) {
        for _ in 0..WEITE {
            for (r, b) in [&self.wandern, &self.aufnehmen]
                .into_iter()
                .zip(&self.wandern_gruppen)
            {
                r.starten_nach(d, &[b], [self.takt, 0, 0, 0], &self.auftrag);
            }
        }
        self.nachhalten
            .starten(d, &[&self.leer, &self.auftrag_gruppe], [0; 4], [1, 1, 1]);
    }

    /// Liest Mengen und Grenzwerte zurück. Wartet auf die Grafikkarte und
    /// gehört deshalb nur in Prüfungen und Werkzeuge.
    pub fn bilanz(&self, g: &Geraet) -> Result<Bilanz, String> {
        let flaeche = f64::from(self.dx) * f64::from(self.dx);
        let stand: Vec<[f32; 4]> = textur_lesen(g, &self.stand[self.aktuell])?;
        let quelle: Vec<f32> = textur_lesen(g, &self.quelle)?;
        let meldung: Vec<u32> = g.zuruecklesen(&self.meldung)?;
        let unterwegs: Vec<[f32; 2]> = g.zuruecklesen(&self.verdraengt)?;
        let menge = |w: &mut dyn Iterator<Item = f32>| w.map(f64::from).sum::<f64>() * flaeche;
        Ok(Bilanz {
            bestand: menge(&mut stand.iter().map(|c| c[0]))
                + menge(&mut unterwegs.iter().map(|m| m[0])),
            quellen: quelle.iter().copied().map(f64::from).sum::<f64>() * flaeche,
            hoechstes_tempo: f32::from_bits(meldung[0]),
            begrenzt: meldung[1],
        })
    }

    /// Setzt den Stand aller Zellen, geordnet wie bei [`Self::stand_lesen`].
    /// Damit beginnen Prüfungen und gespeicherte Szenen.
    pub fn stand_setzen(&mut self, g: &Geraet, werte: &[[f32; 4]]) {
        let t = &self.stand[self.aktuell].textur;
        g.textur_schreiben(
            t.as_image_copy(),
            bytemuck::cast_slice(werte),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.n * 16),
                rows_per_image: None,
            },
            t.size(),
        );
        self.begonnen = true;
    }

    /// Tiefe, Tempo West- und Südkante, Boden je Zelle. Wartet auf die
    /// Grafikkarte.
    pub fn stand_lesen(&self, g: &Geraet) -> Result<Vec<[f32; 4]>, String> {
        textur_lesen(g, &self.stand[self.aktuell])
    }
}

/// Liest eine Textur zurück und wartet darauf, nur für Prüfungen.
pub fn textur_lesen<T: Pod>(g: &Geraet, t: &Textur) -> Result<Vec<T>, String> {
    let (b, h) = (t.textur.width(), t.textur.height());
    let zeile = (b * u32::try_from(size_of::<T>()).unwrap_or(0)).next_multiple_of(256);
    let puffer = g.speicher("Rücklesen", u64::from(zeile) * u64::from(h));
    let mut befehle = g.device.create_command_encoder(&Default::default());
    befehle.copy_texture_to_buffer(
        t.textur.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &puffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(zeile),
                rows_per_image: None,
            },
        },
        t.textur.size(),
    );
    g.sofort_einreichen([befehle.finish()]);
    let roh: Vec<u8> = g.zuruecklesen(&puffer)?;
    Ok(roh
        .chunks_exact(zeile as usize)
        .flat_map(|z| bytemuck::pod_collect_to_vec::<u8, T>(&z[..b as usize * size_of::<T>()]))
        .collect())
}
