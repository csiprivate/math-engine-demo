//! Himmelstabellen, Wolken, Kugelfunktionen und Umgebungswürfel.

use crate::werk::{HALB, Kern, Stapel, Werk, Zugriff, blick, kacheln, raum};
use bytemuck::{Pod, Zeroable};
use glam::Vec4;
use grafik::{Art, Geraet, textur::Textur, wgpu};
use szene::{
    LichtDaten, Szene,
    licht::{HIMMEL_GROESSE, UMGEBUNG_N, UMGEBUNG_STUFEN},
};

const OBEN: [u32; 2] = [512, 96];
const FERN: [u32; 3] = [128, 64, 32];
/// Rundbild der fernen Haufenwolken und die Teile, in denen es sich erneuert.
const HAUFEN: [u32; 2] = [4096, 256];
const HAUFEN_TEILE: u32 = 32;
/// Solange sich die Luft ändert, sind die Teile grösser. Rundum ist es dann nach einer
/// halben Sekunde neu.
const HAUFEN_EILIG: u32 = 8;
const WOLKEN_N: u32 = 2048;
const WOLKEN_STUFEN: u32 = 10;
/// Stelle der Kugelfunktionen in [`LichtDaten`].
const SH_AB: u64 = std::mem::offset_of!(LichtDaten, himmel_sh) as u64;
const SH_BYTES: u64 = 9 * size_of::<Vec4>() as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Seite {
    nr: f32,
    rauheit: f32,
    frei: [f32; 2],
}

struct Lauf {
    kern: Kern,
    gruppe: wgpu::BindGroup,
    mass: [u32; 3],
}

impl Lauf {
    fn laufen(&self, w: &Werk, s: &Szene, b: &mut wgpu::CommandEncoder) {
        self.kern.laufen(w, s, b, &self.gruppe, self.mass);
    }
}

/// Was mit dem Rundbild der Haufenwolken in diesem Bild geschieht.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rundbild {
    Ganz,
    Reihum,
    /// Reihum in grösseren Teilen, solange jemand das Wetter verstellt.
    Eilig,
    /// Wolken als Körper schreiben es selbst.
    Fremd,
}

pub struct Himmel {
    /// Obere Hälfte ohne Wolken, fein genug für den Hintergrund.
    pub oben: Textur,
    pub durchlass: Textur,
    pub mehrfach: Textur,
    /// Eingestreutes Licht zwischen Auge und Gegenstand bis 32 km.
    pub fern: wgpu::TextureView,
    pub wolken: Stapel,
    /// Ferne Haufen- und Schichtwolken als Rundbild.
    pub haufen: Textur,
    haufen_backen: Lauf,
    /// Vorgerechneter Anteil der Spiegelung nach Blickwinkel und Rauheit.
    pub glanz: Textur,
    glanz_backen: Lauf,
    stoffe: [Lauf; 2],
    backen: Lauf,
    verkleinern: Vec<Lauf>,
    je_bild: [Lauf; 5],
    sh: wgpu::Buffer,
    wuerfel: Kern,
    /// Je Seite die Bindungen aller Rauheitsstufen.
    seiten: Vec<Vec<(wgpu::BindGroup, [u32; 3])>>,
}

