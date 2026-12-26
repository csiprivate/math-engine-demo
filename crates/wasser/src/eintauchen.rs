//! Wellen und Spritzer von Körpern, die sich im Wasser bewegen.

use crate::{
    gischt::{Gischt, TROPFENPLATZ_WGSL},
    loeser::Loeser,
    rechner::Rechner,
};
use glam::{IVec2, Vec3};
use grafik::{Art, Geraet, Rueckleser, textur::Textur, wgpu, wgpu::TextureFormat};
use kern::zeit::Schritt;
use std::collections::VecDeque;
use szene::{
    FELDER_WGSL, Felder, GEMEINSAM_WGSL,
    felder::{BACH_N, GEFUEHRT_MAX, KOERPER_FELD, WASSER_N},
};

pub const EINSCHLAG_WGSL: &str = include_str!("einschlag.wgsl");

/// Plätze für Einschläge, entspricht `EINSCHLAEGE` in `einschlag.wgsl`.
pub const EINSCHLAEGE: u32 = 8;
/// Grösse von `Einschlaege` in `einschlag.wgsl`.
pub const BYTES: u64 = 16 + EINSCHLAEGE as u64 * 32;
/// So viele Schritte zu 1/120 s lang spritzt eine Welle an einem Körper hoch.
const ANPRALL_SCHRITTE: u32 = 20;
/// Bewegte und geführte Körper, für jeden steht ein Einschlag bereit.
const ALLE: u64 = (KOERPER_FELD + GEFUEHRT_MAX) as u64;
/// Byte, ab dem `Anprall` in `Eben` steht, siehe `eintauchen.wgsl`.
const ANPRALL_AB: u64 = ALLE * 32 + TREFFERWORTE * 4;
/// Ein Bit je Körper, aufgerundet auf ganze Zeilen.
const TREFFERWORTE: u64 = ALLE.div_ceil(128) * 4;
/// Mehr wartende Einschläge hebt niemand auf.
const HOECHSTENS: usize = 32;

/// Ein Körper hat die Wasserfläche durchstossen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Einschlag {
    /// Auftreffpunkt auf dem Wasserspiegel in m.
    pub ort: Vec3,
    /// Halbmesser der Kugel gleichen Rauminhalts in m.
    pub halbmesser: f32,
    /// Tempo im Augenblick des Auftreffens in m/s. In flachem Wasser ist der
    /// senkrechte Anteil auf bis zu 45 % vermindert, wie der Spritzer auch.
    pub tempo: Vec3,
}

/// Eine Welle trifft einen stehenden Körper, oder er fällt ins Wasser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anprall {
    /// Mitte der getroffenen Fläche auf dem Wasserspiegel in m.
    pub ort: Vec3,
    /// Tempo des Wassers gegen den Körper in m/s, waagrecht.
    pub tempo: Vec3,
    /// Kraft auf den Körper in N.
    pub kraft: f32,
    /// Eingetauchte Höhe in m.
    pub tiefe: f32,
    /// Breite quer zur Strömung in m.
    pub breite: f32,
    /// Der ganze Körper fällt um.
    pub sturz: bool,
}

pub struct Eintauchen {
    rechner: Rechner,
    zerreissen: Rechner,
    gefuehrte: Rechner,
    anlegen: Rechner,
    einreihen: Rechner,
    spuren: Rechner,
    anprallen: Rechner,
    /// Einschläge des Schritts, dahinter der letzte Anprall.
    eben: wgpu::Buffer,
    /// Schritte seit dem letzten Anprall.
    anprall_seit: u32,
    schaum_l: wgpu::BindGroupLayout,
    schaum: Vec<wgpu::BindGroup>,
    gruppen: [wgpu::BindGroup; 2],
    /// Einschläge für das Bild, siehe `Einschlaege` in `einschlag.wgsl`.
    pub einschlaege: wgpu::Buffer,
    leser: Rueckleser,
    gezaehlt: u32,
    neue: VecDeque<Einschlag>,
}

impl Eintauchen {
    #[must_use]
    pub fn neu(g: &Geraet, f: &Felder, loeser: &Loeser, gischt: &Gischt) -> Self {
        let einschlaege = g.speicher("Einschläge", BYTES);
        let eben = g.speicher("Einschläge des Schritts", ANPRALL_AB + 48);
        Self::in_gebiet(g, f, loeser, gischt, (einschlaege, eben), WASSER_N)
    }

    /// Dieselben Körper in einem Bachstück mit 64-mm-Zellen. Einschläge reiht weiter das
    /// Meer ein, siehe [`Self::nur_stossen`].
    pub fn im_bach(&self, g: &Geraet, f: &Felder, loeser: &Loeser, gischt: &Gischt) -> Self {
        let puffer = (self.einschlaege.clone(), self.eben.clone());
        Self::in_gebiet(g, f, loeser, gischt, puffer, BACH_N)
    }

