//! Vom beleuchteten Bild zur Anzeige: Dunst vor dem Wasser, zeitliche
//! Glättung, Belichtung, Schein, Tonwerte.

use crate::sonden::Sonden;
use crate::werk::{HALB, Kern, Rechenschritt, Stapel, Werk, Zugriff, blick, kacheln};
use grafik::{Art, Geraet, Vollbild, wgpu};
use szene::{Bildziele, FELDER_WGSL, GEMEINSAM_WGSL, LICHT_WGSL, Szene};

const SCHEIN_STUFEN: u32 = 7;

struct Bilder {
    verlauf: [Stapel; 2],
    hinab: Stapel,
    hinauf: Stapel,
    lokal: [Stapel; 2],
}

pub struct Abschluss {
    dunst: Kern,
    glaetten: Kern,
    histogramm: Kern,
    belichten: Kern,
    hinab: Kern,
    hinauf: Kern,
    /// Messen, quer, hoch, Gerade des geführten Filters.
    lokal: [Kern; 4],
    ende: Vollbild,
    ende_layout: wgpu::BindGroupLayout,
    klassen: wgpu::Buffer,
    pub belichtung: wgpu::Buffer,
    bilder: Bilder,
    /// Welcher Verlauf zuletzt geschrieben wurde.
    neu: usize,
}

impl Abschluss {
    pub fn neu(g: &Geraet, w: &Werk, s: &Szene, groesse: [u32; 2]) -> Self {
        let sicht = include_str!("sicht.wgsl");
        let m = w.modul(
            g,
            "Glättung",
            &[
                sicht,
                include_str!("dunst.wgsl"),
                include_str!("glaettung.wgsl"),
            ],
        );
        let ferne = Sonden::wgsl(4, false);
        let mb = w.modul(g, "Belichtung", &[&ferne, include_str!("belichtung.wgsl")]);
        let ml = w.modul(g, "Örtliche Belichtung", &[include_str!("lokal.wgsl")]);
        let halb = Art::Feld(HALB);
        let kern = |m, name, arten: &[Art]| Kern::neu(g, w, s, m, name, Zugriff::Alles, arten);
        let me = g.shader(
            "Abschluss",
            &[
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                LICHT_WGSL,
                include_str!("luft.wgsl"),
                Vollbild::WGSL,
                include_str!("abschluss.wgsl"),
            ],
        );
        let ende_layout = g.layout(
            "Abschluss",
            &[
                Art::Uniform,
                Art::Textur,
                Art::Textur,
                Art::Lesen,
                Art::Filter,
                Art::Textur,
            ],
        );
        Self {
            dunst: kern(
                &m,
                "wasser_dunst",
                &[
                    Art::TexturRaum,
                    Art::Filter,
                    Art::Tiefe,
                    Art::Tiefe,
                    Art::FeldBeides(HALB),
                    Art::Textur,
                ],
            ),
            glaetten: kern(
                &m,
                "glaetten",
                &[
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Tiefe,
                    halb,
                    Art::Textur,
                    Art::Textur,
                    Art::Textur,
                    Art::Lesen,
                ],
            ),
            histogramm: kern(
                &mb,
                "histogramm",
                &[Art::Textur, Art::Schreiben, Art::Schreiben],
            ),
            belichten: kern(
                &mb,
                "belichten",
                &[
                    Art::Textur,
                    Art::Schreiben,
                    Art::Schreiben,
                    Art::TexturRaum,
                    Art::TexturRaum,
                    Art::TexturRaum,
                    Art::Textur,
                ],
            ),
            hinab: kern(&mb, "schein_hinab", &[Art::Textur, halb]),
            hinauf: kern(&mb, "schein_hinauf", &[Art::Textur, halb, Art::Textur]),
            lokal: ["lokal_messen", "lokal_quer", "lokal_hoch", "lokal_gerade"]
                .map(|name| kern(&ml, name, &[Art::Textur, halb])),
            ende: Vollbild::neu(
                g,
                &me,
                "abschliessen",
                &[Bildziele::FERTIG],
                &w.layouts(s, Zugriff::Eigen, &ende_layout),
            ),
            ende_layout,
            klassen: g.speicher("Histogramm", 259 * 4),
            belichtung: g.speicher("Belichtung", 48),
            bilder: Bilder::neu(g, groesse),
            neu: 0,
        }
    }

    pub fn groesse(&mut self, g: &Geraet, groesse: [u32; 2]) {
        self.bilder = Bilder::neu(g, groesse);
    }

    pub fn dunst_vor_wasser(
        &self,
        g: &Geraet,
        w: &mut Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        [fern, feuer]: [&wgpu::TextureView; 2],
        z: &Bildziele,
    ) {
        w.abschnitt(b, "dunst vor wasser", |w, b| {
            let gruppe = self.dunst.gruppe(
                g,
                w,
                &[
                    blick(fern),
                    wgpu::BindingResource::Sampler(&w.filter),
                    (&z.puffer.tiefe).into(),
                    (&z.tiefe_ohne_wasser).into(),
                    (&z.hell).into(),
                    blick(feuer),
                ],
            );
            self.dunst.laufen(w, s, b, &gruppe, kacheln(z.groesse));
        });
    }

