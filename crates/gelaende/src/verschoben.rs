//! Dieselbe Landschaft an einem anderen Ort, um Rechnungen fern vom Nullpunkt mit denen
//! dort zu vergleichen.

use crate::bachstueck::Stromstelle;
use crate::{
    Ader, Boden, FELSKACHEL, Felsplatz, Gelaende, Standort, Ufer, Umwelt, geroell::Geroellboden,
    gitter::Gitter,
};
use glam::{DVec2, DVec3, IVec2, Vec2, Vec3Swizzles};
use kern::{kennung::BezugId, pruefsumme::Pruefsumme};
use std::sync::Arc;

pub struct Verschoben {
    form: Arc<dyn Gelaende>,
    um: DVec2,
    adern: Vec<Ader>,
    raster: Option<Gitter<f32>>,
}

impl Verschoben {
    /// Was bei `p` lag, liegt danach bei `p + um`.
    #[must_use]
    pub fn neu(form: Arc<dyn Gelaende>, um: DVec2) -> Self {
        let adern = (form.adern().iter())
            .map(|a| Ader {
                von: a.von + um,
                nach: a.nach + um,
                ..*a
            })
            .collect();
        let raster = form.hoehenraster().cloned().map(|mut r| {
            r.raster.ecke += um;
            r
        });
        Self {
            form,
            um,
            adern,
            raster,
        }
    }
}

impl Gelaende for Verschoben {
    fn kennung(&self) -> Pruefsumme {
        let ort = [self.um.x, self.um.y].map(f64::to_le_bytes).concat();
        let form = self.form.kennung().0.to_le_bytes();
        Pruefsumme::von(17, &[&form[..], &ort].concat())
    }
    fn blatt(&self) -> BezugId {
        self.form.blatt()
    }
    fn hoehe(&self, p: DVec2) -> f64 {
        self.form.hoehe(p - self.um)
    }
    fn fest(&self, p: DVec2) -> f64 {
        self.form.fest(p - self.um)
    }
    fn boden(&self, p: DVec2) -> Boden {
        self.form.boden(p - self.um)
    }
    fn standort(&self, p: DVec2) -> Standort {
        self.form.standort(p - self.um)
    }
    fn ufer(&self, p: DVec2) -> Ufer {
        self.form.ufer(p - self.um)
    }
    fn felsanteil(&self, p: DVec2) -> f32 {
        self.form.felsanteil(p - self.um)
    }
    fn schichten(&self, p: DVec2) -> [f64; 2] {
        self.form.schichten(p - self.um)
    }
    fn kuestenart(&self, p: DVec2) -> [f32; 2] {
        self.form.kuestenart(p - self.um)
    }
    fn spiegel(&self, p: DVec2) -> Option<f64> {
        self.form.spiegel(p - self.um)
    }
    fn suesswasser(&self, p: DVec2) -> Option<f32> {
        self.form.suesswasser(p - self.um)
    }
    fn gewaesser(&self) -> Vec<(Vec2, f32)> {
        let um = self.um.as_vec2();
        let kreise = self.form.gewaesser().into_iter();
        kreise.map(|(p, r)| (p + um, r)).collect()
    }
    fn bachstrom(&self) -> Vec<Vec<Stromstelle>> {
        let mut baeche = self.form.bachstrom();
        for s in baeche.iter_mut().flatten() {
            s.ort += self.um.as_vec2();
        }
        baeche
    }
    fn felsen(&self, kachel: IVec2) -> Arc<[Felsplatz]> {
        let von = ((kachel.as_dvec2() * FELSKACHEL - self.um) / FELSKACHEL).floor();
        let von = von.as_ivec2();
        let um = DVec3::new(self.um.x, 0.0, self.um.y);
        (0..4)
            .flat_map(|i| self.form.felsen(von + IVec2::new(i & 1, i >> 1)).to_vec())
            .map(|f| Felsplatz {
                ort: f.ort + um,
                ..f
            })
            .filter(|f| (f.ort.xz() / FELSKACHEL).floor().as_ivec2() == kachel)
            .collect()
    }
    fn umwelt(&self) -> &Umwelt {
        self.form.umwelt()
    }
    fn adern(&self) -> &[Ader] {
        &self.adern
    }
    fn geroell(&self, p: DVec2) -> Geroellboden {
        self.form.geroell(p - self.um)
    }
    fn am_lauf(&self, p: DVec2) -> bool {
        self.form.am_lauf(p - self.um)
    }
    fn erde_im_gebiet(&self) -> bool {
        self.form.erde_im_gebiet()
    }
    fn hoehenraster(&self) -> Option<&Gitter<f32>> {
        self.raster.as_ref()
    }
    fn zulauf(&self, p: DVec2) -> f32 {
        self.form.zulauf(p - self.um)
    }
}
