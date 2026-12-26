//! Fernes Licht über einer Landschaft: Schatten von Berg und Graten, offener Himmel
//! in den Tälern und Schatten der Schleierwolken.
//!
//! Eingang ist ein [`Hoehenraster`], die Herkunft ist gleich. Das Bild liest zwei
//! Karten über die Funktionen aus [`wgsl`]:
//!
//! - **Schattengrenze.** Für jeden Ort die Höhe, unter der Gelände die Sonne
//!   verdeckt, und der Abstand des Verdeckers für den Halbschatten. Jeder
//!   Durchgang verdoppelt die abgesuchte Strecke. Ein Durchgang je Bild hält die
//!   Karte frisch.
//! - **Himmelssicht.** Welcher Anteil des Himmels über einer Fläche frei ist und
//!   wohin sie sich öffnet. Sie ändert sich nur mit der Landschaft.
//!
//! Formeln und Messwerte stehen in `docs/recherche/licht-insel.md`.

use crate::werk::{HALB, Kern, Werk, Zugriff, blick, kacheln};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec4};
use grafik::{Art, Geraet, textur::Textur, wgpu};
use std::f32::consts::{FRAC_PI_2, TAU};
use szene::Szene;

/// Höhen in den Zellmitten eines quadratischen Blatts, Zeile für Zeile nach `z`.
#[derive(Clone, Copy, Debug)]
pub struct Hoehenraster<'a> {
    /// Zellen je Kante.
    pub n: usize,
    /// Kante einer Zelle in m.
    pub weite: f32,
    /// Ecke mit dem kleinsten `x` und `z`.
    pub ecke: Vec2,
    pub hoehen: &'a [f32],
}

/// Feiner als so viele Zellen je Kante rechnet die Karte nicht. Auf einer Insel von
/// 4 km sind das 4 m, siehe Prüfung in der Unterlage.
const ZELLEN: usize = 1024;
/// Verdecker, die näher liegen als so viele Zellen, zählen nicht. Sonst beschattete
/// sich ein Hang über seine eigene grobe Zelle.
const ANFANG: f32 = 2.0;
/// Durchgänge, die für jede Karte reichen: 2^14 Zellen.
const DURCHGAENGE: usize = 15;
/// Tiefer als hier wirft die Sonne keinen berechneten Schatten mehr, als Sinus.
const FLACH: f32 = 0.02;
/// Ausserhalb des Blatts liegt nichts, was Schatten wirft.
const NICHTS: f32 = -1.0e4;

/// Blatt in der Auflösung der Karten, das Meer liegt auf 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Blatt {
    pub n: usize,
    pub weite: f32,
    pub ecke: Vec2,
    pub hoehen: Vec<f32>,
}

/// Rechnet jede Zelle für sich, die Zeilen auf mehrere Fäden verteilt.
#[expect(clippy::disallowed_methods, reason = "Laden: Schatten der Berge")]
fn zellen<T: Copy + Default + Send>(n: usize, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    let mut werte = vec![T::default(); n * n];
    let faeden = std::thread::available_parallelism().map_or(4, |z| z.get().min(16));
    let zeilen = n.div_ceil(faeden).max(1);
    std::thread::scope(|s| {
        for (teil, werte) in werte.chunks_mut(zeilen * n).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, w) in werte.iter_mut().enumerate() {
                    *w = f(i % n, teil * zeilen + i / n);
                }
            });
        }
    });
    werte
}

/// Bilinear in Zellen, 0 ist die Mitte der ersten. `None` ausserhalb.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn lesen(werte: &[f32], n: usize, p: Vec2) -> Option<f32> {
    let ende = (n - 1) as f32;
    if p.x < 0.0 || p.y < 0.0 || p.x >= ende || p.y >= ende {
        return None;
    }
    let (i, j) = (p.x as usize, p.y as usize);
    let f = p.fract();
    let k = j * n + i;
    let oben = werte[k] + (werte[k + 1] - werte[k]) * f.x;
    let unten = werte[k + n] + (werte[k + n + 1] - werte[k + n]) * f.x;
    Some(oben + (unten - oben) * f.y)
}

