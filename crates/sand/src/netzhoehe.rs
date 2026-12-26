//! Vorgerechnete Grenzen für den freien Sand im Netz, siehe `netzhoehe.wgsl`.
//!
//! Je Ecke bis zu 96 Proben in jedem Bild kosteten nah an einer Schüttung 2,2 ms. Gerechnet
//! wird darum nur, was neu ins Bild kommt oder in dessen Umkreis sich etwas geändert hat.

use crate::rechnen::{Kern, gruppen};
use glam::Vec4;
use grafik::{Art, Geraet, teile::rechenteil, textur::Textur, wgpu};
use szene::Szene;

/// Grenzen unten und oben
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
/// Acht Stufen von 1 bis 128 mm, je 32 × 32 Stücke zu 17 × 17 Ecken.
const GROESSE: [u32; 2] = [4 * 32 * 17, 2 * 32 * 17];
/// Je Zelle Fingerabdruck, Bild und Stein, je Stück Ort, Bild und ob es leer ist.
const STAND: u64 = (512 * 512 * 3 + 8 * 32 * 32 * 4) * 4;
/// Je Kachel von 16 mm im Umlauf 16 Proben zu drei Zahlen, das Nahfeld hat 160 je Kante. Dahinter
/// 24 Zahlen je Zelle um das Auge.
const PROBEN: u64 = (256 * 256 * 48 + 128 * 128 * 24) * 4;
/// Weniger bewegt keine Ecke sichtbar, in m.
const RUHIG: f32 = 1e-4;
/// Drei Zahlen für den Start
const KOPF: u64 = 3 * 4;

pub struct Kerne {
    nah: Kern,
    zellen: Kern,
    waehlen: Kern,
    rechnen: Kern,
    wahl_layout: wgpu::BindGroupLayout,
    ziel_layout: wgpu::BindGroupLayout,
    /// Für die Shader, die lesen.
    pub lesen: wgpu::BindGroupLayout,
}

impl Kerne {
    /// `l` sind die Gruppen 0 bis 2 der Oberfläche.
    pub fn neu(g: &Geraet, modul: &wgpu::ShaderModule, l: &[&wgpu::BindGroupLayout; 3]) -> Self {
        let wahl_layout = g.layout("Netzhöhe Wahl", &[Art::Schreiben; 3]);
        let ziel_layout = g.layout("Netzhöhe Ziel", &[Art::Lesen, Art::Feld(FORMAT)]);
        let kern = |name, eigen| Kern::neu(g, modul, name, &[l[0], l[1], l[2], eigen]);
        Self {
            nah: kern("nh_nah", &wahl_layout),
            zellen: kern("nh_zellen", &wahl_layout),
            waehlen: kern("nh_waehlen", &wahl_layout),
            rechnen: kern("nh_rechnen", &ziel_layout),
            lesen: g.layout("Netzhöhe", &[Art::Textur]),
            wahl_layout,
            ziel_layout,
        }
    }
}

pub struct Netzhoehe {
    stand: wgpu::Buffer,
    proben: wgpu::Buffer,
    liste: wgpu::Buffer,
    grenzen: Textur,
    wahl: wgpu::BindGroup,
    ziel: wgpu::BindGroup,
    pub lesen: wgpu::BindGroup,
    bild: u32,
    auge: Vec4,
    /// Bild, in dem es sich zuletzt bewegt hat.
    bewegt: u32,
}

impl Netzhoehe {
    pub fn neu(g: &Geraet, k: &Kerne, plaetze: u64) -> Self {
        let stand = g.speicher("Netzhöhe Stand", STAND);
        let proben = g.speicher("Netzhöhe Proben", PROBEN);
        let liste = Self::liste(g, plaetze);
        let grenzen = Textur::feld(g, "Netzhöhe", GROESSE[0], GROESSE[1], FORMAT);
        let [wahl, ziel] = Self::binden(g, k, [&stand, &liste, &proben], &grenzen);
        Self {
            lesen: g.gruppe("Netzhöhe", &k.lesen, &[(&grenzen).into()]),
            stand,
            proben,
            liste,
            grenzen,
            wahl,
            ziel,
            bild: 0,
            auge: Vec4::ZERO,
            bewegt: 0,
        }
    }

    fn liste(g: &Geraet, plaetze: u64) -> wgpu::Buffer {
        g.speicher("Netzhöhe Liste", KOPF + plaetze * 4)
    }

    fn binden(
        g: &Geraet,
        k: &Kerne,
        puffer: [&wgpu::Buffer; 3],
        grenzen: &Textur,
    ) -> [wgpu::BindGroup; 2] {
        let liste = puffer[1];
        let puffer = puffer.map(wgpu::Buffer::as_entire_binding);
        [
            g.gruppe("Netzhöhe Wahl", &k.wahl_layout, &puffer),
            g.gruppe(
                "Netzhöhe Ziel",
                &k.ziel_layout,
                &[liste.as_entire_binding(), grenzen.into()],
            ),
        ]
    }

    /// Platz für so viele Netzstücke.
    pub fn wachsen(&mut self, g: &Geraet, k: &Kerne, plaetze: u64) {
        self.liste = Self::liste(g, plaetze);
        [self.wahl, self.ziel] = Self::binden(
            g,
            k,
            [&self.stand, &self.liste, &self.proben],
            &self.grenzen,
        );
    }

    /// Einmal je Bild, wenn die Netzstücke stehen. `auge` wie in der Ansicht.
    pub fn nachfuehren(
        &mut self,
        g: &Geraet,
        k: &Kerne,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        aussehen: &wgpu::BindGroup,
        (stuecke, auge): (u32, Vec4),
    ) {
        self.bild += 1;
        if !self.auge.abs_diff_eq(auge, RUHIG) {
            (self.auge, self.bewegt) = (auge, self.bild);
        }
        g.schreiben(&self.liste, &[0_u32, 1, 1]);
        let l = |eigen| [&szene.bild_gruppe, &szene.felder.gruppe, aussehen, eigen];
        let direkt = |fern| [self.bild, stuecke, fern, self.bewegt, 0, 0, 0, 0];
        let mut d = befehle.begin_compute_pass(&Default::default());
        rechenteil(&mut d, "netzhöhe wählen", |d| {
            k.zellen.starten(d, &l(&self.wahl), direkt(1), [64, 2]);
            k.nah.starten(d, &l(&self.wahl), direkt(0), [20, 20]);
            k.zellen.starten(d, &l(&self.wahl), direkt(0), [15, 15]);
            k.waehlen
                .starten(d, &l(&self.wahl), direkt(0), [gruppen(stuecke, 64), 1]);
        });
        rechenteil(&mut d, "netzhöhe rechnen", |d| {
            k.rechnen
                .starten_nach(d, &l(&self.ziel), direkt(0), &self.liste, 0);
        });
    }
}
