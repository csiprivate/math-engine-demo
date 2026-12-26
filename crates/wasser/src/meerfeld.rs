//! Das Meer am Ufer neben dem wandernden Bereich. Sein Löser folgt dem Spieler am Ufer
//! entlang, siehe [`crate::uferlage`].
//!
//! Wo Meer und Bereich übereinander liegen, liest das Meer den Boden des Bereichs und schreibt
//! sein Wasser hinein. Zieht der Bereich weg, behält es den letzten Boden. Fern vom Spieler und
//! vor Ufern, die der Löser nicht kann, ruht es, dort steht im Bild die offene See.
//!
//! Seine Felder liegen in sich gerade, erste Zelle an der Ecke. Beim Umzug wandern sie um ganze
//! Zellen, was bleibt, behält jeden Wert.
//!
//! - **Vom vorigen Schritt:** Boden und Steine des Bereichs.
//! - **Aus dem laufenden:** Lage des Bereichs, `Felder::meer`.
//! - **Gibt frei:** `Felder::wasser`, soweit es dem Meer gehört, `meer_gilt`, `meermitte` und
//!   `meerrand` im Shader.
//! - **Aufträge:** keine.

use crate::{
    rechner::Rechner,
    uferlage::{Ausschnitt, mitte, wuenschen},
};
use glam::{IVec2, UVec2, Vec2};
use grafik::{Art, Geraet, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};
use szene::{
    FELDER_WGSL, GEMEINSAM_WGSL, Szene,
    bereich::{Bereich, MITTIG, TAKT},
    felder::{BODEN_N, GEBIET, WASSER_N},
};

/// So nah am gerechneten Meer rechnet es, in m vom Rand bis zur Mitte des Bereichs.
const NAH: f32 = 60.0;
/// So viele Schritte dauert der Übergang zwischen Brandung und offener See im Bild.
const BLENDE: f32 = 240.0;
/// So viele Schritte laufen die Wellen auf, bis sie den Strand bis zur üblichen Höhe genetzt
/// haben. Mehrere Wellengruppen zu 45 s gehören dazu.
const NETZEN: f32 = 90.0 * 120.0;
/// So oft wächst der nasse Saum daneben mit, in Schritten.
const SAUMTAKT: u16 = 12;
/// So oft holt das Meer den Boden des Bereichs. Es sind 64 MiB, wenn beide sich decken.
const ALLE: u64 = 16;

/// Weiter landwärts der Uferlinie kommt kein Auflauf, in m. Gemessen sind 8 bis 13 m.
const AUFLAUF: f32 = 20.0;
/// In so viele Teile je Kante zerfällt die gemeinsame Fläche, um das zu prüfen.
const PROBEN: u16 = 16;

/// So viele Schritte liegen zwischen zwei Umzügen mindestens.
const PAUSE: u64 = 16;
/// Weiter als so viele Umzugsschritte neben dem Ziel blendet es aus und beginnt dort neu.
const SPRUNG: i32 = 4;

/// Eigener Boden, nur neben einem wandernden Bereich.
struct Boden {
    grund: Textur,
    sand: Textur,
    sohle: Textur,
    feuchte: Textur,
    legen: Rechner,
    gruppe: wgpu::BindGroup,
    /// Nimmt beim Umzug eine Scheibe eines Felds auf
    scheibe: wgpu::Buffer,
}

pub struct Meerfeld {
    boden: Option<Boden>,
    /// Anteil des Gerechneten im Bild, 0 bis 1
    gilt: f32,
    /// Wie weit seine Wellen den Strand schon genetzt haben, 0 bis 1
    genetzt: f32,
    /// Ecke in Umzugsschritten, `None`, solange nichts gerechnet wurde
    ecke: Option<IVec2>,
    /// Wo es liegen soll, und für welche Lagen von Bereich und Meer das gefragt wurde
    ziel: Option<IVec2>,
    gefragt: Option<(IVec2, Option<IVec2>)>,
    ausschnitt: Ausschnitt,
    zuletzt: u64,
    /// Es blendet gerade ein, sein Becken läuft noch voll.
    kommt: bool,
    /// Ob es bei diesen Lagen von Bereich und Meer nur trockenen Strand mit ihm teilt
    trocken: Option<([IVec2; 2], bool)>,
}

/// Was vor einem Schritt mit dem Meer geschah.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lage {
    Bleibt,
    /// Es liegt an einem neuen Ort, das Becken ist noch leer.
    Neu,
    /// Um so viele Umzugsschritte weiter, der Boden ist schon da.
    Umgezogen(IVec2),
}

