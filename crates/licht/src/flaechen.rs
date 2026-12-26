//! Beleuchtung der festen Oberflächen: Sonnenmaske, nahes Rücklicht,
//! Zusammensetzen, Wasserfilm, Dunst und Hintergrund.

use crate::feuerkarte::Feuerkarte;
use crate::{
    himmel::Himmel,
    sonden::Sonden,
    werk::{HALB, Kern, Stapel, Werk, Zugriff, blick, kacheln, raum},
};
use grafik::{Art, Geraet, textur::Textur, wgpu};
use szene::{Bildziele, Szene, bild::BildPuffer};

const NAH_STUFEN: u32 = 5;
/// Raumgitter für entfernte Feuer, drei Stufen übereinander. Wie in `lampen.wgsl`.
const GITTER: [u32; 3] = [40, 48, 40];
/// Ab so vielen Lichtern lohnt es sich. Der Baum hat dann 2 n - 1 Knoten.
const GITTER_AB: usize = 32;

/// Zwischenbilder in Bildschirmgrösse.
struct Bilder {
    /// Dieses und das vorige Bild, die Glättung erkennt daran wandernde Schatten.
    maske: [Stapel; 2],
    tiefe: Stapel,
    normale: Stapel,
    glut: Stapel,
    /// Roh, dann dieses und das vorige Bild geglättet im Wechsel.
    nah: [Stapel; 3],
    /// Anteil von `nah`, den besonnte Nachbarn abgeben.
    sonnig: [Stapel; 3],
    frei: [Stapel; 3],
    /// Sicht auf den Lichthof der Sonne.
    hof: [Stapel; 2],
    /// Licht der Flammen ohne Schatten, woher es im Mittel kommt, und mit Schatten.
    flammen: [Stapel; 3],
    /// Wie viel der Flammen jeder Punkt über die letzten Bilder sah, abwechselnd beschrieben.
    flammensicht: [Stapel; 2],
    /// Was die Luft vom Feuer ins Auge streut.
    luftschein: Stapel,
    roh: Stapel,
    offen: Stapel,
    /// Bewegung der festen Flächen. Das Wasser überschreibt danach die gemeinsame.
    bewegung: Textur,
    verkleinern: Vec<(wgpu::BindGroup, [u32; 3])>,
}

pub struct Flaechen {
    /// Ohne und mit Lichträumen, wie `licht`.
    maske: [Kern; 2],
    halb: Kern,
    verkleinern: Kern,
    nah: Kern,
    filtern: Kern,
    gitter: Kern,
    /// Licht der entfernten Feuer und ihre Richtung.
    gitterbilder: [wgpu::TextureView; 2],
    flammen: Kern,
    halbschatten: Kern,
    luft: Kern,
    /// Ohne und mit Lichträumen.
    licht: [Kern; 2],
    glanz: [Kern; 2],
    bilder: Bilder,
    /// Welche Sonnenmaske zuletzt geschrieben wurde.
    neu: usize,
}

