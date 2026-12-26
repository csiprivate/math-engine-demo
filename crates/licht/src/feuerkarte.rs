//! Schattenkarte um ein Feuer, siehe `docs/recherche/schatten.md`, Schritt 2.
//!
//! Sechs Würfelseiten rund um das Feuer, das am Auge am hellsten ist. Jede entsteht mit
//! denselben Aufrufen wie eine Schattenstufe der Sonne. Was darin steht, wählen die Bausteine in
//! einer eigenen Sicht aus, [`szene::bild::FEUERSICHT`]: ein Würfel um das Feuer, unabhängig
//! von Sonne und Mond.
//!
//! Je Bild kommt höchstens eine Seite dran. Solange noch nicht alle sechs da sind, gilt der
//! Strahl im Bild, danach gleitet es in die Karte über. Bewegt sich nichts, ruht sie.
//!
//! Eine getragene Fackel nimmt ihre Karte mit. Jede Seite merkt sich, von wo aus sie entstand,
//! und gilt dort weiter, bis sie wieder drankommt. Beim Gehen hinkt sie höchstens um das nach,
//! was die Fackel in [`WARTET`] Bildern zurücklegt.

use crate::schatten::matrix;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use grafik::{Geraet, textur::Textur, wgpu};
use szene::{
    Bewegtes, BildDaten, Lichtquelle, Oberflaeche, Szene,
    bild::{FEUERSICHT, FEUERWEITE, TIEFE_FORMAT},
};

/// Texel je Kante einer Seite. Mit 512 stünde hinter einem Stamm in 5 m ein Spalt von
/// mehreren Zentimetern.
const N: u32 = 1024;
/// Ab diesem Wind schwingen die Pflanzen sichtbar, in m/s. Geschätzt.
const WIND_AB: f32 = 0.5;
/// Von der Mitte bis in die Ecke des Würfels, aus dem die Karte entsteht, in m.
const ECKE: f32 = 0.87 * FEUERWEITE;
/// So viele Bilder ruht die Karte höchstens. Nicht jede Änderung ist schon gemeldet.
const RUHT: u32 = 30;
/// Springt das Feuer in einem Bild weiter, ist es ein anderes, und die Karte entsteht neu, in m.
const WANDERT: f32 = 0.5;
/// So weit darf die gemittelte Flamme von der Mitte der Karte weg sein, in m und dazu in
/// Vielfachen ihres Halbmessers. Ist sie weiter, trägt sie jemand. Tanzt sie nur am Ort,
/// bleibt das Mittel näher.
const TANZT: [f32; 2] = [0.05, 0.3];
/// So lange folgt die Karte noch, nachdem das Feuer zuletzt weiterging, in s.
const FOLGT: f32 = 0.5;
/// So träge zieht die Mitte nach und so träge ist das Mittel der Flamme, in s. Sofort wäre ein
/// Ruck, wenn eine langsam getragene Fackel die Schwelle überschreitet.
const ZIEHT: [f32; 2] = [0.05, 0.3];
/// So viele Bilder wartet eine Seite höchstens, wenn sich etwas bewegt.
const WARTET: u32 = 8;
/// Halbe Breite einer Seite im Verhältnis zum Abstand. Getragen sieht jede etwas über ihren
/// Rand, denn ihre Nachbarin entstand an einem anderen Ort.
const BREIT: [f32; 2] = [1.0, 1.25];
/// So viele Bilder darf das Feuer fehlen, bevor die Karte es vergisst.
const FEHLT: u32 = 10;
/// Ein anderes Feuer muss um so viel heller sein, um die Karte zu übernehmen.
const HELLER: f32 = 1.5;
/// Bilder, in denen eine fertige Karte den Strahl im Bild ablöst.
const GLEITEN: f32 = 20.0;
/// Seiten in der Folge, in der sie entstehen: erst rundum, dann Boden und Himmel. Je Seite
/// Blick und oben. Entspricht `feuer_seite` in `lampen.wgsl`.
const SEITEN: [[Vec3; 2]; 6] = [
    [Vec3::X, Vec3::Y],
    [Vec3::NEG_X, Vec3::Y],
    [Vec3::Z, Vec3::Y],
    [Vec3::NEG_Z, Vec3::Y],
    [Vec3::NEG_Y, Vec3::Z],
    [Vec3::Y, Vec3::Z],
];