/// Gemeinsames Rechteck von Meer und Bereich in einem Feld mit `n` Zellen je Kante, geteilt an
/// der Naht des Bereichs: Platz im Bereich, Platz im Meer, Mass.
fn gemeinsam(bereich: IVec2, meer: IVec2, n: u32) -> Vec<[UVec2; 3]> {
    let je = n.cast_signed() / 16;
    let von = bereich.max(meer);
    let bis = bereich.min(meer) + 16;
    if (bis - von).min_element() <= 0 {
        return Vec::new();
    }
    let [von, bis, meer] = [von, bis, meer].map(|e| (e - MITTIG) * je);
    let n = n.cast_signed();
    let achse = |von: i32, bis: i32| {
        let naht = (von.div_euclid(n) + 1) * n;
        [(von, bis.min(naht)), (naht.min(bis), bis)]
            .into_iter()
            .filter(|(a, b)| a < b)
    };
    achse(von.y, bis.y)
        .flat_map(|z| achse(von.x, bis.x).map(move |x| (x, z)))
        .map(|((x0, x1), (z0, z1))| {
            let zelle = IVec2::new(x0, z0);
            let mass = IVec2::new(x1 - x0, z1 - z0);
            [Bereich::platz(zelle, n.cast_unsigned()), zelle - meer, mass].map(|v| v.as_uvec2())
        })
        .collect()
}

fn stelle(t: &wgpu::Texture, ab: UVec2) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        origin: wgpu::Origin3d {
            x: ab.x,
            y: ab.y,
            z: 0,
        },
        ..t.as_image_copy()
    }
}

fn gross(mass: UVec2) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: mass.x,
        height: mass.y,
        depth_or_array_layers: 1,
    }
}

/// Holt den Boden des Bereichs ins Meer.
fn holen(b: &mut wgpu::CommandEncoder, lagen: [IVec2; 2], bereich: &Textur, meer: &Textur) {
    let [bei, ecke] = lagen;
    for [q, p, mass] in gemeinsam(bei, ecke, meer.textur.width()) {
        let (von, nach) = (stelle(&bereich.textur, q), stelle(&meer.textur, p));
        b.copy_texture_to_texture(von, nach, gross(mass));
    }
}

/// Scheiben, in denen ein Feld mit `n` Zellen je Kante um `weg` Zellen wandert: woher, wohin,
/// Mass. In dieser Folge überschreibt keine, was eine spätere noch braucht.
fn scheiben(n: u32, weg: IVec2) -> Vec<[UVec2; 3]> {
    let n = n.cast_signed();
    let mut alle = Vec::new();
    for (achse, w) in [(IVec2::X, weg.x), (IVec2::Y, weg.y)] {
        let dick = w.abs();
        if dick == 0 || dick >= n {
            continue;
        }
        let quer = (IVec2::ONE - achse) * n;
        for i in 0..n / dick - 1 {
            // Der Inhalt rückt gegen `weg`: Wer nach rechts zieht, beginnt links.
            let nach = if w > 0 { i } else { n / dick - 1 - i } * dick;
            let [von, nach] = [nach + w, nach].map(|k| (achse * k).as_uvec2());
            alle.push([von, nach, (quer + achse * dick).as_uvec2()]);
        }
    }
    alle
}

/// Schiebt den Inhalt eines Felds, ohne dass ein Wert sich ändert.
fn schieben(b: &mut wgpu::CommandEncoder, feld: &Textur, weg: IVec2, scheibe: &wgpu::Buffer) {
    let t = &feld.textur;
    let bytes = t.format().block_copy_size(None).unwrap_or(16);
    debug_assert!(weg.abs().max_element() <= t.width().cast_signed() / 16);
    for [von, nach, mass] in scheiben(t.width(), weg) {
        let zeile = mass.x * bytes;
        debug_assert!(zeile.is_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let puffer = || wgpu::TexelCopyBufferInfo {
            buffer: scheibe,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(zeile),
                rows_per_image: None,
            },
        };
        b.copy_texture_to_buffer(stelle(t, von), puffer(), gross(mass));
        b.copy_buffer_to_texture(puffer(), stelle(t, nach), gross(mass));
    }
}

/// Zellen, die ein Umzug um `weg` neu dazunimmt, als Rechtecke im Meer: erste Zelle, Mass.
fn streifen(n: u32, weg: IVec2) -> Vec<[IVec2; 2]> {
    let n = n.cast_signed();
    if weg.abs().max_element() >= n {
        return vec![[IVec2::ZERO, IVec2::splat(n)]];
    }
    let ab = |w: i32| if w > 0 { n - w } else { 0 };
    let mut alle = Vec::new();
    if weg.x != 0 {
        alle.push([IVec2::new(ab(weg.x), 0), IVec2::new(weg.x.abs(), n)]);
    }
    if weg.y != 0 {
        alle.push([IVec2::new(0, ab(weg.y)), IVec2::new(n, weg.y.abs())]);
    }
    alle
}

