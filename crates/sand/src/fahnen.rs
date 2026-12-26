//! Kolk und Sandfahne an losen Steinen im Ausgangszustand. Sie stehen als Spuren
//! bereit, darum sehen Bild und Nahfeld dieselbe Form.

use crate::aussehen::Relief;
use crate::grob::Grob;
use crate::nah::NahBild;
use crate::rechnen::Kern;
use crate::spurlager::Auswahl;
use glam::{IVec2, Vec2, Vec3};
use grafik::{Art, Geraet, wgpu};
use std::collections::BTreeMap;
use szene::{Szene, bereich::Bereich};
use wgpu::TextureFormat;

/// Mehr als die Hälfte der Plätze bleibt für Spuren aus dem Spiel frei.
const SEITEN: usize = 400;
/// Ungefähr hier steht der Spieler zu Beginn, in m.
const ANFANG: Vec2 = Vec2::new(1.0, 5.5);

/// Trägt die Fahnen ein, `mehr` nennt Ort und halbe
/// Länge weiterer Steine. Das grobe Feld muss schon stehen.
pub fn eintragen(
    g: &Geraet,
    szene: &Szene,
    (grob, relief, bild): (&Grob, &Relief, &mut NahBild),
    mehr: impl Iterator<Item = (Vec3, f32)>,
) {
    let bucht = &szene.bucht;
    // Wind weht Sand zu Fahnen, keine Erde.
    let form = bucht.gelaende();
    let aus_sand = |x: f32, z: f32| {
        !bucht.erde_im_gebiet()
            || landbild::erde(form.boden(Vec2::new(x, z).as_dvec2()).art[0]).is_none()
    };
    let lose = bucht.steine.iter().filter(|s| s.lose);
    let mut steine: Vec<[f32; 4]> = lose
        .map(|s| (s.ort, f32::midpoint(s.groesse.x, s.groesse.z), s.groesse.y))
        .chain(mehr.map(|(ort, halb)| (ort, halb * 0.85, halb * 0.5)))
        // Weiter unten formt das Wasser den Sand, nicht der Wind.
        .filter(|(ort, r, _)| *r > 0.015 && bucht.sandhoehe(Vec2::new(ort.x, ort.z)) > 0.26)
        .filter(|(ort, _, _)| aus_sand(ort.x, ort.z))
        .map(|(ort, r, hoch)| [ort.x, ort.z, r, hoch])
        .collect();
    // Die Plätze reichen nicht für alle Kiesel. Vorrang hat, was gross ist und nahe
    // am Anfang des Spiels liegt.
    let rang = |s: &[f32; 4]| s[2] / (1.0 + Vec2::new(s[0], s[1]).distance_squared(ANFANG) / 9.0);
    steine.sort_by(|a, b| rang(b).total_cmp(&rang(a)));
    let mut belegt: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (nr, [x, z, r, _]) in (0_u32..).zip(steine.iter().copied()) {
        // So weit reichen Fahne und verbogene Rippeln um die Mitte der Form.
        let mitte = Vec2::new(x + 1.0 * r, z + 0.8 * r);
        let [von, bis] = [-3.6 * r, 3.6 * r].map(|w| Bereich::zelle(mitte + w, 256));
        let seiten: Vec<u32> = (von.y..=bis.y)
            .flat_map(|z| (von.x..=bis.x).map(move |x| IVec2::new(x, z)))
            .filter(|s| szene.bereich.zelle_am_platz(Bereich::platz(*s, 256), 256) == *s)
            .map(|s| Bereich::platz(s, 256).as_uvec2())
            .map(|s| s.y * 256 + s.x)
            .collect();
        let neu = seiten.iter().filter(|s| !belegt.contains_key(s)).count();
        // Ganz oder gar nicht, eine halbe Fahne endete an einer Kante.
        if belegt.len() + neu > SEITEN {
            continue;
        }
        for s in seiten {
            belegt.entry(s).or_default().push(nr);
        }
    }
    if belegt.is_empty() {
        return;
    }
    let mut seiten: Vec<[u32; 4]> = Vec::new();
    let mut reihe: Vec<u32> = Vec::new();
    for (seite, wer) in &belegt {
        let von = reihe.len();
        reihe.extend(wer);
        #[expect(clippy::cast_possible_truncation)]
        seiten.push([*seite, von as u32, reihe.len() as u32, 0]);
    }
    let plaetze = (0_u32..).zip(seiten.iter().map(|s| s[0]));
    bild.spuren.eintragen(g, plaetze);
    let fuellen = |name, bytes: &[u8]| {
        let p = g.speicher(name, bytes.len() as u64);
        g.schreiben(&p, bytes);
        p
    };
    let puffer = [
        fuellen("Fahnen Steine", bytemuck::cast_slice(&steine)),
        fuellen("Fahnen Seiten", bytemuck::cast_slice(&seiten)),
        fuellen("Fahnen Reihe", bytemuck::cast_slice(&reihe)),
    ];
    let layout = g.layout(
        "Fahnen",
        &[
            Art::Lesen,
            Art::Lesen,
            Art::Lesen,
            Art::Textur,
            Art::FeldBeides(TextureFormat::Rgba8Unorm),
            Art::TexturStapel,
            Art::Filter,
            Art::Feld(TextureFormat::R16Float),
        ],
    );
    let gruppe = g.gruppe(
        "Fahnen",
        &layout,
        &[
            puffer[0].as_entire_binding(),
            puffer[1].as_entire_binding(),
            puffer[2].as_entire_binding(),
            (&grob.flaeche).into(),
            (&grob.zone).into(),
            relief.bild.alles(),
            wgpu::BindingResource::Sampler(&relief.filter),
            (&bild.spuren.bild).into(),
        ],
    );
    let m = g.shader(
        "Fahnen",
        &[
            szene::GEMEINSAM_WGSL,
            include_str!("zone.wgsl"),
            include_str!("relief.wgsl"),
            include_str!("fahnen.wgsl"),
        ],
    );
    let mut b = g.device.create_command_encoder(&Default::default());
    {
        let mut d = b.begin_compute_pass(&Default::default());
        #[expect(clippy::cast_possible_truncation)]
        let zahl = seiten.len() as u32;
        let [x, z] = szene.bereich.ecke().to_array();
        for (name, je_seite) in [("fahnen", 256), ("fahnen_zone", 1)] {
            Kern::neu(g, &m, name, &[&layout]).starten(
                &mut d,
                &[&gruppe],
                [x.cast_unsigned(), z.cast_unsigned(), 0, 0, 0, 0, 0, 0],
                [je_seite, zahl],
            );
        }
        bild.spuren
            .vergroebern(g, &mut d, &puffer[1], Auswahl::Liste(zahl));
    }
    g.sofort_einreichen([b.finish()]);
}
