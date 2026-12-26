//! Sieben Schattenstufen um den Blickpunkt.

use glam::{Mat4, Vec2, Vec3, Vec4, Vec4Swizzles};
use grafik::{Geraet, textur::Textur, wgpu};
use szene::{
    Bewegtes, BildDaten, Bucht, Oberflaeche, Schattenteil, Szene, TIEFE_FORMAT,
    bild::SCHATTEN_STUFEN, licht::SCHATTEN_N,
};

/// Tiefenspanne aller Stufen in m. Bei 5° Sonnenhöhe wirft damit noch ein 30 m
/// hoher Fels vom Rand der Bucht seinen Schatten hinein. Wie in `schatten.wgsl`.
const TIEFE: f32 = 800.0;
/// So viele feine Stufen entstehen in jedem Bild neu, die übrigen reihum.
const STAENDIG: usize = 3;
/// So weit darf die Sonne einer Stufe davonlaufen, ein Zehntel ihrer Breite.
/// Bei echter Geschwindigkeit sind das 13 s.
const SONNE_SPIEL: f32 = 0.000_93;
/// So weit darf sich Bewegtes von seinem Abbild entfernen, in Texeln. Der Versatz
/// gegen Selbstschatten in `sonne_sicht_weich` deckt einen ganzen.
const WEG_SPIEL: f32 = 0.5;
/// Bis hierher gilt eine Stufe im Bild, siehe `sonne_sicht_weich`.
const GILT: f32 = 0.985 - 0.09;
const REIHUM: usize = SCHATTEN_STUFEN - STAENDIG;
/// Stufen, die Ruhendes in einer eigenen Karte halten, sobald sich darin etwas
/// bewegt. Die feineren entstehen ohnehin jedes Bild neu. In der gröbsten misst ein
/// Texel 12,5 cm, dort dürfen Bäume stillstehen, und die Karte kostete weitere 16 MiB.
const TEILBAR: std::ops::Range<usize> = 3..6;

pub struct Schatten {
    matrizen: [Mat4; SCHATTEN_STUFEN],
    mitten: [Vec3; SCHATTEN_STUFEN],
    faellig: [bool; SCHATTEN_STUFEN],
    /// Sonnenrichtung, mit der die Stufe gezeichnet ist.
    sonnen: [Vec3; SCHATTEN_STUFEN],
    /// Weg des Bewegten, seit die Stufe entstand, in m.
    wege: [f32; SCHATTEN_STUFEN],
    sichten: Vec<wgpu::TextureView>,
    /// Zu welchen Stufen es gerade eine Karte mit Ruhendem gibt.
    geteilt: [bool; SCHATTEN_STUFEN],
    /// In welchen Stufen in diesem Bild Bewegtes darüber kommt.
    darueber: [bool; SCHATTEN_STUFEN],
    /// Ruhendes der Stufen [`TEILBAR`], angelegt beim ersten Bedarf.
    ruhend: Option<Ruhend>,
    nr: usize,
    /// Kante der feinsten Stufe in m.
    fein: f32,
}

struct Ruhend {
    textur: wgpu::Texture,
    sichten: Vec<wgpu::TextureView>,
}

fn sicht(textur: &wgpu::Texture, lage: usize) -> wgpu::TextureView {
    textur.create_view(&wgpu::TextureViewDescriptor {
        label: Some("Schattenstufe"),
        format: Some(TIEFE_FORMAT),
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: u32::try_from(lage).unwrap_or(0),
        array_layer_count: Some(1),
        ..Default::default()
    })
}

impl Ruhend {
    fn neu(g: &Geraet) -> Self {
        let textur = Textur::neu(
            g,
            "Schatten ruhend",
            [
                SCHATTEN_N,
                SCHATTEN_N,
                u32::try_from(TEILBAR.len()).unwrap_or(1),
            ],
            TIEFE_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        )
        .textur;
        let sichten = (0..TEILBAR.len()).map(|i| sicht(&textur, i)).collect();
        Self { textur, sichten }
    }