impl Boden {
    /// Land der Ringe in diese Rechtecke, darüber den Boden des Bereichs.
    fn auslegen(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ecke: IVec2,
        neu: &[[IVec2; 2]],
    ) {
        let erste = (ecke - MITTIG) * (BODEN_N / 16).cast_signed();
        let mut d = befehle.begin_compute_pass(&Default::default());
        let gruppen = [&szene.bild_gruppe, &szene.felder.gruppe, &self.gruppe];
        for [platz, mass] in neu {
            let zelle = erste + platz;
            let direkt = [platz.x, platz.y, zelle.x, zelle.y].map(i32::cast_unsigned);
            let n = mass.as_uvec2() / 8;
            self.legen.starten(&mut d, &gruppen, direkt, [n.x, n.y, 1]);
        }
        drop(d);
        self.nachholen(szene, befehle, ecke);
    }

    fn nachholen(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder, ecke: IVec2) {
        let f = &szene.felder;
        let lagen = [szene.bereich.ecke(), ecke];
        for (von, nach) in [
            (&f.grund, &self.grund),
            (&f.sand, &self.sand),
            (&f.sohle, &self.sohle),
        ] {
            holen(befehle, lagen, von, nach);
        }
    }
}

impl Meerfeld {
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        let fest = szene.bucht.alte_bucht();
        let boden = (!fest).then(|| {
            let einzel = TextureFormat::R32Float;
            let paar = TextureFormat::Rg32Float;
            let feld = |name, format| Textur::feld(g, name, BODEN_N, BODEN_N, format);
            let grund = feld("Meergrund", einzel);
            let sand = feld("Meersand", einzel);
            let sohle = feld("Meersohle", paar);
            let feuchte = Textur::feld(g, "Meerfeuchte", 1, 1, TextureFormat::Rgba16Float);
            // Halb voll: Der Strand am Wasser ist nass, der Film versickert dort langsam.
            g.queue.write_texture(
                feuchte.textur.as_image_copy(),
                bytemuck::cast_slice(&[0x3800_u16, 0, 0, 0]),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(8),
                    rows_per_image: None,
                },
                feuchte.textur.size(),
            );
            let l = g.layout(
                "Meergrund",
                &[Art::Feld(einzel), Art::Feld(einzel), Art::Feld(paar)],
            );
            let m = g.shader(
                "Meergrund",
                &[GEMEINSAM_WGSL, FELDER_WGSL, include_str!("meergrund.wgsl")],
            );
            let layouts = [&szene.bild_layout, &szene.felder.layout, &l];
            Boden {
                legen: Rechner::neu(g, &m, "meergrund_legen", &layouts),
                gruppe: g.gruppe(
                    "Meergrund",
                    &l,
                    &[(&grund).into(), (&sand).into(), (&sohle).into()],
                ),
                grund,
                sand,
                sohle,
                feuchte,
                // Eine Scheibe von 4,096 m aus dem Feld mit den grössten Zellen
                scheibe: g.speicher(
                    "Meerscheibe",
                    u64::from(BODEN_N) * u64::from(BODEN_N / 16) * 8,
                ),
            }
        });
        Self {
            boden,
            gilt: f32::from(u8::from(fest)),
            genetzt: f32::from(u8::from(fest)),
            ecke: fest.then_some(MITTIG),
            ziel: None,
            gefragt: None,
            ausschnitt: Ausschnitt::ganz(MITTIG),
            zuletzt: 0,
            kommt: false,
            trocken: None,
        }
    }

    /// Grund, Sand, Sohle und Feuchte, die das Meer liest.
    pub fn boden<'a>(&'a self, szene: &'a Szene) -> [&'a Textur; 4] {
        let f = &szene.felder;
        match &self.boden {
            Some(b) => [&b.grund, &b.sand, &b.sohle, &b.feuchte],
            None => [&f.grund, &f.sand, &f.sohle, &f.feuchte],
        }
    }

    /// Ob das Meer etwas zu rechnen hat.
    pub fn rechnet(&self) -> bool {
        self.gilt > 0.0
    }

    /// Ob es anhalten darf: eingelaufen, und keine Stelle, die es mit dem Bereich teilt,
    /// erreichen seine Wellen. Dann liest kein Sand, kein Stein und kein Körper sein Wasser.
    pub fn abseits(&mut self, szene: &Szene) -> bool {
        if self.boden.is_none() || self.kommt {
            return false;
        }
        let lagen = [szene.bereich.ecke(), self.ecke()];
        if self.trocken.is_none_or(|(fuer, _)| fuer != lagen) {
            let form = &**szene.bucht.gelaende();
            let von = mitte(lagen[0].max(lagen[1])) - 0.5 * GEBIET;
            let bis = mitte(lagen[0].min(lagen[1])) + 0.5 * GEBIET;
            let mut trocken = true;
            if (bis - von).min_element() > 0.0 {
                let teile = (bis - von) / f32::from(PROBEN);
                for k in 0..(PROBEN + 1) * (PROBEN + 1) {
                    let p = Vec2::new(f32::from(k % (PROBEN + 1)), f32::from(k / (PROBEN + 1)));
                    let landwaerts = form.ufer((von + p * teile).as_dvec2()).abstand;
                    trocken &= landwaerts > AUFLAUF;
                }
            }
            self.trocken = Some((lagen, trocken));
        }
        self.trocken.is_some_and(|(_, t)| t)
    }

    /// Ecke in Umzugsschritten
    pub fn ecke(&self) -> IVec2 {
        self.ecke.unwrap_or(MITTIG)
    }

    /// Mitte in m
    pub fn mitte(&self) -> Vec2 {
        mitte(self.ecke())
    }

    /// Was das Bild gerade vom gerechneten Meer zeigt: kleinstes x und z, grösstes x und z in
    /// m, und wie weit es gilt.
    pub fn im_bild(&self) -> ([f32; 4], f32) {
        (self.ausschnitt.rand, self.gilt)
    }

    /// Wohin es soll, `None`, wo es nichts zu rechnen gibt. Gefragt wird nur nach einem Umzug.
    fn suchen(&mut self, szene: &Szene) -> Option<IVec2> {
        let bei = szene.bereich.ecke();
        // Ruht es, zählt die alte Lage nicht mehr.
        let jetzt = self.ecke.filter(|_| self.gilt > 0.0);
        if self.gefragt != Some((bei, jetzt)) {
            self.gefragt = Some((bei, jetzt));
            let ziel = wuenschen(&**szene.bucht.gelaende(), bei, jetzt);
            self.ziel = ziel.filter(|z| {
                let weit = (mitte(*z) - szene.bereich.mitte()).abs();
                weit.max_element() - 0.5 * GEBIET < NAH
            });
        }
        self.ziel
    }

    /// Vor jedem Schritt des Meers: ob es rechnet, wo es liegt, und der Boden dafür.
    pub fn beginnen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
    ) -> Lage {
        if self.boden.is_none() {
            return Lage::Bleibt;
        }
        let wunsch = self.suchen(szene);
        let bild = |s: &Self| {
            let nass = s.genetzt.min(s.gilt);
            ([s.gilt, nass], s.ausschnitt.rand, s.ecke)
        };
        let vorher = bild(self);
        let mut lage = Lage::Bleibt;
        if self.gilt <= 0.0 {
            // Fronten und Schaum rechnen nur in geraden Schritten. Bis dahin stände im Bild
            // noch, was am alten Ort lag.
            let Some(ziel) = wunsch.filter(|_| nr.0.is_multiple_of(TAKT)) else {
                return Lage::Bleibt;
            };
            self.ecke = Some(ziel);
            self.ausschnitt = Ausschnitt::ganz(ziel);
            self.genetzt = 0.0;
            lage = Lage::Neu;
        }
        let Some(ecke) = self.ecke else {
            return Lage::Bleibt;
        };
        let nah = wunsch.filter(|z| (z - ecke).abs().max_element() <= SPRUNG);
        let soll = f32::from(u8::from(nah.is_some()));
        self.kommt = self.gilt < soll;
        self.gilt += (soll - self.gilt).clamp(-1.0 / BLENDE, 1.0 / BLENDE);
        if (self.gilt - soll).abs() < 0.5 / BLENDE {
            self.gilt = soll;
        }
        if lage == Lage::Bleibt {
            #[expect(clippy::cast_precision_loss)]
            let dt = 1.0 / SCHRITTE_PRO_SEKUNDE as f32;
            let schritt = self.ausschnitt.fuehren(ecke, nah.unwrap_or(ecke), dt);
            let darf = nr.0.is_multiple_of(TAKT) && nr.0 >= self.zuletzt + PAUSE;
            if schritt != IVec2::ZERO && darf {
                self.ecke = Some(ecke + schritt);
                self.zuletzt = nr.0;
                lage = Lage::Umgezogen(schritt);
            }
        }
        self.boden_fuehren(szene, befehle, nr, lage);
        if nr.0.is_multiple_of(SAUMTAKT.into()) {
            self.genetzt = (self.genetzt + f32::from(SAUMTAKT) / NETZEN).min(1.0);
        }
        let jetzt = bild(self);
        if vorher != jetzt {
            let (f, m) = (&szene.felder, self.mitte());
            f.meer_setzen(g, befehle, jetzt.0, m, jetzt.1);
        }
        lage
    }

    fn boden_fuehren(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
        lage: Lage,
    ) {
        let Some(b) = &self.boden else { return };
        let ecke = self.ecke();
        match lage {
            Lage::Neu => {
                let alles = [[IVec2::ZERO, IVec2::splat(BODEN_N.cast_signed())]];
                b.auslegen(szene, befehle, ecke, &alles);
            }
            Lage::Umgezogen(schritt) => {
                let weg = schritt * (BODEN_N / 16).cast_signed();
                for t in [&b.grund, &b.sand, &b.sohle] {
                    schieben(befehle, t, weg, &b.scheibe);
                }
                b.auslegen(szene, befehle, ecke, &streifen(BODEN_N, weg));
            }
            Lage::Bleibt if nr.0.is_multiple_of(ALLE) => b.nachholen(szene, befehle, ecke),
            Lage::Bleibt => {}
        }
    }

    /// Nach jedem Schritt, in dem das Meer gerechnet hat, und nach dem Süsswasser.
    pub fn uebergeben(&self, szene: &Szene, befehle: &mut wgpu::CommandEncoder) {
        let f = &szene.felder;
        for [q, p, mass] in gemeinsam(szene.bereich.ecke(), self.ecke(), WASSER_N) {
            let (von, nach) = (stelle(&f.meer.textur, p), stelle(&f.wasser.textur, q));
            befehle.copy_texture_to_texture(von, nach, gross(mass));
        }
    }
}

