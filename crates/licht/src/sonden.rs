//! Sondenfeld für den Fernanteil des indirekten Lichts. 64 × 64 × 4 Sonden im
//! Abstand von 1 m bedecken das ganze Gebiet. Zieht es um, beginnt nur der neue Streifen.

use crate::werk::{HALB, Kern, Stapel, Werk, Zugriff, blick, kacheln, raum};
use glam::{IVec2, Vec2};
use grafik::{Art, Geraet, textur::Textur, wgpu};
use kern::aufgaben::{Arena, Auftrag, im_spiel};
use std::sync::{Mutex, PoisonError};
use szene::{
    Bildziele, Bucht, Szene,
    bereich::{Bereich, Umzug},
};

const N: [u32; 3] = [64, 64, 4];
/// Kante des Reliefs (64 mm) und seine Stufen bis 4 m. Wie in `sonden.wgsl`.
const RELIEF_N: u32 = 1024;
const RELIEF_STUFEN: u32 = 7;
const REIHUM: u32 = 8;
/// Kante der gemerkten Grundfarben, 12,5 cm je Feld.
const FARBEN_N: u32 = 512;
/// Standorte je Achse und Richtungen des Horizonts. Wie in `relief.wgsl`.
const HORIZONT: [u32; 2] = [16, 64];

pub struct Sonden {
    relief: Kern,
    relief_gruppe: wgpu::BindGroup,
    verkleinern: Kern,
    verkleinern_gruppen: Vec<(wgpu::BindGroup, [u32; 3])>,
    basis: Kern,
    basis_gruppe: wgpu::BindGroup,
    rechnen: Kern,
    rechnen_gruppe: wgpu::BindGroup,
    ablegen: Kern,
    ablegen_gruppe: wgpu::BindGroup,
    farben: [wgpu::TextureView; 3],
    hoehe: Stapel,
    relief_bild: Stapel,
    merken: Kern,
    grundfarbe: Textur,
    horizont: Textur,
    /// Ecke des Bereichs nach dem angekündigten Umzug, dann die Nummern der Sonden, die
    /// dieses Bild rechnet.
    faellig: wgpu::Buffer,
    /// Lage des Bereichs, für die alles hier gilt.
    ecke: IVec2,
    /// Sonden, die ein Umzug eben gebracht hat.
    frisch: Vec<u32>,
    vorlauf: Option<Vorlauf>,
}

/// Sinus der Höhe, bis zu der die Klippen den Himmel verdecken, je Richtung am Standort
/// dieser Weltzelle. Die Klippen ändern sich nicht, einmal je Standort genügt.
#[expect(clippy::cast_precision_loss)]
fn horizont(bucht: &Bucht, zelle: IVec2) -> Vec<f32> {
    let [n, winkel] = HORIZONT;
    let ort = Bereich::zellort(zelle, n);
    let auge = bucht.sandhoehe(ort).max(0.0) + 0.5;
    (0..winkel)
        .map(|k| {
            let a = (k as f32 / winkel as f32 - 0.5) * std::f32::consts::TAU;
            let r = Vec2::new(a.sin(), -a.cos());
            let steil = (0..36).map(|s| {
                let weg = 24.0 * 1.08_f32.powi(s);
                let p = ort + r * weg;
                (bucht.sandhoehe(p).max(bucht.grundhoehe(p)) - auge) / weg
            });
            let steil = steil.fold(0.0, f32::max);
            steil / (1.0 + steil * steil).sqrt()
        })
        .collect()
}

/// Der Horizont je Weltzelle, auf den Nebenfäden gerechnet.
type Horizonte = Vec<(IVec2, Vec<f32>)>;

fn horizonte(bucht: &Bucht, zellen: &[IVec2]) -> Horizonte {
    let je = im_spiel(Arena::Hintergrund).sammeln(zellen.len(), 1, |teil| {
        teil.map(|i| (zellen[i], horizont(bucht, zellen[i])))
            .collect::<Vec<_>>()
    });
    je.into_iter().flatten().collect()
}