impl Flaechen {
    #[expect(clippy::too_many_lines)]
    pub fn neu(g: &Geraet, w: &Werk, s: &Szene, groesse: [u32; 2]) -> Self {
        const SICHT: &str = include_str!("sicht.wgsl");
        let ferne = Sonden::wgsl(1, false);
        let r32 = Art::Feld(wgpu::TextureFormat::R32Float);
        let rgba8 = Art::Feld(wgpu::TextureFormat::Rgba8Unorm);
        let halb = Art::Feld(HALB);
        let maske = [SICHT, include_str!("maske.wgsl")];
        let m_maske = [
            w.modul_ohne_raeume(g, "Sonnenmaske ohne Räume", &maske),
            w.modul(g, "Sonnenmaske", &maske),
        ];
        let m_nah = w.modul(g, "Nahlicht", &[SICHT, &ferne, include_str!("nah.wgsl")]);
        let m_flammen = w.modul(g, "Flammenlicht", &[SICHT, include_str!("lampen.wgsl")]);
        let licht = [SICHT, &ferne, include_str!("licht.wgsl")];
        let m_licht = [
            w.modul_ohne_raeume(g, "Licht ohne Räume", &licht),
            w.modul(g, "Licht", &licht),
        ];
        let relief = Sonden::wgsl(16, true);
        let glanz = [
            SICHT,
            include_str!("tabellen.wgsl"),
            &relief,
            include_str!("dunst.wgsl"),
            include_str!("glanz.wgsl"),
        ];
        let m_glanz = [
            w.modul_ohne_raeume(g, "Glanz ohne Räume", &glanz),
            w.modul(g, "Glanz", &glanz),
        ];
        let kern = |m, name, zugriff, arten: &[Art]| Kern::neu(g, w, s, m, name, zugriff, arten);
        let verkleinern = kern(
            &m_nah,
            "halb_verkleinern",
            Zugriff::Eigen,
            &[Art::Textur, Art::Textur, r32, halb],
        );
        Self {
            maske: m_maske.each_ref().map(|m| {
                kern(
                    m,
                    "maske_rechnen",
                    Zugriff::Alles,
                    &[Art::Tiefe, Art::Textur, rgba8, Art::Textur],
                )
            }),
            halb: kern(
                &m_nah,
                "halb_rechnen",
                Zugriff::Alles,
                &[
                    Art::TexturRaum,
                    Art::TexturRaum,
                    Art::TexturRaum,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Tiefe,
                    Art::Textur,
                    r32,
                    halb,
                    halb,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                ],
            ),
            nah: kern(
                &m_nah,
                "nah_rechnen",
                Zugriff::Eigen,
                &[Art::Textur, Art::Textur, Art::Textur, halb, halb, halb],
            ),
            filtern: kern(
                &m_nah,
                "nah_filtern",
                Zugriff::Eigen,
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    halb,
                    halb,
                    rgba8,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    halb,
                ],
            ),
            gitter: kern(
                &m_flammen,
                "gitter_rechnen",
                Zugriff::Alles,
                &[Art::FeldRaum(HALB), Art::FeldRaum(HALB)],
            ),
            gitterbilder: ["Feuergitter", "Feuergitter Richtung"].map(|n| raum(g, n, GITTER)),
            flammen: kern(
                &m_flammen,
                "flammen_rechnen",
                Zugriff::Alles,
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Tiefe,
                    Art::Textur,
                    halb,
                    halb,
                    Art::TexturRaum,
                    Art::TexturRaum,
                    Art::TiefeStapel,
                    Art::Uniform,
                ],
            ),
            luft: kern(
                &m_flammen,
                "luft_rechnen",
                Zugriff::Alles,
                &[Art::Textur, halb],
            ),
            halbschatten: kern(
                &m_flammen,
                "flammen_glaetten",
                Zugriff::Alles,
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    halb,
                    halb,
                    Art::Textur,
                    Art::Textur,
                ],
            ),
            licht: m_licht.each_ref().map(|m| {
                kern(
                    m,
                    "beleuchten",
                    Zugriff::Alles,
                    &[
                        Art::TexturRaum,
                        Art::TexturRaum,
                        Art::TexturRaum,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Tiefe,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        halb,
                        rgba8,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                    ],
                )
            }),
            glanz: m_glanz.each_ref().map(|m| {
                kern(
                    m,
                    "glanz_rechnen",
                    Zugriff::Alles,
                    &[
                        Art::Textur,
                        Art::Textur,
                        Art::Filter,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::TexturRaum,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Tiefe,
                        Art::Textur,
                        Art::Textur,
                        halb,
                        Art::TexturRaum,
                        Art::TexturRaum,
                        Art::TexturRaum,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                        Art::Textur,
                    ],
                )
            }),
            bilder: Bilder::neu(g, w, &verkleinern, groesse),
            verkleinern,
            neu: 0,
        }
    }

    /// Was die Glättung über die festen Flächen wissen muss: Sonnenmaske dieses und
    /// des vorigen Bilds, dazu ihre Bewegung.
    pub fn verlauf(&self) -> [&wgpu::TextureView; 3] {
        let t = &self.bilder;
        [
            &t.maske[self.neu].ganz,
            &t.maske[1 - self.neu].ganz,
            &t.bewegung.sicht,
        ]
    }

    /// Vom Feuer beleuchtete Luft, ein Viertel aufgelöst.
    pub fn luftschein(&self) -> &wgpu::TextureView {
        &self.bilder.luftschein.ganz
    }

    pub fn groesse(&mut self, g: &Geraet, w: &Werk, groesse: [u32; 2]) {
        self.bilder = Bilder::neu(g, w, &self.verkleinern, groesse);
    }

    pub fn beleuchten(
        &mut self,
        g: &Geraet,
        w: &mut Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        (himmel, sonden, feuerkarte): (&Himmel, &Sonden, &Feuerkarte),
        z: &Bildziele,
    ) {
        self.neu = 1 - self.neu;
        let (p, t) = (&z.puffer, &self.bilder);
        let maske = &t.maske[self.neu].ganz;
        let (neu, alt) = (1 + self.neu, 2 - self.neu);
        let voll = kacheln(z.groesse);
        let halb = kacheln(t.nah[0].groesse);
        let ferne = sonden.bindungen();
        w.abschnitt(b, "sonnenmaske", |w, b| {
            let kern = &self.maske[usize::from(!s.raeume.is_empty())];
            let gruppe = kern.gruppe(
                g,
                w,
                &[
                    (&p.tiefe).into(),
                    (&p.normale).into(),
                    blick(maske),
                    (&p.stoff).into(),
                ],
            );
            kern.laufen(w, s, b, &gruppe, voll);
        });
        w.abschnitt(b, "halbes bild", |w, b| {
            let gruppe = self.halb.gruppe(
                g,
                w,
                &[
                    &ferne[..4],
                    &[
                        (&p.farbe).into(),
                        (&p.normale).into(),
                        (&p.tiefe).into(),
                        blick(maske),
                        blick(&t.tiefe.stufen[0]),
                        blick(&t.normale.ganz),
                        blick(&t.glut.stufen[0]),
                        blick(&t.nah[alt].ganz),
                        blick(&t.frei[alt].ganz),
                        (&p.bewegung).into(),
                        blick(&t.flammen[2].ganz),
                        blick(&t.flammen[1].ganz),
                    ],
                ]
                .concat(),
            );
            self.halb.laufen(w, s, b, &gruppe, halb);
            for (gruppe, mass) in &t.verkleinern {
                self.verkleinern.laufen(w, s, b, gruppe, *mass);
            }
        });
        w.abschnitt(b, "nahlicht", |w, b| {
            let gruppe = self.nah.gruppe(
                g,
                w,
                &[
                    blick(&t.tiefe.ganz),
                    blick(&t.normale.ganz),
                    blick(&t.glut.ganz),
                    blick(&t.nah[0].ganz),
                    blick(&t.frei[0].ganz),
                    blick(&t.sonnig[0].ganz),
                ],
            );
            // Je Zeile nur jedes zweite Feld, siehe `nah_rechnen`.
            let [breit, hoch] = t.nah[0].groesse;
            self.nah
                .laufen(w, s, b, &gruppe, kacheln([breit.div_ceil(2), hoch]));
        });
        w.abschnitt(b, "nahlicht filtern", |w, b| {
            let gruppe = self.filtern.gruppe(
                g,
                w,
                &[
                    blick(&t.nah[0].ganz),
                    blick(&t.frei[0].ganz),
                    blick(&t.normale.ganz),
                    blick(&t.nah[neu].ganz),
                    blick(&t.frei[neu].ganz),
                    blick(&t.hof[self.neu].ganz),
                    blick(&t.tiefe.stufen[0]),
                    blick(&t.nah[alt].ganz),
                    blick(&t.frei[alt].ganz),
                    (&p.bewegung).into(),
                    blick(&t.hof[1 - self.neu].ganz),
                    blick(&t.sonnig[0].ganz),
                    blick(&t.sonnig[alt].ganz),
                    blick(&t.sonnig[neu].ganz),
                ],
            );
            self.filtern.laufen(w, s, b, &gruppe, halb);
        });
        if !s.lichter.is_empty() {
            let [gitter, richtung] = &self.gitterbilder;
            if s.lichter.len() > GITTER_AB {
                w.abschnitt(b, "feuergitter", |w, b| {
                    let gruppe = self.gitter.gruppe(g, w, &[blick(gitter), blick(richtung)]);
                    self.gitter
                        .laufen(w, s, b, &gruppe, GITTER.map(|n| n.div_ceil(4)));
                });
            }
            w.abschnitt(b, "flammenlicht", |w, b| {
                let gruppe = self.flammen.gruppe(
                    g,
                    w,
                    &[
                        blick(&t.tiefe.stufen[0]),
                        blick(&t.normale.ganz),
                        (&p.tiefe).into(),
                        (&p.stoff).into(),
                        blick(&t.flammen[0].ganz),
                        blick(&t.flammen[1].ganz),
                        blick(gitter),
                        blick(richtung),
                        blick(feuerkarte.stapel()),
                        feuerkarte.werte.as_entire_binding(),
                    ],
                );
                self.flammen.laufen(w, s, b, &gruppe, halb);
                let gruppe = self.halbschatten.gruppe(
                    g,
                    w,
                    &[
                        blick(&t.tiefe.stufen[0]),
                        blick(&t.normale.ganz),
                        blick(&t.flammen[0].ganz),
                        blick(&t.flammen[1].ganz),
                        blick(&t.flammen[2].ganz),
                        blick(&t.flammensicht[self.neu].ganz),
                        blick(&t.flammensicht[1 - self.neu].ganz),
                        (&p.bewegung).into(),
                    ],
                );
                self.halbschatten.laufen(w, s, b, &gruppe, halb);
            });
            w.abschnitt(b, "luftschein", |w, b| {
                let tiefe = &t.tiefe.stufen[usize::from(t.tiefe.stufen.len() > 1)];
                let gruppe = self
                    .luft
                    .gruppe(g, w, &[blick(tiefe), blick(&t.luftschein.ganz)]);
                self.luft
                    .laufen(w, s, b, &gruppe, kacheln(t.luftschein.groesse));
            });
        }
        w.abschnitt(b, "zusammensetzen", |w, b| {
            let licht = &self.licht[usize::from(!s.raeume.is_empty())];
            let gruppe = licht.gruppe(
                g,
                w,
                &[
                    &ferne[..4],
                    &[
                        (&p.farbe).into(),
                        (&p.normale).into(),
                        (&p.stoff).into(),
                        (&p.tiefe).into(),
                        blick(maske),
                        blick(&t.nah[neu].ganz),
                        blick(&t.frei[neu].ganz),
                        blick(&t.normale.ganz),
                        (&himmel.glanz).into(),
                        blick(&t.roh.ganz),
                        blick(&t.offen.ganz),
                        blick(&t.hof[self.neu].ganz),
                        blick(&t.flammen[2].ganz),
                        blick(&t.flammen[1].ganz),
                    ],
                ]
                .concat(),
            );
            licht.laufen(w, s, b, &gruppe, voll);
        });
        w.abschnitt(b, "glanz und dunst", |w, b| {
            let kern = &self.glanz[usize::from(!s.raeume.is_empty())];
            let gruppe = kern.gruppe(
                g,
                w,
                &[
                    &[
                        (&himmel.durchlass).into(),
                        (&himmel.mehrfach).into(),
                        wgpu::BindingResource::Sampler(&w.filter),
                        (&himmel.oben).into(),
                        blick(&himmel.wolken.ganz),
                        (&himmel.haufen).into(),
                        blick(&himmel.fern),
                        blick(&t.roh.ganz),
                        blick(&t.offen.ganz),
                        (&p.normale).into(),
                        (&p.stoff).into(),
                        (&p.tiefe).into(),
                        blick(&t.tiefe.stufen[0]),
                        (&himmel.glanz).into(),
                        (&z.hell).into(),
                    ][..],
                    &ferne,
                    &[blick(&t.luftschein.ganz)],
                ]
                .concat(),
            );
            kern.laufen(w, s, b, &gruppe, voll);
        });
        b.copy_texture_to_texture(
            p.bewegung.textur.as_image_copy(),
            t.bewegung.textur.as_image_copy(),
            p.bewegung.textur.size(),
        );
    }
}