/// Waagrechte Richtung zur Sonne und Tangens ihrer Höhe.
fn strahl(sonne: Vec3) -> (Vec2, f32) {
    let flach = Vec2::new(sonne.x, sonne.z);
    let laenge = flach.length().max(1e-6);
    (flach / laenge, sonne.y / laenge)
}

impl Blatt {
    /// Mittelt je vier Zellen, bis die Karte klein genug ist. Der Höchstwert höbe
    /// die Schattengrenze um rund einen halben Meter an.
    ///
    /// # Panics
    /// Wenn die Zahl der Höhen nicht zu `n` passt.
    #[must_use]
    pub fn neu(r: &Hoehenraster<'_>) -> Self {
        assert_eq!(r.hoehen.len(), r.n * r.n, "Höhenraster ist nicht voll");
        assert!(r.n > 1, "Höhenraster ist leer");
        let mut b = Self {
            n: r.n,
            weite: r.weite,
            ecke: r.ecke,
            hoehen: r.hoehen.iter().map(|h| h.max(0.0)).collect(),
        };
        while b.n > ZELLEN {
            // Eine ungerade letzte Zeile fällt weg, dort liegt Meer.
            let (n, h) = (b.n, &b.hoehen);
            let klein = zellen(n / 2, |x, z| {
                let k = 2 * z * n + 2 * x;
                0.25 * (h[k] + h[k + 1] + h[k + n] + h[k + n + 1])
            });
            b.hoehen = klein;
            b.n /= 2;
            b.weite *= 2.0;
        }
        b
    }

    /// Strecke, nach der auch der höchste Berg keinen Schatten mehr wirft.
    #[expect(clippy::cast_precision_loss)]
    fn weitester(&self, steigung: f32) -> f32 {
        let gipfel = self.hoehen.iter().copied().fold(0.0, f32::max);
        (gipfel / steigung).min(1.5 * self.n as f32 * self.weite)
    }