/// Legt jeden Horizont auf den Platz seiner Weltzelle.
fn horizonte_ablegen(g: &Geraet, bild: &Textur, werte: &Horizonte) {
    let [n, winkel] = HORIZONT;
    for (zelle, zeile) in werte {
        let platz = Bereich::platz(*zelle, n).as_uvec2();
        let ab = wgpu::Origin3d {
            x: 0,
            y: platz.y * n + platz.x,
            z: 0,
        };
        schreiben(g, bild, ab, [winkel, 1], bytemuck::cast_slice(zeile));
    }
}

/// Der Horizont eines angekündigten Umzugs, bevor er gilt.
struct Vorlauf {
    nach: IVec2,
    /// Im `Mutex`, damit andere Fäden das Licht lesen dürfen.
    auftrag: Mutex<Auftrag<Horizonte>>,
}

/// Schreibt ein Rechteck in ein Feld mit vier Bytes je Zelle.
fn schreiben(g: &Geraet, bild: &Textur, ab: wgpu::Origin3d, [breit, hoch]: [u32; 2], werte: &[u8]) {
    g.textur_schreiben(
        wgpu::TexelCopyTextureInfo {
            origin: ab,
            ..bild.textur.as_image_copy()
        },
        werte,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(breit * 4),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: breit,
            height: hoch,
            depth_or_array_layers: 1,
        },
    );
}

/// Alle Weltzellen eines Streifens.
fn zellen(s: &szene::bereich::Streifen) -> impl Iterator<Item = IVec2> + use<> {
    let (ab, groesse) = (s.zelle, s.groesse.as_ivec2());
    (0..groesse.y).flat_map(move |z| (0..groesse.x).map(move |x| ab + IVec2::new(x, z)))
}

impl Sonden {
    /// Quelltext für den Zugriff auf die Sonden ab Bindung `ab`, auf Wunsch mit
    /// den Strahlen durch das Relief. Belegt vier oder sieben Bindungen.
    pub fn wgsl(ab: u32, relief: bool) -> String {
        let mut text = include_str!("ferne.wgsl").to_owned();
        if relief {
            text += include_str!("relief.wgsl");
        }
        for i in 0..7 {
            text = text.replace(&format!("FERNE_{i}"), &(ab + i).to_string());
        }
        text
    }

