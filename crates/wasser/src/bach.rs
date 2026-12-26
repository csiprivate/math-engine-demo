//! Das gerechnete Süsswasser: derselbe Löser wie in der Bucht, in einem Fenster, das dem
//! Spieler folgt. Boden, Steine und Zufluss dürfen sich jederzeit ändern.
//!
//! Zieht das Fenster um, wandert der Stand mit. Neue Zellen und der Rand beginnen mit Spiegel
//! und Strömung der Landkarte, siehe `bachumzug.wgsl`.
//!
//! - **Vom vorigen Schritt:** Boden des wandernden Bereichs, Draufsicht der Steine, Körper.
//! - **Aus dem laufenden:** Zufluss nach Wetter.
//! - **Gibt frei:** `Felder::bach` und `Felder::bachschaum` für Bild, Physik und Tastung,
//!   dazu [`Bach::ton`].
//! - **Aufträge:** [`Bach::folgen`], [`Bach::spieler_setzen`], [`Bach::zufluss_setzen`], für den Spielstand
//!   [`Bach::tiefe_ablegen`] und [`Bach::tiefe_setzen`].

use crate::{
    bachton::Bachton,
    loeser::{Einstellung, Kachelpuffer, Loeser, Untergrund},
    rechner::Rechner,
    seegang::Seegang,
};
use glam::{IVec2, Vec2, Vec3};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::Schritt;
use szene::{
    FELDER_WGSL, GEMEINSAM_WGSL, Szene,
    bereich::{Bereich, UMZUG},
    felder::{BACH_KANTE, BACH_N, BODEN_N, GEBIET, MASSE_WGSL},
};

/// Zellen des Bodens je Kante, zwei je Wasserzelle.
const BODEN: u32 = 2 * BACH_N;
/// Zellen am oberen und unteren Rand, in denen Wasser zu- und abfliesst.
pub const RANDZELLEN: u32 = 8;
/// Rauheit des Betts nach Manning. Die Blöcke bremsen schon als Hindernis.
const MANNING: f32 = 0.040;
/// Weiter weg rechnet das Stück nicht, in m ab seinem Rand.
const NAH: f32 = 60.0;
/// So viele Schritte zu 1/60 s läuft das Stück zu Beginn ein, rund 45 s. Der Spiegel der
/// Landkarte liegt höher, als das Wasser zwischen den Blöcken wirklich steht.
const EINLAUF: u32 = 2700;
/// So viele Aufrufe von [`Bach::folgen`] lang blendet das Bild das Stück danach ein, je Schritt
/// des Spiels einer.
const ERSCHEINEN: u32 = 180;
/// So viele davon je Schritt des Spiels.
const EINLAUF_JE: u32 = 30;
/// So viele Schritte vergehen höchstens, bis der Fels neue Blöcke in die Sohle gezeichnet hat.
const DRAUFSICHT: u32 = 3;
/// So weit darf der Spieler von der Mitte weg, bevor das Fenster nachzieht, in m. Es rückt dann
/// einen Schritt, der Rand bleibt immer mindestens 13 m entfernt.
const SPIEL: f32 = 0.75 * UMZUG;
/// Umgezogen wird nur im ersten von so vielen Schritten. Er ist ungerade, dann rechnet der Bach
/// noch im selben Schritt. Sonst zeigte ein Bild dazwischen den neuen Ort mit alten Feldern.
const TAKT: u64 = 4;