    /// Schattengrenze auf dem Prozessor: Höhe über der Zelle und Abstand des
    /// Verdeckers, beides in m. Ein Punkt ist beleuchtet, wenn er höher über dem
    /// Boden liegt als die Grenze. Dieselbe Rechnung wie auf der Karte.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn schattengrenze(&self, sonne: Vec3) -> Vec<[f32; 2]> {
        let (d, steigung) = strahl(sonne);
        if sonne.y < FLACH {
            return vec![[NICHTS, 0.0]; self.n * self.n];
        }
        let (n, weite) = (self.n, self.weite);
        let anfang = ANFANG * weite;
        let mut grenze = zellen(n, |x, z| {
            let p = Vec2::new(x as f32, z as f32) + d * ANFANG;
            lesen(&self.hoehen, n, p).map_or([NICHTS, 0.0], |h| [h - anfang * steigung, anfang])
        });
        for strecke in strecken(weite, self.weitester(steigung)) {
            let [hoehe, weg] = [0, 1].map(|k| grenze.iter().map(|g| g[k]).collect::<Vec<_>>());
            let alt = std::mem::take(&mut grenze);
            grenze = zellen(n, |x, z| {
                let hier = alt[z * n + x];
                let p = Vec2::new(x as f32, z as f32) + d * (strecke / weite);
                match lesen(&hoehe, n, p).zip(lesen(&weg, n, p)) {
                    Some((h, w)) if h - strecke * steigung > hier[0] => {
                        [h - strecke * steigung, w + strecke]
                    }
                    _ => hier,
                }
            });
        }
        for (g, h) in grenze.iter_mut().zip(&self.hoehen) {
            g[0] -= h;
        }
        grenze
    }

    /// Freier Anteil des Himmels über dem Hang, 0 bis 1, und die Richtung, in die er
    /// sich öffnet. Was die Fläche selbst abgewandt ist, zählt nicht als verdeckt:
    /// Ein glatter Hang hat überall 1. Das Licht rechnet seine Neigung schon ein.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn himmelssicht(&self) -> Vec<Vec4> {
        const RICHTUNGEN: usize = 16;
        const SCHRITTE: usize = 40;
        let (n, weite, h) = (self.n, self.weite, &self.hoehen);
        let weit = (0.35 * n as f32).max(2.0);
        // Die Abstände wachsen im gleichen Verhältnis.
        let abstaende: [f32; SCHRITTE] =
            std::array::from_fn(|i| weit.powf(i as f32 / (SCHRITTE - 1) as f32));
        let strahlen: [Vec2; RICHTUNGEN] =
            std::array::from_fn(|k| Vec2::from_angle(TAU * (k as f32 + 0.5) / RICHTUNGEN as f32));
        zellen(n, |x, z| {
            let k = z * n + x;
            let bei = |x: usize, z: usize| h[z * n + x];
            let (links, rechts) = (x.saturating_sub(1), (x + 1).min(n - 1));
            let (vorn, hinten) = (z.saturating_sub(1), (z + 1).min(n - 1));
            let gefaelle = Vec2::new(
                (bei(rechts, z) - bei(links, z)) / ((rechts - links) as f32 * weite),
                (bei(x, hinten) - bei(x, vorn)) / ((hinten - vorn) as f32 * weite),
            );
            let normale = Vec3::new(-gefaelle.x, 1.0, -gefaelle.y).normalize();
            let (mut frei, mut ganz) = (0.0, 0.0);
            let mut offen = Vec3::ZERO;
            for d in strahlen {
                let mut steil = 0.0_f32;
                for a in abstaende {
                    let p = Vec2::new(x as f32, z as f32) + d * a;
                    if let Some(dort) = lesen(h, n, p) {
                        steil = steil.max((dort - h[k]) / (a * weite));
                    }
                }
                let eigen = gefaelle.dot(d).max(0.0).atan();
                let ab = steil.atan().max(eigen);
                let quer = Vec2::new(normale.x, normale.z).dot(d);
                ganz += kosinusanteil(normale.y, quer, eigen);
                frei += kosinusanteil(normale.y, quer, ab);
                let (s, c) = ab.sin_cos();
                offen += Vec3::new(d.x * c.powi(3), 1.0 - s.powi(3), d.y * c.powi(3));
            }
            offen
                .normalize_or(Vec3::Y)
                .extend((frei / ganz.max(1e-6)).clamp(0.0, 1.0))
        })
    }
}

/// Integral von `n·ω` über die Höhenwinkel von `ab` bis zum Zenit in einer
/// Himmelsrichtung. `quer` ist der Anteil der Normale in diese Richtung.
fn kosinusanteil(auf: f32, quer: f32, ab: f32) -> f32 {
    let (s, c) = ab.sin_cos();
    (auf * 0.5 * c * c + quer * 0.5 * (FRAC_PI_2 - ab - s * c)).max(0.0)
}

/// Strecken der Durchgänge nach dem ersten, jede doppelt so lang wie die vorige.
fn strecken(weite: f32, weit: f32) -> impl Iterator<Item = f32> {
    (0..DURCHGAENGE - 1)
        .scan(weite, |s, _| {
            let jetzt = *s;
            *s *= 2.0;
            Some(jetzt)
        })
        .take_while(move |s| *s < weit)
}

/// Entspricht `Gang` in `berg.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Gang {
    /// Waagrechte Richtung zur Sonne, Tangens ihrer Höhe, Strecke in m.
    strahl: Vec4,
    /// Ecke, Kante einer Zelle und Kante des Blatts in m.
    lage: Vec4,
}

/// Shaderteil mit `berg_sonne` und `berg_himmel`. Er belegt in Gruppe `gruppe` ab
/// `ab` drei Bindungen in der Reihenfolge von [`Berg::bindungen`].
#[must_use]
pub fn wgsl(gruppe: u32, ab: u32) -> String {
    let mut text = include_str!("berg_lesen.wgsl").replace("BERG_GRUPPE", &gruppe.to_string());
    for i in 0..3 {
        text = text.replace(&format!("BERG_{i}"), &(ab + i).to_string());
    }
    text
}