/// Zwei Fassungen eines Felds, die mit dem Meer umziehen. Danach steht in beiden dasselbe.
pub struct Umzugspaar {
    umziehen: Rechner,
    gruppen: [wgpu::BindGroup; 2],
    paar: [wgpu::Texture; 2],
    art: Umzugsart,
}

/// Wie sich ein Feld in den neuen Streifen fortsetzt, siehe `meerumzug.wgsl`.
#[derive(Clone, Copy)]
pub enum Umzugsart {
    Gleich = 0,
    Schaum = 1,
    Fronten = 2,
}

impl Umzugspaar {
    pub fn neu(g: &Geraet, paar: &[Textur; 2], art: Umzugsart) -> Self {
        let format = paar[0].textur.format();
        let name = if format == TextureFormat::Rgba16Float {
            "rgba16float"
        } else {
            "rgba32float"
        };
        let l = g.layout("Meerumzug", &[Art::Textur, Art::Feld(format)]);
        let quelle =
            include_str!("meerumzug.wgsl").replace("FORMAT, write", &format!("{name}, write"));
        let m = g.shader("Meerumzug", &[&quelle]);
        Self {
            umziehen: Rechner::neu(g, &m, "umziehen", &[&l]),
            gruppen: [0, 1].map(|i: usize| {
                g.gruppe("Meerumzug", &l, &[(&paar[i]).into(), (&paar[1 - i]).into()])
            }),
            paar: paar.each_ref().map(|t| t.textur.clone()),
            art,
        }
    }

    /// `schritt` in Umzugsschritten, bei 16 beginnt das Feld leer. `aktuell` nennt die gültige Fassung.
    pub fn umziehen(&self, befehle: &mut wgpu::CommandEncoder, schritt: IVec2, aktuell: usize) {
        let t = &self.paar[aktuell];
        let weg = match self.art {
            // Die Zeilen sind Plätze, keine Orte.
            Umzugsart::Fronten => IVec2::new(schritt.x * t.width().cast_signed() / 16, 0),
            _ => schritt * t.width().cast_signed() / 16,
        };
        let direkt = [
            weg.x.cast_unsigned(),
            weg.y.cast_unsigned(),
            self.art as u32,
            0,
        ];
        let n = [t.width().div_ceil(8), t.height().div_ceil(8), 1];
        self.umziehen.starten(
            &mut befehle.begin_compute_pass(&Default::default()),
            &[&self.gruppen[aktuell]],
            direkt,
            n,
        );
        let neu = &self.paar[1 - aktuell];
        befehle.copy_texture_to_texture(neu.as_image_copy(), t.as_image_copy(), t.size());
    }
}