pub struct Bach {
    /// In Umzugsschritten, wie [`Bereich::ecke`]
    ecke: IVec2,
    pub loeser: Loeser,
    /// Faktor zum gewöhnlichen Zufluss
    zufluss: f32,
    /// Was der Klang vom Bach wissen muss
    pub ton: Bachton,
    boden_holen: Rechner,
    boden_gruppe: wgpu::BindGroup,
    ueberhang_holen: Rechner,
    ueberhang_gruppe: wgpu::BindGroup,
    /// Steine über dem Bett, die dem Wasser den Weg versperren, siehe `ueberhang.wgsl`
    pub ueberhang: Textur,
    /// Ob der Bereich beim letzten Schritt über dem Stück lag
    boden_frisch: bool,
    schaeumen: Rechner,
    /// Betrag in m/s², nie 0, denn der Schaum teilt durch sie.
    schwere: f32,
    gruppen: [wgpu::BindGroup; 2],
    schaumstand: [Textur; 2],
    aktuell: usize,
    einlauf: u32,
    /// So viele Schritte fliesst es noch wie es ist, bis die Blöcke im Bett stehen.
    /// `u32::MAX`, solange niemand weiss, wann.
    warten: u32,
    wach: bool,
    /// Wassertiefe in m für den Spielstand, `R32Float`, [`BACH_N`] Zellen je Kante
    pub tiefe: Textur,
    ablegen: Rechner,
    setzen: Rechner,
    tiefe_gruppen: [wgpu::BindGroup; 3],
    /// Ob der nächste Schritt mit [`Self::tiefe`] beginnt
    geladen: bool,
    umzug: Umzug,
    /// Zufluss und gehaltener Spiegel am Rand, siehe `bachrand.wgsl`
    pub rand: Textur,
    /// Ob Bild, Kiesel und Physik das Stück schon sehen. Vorher gilt dort die Landkarte.
    gezeigt: bool,
    /// Schritte seither, höchstens [`ERSCHEINEN`]. So lange blendet das Bild es ein.
    erschienen: u32,
    /// Der Stand gehört noch zu keinem Ort.
    leer: bool,
    /// Zufluss, für den der Rand zuletzt gelegt wurde
    randzufluss: f32,
}

/// Was beim Umzug rechnet. Der neue Stand entsteht daneben und wird dann kopiert.
struct Umzug {
    merken: Rechner,
    merken_gruppe: wgpu::BindGroup,
    umziehen: Rechner,
    naht_messen: Rechner,
    naht_gruppe: wgpu::BindGroup,
    rand_legen: Rechner,
    rand_ausgleichen: Rechner,
    /// Aus dem Stand nach `stand`, von dort in den Zufluss des Lösers
    rand_gruppen: [wgpu::BindGroup; 2],
    steine_ziehen: Rechner,
    steine_gruppe: wgpu::BindGroup,
    /// Oberkante mit Decke und höchste Oberseite der Steine
    steine: [Textur; 2],
    bett_legen: Rechner,
    /// Je Stand des Schaums eine
    gruppen: [wgpu::BindGroup; 2],
    stand: Textur,
    schaum: Textur,
}

/// Zwei Zahlen zu 16 Bit in einem Wort, x unten.
fn gepackt(v: IVec2) -> u32 {
    ((v.x & 0xffff) | (v.y << 16)).cast_unsigned()
}