/// Entspricht `Feuer` in `lampen.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Feuerdaten {
    /// Mitte der Karte, w vordere Ebene in m
    mitte: Vec4,
    /// Wie weit die Karte schon gilt, 0 bis 1; Umkreis in m, in dem eine Lampe als dieses
    /// Feuer zählt; Weichheit; wie stark der Schatten mit der Flamme tanzt
    werte: Vec4,
    seiten: [Mat4; 6],
    /// Von wo aus jede Seite entstand, w halbe Breite im Verhältnis zum Abstand
    mitten: [Vec4; 6],
}

struct Karte {
    stapel: wgpu::TextureView,
    seiten: Vec<wgpu::TextureView>,
    daten: wgpu::Buffer,
    gruppe: wgpu::BindGroup,
}

impl Karte {
    fn neu(g: &Geraet, szene: &Szene) -> Self {
        let nutzen = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let textur = Textur::neu(g, "Feuerkarte", [N, N, 6], TIEFE_FORMAT, nutzen).textur;
        let daten = g.uniform::<BildDaten>("Bilddaten Feuer");
        let leer = szene::tiefenkarte(g, "Keine Regenkarte am Feuer", 1);
        let ohne = szene::pfuetzen::textur(g, "Keine Pfützen am Feuer", 1);
        Self {
            stapel: textur.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            seiten: (0..6)
                .map(|i| {
                    textur.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: i,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect(),
            gruppe: g.gruppe(
                "Bilddaten Feuer",
                &szene.bild_layout,
                &[daten.as_entire_binding(), (&leer).into(), (&ohne).into()],
            ),
            daten,
        }
    }
}

pub struct Feuerkarte {
    /// Entsteht mit dem ersten Feuer.
    karte: Option<Karte>,
    /// Steht in den Bindungen, solange es keine gibt.
    leer: wgpu::TextureView,
    pub werte: wgpu::Buffer,
    mitte: Option<Vec3>,
    vorn: f32,
    /// Welche Seiten schon von dieser Mitte aus stehen, ein Bit je Seite
    fertig: u32,
    /// Von wo aus jede Seite entstand und wie viele Bilder das her ist
    mitten: [Vec4; 6],
    alter: [u32; 6],
    /// Seite, die in diesem Bild entsteht
    naechste: usize,
    /// Ort der Flamme, über einige Zeit gemittelt
    mittel: Vec3,
    /// Sekunden, in denen die Karte ihr noch folgt
    folgt: f32,
    /// Bilder, seit denen das Feuer fehlt
    fehlt: u32,
    gilt: f32,
    /// Bilddaten, wenn in diesem Bild eine Seite entsteht
    dran: Option<BildDaten>,
    /// Bilder seit der letzten Seite
    seither: u32,
    /// So viele Seiten sind nach einer Bewegung noch zu erneuern.
    offen: usize,
    /// Neben dem Feuer rollt oder fällt gerade etwas.
    rollt: bool,
    pub weich: f32,
    pub tanzt: f32,
}

fn seitenmatrix(mitte: Vec4, seite: usize, vorn: f32) -> Mat4 {
    let [nach, oben] = SEITEN[seite];
    glam::camera::rh::proj::directx::perspective_infinite_reverse(2.0 * mitte.w.atan(), 1.0, vorn)
        * glam::camera::rh::view::look_to_mat4(mitte.xyz(), nach, oben)
}

/// Welche Seite als nächste entsteht: zuerst fehlende, dann solche, die zu lange warten, dann
/// die im Blick. Unter ihnen die älteste.
fn naechste(fertig: u32, alter: &[u32; 6], im_blick: impl Fn(usize) -> bool) -> usize {
    (0..SEITEN.len())
        .max_by_key(|&i| {
            let rang = if fertig >> i & 1 == 0 {
                3
            } else if alter[i] >= WARTET {
                2
            } else {
                u32::from(im_blick(i))
            };
            // Bei Gleichstand in der Folge der Seiten.
            (rang, alter[i], SEITEN.len() - i)
        })
        .unwrap_or(0)
}

/// Ob etwas von dem, was diese Seite sieht, bis in 8 m im Bild liegt. Grob, an einigen Punkten.
fn sieht(blick: &Mat4, mitte: Vec3, seite: usize) -> bool {
    let [nach, oben] = SEITEN[seite];
    let quer = nach.cross(oben);
    [1.0, 3.0, 8.0].iter().any(|weit| {
        (0..9).any(|k| {
            let [a, b] = [k % 3, k / 3].map(|n| 0.8 * (n as f32 - 1.0));
            let p = *blick * (mitte + *weit * (nach + a * quer + b * oben)).extend(1.0);
            p.w > 0.0 && p.x.abs() < p.w && p.y.abs() < p.w
        })
    })
}

impl Feuerkarte {
    pub fn neu(g: &Geraet) -> Self {
        let nutzen = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let leer = Textur::neu(g, "Keine Feuerkarte", [1, 1, 6], TIEFE_FORMAT, nutzen).textur;
        Self {
            karte: None,
            leer: leer.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            werte: g.uniform::<Feuerdaten>("Feuerkarte"),
            mitte: None,
            vorn: 0.05,
            fertig: 0,
            mitten: [Vec4::ZERO; 6],
            alter: [0; 6],
            naechste: 0,
            mittel: Vec3::ZERO,
            folgt: 0.0,
            fehlt: 0,
            gilt: 0.0,
            dran: None,
            seither: 0,
            offen: 0,
            rollt: false,
            weich: 1.0,
            tanzt: 1.0,
        }
    }

    /// Ort und Halbmesser von allem, was sich gerade bewegt, siehe
    /// [`crate::Licht::am_feuer_rollt`].
    pub fn rollt(&mut self, mut kugeln: impl Iterator<Item = Vec4>) {
        if let Some(mitte) = self.mitte {
            self.rollt |= kugeln.any(|k| k.xyz().distance(mitte) < k.w + ECKE);
        }
    }

    pub fn stapel(&self) -> &wgpu::TextureView {
        self.karte.as_ref().map_or(&self.leer, |k| &k.stapel)
    }

    /// Wählt das Feuer und was in diesem Bild entsteht. `daten` sind die fertigen Bilddaten
    /// samt den Schattenstufen, hinein kommt die Auswahl um das Feuer.
    pub fn vorbereiten(
        &mut self,
        g: &Geraet,
        daten: &mut BildDaten,
        lichter: &[Lichtquelle],
        bewegt: &[(Bewegtes, bool)],
    ) {
        self.dran = None;
        daten.schatten[FEUERSICHT] = Mat4::ZERO;
        let auge = daten.auge_zeit.xyz();
        let am_auge = |l: &Lichtquelle| l.candela() / l.ort.distance_squared(auge).max(0.25);
        let hellstes = |bis: f32, um: Vec3| {
            lichter
                .iter()
                .filter(|l| l.halbmesser > 0.0 && l.ort.distance(um) < bis)
                .max_by(|a, b| am_auge(a).total_cmp(&am_auge(b)))
        };
        let bestes = hellstes(f32::MAX, auge);
        // Das bisherige behält die Karte, bis ein anderes deutlich heller ist.
        let bisher = self.mitte.and_then(|m| hellstes(WANDERT, m));
        let feuer = match (bisher, bestes) {
            (Some(a), Some(b)) if am_auge(b) < HELLER * am_auge(a) => Some(a),
            (_, b) => b,
        };
        let Some(feuer) = feuer else {
            self.fehlt += 1;
            if self.fehlt > FEHLT && self.mitte.take().is_some() {
                self.gilt = 0.0;
                g.schreiben(&self.werte, &[Feuerdaten::zeroed()]);
            }
            return;
        };
        self.fehlt = 0;
        // Brennende Scheite nehmen ihrer eigenen Flamme nichts.
        let vorn = (0.9 * feuer.halbmesser).clamp(0.05, 0.5);
        let dt = daten.sonne_dt.w;
        let [zieht, traege] = ZIEHT.map(|t| 1.0 - (-dt / t).exp());
        let mitte = match self.mitte {
            Some(m)
                if m.distance(feuer.ort) < WANDERT && (0.4..2.5).contains(&(vorn / self.vorn)) =>
            {
                self.mittel = self.mittel.lerp(feuer.ort, traege);
                if self.mittel.distance(m) > TANZT[0] + TANZT[1] * feuer.halbmesser {
                    self.folgt = FOLGT;
                }
                if self.folgt > 0.0 {
                    *self.mitte.insert(m.lerp(feuer.ort, zieht))
                } else {
                    m
                }
            }
            _ => {
                self.fertig = 0;
                self.alter = [0; 6];
                self.offen = 0;
                self.gilt = 0.0;
                self.mittel = feuer.ort;
                self.folgt = 0.0;
                self.vorn = vorn;
                *self.mitte.insert(feuer.ort)
            }
        };
        let getragen = self.folgt > 0.0;
        self.folgt = (self.folgt - dt).max(0.0);
        self.alter = self.alter.map(|a| a.saturating_add(1));
        if self.fertig == (1 << SEITEN.len()) - 1 {
            self.gilt = (self.gilt + 1.0 / GLEITEN).min(1.0);
        }
        self.seither = self.seither.saturating_add(1);
        let regt_sich = getragen
            || std::mem::take(&mut self.rollt)
            || daten.wind.xy().length() > WIND_AB
            || bewegt
                .iter()
                .any(|(b, _)| b.hoechstens > 0.0 && b.mitte.distance(mitte) < b.radius + ECKE);
        let ganz = self.fertig == (1 << SEITEN.len()) - 1;
        // Hört die Bewegung auf, zeigen die übrigen Seiten noch den Stand davor.
        if regt_sich {
            self.offen = SEITEN.len();
        }
        if !ganz || self.offen > 0 || self.seither >= RUHT {
            daten.schatten[FEUERSICHT] = matrix(Vec3::Y, mitte, FEUERWEITE);
            daten.schatten_faellig.x |= 1 << FEUERSICHT;
            self.dran = Some(*daten);
            let blick = daten.proj_sicht_ruhig;
            // Kommt alles zur Ruhe, zählt nur noch, welche Seite am ältesten ist.
            let im_blick = |i| regt_sich && sieht(&blick, mitte, i);
            self.naechste = naechste(self.fertig, &self.alter, im_blick);
            self.alter[self.naechste] = 0;
            self.mitten[self.naechste] = mitte.extend(BREIT[usize::from(getragen)]);
        }
        g.schreiben(
            &self.werte,
            &[Feuerdaten {
                mitte: mitte.extend(self.vorn),
                werte: Vec4::new(
                    self.gilt,
                    WANDERT + 0.5 * feuer.halbmesser,
                    self.weich,
                    self.tanzt,
                ),
                seiten: std::array::from_fn(|i| seitenmatrix(self.mitten[i], i, self.vorn)),
                mitten: self.mitten,
            }],
        );
    }

    pub fn faellig(&self) -> bool {
        self.dran.is_some()
    }

    /// Zeichnet höchstens eine Seite.
    pub fn zeichnen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        flaechen: &[&dyn Oberflaeche],
    ) {
        let Some(mut daten) = self.dran.take() else {
            return;
        };
        let karte = self.karte.get_or_insert_with(|| Karte::neu(g, szene));
        let seite = self.naechste;
        daten.schatten[FEUERSICHT] = seitenmatrix(self.mitten[seite], seite, self.vorn);
        g.schreiben(&karte.daten, &[daten]);
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Feuerkarte"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &karte.seiten[seite],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        d.set_bind_group(0, &karte.gruppe, &[]);
        #[expect(clippy::cast_possible_truncation)]
        for f in flaechen {
            f.schatten(szene, &mut d, FEUERSICHT as u32);
        }
        self.fertig |= 1 << seite;
        self.seither = 0;
        self.offen = self.offen.saturating_sub(1);
    }
}