/// Arten der Bindungen aus [`wgsl`].
pub const ARTEN: [Art; 3] = [Art::Uniform, Art::Textur, Art::Textur];

/// Karten einer Landschaft auf der Grafikkarte.
pub struct Berg {
    blatt: Blatt,
    lage: wgpu::Buffer,
    /// Grenze über dem Boden in m, Abstand des Verdeckers in m, Wolkenlicht 0 bis 1,
    /// Boden in m. Nahe der Grenze trägt der erste Wert die feinen Stufen.
    sicht: Textur,
    himmel: Textur,
    gaenge: Vec<wgpu::Buffer>,
    k_erster: Kern,
    k_doppeln: Kern,
    k_ablegen: Kern,
    erster: wgpu::BindGroup,
    doppeln: Vec<wgpu::BindGroup>,
    ablegen: [wgpu::BindGroup; 2],
    /// Nächster Durchgang und ihre Zahl in dieser Runde, ohne das Ablegen.
    gang: usize,
    zahl: usize,
}

impl Berg {
    #[expect(clippy::too_many_lines, reason = "nur Aufbau")]
    pub(crate) fn neu(
        g: &Geraet,
        w: &Werk,
        s: &Szene,
        wolken: &wgpu::TextureView,
        raster: &Hoehenraster<'_>,
    ) -> Self {
        use wgpu::TextureFormat as F;
        let blatt = Blatt::neu(raster);
        #[expect(clippy::cast_possible_truncation)]
        let n = blatt.n as u32;
        let m = w.modul(g, "Bergschatten", &[include_str!("berg.wgsl")]);
        let feld = |name, format| Textur::feld(g, name, n, n, format);
        let hoehe = feld("Berghöhen", F::R32Float);
        let himmel = feld("Himmelssicht", F::Rgba8Unorm);
        let sicht = feld("Schattengrenze", HALB);
        let arbeit = ["Grenze A", "Grenze B"].map(|name| feld(name, F::Rg32Float));
        let laden = |t: &Textur, bytes: &[u8]| {
            g.textur_schreiben(
                t.textur.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(n * 4),
                    rows_per_image: None,
                },
                t.textur.size(),
            );
        };
        laden(&hoehe, bytemuck::cast_slice(&blatt.hoehen));
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let offen: Vec<[u8; 4]> = blatt
            .himmelssicht()
            .iter()
            .map(|o| {
                let rund = |x: f32| (x * 255.0).round() as u8;
                let r = o.truncate() * 0.5 + 0.5;
                [rund(r.x), rund(r.y), rund(r.z), rund(o.w)]
            })
            .collect();
        laden(&himmel, offen.as_flattened());