impl Bach {
    /// `None`, wenn das Gelände kein Bachstück vorsieht.
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene, seegang: &Seegang) -> Option<Self> {
        let ecke = (szene.felder.bachecke? / UMZUG).round().as_ivec2();
        let feld = |name, n, format| Textur::feld(g, name, n, n, format);
        let grund_t = feld("Bachgrund", BODEN, TextureFormat::R32Float);
        let sand = feld("Bachsand", BODEN, TextureFormat::R32Float);
        let sohle = &szene.felder.bachsohle;
        let feuchte = feld("Bachfeuchte", 1, TextureFormat::Rgba16Float);
        let zufluss = feld("Bachzufluss", BACH_N, TextureFormat::Rgba32Float);
        // Bis der Fels die Steine von oben gezeichnet hat, liegt dort keiner.
        let ohne = [[-1000.0_f32, 1000.0]].repeat((BODEN * BODEN) as usize);
        g.queue.write_texture(
            sohle.textur.as_image_copy(),
            bytemuck::cast_slice(&ohne),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(BODEN * 8),
                rows_per_image: None,
            },
            sohle.textur.size(),
        );
        let ueberhang = feld("Bachüberhang", BACH_N, TextureFormat::Rgba32Float);
        let ueberhang_l = g.layout(
            "Bachüberhang",
            &[
                Art::Textur,
                Art::Textur,
                Art::Feld(TextureFormat::Rgba32Float),
            ],
        );
        let ueberhang_m = g.shader("Bachüberhang", &[include_str!("ueberhang.wgsl")]);
        let ueberhang_gruppe = g.gruppe(
            "Bachüberhang",
            &ueberhang_l,
            &[
                sohle.into(),
                (&szene.felder.bachsteinhoch).into(),
                (&ueberhang).into(),
            ],
        );
        let ziel = &szene.felder.bach;
        let loeser = Loeser::neu(
            g,
            &Untergrund {
                grund: &grund_t,
                sand: &sand,
                hindernis: sohle,
                feuchte: &feuchte,
            },
            seegang,
            ziel,
            &Einstellung {
                gebiet: BACH_KANTE,
                manning: MANNING,
                sickern: 0.0,
                seegang: false,
                takte: 2,
                zufluss: Some(&zufluss),
                ueberhang: Some(&ueberhang),
                kacheln: Some(Kachelpuffer {
                    liste: &szene.felder.bachkacheln,
                    auftrag: &szene.felder.bachauftrag,
                }),
            },
        );
        let einzel = TextureFormat::R32Float;
        let boden_l = g.layout(
            "Bachboden",
            &[
                Art::Textur,
                Art::Textur,
                Art::Feld(einzel),
                Art::Feld(einzel),
            ],
        );
        let boden_m = g.shader("Bachboden", &[MASSE_WGSL, include_str!("bachboden.wgsl")]);
        let boden_gruppe = g.gruppe(
            "Bachboden",
            &boden_l,
            &[
                (&szene.felder.grund).into(),
                (&szene.felder.sand).into(),
                (&grund_t).into(),
                (&sand).into(),
            ],
        );
        let format = TextureFormat::Rgba16Float;
        let stand = [0, 1].map(|_| feld("Bachschaum Stand", BACH_N, format));
        let l = g.layout(
            "Bachschaum",
            &[
                Art::Textur,
                Art::Textur,
                Art::Feld(format),
                Art::Feld(format),
                Art::Filter,
                Art::Feld(format),
                Art::Textur,
            ],
        );
        #[expect(clippy::cast_possible_truncation)]
        let schwere = (szene.bucht.schwere().laenge() as f32).max(0.001);
        let m = g.shader("Bachschaum", &[include_str!("bachschaum.wgsl")]);
        let filter = g.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Bachschaum"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let gruppen = [0, 1].map(|i: usize| {
            g.gruppe(
                "Bachschaum",
                &l,
                &[
                    ziel.into(),
                    (&stand[i]).into(),
                    (&stand[1 - i]).into(),
                    (&szene.felder.bachschaum).into(),
                    wgpu::BindingResource::Sampler(&filter),
                    (&szene.felder.bachneigung).into(),
                    sohle.into(),
                ],
            )
        });
        let tiefe = feld("Bachtiefe", BACH_N, einzel);
        let lt = g.layout("Bachtiefe", &[Art::Textur, Art::Feld(einzel)]);
        let ls = g.layout(
            "Bachtiefe setzen",
            &[Art::Textur, Art::Feld(TextureFormat::Rgba32Float)],
        );
        let mt = g.shader("Bachtiefe", &[include_str!("bachtiefe.wgsl")]);
        let [vorn, hinten] = loeser.staende();
        // Beim Setzen schreibt niemand die Tiefe, Gruppe 0 braucht dort trotzdem ein Ziel.
        let leer = feld("Ohne Bachtiefe", 1, einzel);
        let tiefe_gruppen = [
            g.gruppe("Bachtiefe", &lt, &[vorn.into(), (&tiefe).into()]),
            g.gruppe("Bachtiefe", &lt, &[hinten.into(), (&leer).into()]),
            g.gruppe("Bachtiefe setzen", &ls, &[(&tiefe).into(), vorn.into()]),
        ];
        let umzug = {
            let voll = TextureFormat::Rgba32Float;
            let l = g.layout(
                "Bachumzug",
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Feld(voll),
                    Art::Feld(format),
                    Art::Feld(einzel),
                    Art::Feld(einzel),
                    Art::Textur,
                ],
            );
            let naht = Textur::feld(g, "Bachnaht", BACH_N, 4, voll);
            let neu = feld("Bachstand unterwegs", BACH_N, voll);
            let schaum = feld("Bachschaum unterwegs", BACH_N, format);
            let gruppen = [0, 1].map(|i: usize| {
                g.gruppe(
                    "Bachumzug",
                    &l,
                    &[
                        vorn.into(),
                        (&stand[i]).into(),
                        (&neu).into(),
                        (&schaum).into(),
                        (&grund_t).into(),
                        (&sand).into(),
                        (&naht).into(),
                    ],
                )
            });
            let quellen = [GEMEINSAM_WGSL, FELDER_WGSL, include_str!("bachumzug.wgsl")];
            let m = g.shader("Bachumzug", &quellen);
            let layouts = [&szene.bild_layout, &szene.felder.layout, &l];
            let lm = g.layout(
                "Bach merken",
                &[
                    Art::Textur,
                    Art::Feld(voll),
                    Art::Feld(TextureFormat::Rg32Float),
                ],
            );
            let rl = g.layout("Bachrand", &[Art::Textur, Art::Feld(voll), Art::Textur]);
            let quellen = [GEMEINSAM_WGSL, FELDER_WGSL, include_str!("bachrand.wgsl")];
            let rm = g.shader("Bachrand", &quellen);
            let quellen = [GEMEINSAM_WGSL, FELDER_WGSL, include_str!("bachnaht.wgsl")];
            let nm = g.shader("Bachnaht", &quellen);
            let rand_layouts = [&szene.bild_layout, &szene.felder.layout, &rl];
            let doppelt = TextureFormat::Rg32Float;
            let steine = [
                feld("Bachsohle unterwegs", BODEN, doppelt),
                feld("Bachsteinhöhe unterwegs", BODEN, einzel),
            ];
            let sl = g.layout(
                "Bachsteine",
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Feld(doppelt),
                    Art::Feld(einzel),
                ],
            );
            let sm = g.shader("Bachsteine", &[include_str!("bachsteine.wgsl")]);
            let mm = g.shader("Bach merken", &[include_str!("bachmerken.wgsl")]);
            Umzug {
                merken: Rechner::neu(g, &mm, "merken", &[&lm]),
                merken_gruppe: g.gruppe(
                    "Bach merken",
                    &lm,
                    &[
                        vorn.into(),
                        (&szene.felder.bachgemerkt).into(),
                        (&szene.felder.bachgemerkt_bett).into(),
                    ],
                ),
                umziehen: Rechner::neu(g, &m, "umziehen", &layouts),
                naht_messen: Rechner::neu(g, &nm, "naht_messen", &rand_layouts),
                naht_gruppe: g.gruppe("Bachnaht", &rl, &[vorn.into(), (&naht).into(), vorn.into()]),
                rand_legen: Rechner::neu(g, &rm, "rand_legen", &rand_layouts),
                rand_ausgleichen: Rechner::neu(g, &rm, "rand_ausgleichen", &rand_layouts),
                rand_gruppen: [(vorn, &neu, &zufluss), (&neu, &zufluss, vorn)].map(
                    |(von, nach, dazu)| {
                        g.gruppe("Bachrand", &rl, &[von.into(), nach.into(), dazu.into()])
                    },
                ),
                steine_ziehen: Rechner::neu(g, &sm, "steine_ziehen", &[&sl]),
                steine_gruppe: g.gruppe(
                    "Bachsteine",
                    &sl,
                    &[
                        sohle.into(),
                        (&szene.felder.bachsteinhoch).into(),
                        (&szene.felder.sohle).into(),
                        (&szene.felder.steinhoch).into(),
                        (&steine[0]).into(),
                        (&steine[1]).into(),
                    ],
                ),
                steine,
                bett_legen: Rechner::neu(g, &m, "bett_legen", &layouts),
                gruppen,
                stand: neu,
                schaum,
            }
        };
        Some(Self {
            ecke,
            loeser,
            zufluss: 1.0,
            schwere,
            ton: Bachton::neu(g, ecke, schwere, ziel, &szene.felder.bachschaum),
            ueberhang_holen: Rechner::neu(g, &ueberhang_m, "ueberhang_holen", &[&ueberhang_l]),
            ueberhang_gruppe,
            ueberhang,
            boden_holen: Rechner::neu(g, &boden_m, "boden_holen", &[&boden_l]),
            boden_gruppe,
            boden_frisch: false,
            schaeumen: Rechner::neu(g, &m, "schaeumen", &[&l]),
            gruppen,
            aktuell: 0,
            einlauf: EINLAUF,
            warten: 0,
            wach: true,
            tiefe,
            ablegen: Rechner::neu(g, &mt, "ablegen", &[&lt]),
            setzen: Rechner::neu(g, &mt, "setzen", &[&lt, &ls]),
            tiefe_gruppen,
            geladen: false,
            umzug,
            leer: true,
            randzufluss: 1.0,
            gezeigt: false,
            erschienen: 0,
            rand: zufluss,
            schaumstand: stand,
        })
    }

    /// Ob jemand bei `auge` das Stück sehen oder betreten kann.
    #[must_use]
    pub fn nah(&self, auge: Vec2) -> bool {
        let halb = 0.5 * BACH_KANTE;
        ((auge - self.ort() - halb).abs() - halb).max_element() < NAH
    }

    /// Wo Spieler sind. Fern von allen ruht das Stück. Die Kamera zählt nicht, sonst liefe
    /// der Bach auf jedem Rechner anders.
    pub fn spieler_setzen(&mut self, orte: &[Vec3]) {
        self.wach = orte.iter().any(|o| self.nah(Vec2::new(o.x, o.z)));
    }

    #[must_use]
    pub fn wach(&self) -> bool {
        self.wach
    }

    /// Das Geröll kommt erst noch. Ohne Blöcke eingelaufen fände der Bach danach sekundenlang
    /// nicht in sein Bett, und im Vorrat läge ein falscher.
    pub fn bloecke_kommen(&mut self) {
        self.warten = u32::MAX;
    }

    /// Das Geröll ringsum liegt. Zu melden in jedem Bild, es zählt das erste Mal in der Nähe.
    pub fn bloecke_liegen(&mut self) {
        if self.wach && self.warten == u32::MAX {
            self.warten = DRAUFSICHT;
        }
    }

    /// Faktor zum gewöhnlichen Zufluss. Gilt ab dem nächsten Schritt.
    pub fn zufluss_setzen(&mut self, x: f32) {
        self.zufluss = x.max(0.0);
    }

    /// Ob das Stück schon gilt oder an seiner Stelle noch die Landkarte.
    #[must_use]
    pub fn gezeigt(&self) -> bool {
        self.gezeigt
    }

    /// Ob es mit allen Blöcken eingelaufen ist und geladene Tiefe schon gilt.
    fn ruhig(&self) -> bool {
        self.einlauf == 0 && self.warten == 0 && !self.geladen
    }

    /// Ob das Stück schon wirklich fliesst. Vorher gibt es nichts zu speichern, und wer nie
    /// in der Nähe war, soll es nach dem Laden nicht trocken antreffen.
    #[must_use]
    pub fn eingelaufen(&self) -> bool {
        self.einlauf == 0
    }

    /// Schreibt die Wassertiefe von jetzt nach [`Self::tiefe`]. Wartet dort noch eine geladene
    /// auf den ersten Schritt, etwa weil niemand am Bach ist, bleibt sie stehen.
    pub fn tiefe_ablegen(&self, befehle: &mut wgpu::CommandEncoder) {
        if self.geladen {
            return;
        }
        let mut d = befehle.begin_compute_pass(&Default::default());
        let n = BACH_N / 8;
        let gruppe = [&self.tiefe_gruppen[0]];
        self.ablegen.starten(&mut d, &gruppe, [0; 4], [n, n, 1]);
    }

    /// Legt das Stück an die Ecke eines Spielstands, vor [`Self::tiefe_setzen`].
    pub(crate) fn ecke_setzen(&mut self, ecke: IVec2) {
        self.ecke = ecke;
        self.leer = true;
    }

    /// Beginnt im nächsten Schritt mit der Wassertiefe aus [`Self::tiefe`] statt einzulaufen.
    /// Boden und Steine müssen dann schon liegen.
    pub fn tiefe_setzen(&mut self) {
        self.geladen = true;
        self.einlauf = 0;
    }

    /// Ecke mit den kleinsten Koordinaten in m
    #[must_use]
    pub fn ort(&self) -> Vec2 {
        self.ecke.as_vec2() * UMZUG
    }

    /// Dieselbe Ecke in Umzugsschritten zu [`UMZUG`]
    #[must_use]
    pub fn ecke(&self) -> IVec2 {
        self.ecke
    }

    /// Zieht nach, wenn der Spieler weit genug gegangen ist, vor dem Schritt `nr`. Hängt nur
    /// von Ort und Schritt ab, damit gleiche Läufe gleich bleiben. Ist er gesprungen, beginnt
    /// das Fenster ganz neu.
    pub fn folgen(
        &mut self,
        g: &Geraet,
        szene: &mut Szene,
        befehle: &mut wgpu::CommandEncoder,
        spieler: Option<Vec2>,
        nr: Schritt,
    ) {
        let mitte = self.ort() + 0.5 * BACH_KANTE;
        let weg = spieler.unwrap_or(mitte) - mitte;
        let weit = weg.abs().cmpgt(Vec2::splat(SPIEL));
        let schritt = IVec2::select(weit, (weg / UMZUG).round().as_ivec2(), IVec2::ZERO);
        // Geladene Tiefe gilt für den Ort, an dem sie gesichert wurde.
        let schritt = if self.geladen { IVec2::ZERO } else { schritt };
        let faellig = schritt != IVec2::ZERO && nr.0 % TAKT == 1;
        if self.leer || faellig {
            self.versetzen(g, szene, befehle, schritt);
        } else if (self.zufluss - self.randzufluss).abs() > 0.01 * self.randzufluss {
            let mut d = befehle.begin_compute_pass(&Default::default());
            self.rand_legen(&mut d, szene, self.randzufluss);
        }
        if self.ruhig() != self.gezeigt {
            self.gezeigt = self.ruhig();
            // Vor dem Einlaufen kannte der Rand nur den Spiegel der Landkarte.
            let mut d = befehle.begin_compute_pass(&Default::default());
            self.rand_legen(&mut d, szene, self.randzufluss);
            drop(d);
            let ort = self.ort();
            (szene.felder).bach_versetzen(g, befehle, ort, self.gezeigt);
            self.erschienen = 0;
        } else if self.gezeigt && self.erschienen < ERSCHEINEN {
            self.erschienen += 1;
        } else {
            return;
        }
        let anteil = self.erschienen as f32 / ERSCHEINEN as f32;
        (szene.felder).bach_erscheint_schreiben(g, befehle, anteil);
    }

    /// Was `bachumzug.wgsl` am jetzigen Ort braucht, `weg` in Zellen seit dem letzten.
    fn direkt(&self, weg: IVec2) -> [u32; 4] {
        let ort = self.ort();
        [
            ort.x.to_bits(),
            ort.y.to_bits(),
            gepackt(weg),
            self.zufluss.to_bits(),
        ]
    }

    /// `vorher` ist der Zufluss, für den der Rand bisher galt, 0 gleich nach einem Umzug.
    fn rand_legen(&mut self, d: &mut wgpu::ComputePass<'_>, szene: &Szene, vorher: f32) {
        let u = &self.umzug;
        let mut direkt = self.direkt(IVec2::ZERO);
        direkt[2] = vorher.to_bits();
        let k = BACH_N / 8;
        for (rechner, gruppe) in [&u.rand_legen, &u.rand_ausgleichen]
            .into_iter()
            .zip(&u.rand_gruppen)
        {
            let gruppen = [&szene.bild_gruppe, &szene.felder.gruppe, gruppe];
            rechner.starten(d, &gruppen, direkt, [k, k, 1]);
        }
        self.randzufluss = self.zufluss;
    }

    /// Zieht die Draufsicht der Steine nach, `weg` in Zellen des Wassers. Der Fels zeichnet sie
    /// erst im nächsten Schritt.
    fn steine_ziehen(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder, weg: IVec2) {
        let u = &self.umzug;
        let ab = Bereich::zelle(self.ort() + 0.001, BODEN_N);
        let von = szene.bereich.mitte() - 0.5 * GEBIET;
        let im_bereich = ab - Bereich::zelle(von + 0.001, BODEN_N);
        // Weit draussen genügt irgendein Platz ausserhalb.
        let weit = IVec2::splat(i32::from(i16::MAX) - BODEN.cast_signed());
        let direkt = [
            ab.x.cast_unsigned(),
            ab.y.cast_unsigned(),
            gepackt(2 * weg),
            gepackt(im_bereich.clamp(-weit, weit)),
        ];
        let k = BODEN / 8;
        let mut d = befehle.begin_compute_pass(&Default::default());
        u.steine_ziehen
            .starten(&mut d, &[&u.steine_gruppe], direkt, [k, k, 1]);
        drop(d);
        let f = &szene.felder;
        for (von, nach) in u.steine.iter().zip([&f.bachsohle, &f.bachsteinhoch]) {
            befehle.copy_texture_to_texture(
                von.textur.as_image_copy(),
                nach.textur.as_image_copy(),
                von.textur.size(),
            );
        }
    }

    fn versetzen(
        &mut self,
        g: &Geraet,
        szene: &mut Szene,
        befehle: &mut wgpu::CommandEncoder,
        schritt: IVec2,
    ) {
        let n = BACH_N.cast_signed();
        let alt = self.ecke;
        self.ecke += schritt;
        let je = n / (BACH_KANTE / UMZUG) as i32;
        let gesprungen = self.leer || (schritt * je).abs().max_element() >= n;
        let weg = if gesprungen {
            IVec2::splat(n)
        } else {
            schritt * je
        };
        let ort = self.ort();
        let direkt = self.direkt(weg);
        let mut d = befehle.begin_compute_pass(&Default::default());
        let u = &self.umzug;
        let gruppen = [
            &szene.bild_gruppe,
            &szene.felder.gruppe,
            &u.gruppen[self.aktuell],
        ];
        let k = BACH_N / 8;
        if !self.leer {
            // Was weiter als 65 m auseinanderliegt, teilt sich einen Platz, dann gilt das
            // zuletzt Verlassene.
            let erste = (alt * je).to_array().map(i32::cast_unsigned);
            // Bis hierher galt der Zufluss, für den der Rand gelegt ist.
            let direkt = [erste[0], erste[1], self.randzufluss.to_bits(), 0];
            u.merken
                .starten(&mut d, &[&u.merken_gruppe], direkt, [k, k, 1]);
        }
        let naht = [&szene.bild_gruppe, &szene.felder.gruppe, &u.naht_gruppe];
        u.naht_messen.starten(&mut d, &naht, direkt, [k, 1, 1]);
        u.umziehen.starten(&mut d, &gruppen, direkt, [k, k, 1]);
        u.bett_legen
            .starten(&mut d, &gruppen, direkt, [2 * k, 2 * k, 1]);
        drop(d);
        let u = &self.umzug;
        let [a, b] = self.loeser.staende();
        let [c, e] = &self.schaumstand;
        for (von, nach) in [(&u.stand, a), (&u.stand, b), (&u.schaum, c), (&u.schaum, e)] {
            befehle.copy_texture_to_texture(
                von.textur.as_image_copy(),
                nach.textur.as_image_copy(),
                von.textur.size(),
            );
        }
        self.steine_ziehen(szene, befehle, weg);
        let mut d = befehle.begin_compute_pass(&Default::default());
        self.rand_legen(&mut d, szene, 0.0);
        drop(d);
        self.loeser.versetzt(befehle);
        self.ton.versetzen(self.ecke, schritt);
        self.leer = false;
        if gesprungen && !self.geladen {
            self.einlauf = EINLAUF;
        }
        self.gezeigt = self.ruhig();
        szene.felder.bach_versetzen(g, befehle, ort, self.gezeigt);
    }

    /// Übernimmt den Boden des wandernden Bereichs, soweit er über dem Stück liegt.
    pub fn boden_folgen(&mut self, d: &mut wgpu::ComputePass<'_>, bereich: &Bereich) {
        let mitte = self.ort() + 0.5 * BACH_KANTE;
        let weit = 0.5 * (GEBIET + BACH_KANTE);
        let da = (bereich.mitte() - mitte).abs().max_element() < weit;
        if da {
            if !self.boden_frisch {
                // Der Boden der Karte war gröber. Der Sprung soll keine Welle werfen.
                self.loeser.boden_springt();
            }
            let erste = Bereich::zelle(self.ort() + 0.001, BODEN_N);
            let direkt = [bereich.ecke().x, bereich.ecke().y, erste.x, erste.y];
            let n = BODEN / 8;
            self.boden_holen.starten(
                d,
                &[&self.boden_gruppe],
                direkt.map(i32::cast_unsigned),
                [n, n, 1],
            );
        }
        self.boden_frisch = da;
        let n = BACH_N / 8;
        self.ueberhang_holen
            .starten(d, &[&self.ueberhang_gruppe], [0; 4], [n, n, 1]);
    }

    /// Rechnet 1/60 s, zu Beginn mehr.
    pub fn rechnen(&mut self, d: &mut wgpu::ComputePass<'_>) {
        if self.warten > 0 {
            if self.warten < u32::MAX {
                self.warten -= 1;
            }
            self.schritt(d);
            return;
        }
        if self.geladen {
            self.geladen = false;
            self.loeser.von_vorn(d);
            let [_, frisch, gespeichert] = &self.tiefe_gruppen;
            let n = BACH_N / 8;
            self.setzen
                .starten(d, &[frisch, gespeichert], [0; 4], [n, n, 1]);
            // Der Rand hält noch den Spiegel der Landkarte und zöge einen Teich schon in diesem
            // Schritt herunter. [`Self::folgen`] legt ihn zuerst neu.
            return;
        }
        if self.einlauf > 0 {
            self.einlauf -= EINLAUF_JE;
            for _ in 0..EINLAUF_JE {
                self.schritt(d);
            }
        }
        self.schritt(d);
    }

    fn schritt(&mut self, d: &mut wgpu::ComputePass<'_>) {
        // Ohne Seegang ist das Wort für die langen Wellen frei.
        self.loeser.rechnen_mit(d, self.zufluss.to_bits());
        let takt = self.loeser.takt();
        let n = BACH_N / 8;
        self.schaeumen.starten(
            d,
            &[&self.gruppen[self.aktuell]],
            [takt, self.schwere.to_bits(), 0, 0],
            [n, n, 1],
        );
        self.aktuell = 1 - self.aktuell;
    }
}