    pub fn neu(g: &Geraet, w: &Werk, s: &Szene) -> Self {
        let m = w.modul(
            g,
            "Sonden",
            &[&Self::wgsl(1, true), include_str!("sonden.wgsl")],
        );
        let r32 = wgpu::TextureFormat::R32Float;
        let relief = Stapel::neu(g, "Relief", [RELIEF_N; 2], RELIEF_STUFEN, r32);
        let hoehe = Stapel::neu(g, "Sondenbasis", [N[0], N[1]], 1, r32);
        let farben = ["Sonden rot", "Sonden grün", "Sonden blau"].map(|name| raum(g, name, N));
        let speicher = g.speicher("Sonden", u64::from(N[0] * N[1] * N[2]) * 80);
        let faellig = g.speicher("Fällige Sonden", 16 + u64::from(N[0] * N[1] * N[2]) * 4);

        let farbe8 = wgpu::TextureFormat::Rgba8Unorm;
        let grundfarbe = Textur::feld(g, "Grundfarben", FARBEN_N, FARBEN_N, farbe8);
        let [n, winkel] = HORIZONT;
        let horizont_bild = Textur::feld(g, "Horizont", winkel, n * n, r32);
        let ecke = s.bereich.ecke();
        let alle: Vec<IVec2> = (0..n * n)
            .map(|i| {
                let platz = IVec2::new((i % n).cast_signed(), (i / n).cast_signed());
                s.bereich.zelle_am_platz(platz, n)
            })
            .collect();
        horizonte_ablegen(g, &horizont_bild, &horizonte(&s.bucht, &alle));

        let k_relief = Kern::neu(
            g,
            w,
            s,
            &m,
            "relief_rechnen",
            Zugriff::Felder,
            &[Art::Feld(r32)],
        );
        let k_klein = Kern::neu(
            g,
            w,
            s,
            &m,
            "relief_verkleinern",
            Zugriff::Eigen,
            &[Art::Feld(r32), Art::Textur],
        );
        let k_basis = Kern::neu(
            g,
            w,
            s,
            &m,
            "basis_rechnen",
            Zugriff::Felder,
            &[Art::Feld(r32)],
        );
        let k_rechnen = Kern::neu(
            g,
            w,
            s,
            &m,
            "sonden_rechnen",
            Zugriff::Alles,
            &[
                Art::TexturRaum,
                Art::TexturRaum,
                Art::TexturRaum,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Schreiben,
                Art::Lesen,
            ],
        );
        let k_merken = Kern::neu(
            g,
            w,
            s,
            &m,
            "farben_merken",
            Zugriff::Alles,
            &[
                Art::TexturRaum,
                Art::TexturRaum,
                Art::TexturRaum,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Tiefe,
                Art::Feld(farbe8),
            ],
        );
        let k_ablegen = Kern::neu(
            g,
            w,
            s,
            &m,
            "sonden_ablegen",
            Zugriff::Eigen,
            &[
                Art::FeldRaum(HALB),
                Art::FeldRaum(HALB),
                Art::FeldRaum(HALB),
                Art::Schreiben,
                Art::Lesen,
            ],
        );
        let [r, gr, bl] = &farben;
        Self {
            relief_gruppe: k_relief.gruppe(g, w, &[blick(&relief.stufen[0])]),
            verkleinern_gruppen: (1..RELIEF_STUFEN)
                .map(|i| {
                    let nr = i as usize;
                    let teile = [blick(&relief.stufen[nr]), blick(&relief.stufen[nr - 1])];
                    (k_klein.gruppe(g, w, &teile), kacheln(relief.mass(i)))
                })
                .collect(),
            basis_gruppe: k_basis.gruppe(g, w, &[blick(&hoehe.ganz)]),
            rechnen_gruppe: k_rechnen.gruppe(
                g,
                w,
                &[
                    blick(r),
                    blick(gr),
                    blick(bl),
                    blick(&hoehe.ganz),
                    blick(&relief.ganz),
                    (&grundfarbe).into(),
                    (&horizont_bild).into(),
                    speicher.as_entire_binding(),
                    faellig.as_entire_binding(),
                ],
            ),
            ablegen_gruppe: k_ablegen.gruppe(
                g,
                w,
                &[
                    blick(r),
                    blick(gr),
                    blick(bl),
                    speicher.as_entire_binding(),
                    faellig.as_entire_binding(),
                ],
            ),
            relief: k_relief,
            verkleinern: k_klein,
            basis: k_basis,
            rechnen: k_rechnen,
            ablegen: k_ablegen,
            farben,
            hoehe,
            relief_bild: relief,
            merken: k_merken,
            grundfarbe,
            horizont: horizont_bild,
            faellig,
            ecke,
            frisch: Vec::new(),
            vorlauf: None,
        }
    }

    /// Bindungen für [`Self::wgsl`], die letzten drei nur mit Relief.
    pub fn bindungen(&self) -> [wgpu::BindingResource<'_>; 7] {
        let [r, g, b] = &self.farben;
        [
            blick(r),
            blick(g),
            blick(b),
            blick(&self.hoehe.ganz),
            blick(&self.relief_bild.ganz),
            (&self.grundfarbe).into(),
            (&self.horizont).into(),
        ]
    }

    /// Merkt sich die Grundfarben der sichtbaren Flächen für spätere Strahlen.
    pub fn farben_merken(
        &self,
        g: &Geraet,
        w: &Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        z: &Bildziele,
    ) {
        let mut teile = self.bindungen().to_vec();
        // Das Ziel darf nicht zugleich lesbar gebunden sein, der Shader liest es hier nicht.
        teile[5] = (&self.horizont).into();
        teile.extend([
            (&z.puffer.farbe).into(),
            (&z.puffer.tiefe).into(),
            (&self.grundfarbe).into(),
        ]);
        let gruppe = self.merken.gruppe(g, w, &teile);
        let mass = kacheln(z.groesse.map(|n| n.div_ceil(4)));
        self.merken.laufen(w, s, b, &gruppe, mass);
    }