impl Bilder {
    fn neu(g: &Geraet, w: &Werk, verkleinern: &Kern, groesse: [u32; 2]) -> Self {
        use wgpu::TextureFormat as F;
        let klein = groesse.map(|n| n.div_ceil(2));
        let stufen = NAH_STUFEN.min(klein[0].min(klein[1]).ilog2() + 1);
        let voll = |name, format| Stapel::neu(g, name, groesse, 1, format);
        let halb = |name, n, format| Stapel::neu(g, name, klein, n, format);
        let tiefe = halb("Tiefe halb", stufen, F::R32Float);
        let glut = halb("Glut", stufen, HALB);
        let gruppen = (1..stufen as usize)
            .map(|i| {
                let gruppe = verkleinern.gruppe(
                    g,
                    w,
                    &[
                        blick(&tiefe.stufen[i - 1]),
                        blick(&glut.stufen[i - 1]),
                        blick(&tiefe.stufen[i]),
                        blick(&glut.stufen[i]),
                    ],
                );
                (gruppe, kacheln(tiefe.mass(u32::try_from(i).unwrap_or(0))))
            })
            .collect();
        Self {
            maske: ["Sonnenmaske A", "Sonnenmaske B"].map(|n| voll(n, F::Rgba8Unorm)),
            tiefe,
            normale: halb("Normale halb", 1, HALB),
            glut,
            nah: ["Nahlicht", "Nahlicht glatt A", "Nahlicht glatt B"].map(|n| halb(n, 1, HALB)),
            sonnig: [
                "Nahlicht besonnt",
                "Nahlicht besonnt glatt A",
                "Nahlicht besonnt glatt B",
            ]
            .map(|n| halb(n, 1, HALB)),
            frei: [
                "Freie Richtung",
                "Freie Richtung glatt A",
                "Freie Richtung glatt B",
            ]
            .map(|n| halb(n, 1, HALB)),
            hof: ["Sicht auf den Lichthof A", "Sicht auf den Lichthof B"]
                .map(|n| halb(n, 1, F::Rgba8Unorm)),
            flammen: ["Flammenlicht", "Flammenrichtung", "Flammenschein"].map(|n| halb(n, 1, HALB)),
            flammensicht: ["Sicht auf Flammen A", "Sicht auf Flammen B"].map(|n| halb(n, 1, HALB)),
            luftschein: Stapel::neu(
                g,
                "Feuerschein der Luft",
                klein.map(|n| n.div_ceil(2)),
                1,
                HALB,
            ),
            roh: voll("Licht ohne Film", HALB),
            offen: voll("Offenheit", F::Rgba8Unorm),
            bewegung: Textur::neu(
                g,
                "Bewegung ohne Wasser",
                [groesse[0], groesse[1], 1],
                BildPuffer::FORMATE[3],
                wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            ),
            verkleinern: gruppen,
        }
    }
}
