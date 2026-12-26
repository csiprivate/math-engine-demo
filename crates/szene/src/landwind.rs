//! Wie das Land den gemeinsamen Wind verändert: stärker auf Kämmen, schwach im Lee,
//! um Berge herum abgelenkt.
//!
//! Eine [`Windkarte`] gilt für eine Windrichtung. Damit der Wind drehen darf, ohne
//! dass etwas nachgerechnet wird oder springt, liegen Karten für [`RICHTUNGEN`]
//! Richtungen bereit, dazwischen wird gemischt. Der Wind am Ort bleibt so eine reine
//! Funktion von Ort und Zeit. Server, Schiff, Klang und Shader (`landwind.wgsl`)
//! lesen dieselben gepackten Werte.

use crate::wind::Wind;
use gelaende::gitter::Raster;
use gelaende::{Gelaende, Windform, Windkarte, Windwirkung};
use glam::{DVec2, Vec2};
use grafik::{Geraet, wgpu};
use kern::{pruefsumme::Pruefsumme, zwischenspeicher::Zwischenspeicher};
use std::f64::consts::TAU;

/// Alle 22,5 Grad eine Karte.
pub const RICHTUNGEN: usize = 16;

pub struct Landwind {
    raster: Raster,
    /// Eine Schicht je Richtung, `[Faktor, Drehung]`, siehe [`packen`].
    werte: Vec<[u8; 2]>,
}

/// Faktor in Schritten von 0,008, 1 liegt genau auf einem Wert. Drehung in
/// Schritten von 0,005 rad.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn packen([faktor, drehung]: [f32; 2]) -> [u8; 2] {
    [faktor * 125.0, drehung * 200.0 + 128.0].map(|w| w.round().clamp(0.0, 255.0) as u8)
}

impl Landwind {
    /// Von der Platte, wenn die Karten dort liegen. Sonst rechnet es sie
    /// und legt sie ab. `None` ohne Höhenraster, dort weht überall der Wind der
    /// offenen See.
    #[must_use]
    pub fn holen(form: &dyn Gelaende) -> Option<Self> {
        let raster = Windkarte::raster(form)?;
        let kennung = form.kennung().0.to_le_bytes();
        let regeln = [
            &kennung[..],
            include_bytes!("landwind.rs"),
            &gelaende::quelltext(),
        ];
        let schluessel = Pruefsumme::von(0, &regeln.concat());
        let speicher = Zwischenspeicher::oeffnen();
        if let Some(bytes) = speicher
            .as_ref()
            .and_then(|s| s.holen("landwind", schluessel))
            && bytes.len() == 2 * RICHTUNGEN * raster.n * raster.n
        {
            let werte = bytemuck::pod_collect_to_vec(&bytes);
            return Some(Self { raster, werte });
        }
        let neu = Self::neu(form)?;
        if let Some(s) = speicher
            && let Err(e) =
                s.ablegen_statt_alter("landwind", schluessel, neu.werte.as_flattened(), 2)
        {
            eprintln!("Windkarten bleiben nicht gespeichert: {e}");
        }
        Some(neu)
    }

    fn neu(form: &dyn Gelaende) -> Option<Self> {
        let raster = Windkarte::raster(form)?;
        let gemeinsam = Windform::neu(form);
        let mut werte = Vec::new();
        for i in 0..RICHTUNGEN {
            #[expect(clippy::cast_precision_loss)]
            let winkel = std::f32::consts::TAU * i as f32 / RICHTUNGEN as f32;
            let karte = gemeinsam.karte(Vec2::from_angle(winkel));
            werte.extend(karte.gitter().werte.iter().map(|w| packen(*w)));
        }
        Some(Self { raster, werte })
    }

    /// Wirkung am Ort `[x, z]` bei diesem mittleren Wind über der offenen See.
    #[must_use]
    pub fn wirkung(&self, mittel: [f64; 2], ort: [f64; 2]) -> Windwirkung {
        #[expect(clippy::cast_precision_loss)]
        let lage = mittel[1].atan2(mittel[0]).rem_euclid(TAU) / TAU * RICHTUNGEN as f64;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = lage as usize;
        #[expect(clippy::cast_possible_truncation)]
        let teil = lage.fract() as f32;
        let (k, g) = self.raster.vier(DVec2::from(ort));
        let schicht = self.raster.n * self.raster.n;
        let mut m = Vec2::ZERO;
        for (i, t) in [(i, 1.0 - teil), (i + 1, teil)] {
            let ab = i % RICHTUNGEN * schicht;
            for (k, g) in k.iter().zip(g.to_array()) {
                m += t * g * Vec2::from(self.werte[ab + k].map(f32::from));
            }
        }
        Windwirkung {
            faktor: m.x / 125.0,
            ablenkung: (m.y - 128.0) / 200.0,
        }
    }

    /// Wind `[x, z]` in m/s am Ort, `hoehe` m über dem Boden.
    #[must_use]
    pub fn bei(&self, wind: &Wind, ort: [f64; 2], hoehe: f64) -> [f64; 2] {
        let w = self.wirkung(wind.mittel, ort);
        let faktor = f64::from(w.faktor);
        let (s, c) = f64::from(w.ablenkung).sin_cos();
        let [x, z] = wind.bei(ort, hoehe);
        [faktor * (c * x - s * z), faktor * (s * x + c * z)]
    }
}

/// Die Karten auf der Grafikkarte, ohne Blatt ein leerer Platzhalter.
pub(crate) fn hochladen(g: &Geraet, wind: Option<&Landwind>) -> wgpu::TextureView {
    let leer = [packen([1.0, 0.0])];
    let (n, schichten, werte) = wind.map_or((1, 1, &leer[..]), |w| {
        (w.raster.n as u32, RICHTUNGEN as u32, &w.werte[..])
    });
    let groesse = wgpu::Extent3d {
        width: n,
        height: n,
        depth_or_array_layers: schichten,
    };
    let textur = g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Landwind"),
        size: groesse,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    g.textur_schreiben(
        textur.as_image_copy(),
        werte.as_flattened(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(2 * n),
            rows_per_image: Some(n),
        },
        groesse,
    );
    textur.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