    fn in_gebiet(
        g: &Geraet,
        f: &Felder,
        loeser: &Loeser,
        gischt: &Gischt,
        (einschlaege, eben): (wgpu::Buffer, wgpu::Buffer),
        n: u32,
    ) -> Self {
        let l = g.layout(
            "Eintauchen",
            &[
                Art::FeldBeides(TextureFormat::Rgba32Float),
                Art::Lesen,
                Art::Lesen,
                Art::Schreiben,
            ],
        );
        let schaum_l = g.layout(
            "Spuren im Schaum",
            &[Art::FeldBeides(TextureFormat::Rgba16Float); 2],
        );
        let werfen_l = g.layout("Einschlag", &[Art::Schreiben; 5]);
        let getaucht = g.speicher("Eingetauchte Körper", ALLE * 4);
        // Drei Zahlen je Zelle, siehe `stoesse` in `eintauchen.wgsl`.
        let stoesse = g.speicher("Stösse", u64::from(n) * u64::from(n) * 12);
        let m = g.shader(
            "Eintauchen",
            &[
                &format!(
                    "const ANPRALL_SCHRITTE = {ANPRALL_SCHRITTE}u; \
                     const KOERPER_FELD = {KOERPER_FELD}u; const ALLE = {ALLE}u; \
                     const TREFFERWORTE = {TREFFERWORTE}u;"
                ),
                // In Umzugsschritten, beide Achsen in einem Wort, siehe `ecke_packen`
                &format!(
                    "const N = {n}; fn ecke_m() -> vec2f {{ return vec2f(vec2i(\
                     extractBits(i32(saat.z), 0u, 16u), i32(saat.z) >> 16u)) * GEBIET / 16.0; }}"
                ),
                GEMEINSAM_WGSL,
                FELDER_WGSL,
                EINSCHLAG_WGSL,
                TROPFENPLATZ_WGSL,
                include_str!("eintauchen.wgsl"),
            ],
        );
        Self {
            rechner: Rechner::neu(g, &m, "eintauchen", &[&l, &werfen_l]),
            zerreissen: Rechner::neu(g, &m, "zerreissen", &[&l, &werfen_l]),
            gefuehrte: Rechner::neu(g, &m, "gefuehrte_eintauchen", &[&l, &werfen_l]),
            anlegen: Rechner::neu(g, &m, "anlegen", &[&l, &werfen_l]),
            einreihen: Rechner::neu(g, &m, "einreihen", &[&l, &werfen_l]),
            spuren: Rechner::neu(g, &m, "spuren", &[&l, &werfen_l, &schaum_l]),
            anprallen: Rechner::neu(g, &m, "anprallen", &[&l, &werfen_l]),
            anprall_seit: ANPRALL_SCHRITTE,
            schaum_l,
            schaum: Vec::new(),
            gruppen: [
                g.gruppe(
                    "Eintauchen",
                    &l,
                    &[
                        loeser.stand().into(),
                        f.koerper.as_entire_binding(),
                        f.gefuehrt.as_entire_binding(),
                        stoesse.as_entire_binding(),
                    ],
                ),
                g.gruppe(
                    "Einschlag",
                    &werfen_l,
                    &[
                        gischt.tropfen.as_entire_binding(),
                        gischt.kopf.as_entire_binding(),
                        einschlaege.as_entire_binding(),
                        getaucht.as_entire_binding(),
                        eben.as_entire_binding(),
                    ],
                ),
            ],
            eben,
            einschlaege,
            leser: Rueckleser::neu(g, "Einschläge lesbar", BYTES),
            gezaehlt: 0,
            neue: VecDeque::new(),
        }
    }

    /// Legt fest, in welchem Schaum die geführten Körper Spuren ziehen.
    pub fn spuren_in(&mut self, g: &Geraet, stand: &[Textur; 2], feld: &Textur) {
        self.schaum = stand
            .iter()
            .map(|s| g.gruppe("Spuren im Schaum", &self.schaum_l, &[s.into(), feld.into()]))
            .collect();
    }

    /// Nach dem Schaum, 60-mal je Sekunde. `aktuell` ist dessen jüngster Stand.
    pub fn spuren_ziehen(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        nr: Schritt,
        ecke: IVec2,
        aktuell: usize,
    ) {
        #[expect(clippy::cast_possible_truncation)]
        let (saat, zahl) = ([nr.0 as u32, 0, ecke_packen(ecke), 0], GEFUEHRT_MAX as u32);
        let gruppen = [&self.gruppen[0], &self.gruppen[1], &self.schaum[aktuell]];
        self.spuren.starten(d, &gruppen, saat, [zahl, 9, 1]);
    }