impl Himmel {
    pub fn neu(g: &Geraet, w: &Werk, s: &Szene) -> Self {
        let m = w.modul(
            g,
            "Himmel",
            &[include_str!("tabellen.wgsl"), include_str!("himmel.wgsl")],
        );
        let mh = w.modul(
            g,
            "Haufenwolken",
            &[include_str!("tabellen.wgsl"), include_str!("haufen.wgsl")],
        );
        let mw = w.modul(g, "Wolken", &[include_str!("wolken.wgsl")]);
        let durchlass = Textur::feld(g, "Durchlass", 256, 64, HALB);
        let mehrfach = Textur::feld(g, "Mehrfachstreuung", 32, 32, HALB);
        let oben = Textur::feld(g, "Himmel oben", OBEN[0], OBEN[1], HALB);
        let fern = raum(g, "Dunst", FERN);
        let r16 = wgpu::TextureFormat::R16Float;
        let wolken = Stapel::neu(g, "Wolken", [WOLKEN_N; 2], WOLKEN_STUFEN, r16);
        let haufen = Textur::feld(g, "Haufenwolken", HAUFEN[0], HAUFEN[1], HALB);
        let sh = g.speicher("Kugelfunktionen", SH_BYTES);
        let boden = g.speicher("Licht auf dem Boden", 32);
        let filter = || wgpu::BindingResource::Sampler(&w.filter);

        let lauf = |modul: &wgpu::ShaderModule,
                    name: &'static str,
                    arten: &[Art],
                    teile: &[wgpu::BindingResource<'_>],
                    mass: [u32; 3]| {
            let kern = Kern::neu(g, w, s, modul, name, Zugriff::Eigen, arten);
            let gruppe = kern.gruppe(g, w, teile);
            Lauf { kern, gruppe, mass }
        };
        let tab = [Art::Textur, Art::Textur, Art::Filter];
        let tabellen = || [(&durchlass).into(), (&mehrfach).into(), filter()];
        let mit = |arten: &[Art]| [&tab[..], arten].concat();

        let stoffe = [
            lauf(
                &m,
                "durchlass_rechnen",
                &[Art::Feld(HALB)],
                &[(&durchlass).into()],
                [32, 8, 1],
            ),
            // Die eigene Tabelle fehlt an Bindung 2, der Shader liest sie hier nicht.
            lauf(
                &m,
                "mehrfach_rechnen",
                &mit(&[Art::Feld(HALB)]),
                &[
                    (&durchlass).into(),
                    (&durchlass).into(),
                    filter(),
                    (&mehrfach).into(),
                ],
                [4, 4, 1],
            ),
        ];
        let backen = lauf(
            &mw,
            "wolken_backen",
            &[Art::Feld(r16)],
            &[blick(&wolken.stufen[0])],
            kacheln(wolken.mass(0)),
        );
        let rg16 = wgpu::TextureFormat::Rg16Float;
        let glanz = Textur::feld(g, "Glanztabelle", 64, 64, rg16);
        let glanz_backen = lauf(
            &m,
            "glanz_backen",
            &[Art::Feld(rg16)],
            &[(&glanz).into()],
            [8, 8, 1],
        );
        let verkleinern = (1..WOLKEN_STUFEN)
            .map(|i| {
                let i_ = i as usize;
                lauf(
                    &mw,
                    "wolken_verkleinern",
                    &[Art::Feld(r16), Art::Textur],
                    &[blick(&wolken.stufen[i_]), blick(&wolken.stufen[i_ - 1])],
                    kacheln(wolken.mass(i)),
                )
            })
            .collect();

        let [d, me, f] = tabellen();
        let ansicht = &s.licht.himmel;
        let je_bild = [
            lauf(
                &m,
                "oben_rechnen",
                &mit(&[Art::Feld(HALB)]),
                &[d.clone(), me.clone(), f.clone(), (&oben).into()],
                kacheln(OBEN),
            ),
            lauf(
                &m,
                "boden_rechnen",
                &mit(&[Art::Textur, Art::Textur, Art::Textur, Art::Schreiben]),
                &[
                    d.clone(),
                    me.clone(),
                    f.clone(),
                    (&oben).into(),
                    blick(&wolken.ganz),
                    (&haufen).into(),
                    boden.as_entire_binding(),
                ],
                [1, 1, 1],
            ),
            lauf(
                &m,
                "himmel_rechnen",
                &mit(&[
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Lesen,
                    Art::Feld(HALB),
                ]),
                &[
                    d.clone(),
                    me.clone(),
                    f.clone(),
                    (&oben).into(),
                    blick(&wolken.ganz),
                    (&haufen).into(),
                    boden.as_entire_binding(),
                    ansicht.into(),
                ],
                kacheln(HIMMEL_GROESSE),
            ),
            lauf(
                &m,
                "sh_rechnen",
                &[Art::Textur, Art::Schreiben, Art::Filter],
                &[ansicht.into(), sh.as_entire_binding(), filter()],
                [1, 1, 1],
            ),
            lauf(
                &m,
                "fern_rechnen",
                &mit(&[Art::FeldRaum(HALB)]),
                &[d.clone(), me.clone(), f.clone(), blick(&fern)],
                [FERN[0] / 8, FERN[1] / 8, 1],
            ),
        ];

        // Bindung 6 ist das Ziel selbst, der Shader liest dort nicht.
        let haufen_backen = lauf(
            &mh,
            "haufen_backen",
            &mit(&[
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Lesen,
                Art::Feld(HALB),
            ]),
            &[
                d.clone(),
                me.clone(),
                f.clone(),
                (&oben).into(),
                blick(&wolken.ganz),
                (&oben).into(),
                boden.as_entire_binding(),
                (&haufen).into(),
            ],
            kacheln(HAUFEN),
        );

        let wuerfel = Kern::neu(
            g,
            w,
            s,
            &m,
            "wuerfel_rechnen",
            Zugriff::Eigen,
            &[Art::Textur, Art::Uniform, Art::Filter, Art::Feld(HALB)],
        );
        let seiten = (0..6_u8)
            .map(|nr| {
                (0..UMGEBUNG_STUFEN)
                    .map(|stufe| {
                        let werte = g.uniform::<Seite>("Würfelseite");
                        #[expect(clippy::cast_precision_loss)]
                        let rauheit = stufe as f32 / (UMGEBUNG_STUFEN - 1) as f32;
                        g.schreiben(
                            &werte,
                            &[Seite {
                                nr: f32::from(nr),
                                rauheit,
                                frei: [0.0; 2],
                            }],
                        );
                        let ziel = s.licht.umgebung.create_view(&wgpu::TextureViewDescriptor {
                            dimension: Some(wgpu::TextureViewDimension::D2),
                            base_mip_level: stufe,
                            mip_level_count: Some(1),
                            base_array_layer: u32::from(nr),
                            array_layer_count: Some(1),
                            ..Default::default()
                        });
                        let gruppe = wuerfel.gruppe(
                            g,
                            w,
                            &[
                                ansicht.into(),
                                werte.as_entire_binding(),
                                filter(),
                                blick(&ziel),
                            ],
                        );
                        (gruppe, kacheln([UMGEBUNG_N >> stufe; 2]))
                    })
                    .collect()
            })
            .collect();

        Self {
            oben,
            durchlass,
            mehrfach,
            fern,
            wolken,
            haufen,
            haufen_backen,
            glanz,
            glanz_backen,
            stoffe,
            backen,
            verkleinern,
            je_bild,
            sh,
            wuerfel,
            seiten,
        }
    }

    /// Einmal beim Start.
    pub fn backen(&self, w: &Werk, s: &Szene, b: &mut wgpu::CommandEncoder) {
        self.glanz_backen.laufen(w, s, b);
        self.backen.laufen(w, s, b);
        for l in &self.verkleinern {
            l.laufen(w, s, b);
        }
    }

    /// Nach jeder Änderung der Luft.
    pub fn stoffe_rechnen(&self, w: &Werk, s: &Szene, b: &mut wgpu::CommandEncoder) {
        for l in &self.stoffe {
            l.laufen(w, s, b);
        }
    }

    /// Himmel, Dunst und Kugelfunktionen, dazu die genannten Würfelseiten. Die
    /// fernen Wolken entstehen nur bei [`Rundbild::Ganz`] auf einmal, sonst stückweise.
    /// Wolken entstehen in jedem vierten Bild, Dunst in jedem zweiten der übrigen.
    /// `nr` ist die Bildnummer.
    pub fn rechnen(
        &self,
        w: &Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        seiten: std::ops::Range<usize>,
        rundbild: Rundbild,
        nr: u32,
    ) {
        let haufen_ganz = rundbild == Rundbild::Ganz;
        let h = &self.haufen_backen;
        let [breit, hoch, _] = h.mass;
        let teile = match rundbild {
            Rundbild::Ganz => 1,
            Rundbild::Eilig => HAUFEN_EILIG,
            Rundbild::Reihum | Rundbild::Fremd => HAUFEN_TEILE,
        };
        // Die Wolken brauchen Himmel und Bodenlicht, alles Weitere die Wolken.
        for l in &self.je_bild[..2] {
            l.laufen(w, s, b);
        }
        if haufen_ganz || rundbild != Rundbild::Fremd && nr % 4 == 1 {
            h.kern.laufen(w, s, b, &h.gruppe, [breit / teile, hoch, 1]);
        }
        let [.., ansicht, sh, fern] = &self.je_bild;
        ansicht.laufen(w, s, b);
        sh.laufen(w, s, b);
        // Nach einem Schnitt oder Sprung der Sonne muss alles auf einmal stimmen.
        if nr.is_multiple_of(2) || seiten.len() > 1 {
            fern.laufen(w, s, b);
        }
        b.copy_buffer_to_buffer(&self.sh, 0, &s.licht.daten, SH_AB, SH_BYTES);
        let alle: Vec<_> = self.seiten[seiten].iter().flatten().collect();
        self.wuerfel.laufen_mehrfach(w, s, b, &alle);
    }
}