        let kern = |name, arten: &[Art]| Kern::neu(g, w, s, &m, name, Zugriff::Eigen, arten);
        let k_erster = kern(
            "berg_erster",
            &[
                Art::Uniform,
                Art::Filter,
                Art::Textur,
                Art::Feld(F::Rg32Float),
            ],
        );
        let k_doppeln = kern(
            "berg_doppeln",
            &[
                Art::Uniform,
                Art::Filter,
                Art::Textur,
                Art::Feld(F::Rg32Float),
            ],
        );
        let k_ablegen = kern(
            "berg_ablegen",
            &[
                Art::Uniform,
                Art::Filter,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Feld(HALB),
            ],
        );
        let gaenge: Vec<_> = (0..DURCHGAENGE)
            .map(|_| g.uniform::<Gang>("Bergschatten"))
            .collect();
        let filter = || wgpu::BindingResource::Sampler(&w.filter);
        let erster = k_erster.gruppe(
            g,
            w,
            &[
                gaenge[0].as_entire_binding(),
                filter(),
                (&hoehe).into(),
                (&arbeit[0]).into(),
            ],
        );
        // Durchgang k liest, was der vorige geschrieben hat.
        let doppeln = (1..DURCHGAENGE)
            .map(|k| {
                let teile = [
                    gaenge[k].as_entire_binding(),
                    filter(),
                    (&arbeit[(k - 1) % 2]).into(),
                    (&arbeit[k % 2]).into(),
                ];
                k_doppeln.gruppe(g, w, &teile)
            })
            .collect();
        let ablegen = [0, 1].map(|i| {
            let teile = [
                gaenge[0].as_entire_binding(),
                filter(),
                (&arbeit[i]).into(),
                (&hoehe).into(),
                blick(wolken),
                (&sicht).into(),
            ];
            k_ablegen.gruppe(g, w, &teile)
        });
        let berg = Self {
            lage: g.uniform::<Vec4>("Berglage"),
            sicht,
            himmel,
            gaenge,
            k_erster,
            k_doppeln,
            k_ablegen,
            erster,
            doppeln,
            ablegen,
            gang: 0,
            zahl: 0,
            blatt,
        };
        g.schreiben(&berg.lage, &[berg.lage()]);
        berg
    }

    #[expect(clippy::cast_precision_loss)]
    fn lage(&self) -> Vec4 {
        let b = &self.blatt;
        Vec4::new(b.ecke.x, b.ecke.y, b.weite, b.n as f32 * b.weite)
    }

    /// Was die Funktionen aus [`wgsl`] lesen, zu den [`ARTEN`].
    #[must_use]
    pub fn bindungen(&self) -> [wgpu::BindingResource<'_>; 3] {
        [
            self.lage.as_entire_binding(),
            (&self.sicht).into(),
            (&self.himmel).into(),
        ]
    }

    #[must_use]
    pub fn blatt(&self) -> &Blatt {
        &self.blatt
    }

    /// Schattengrenze als Bild, für Prüfungen.
    #[must_use]
    pub fn grenze(&self) -> &wgpu::Texture {
        &self.sicht.textur
    }

    /// Durchgänge bis zur nächsten fertigen Karte, das Ablegen mitgezählt.
    #[must_use]
    pub fn runde(&self) -> usize {
        self.zahl + 1
    }

    /// Ein Durchgang je Bild, mit `ganz` die volle Runde. Unter dem Horizont bleibt
    /// die letzte Karte stehen, dort scheint keine Sonne.
    pub(crate) fn rechnen(
        &mut self,
        g: &Geraet,
        w: &Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        sonne: Vec3,
        ganz: bool,
    ) {
        if ganz {
            self.gang = 0;
        }
        if self.gang == 0 {
            if sonne.y < FLACH {
                return;
            }
            self.beginnen(g, sonne);
        }
        #[expect(clippy::cast_possible_truncation)]
        let mass = kacheln([self.blatt.n as u32; 2]);
        loop {
            if self.gang == 0 {
                self.k_erster.laufen(w, s, b, &self.erster, mass);
            } else if self.gang < self.zahl {
                let gruppe = &self.doppeln[self.gang - 1];
                self.k_doppeln.laufen(w, s, b, gruppe, mass);
            } else {
                let gruppe = &self.ablegen[(self.zahl - 1) % 2];
                self.k_ablegen.laufen(w, s, b, gruppe, mass);
                self.gang = 0;
                return;
            }
            self.gang += 1;
            if !ganz {
                return;
            }
        }
    }

    /// Alle Durchgänge einer Runde rechnen mit derselben Sonne.
    fn beginnen(&mut self, g: &Geraet, sonne: Vec3) {
        let (d, steigung) = strahl(sonne);
        let lage = self.lage();
        let anfang = ANFANG * self.blatt.weite;
        let weit = self.blatt.weitester(steigung);
        let alle = std::iter::once(anfang).chain(strecken(self.blatt.weite, weit));
        self.zahl = 0;
        for (strecke, puffer) in alle.zip(&self.gaenge) {
            let strahl = Vec4::new(d.x, d.y, steigung, strecke);
            g.schreiben(puffer, &[Gang { strahl, lage }]);
            self.zahl += 1;
        }
    }
}