    pub fn zeichnen<'a>(
        &'a mut self,
        g: &Geraet,
        w: &mut Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        (fest, sonden): ([&wgpu::TextureView; 3], &Sonden),
        z: &Bildziele,
    ) {
        let p = &z.puffer;
        let alt = &self.bilder.verlauf[self.neu];
        self.neu = 1 - self.neu;
        let neu = &self.bilder.verlauf[self.neu];
        // 22 kleine Rechnungen. Alle in einem Durchlauf, denn jeder eigene kostet beim
        // Abschliessen der Befehle.
        let mut folge = Vec::with_capacity(24);
        let mut dann = |abschnitt, kern: &'a Kern, gruppe, mass| {
            folge.push(Rechenschritt {
                abschnitt,
                kern,
                gruppe,
                mass,
            });
        };
        let gruppe = self.glaetten.gruppe(
            g,
            w,
            &[
                (&z.hell).into(),
                blick(&alt.ganz),
                (&p.bewegung).into(),
                (&p.tiefe).into(),
                blick(&neu.ganz),
                blick(fest[0]),
                blick(fest[1]),
                blick(fest[2]),
                self.belichtung.as_entire_binding(),
            ],
        );
        dann(
            "glättung",
            &self.glaetten,
            gruppe,
            kacheln(z.fertig_groesse),
        );
        let teile = [
            blick(&neu.ganz),
            self.klassen.as_entire_binding(),
            self.belichtung.as_entire_binding(),
        ];
        let gruppe = self.histogramm.gruppe(g, w, &teile);
        let achtel = kacheln(z.fertig_groesse.map(|n| n.div_ceil(8)));
        dann("belichtung", &self.histogramm, gruppe, achtel);
        let mut mit_ferne = teile.to_vec();
        mit_ferne.extend(sonden.bindungen().into_iter().take(4));
        let gruppe = self.belichten.gruppe(g, w, &mit_ferne);
        dann("belichtung", &self.belichten, gruppe, [1, 1, 1]);
        self.schein(g, w, &neu.ganz, &mut dann);
        let [messen, quer, hoch, gerade] = &self.lokal;
        let [x, y] = &self.bilder.lokal;
        let mass = kacheln(x.groesse);
        for (kern, von, nach) in [
            (messen, neu, x),
            (quer, x, y),
            (hoch, y, x),
            (gerade, x, y),
            (quer, y, x),
            (hoch, x, y),
        ] {
            let gruppe = kern.gruppe(g, w, &[blick(&von.ganz), blick(&nach.ganz)]);
            dann("örtliche belichtung", kern, gruppe, mass);
        }
        w.folge(s, b, "Abschluss", &folge);
        let gruppe = g.gruppe(
            "Abschluss",
            &self.ende_layout,
            &[
                w.eigen.as_entire_binding(),
                blick(&neu.ganz),
                blick(&self.bilder.hinauf.stufen[0]),
                self.belichtung.as_entire_binding(),
                wgpu::BindingResource::Sampler(&w.filter),
                blick(&self.bilder.lokal[1].ganz),
            ],
        );
        w.abschnitt(b, "tonwerte", |w, b| {
            self.ende.zeichnen(
                b,
                &[&z.fertig.sicht],
                &w.gruppen(s, Zugriff::Eigen, &gruppe),
            );
        });
    }

    fn schein<'a>(
        &'a self,
        g: &Geraet,
        w: &Werk,
        bild: &wgpu::TextureView,
        dann: &mut impl FnMut(&'static str, &'a Kern, wgpu::BindGroup, [u32; 3]),
    ) {
        let (ab, auf) = (&self.bilder.hinab, &self.bilder.hinauf);
        let mass = |i: usize| kacheln(ab.mass(u32::try_from(i).unwrap_or(0)));
        for i in 0..ab.stufen.len() {
            let von = if i == 0 { bild } else { &ab.stufen[i - 1] };
            let gruppe = self.hinab.gruppe(g, w, &[blick(von), blick(&ab.stufen[i])]);
            dann("schein", &self.hinab, gruppe, mass(i));
        }
        let oben = ab.stufen.len() - 1;
        for i in (0..oben).rev() {
            let grob = if i + 1 == oben {
                &ab.stufen[oben]
            } else {
                &auf.stufen[i + 1]
            };
            let gruppe = self.hinauf.gruppe(
                g,
                w,
                &[blick(&ab.stufen[i]), blick(&auf.stufen[i]), blick(grob)],
            );
            dann("schein", &self.hinauf, gruppe, mass(i));
        }
    }
}

impl Bilder {
    fn neu(g: &Geraet, groesse: [u32; 2]) -> Self {
        let klein = groesse.map(|n| n.div_ceil(2));
        let achtel = groesse.map(|n| n.div_ceil(8));
        let stufen = SCHEIN_STUFEN.min(klein[0].min(klein[1]).ilog2() + 1).max(2);
        Self {
            verlauf: [
                Stapel::neu(g, "Verlauf A", groesse, 1, HALB),
                Stapel::neu(g, "Verlauf B", groesse, 1, HALB),
            ],
            lokal: ["Lokal A", "Lokal B"].map(|n| Stapel::neu(g, n, achtel, 1, HALB)),
            hinab: Stapel::neu(g, "Schein hinab", klein, stufen, HALB),
            hinauf: Stapel::neu(g, "Schein hinauf", klein, stufen, HALB),
        }
    }
}