    /// Folgt dem Bereich an seine neue Lage, vor allem anderen in diesem Bild. Was bleibt,
    /// behält seinen Platz und sein Licht.
    pub fn nachziehen(&mut self, g: &Geraet, s: &Szene) {
        let nach = s.bereich.ecke();
        let standorte = |umzug: &Umzug| -> Vec<IVec2> {
            let streifen = umzug.streifen(HORIZONT[0]);
            streifen.iter().flat_map(zellen).collect()
        };
        if nach == self.ecke {
            if self.vorlauf.is_none()
                && let Some(u) = s.bereich.angekuendigt()
            {
                let (land, orte) = (s.bucht.nur_form(), standorte(&u));
                let auftrag = im_spiel(Arena::Hintergrund).starten(move || horizonte(&land, &orte));
                self.vorlauf = Some(Vorlauf {
                    nach: u.nach,
                    auftrag: Mutex::new(auftrag),
                });
            }
            return;
        }
        let umzug = Umzug {
            ab_schritt: 0,
            von: self.ecke,
            nach,
        };
        self.ecke = nach;
        for st in umzug.streifen(FARBEN_N) {
            let ab = wgpu::Origin3d {
                x: st.platz.x,
                y: st.platz.y,
                z: 0,
            };
            let leer = vec![0; (st.groesse.x * st.groesse.y * 4) as usize];
            schreiben(g, &self.grundfarbe, ab, st.groesse.to_array(), &leer);
        }
        // Kamen zwei Umzüge zwischen zwei Bildern, passt der Vorlauf nicht mehr.
        let gerechnet = match self.vorlauf.take() {
            Some(v) if v.nach == nach => {
                let auftrag = v.auftrag.into_inner();
                auftrag.unwrap_or_else(PoisonError::into_inner).holen()
            }
            _ => horizonte(&s.bucht, &standorte(&umzug)),
        };
        horizonte_ablegen(g, &self.horizont, &gerechnet);
        self.frisch = (umzug.streifen(N[0]).iter().flat_map(zellen))
            .flat_map(|zelle| {
                let p = Bereich::platz(zelle, N[0]).as_uvec2();
                (0..N[2]).map(move |schicht| p.x + N[0] * (p.y + N[1] * schicht))
            })
            .collect();
    }

    /// `seit_schnitt` zählt Bilder. Beim ersten rechnen alle Sonden, danach jede achte und
    /// was ein Umzug gebracht hat. Ebenso entsteht das Relief neu.
    pub fn laufen(
        &mut self,
        g: &Geraet,
        w: &Werk,
        s: &Szene,
        b: &mut wgpu::CommandEncoder,
        seit_schnitt: u32,
    ) {
        if seit_schnitt.is_multiple_of(REIHUM) || !self.frisch.is_empty() {
            let relief = kacheln([RELIEF_N; 2]);
            self.relief.laufen(w, s, b, &self.relief_gruppe, relief);
            for (gruppe, mass) in &self.verkleinern_gruppen {
                self.verkleinern.laufen(w, s, b, gruppe, *mass);
            }
            self.basis
                .laufen(w, s, b, &self.basis_gruppe, kacheln([N[0], N[1]]));
        }
        let je = if seit_schnitt == 0 { 1 } else { REIHUM };
        let dran = seit_schnitt % je;
        let mut liste: Vec<u32> = (dran..N[0] * N[1] * N[2]).step_by(je as usize).collect();
        liste.extend(self.frisch.drain(..).filter(|nr| nr % je != dran));
        let bald = s.bereich.angekuendigt().map_or(self.ecke, |u| u.nach);
        g.schreiben(&self.faellig, &[[bald.x, bald.y, 0, 0]]);
        g.schreiben_ab(&self.faellig, 16, &liste);
        #[expect(clippy::cast_possible_truncation)]
        let zahl = liste.len() as u32;
        self.rechnen
            .laufen(w, s, b, &self.rechnen_gruppe, [zahl, 1, 1]);
        self.ablegen
            .laufen(w, s, b, &self.ablegen_gruppe, [N[0] / 8, N[1] / 8, 1]);
    }
}