    /// Einmal je Bild: holt gemeldete Einschläge ab und bestellt den Stand.
    pub fn melden(&mut self, befehle: &mut wgpu::CommandEncoder) {
        let (gezaehlt, neue) = (&mut self.gezaehlt, &mut self.neue);
        self.leser.abholen(|w: &[[u32; 4]], _| {
            einschlaege_lesen(w, gezaehlt, neue);
        });
        self.leser.bestellen(befehle, &self.einschlaege);
    }

    /// Alle Einschläge seit dem letzten Aufruf, älteste zuerst.
    pub fn abholen(&mut self) -> Vec<Einschlag> {
        self.neue.drain(..).collect()
    }

    /// Ab dem nächsten Schritt spritzt es am Körper hoch.
    pub fn treffen(&mut self, g: &Geraet, a: &Anprall) {
        let werte = [
            a.ort.extend(a.breite).to_array(),
            a.tempo.extend(a.tiefe).to_array(),
            [a.kraft, f32::from(u8::from(a.sturz)), 0.0, 0.0],
        ];
        g.schreiben_ab(&self.eben, ANPRALL_AB, &werte);
        self.anprall_seit = 0;
    }

    /// Nur Druck und Sog der Körper, 1/120 s, vor [`Self::rechnen`] des Meers im selben
    /// Schritt. Das reiht die Einschläge ein und wirft die Tropfen.
    pub fn nur_stossen(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        koerper: u32,
        nr: Schritt,
        takt: u32,
        ecke: IVec2,
    ) {
        #[expect(clippy::cast_possible_truncation)]
        let saat = [nr.0 as u32, takt, ecke_packen(ecke), koerper];
        #[expect(clippy::cast_possible_truncation)]
        let gefuehrt = GEFUEHRT_MAX as u32;
        let gruppen = self.gruppen.each_ref();
        self.rechner.starten(d, &gruppen, saat, [koerper, 1, 1]);
        self.gefuehrte.starten(d, &gruppen, saat, [gefuehrt, 1, 1]);
        self.anlegen
            .starten(d, &gruppen, saat, [koerper.max(gefuehrt), 2, 1]);
    }

    /// Rechnet 1/120 s, vor dem Löser. `ecke` ist die des Wassers in Umzugsschritten.
    pub fn rechnen(
        &mut self,
        d: &mut wgpu::ComputePass<'_>,
        koerper: u32,
        nr: Schritt,
        takt: u32,
        ecke: IVec2,
    ) {
        // Nur Saat für Zufallszahlen, der Überlauf stört nicht.
        #[expect(clippy::cast_possible_truncation)]
        let saat = [nr.0 as u32, takt, ecke_packen(ecke), koerper];
        self.rechner
            .starten(d, &self.gruppen.each_ref(), saat, [koerper, 1, 1]);
        #[expect(clippy::cast_possible_truncation)]
        let zahl = GEFUEHRT_MAX as u32;
        self.gefuehrte
            .starten(d, &self.gruppen.each_ref(), saat, [zahl, 1, 1]);
        if self.anprall_seit < ANPRALL_SCHRITTE {
            let saat = [saat[0], takt, saat[2], self.anprall_seit];
            self.anprallen
                .starten(d, &self.gruppen.each_ref(), saat, [1, 1, 1]);
            self.anprall_seit += 1;
        }
        self.anlegen
            .starten(d, &self.gruppen.each_ref(), saat, [koerper.max(zahl), 2, 1]);
        self.einreihen
            .starten(d, &self.gruppen.each_ref(), saat, [1, 1, 1]);
        self.zerreissen
            .starten(d, &self.gruppen.each_ref(), saat, [EINSCHLAEGE, 1, 1]);
    }
}

/// Beide Achsen in einem Wort, je 16 Bit
fn ecke_packen(ecke: IVec2) -> u32 {
    ecke.x.cast_unsigned() & 0xffff | ecke.y.cast_unsigned() << 16
}

/// `w` ist der Puffer aus `einschlag.wgsl`: Zähler, dann je Platz zwei Zeilen.
fn einschlaege_lesen(w: &[[u32; 4]], gezaehlt: &mut u32, neue: &mut VecDeque<Einschlag>) {
    let zahl = w[0][0];
    // Mehr als alle Plätze sind seither überschrieben worden.
    let von = (*gezaehlt).max(zahl.saturating_sub(EINSCHLAEGE));
    for nr in von..zahl {
        let i = 1 + 2 * (nr % EINSCHLAEGE) as usize;
        let [x, y, z, halbmesser] = w[i].map(f32::from_bits);
        let [vx, vz, ab, _] = w[i + 1].map(f32::from_bits);
        if neue.len() == HOECHSTENS {
            neue.pop_front();
        }
        neue.push_back(Einschlag {
            ort: Vec3::new(x, y, z),
            halbmesser,
            tempo: Vec3::new(vx, -ab, vz),
        });
    }
    *gezaehlt = zahl;
}