    /// Kopiert das Ruhende einer Stufe in ihre gültige Karte.
    fn kopieren(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder, stufe: usize) {
        let ort = |texture, lage: usize| wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: u32::try_from(lage).unwrap_or(0),
            },
            aspect: wgpu::TextureAspect::All,
        };
        befehle.copy_texture_to_texture(
            ort(&self.textur, stufe - TEILBAR.start),
            ort(&szene.licht.schatten, stufe),
            wgpu::Extent3d {
                width: SCHATTEN_N,
                height: SCHATTEN_N,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// Kante der gröbsten Stufe in m.
const WEIT: f32 = 256.0;

/// Kantenlänge einer Stufe in m. Zwischen feinster und gröbster wachsen alle im
/// gleichen Verhältnis.
#[expect(clippy::cast_precision_loss)]
fn kante(fein: f32, stufe: usize) -> f32 {
    fein * (WEIT / fein).powf(stufe as f32 / (SCHATTEN_STUFEN - 1) as f32)
}

/// Wer in die Hocke geht, sieht Schatten aus wenigen Dezimetern. Die feinste
/// Stufe schrumpft dann auf 2 m oder 1 m. Der Spielraum verhindert, dass sie an
/// der Grenze hin und her springt.
fn feinste(bisher: f32, ueber: f32) -> f32 {
    let passt = |kante: f32, spiel: f32| ueber <= kante * 0.45 * spiel;
    if passt(1.0, if bisher <= 1.0 { 1.15 } else { 1.0 }) {
        1.0
    } else if passt(2.0, if bisher <= 2.0 { 1.15 } else { 1.0 }) {
        2.0
    } else {
        4.0
    }
}

/// Abbildung einer Stufe, auf ganze Texel gerastet, damit Kanten beim Gehen
/// nicht kriechen. Tiefe 1 liegt zur Sonne hin.
#[expect(clippy::cast_precision_loss)]
pub fn matrix(sonne: Vec3, mitte: Vec3, weite: f32) -> Mat4 {
    let u = Vec3::Y.cross(sonne).normalize_or(Vec3::X);
    let v = sonne.cross(u);
    let texel = weite / SCHATTEN_N as f32;
    let rasten = |x: f32, r: f32| (x / r).round() * r;
    let (mu, mv, ms) = (
        rasten(u.dot(mitte), texel),
        rasten(v.dot(mitte), texel),
        rasten(sonne.dot(mitte), 8.0),
    );
    let halb = 2.0 / weite;
    Mat4::from_cols(
        (u * halb).extend(-mu * halb),
        (v * halb).extend(-mv * halb),
        (sonne / TIEFE).extend(0.5 - ms / TIEFE),
        Vec4::W,
    )
    .transpose()
}

/// Ein Bit je Stufe.
fn maske(stufen: &[bool; SCHATTEN_STUFEN]) -> u32 {
    (0..)
        .zip(stufen)
        .fold(0, |m, (i, f)| m | u32::from(*f) << i)
}

/// Feinste Stufe, in der die Kugel ganz steht. Jeder ihrer Punkte liest seinen
/// Schatten dort oder in einer feineren.
fn umfasst(matrizen: &[Mat4; SCHATTEN_STUFEN], fein: f32, b: &Bewegtes) -> usize {
    (0..SCHATTEN_STUFEN)
        .position(|i| {
            let p = matrizen[i].transform_point3(b.mitte);
            p.truncate().abs().max_element() + 2.0 * b.radius / kante(fein, i) < GILT
        })
        .unwrap_or(SCHATTEN_STUFEN - 1)
}

/// Steht ein Teil der Kugel in der Stufe?
fn beruehrt(m: &Mat4, weite: f32, b: &Bewegtes) -> bool {
    let p = m.transform_point3(b.mitte);
    p.truncate().abs().max_element() < 1.0 + 2.0 * b.radius / weite
}

impl Schatten {
    pub fn neu(szene: &Szene) -> Self {
        let sichten = (0..SCHATTEN_STUFEN)
            .map(|i| sicht(&szene.licht.schatten, i))
            .collect();
        Self {
            matrizen: [Mat4::ZERO; SCHATTEN_STUFEN],
            mitten: [Vec3::ZERO; SCHATTEN_STUFEN],
            faellig: [false; SCHATTEN_STUFEN],
            sonnen: [Vec3::ZERO; SCHATTEN_STUFEN],
            wege: [0.0; SCHATTEN_STUFEN],
            sichten,
            geteilt: [false; SCHATTEN_STUFEN],
            darueber: [false; SCHATTEN_STUFEN],
            ruhend: None,
            nr: 0,
            fein: 4.0,
        }
    }

    /// Wählt die Stufen, die dieses Bild neu entstehen, und legt alle
    /// Abbildungen in `daten` ab. Alte Stufen behalten ihre alte Abbildung.
    ///
    /// Bewegt sich in einer der Stufen [`TEILBAR`] nur, was sein Baustein getrennt
    /// zeichnet, bleibt Ruhendes stehen, und die Stufe behält ihre Abbildung.
    pub fn vorbereiten(
        &mut self,
        daten: &mut BildDaten,
        bucht: &Bucht,
        schnitt: bool,
        bewegt: &[(Bewegtes, bool)],
    ) {
        let sonne = daten.sonne_dt.xyz();
        if sonne.y < -0.01 {
            self.faellig.fill(false);
            self.darueber.fill(false);
            daten.schatten.fill(Mat4::ZERO);
            daten.schatten_faellig.x = 0;
            daten.schatten_faellig.y = 0;
            self.sonnen.fill(Vec3::ZERO);
            return;
        }
        self.nr += 1;
        let auge = daten.auge_zeit.xyz();
        let vorn = (daten.proj_sicht_invers.w_axis.xyz() * Vec3::new(1.0, 0.0, 1.0))
            .normalize_or(Vec3::NEG_Z);
        let ueber = (auge.y - bucht.sandhoehe(Vec2::new(auge.x, auge.z)).max(0.0)).max(0.0);
        let fein = feinste(if schnitt { 4.0 } else { self.fein }, ueber);
        let umgestellt = fein != self.fein;
        self.fein = fein;
        let bis: Vec<usize> = bewegt
            .iter()
            .map(|(b, _)| umfasst(&self.matrizen, fein, b))
            .collect();
        for i in 0..SCHATTEN_STUFEN {
            let weite = kante(fein, i);
            let mitte = Self::mitte(auge, vorn, bucht, weite);
            let weit = self.mitten[i].distance(mitte) > 0.12 * weite;
            let spiel = WEG_SPIEL * weite / SCHATTEN_N as f32;
            // Was nie so weit kommt, verlangt auch keine neue Stufe.
            let darin = || {
                bewegt.iter().zip(&bis).filter(|((b, _), bis)| {
                    b.hoechstens > spiel && i <= **bis && beruehrt(&self.matrizen[i], weite, b)
                })
            };
            let weg = darin().map(|((b, _), _)| b.weg).fold(0.0, f32::max);
            let alle_teilen = darin().all(|((_, teilt), _)| *teilt);
            self.wege[i] += weg;
            let davon = self.wege[i] > spiel;
            // Hört die Bewegung kurz auf, bleibt die Stufe geteilt, bis Ruhendes
            // ohnehin neu entsteht.
            let teilen = TEILBAR.contains(&i) && alle_teilen && (weg > 0.0 || self.geteilt[i]);
            // Grobe Stufen kommen alle vier Bilder ohnehin dran.
            let spiel_sonne = SONNE_SPIEL * if i < STAENDIG { 1.0 } else { 5.0 };
            let gewandert = self.sonnen[i].distance(sonne) > spiel_sonne;
            self.faellig[i] = schnitt
                || umgestellt
                || gewandert
                || teilen != self.geteilt[i]
                || davon && !teilen
                || weit
                || i < STAENDIG
                || self.nr % REIHUM == (i - STAENDIG) % REIHUM;
            if self.faellig[i] {
                self.geteilt[i] = teilen && weg > 0.0;
                self.mitten[i] = mitte;
                self.sonnen[i] = sonne;
                self.matrizen[i] = matrix(sonne, mitte, weite);
            }
            self.darueber[i] = self.geteilt[i] && (davon || self.faellig[i]);
            if self.faellig[i] || self.darueber[i] {
                self.wege[i] = 0.0;
            }
        }
        daten.schatten[..SCHATTEN_STUFEN].copy_from_slice(&self.matrizen);
        daten.schatten_faellig.x = maske(&self.faellig);
        daten.schatten_faellig.y = maske(&self.darueber);
    }

    /// Die Stufe liegt auf dem Boden vor dem Betrachter. Um das Auge herum
    /// bliebe in den feinen Stufen fast alles leer.
    fn mitte(auge: Vec3, vorn: Vec3, bucht: &Bucht, weite: f32) -> Vec3 {
        let ueber = (auge.y - bucht.sandhoehe(Vec2::new(auge.x, auge.z)).max(0.0)).max(0.0);
        let mut p = auge + vorn * (weite * 0.3).max(ueber.min(weite) * 1.1).min(40.0);
        p.y = bucht.sandhoehe(Vec2::new(p.x, p.z)).max(0.0);
        // Wer hoch steht, sieht den Boden erst in den groben Stufen.
        p.y += (auge.y - p.y).max(0.0) * 0.25;
        p
    }

    pub fn zeichnen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        flaechen: &[&dyn Oberflaeche],
    ) {
        if self.geteilt.contains(&true) && self.ruhend.is_none() {
            self.ruhend = Some(Ruhend::neu(g));
        }
        for (stufe, sicht) in self.sichten.iter().enumerate() {
            #[expect(clippy::cast_possible_truncation)]
            let nr = stufe as u32;
            let durchlauf = |befehle: &mut wgpu::CommandEncoder,
                             sicht,
                             leeren,
                             f: &dyn Fn(&mut wgpu::RenderPass<'_>)| {
                let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Schattenstufe"),
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: sicht,
                        depth_ops: Some(wgpu::Operations {
                            load: if leeren {
                                wgpu::LoadOp::Clear(0.0)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                d.set_bind_group(0, &szene.bild_gruppe, &[]);
                f(&mut d);
            };
            let ruhend = self.ruhend.as_ref().filter(|_| self.geteilt[stufe]);
            let Some(ruhend) = ruhend else {
                if self.faellig[stufe] {
                    durchlauf(befehle, sicht, true, &|d| {
                        flaechen.iter().for_each(|f| f.schatten(szene, d, nr));
                    });
                }
                continue;
            };
            let teil = |d: &mut wgpu::RenderPass<'_>, teil| {
                for f in flaechen {
                    f.schattenteil(szene, d, nr, teil);
                }
            };
            if self.faellig[stufe] {
                let karte = &ruhend.sichten[stufe - TEILBAR.start];
                durchlauf(befehle, karte, true, &|d| teil(d, Schattenteil::Ruhend));
            }
            if self.darueber[stufe] {
                ruhend.kopieren(szene, befehle, stufe);
                durchlauf(befehle, sicht, false, &|d| teil(d, Schattenteil::Bewegt));
            }
        }
    }
}
