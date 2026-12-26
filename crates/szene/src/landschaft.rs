//! Die Landschaft einer Szene: ihre Form und was zu Beginn darauf liegt.

use crate::bereich::{Bereich, MITTIG};
use crate::bewuchs::Bueschel;
use crate::bucht::{Buchtform, Steinplatz};
use crate::felder::GEBIET;
use crate::landwind::Landwind;
use crate::wind::Wind;
use gelaende::{FELSKACHEL, Gelaende, kronen::Kronendach, waldboden::Waldboden};
use glam::{DVec2, IVec2, Vec2, Vec3Swizzles};
use std::sync::{Arc, OnceLock};

/// Alle Bausteine fragen hier nach Höhen und Steinen. Woher die Form kommt,
/// weiss nur das Trait [`Gelaende`].
#[derive(Clone)]
pub struct Landschaft {
    form: Arc<dyn Gelaende>,
    /// Wo zu Beginn gerechnet wird. Wo es gerade geschieht, steht in
    /// [`crate::Szene::bereich`].
    pub bereich: Bereich,
    /// Die Reihenfolge bleibt: Formen, Körper und Spielstände zählen nach ihr.
    pub steine: Vec<Steinplatz>,
    /// Büschel auf den Dünen
    pub bueschel: Vec<Bueschel>,
    /// Klippen und Riffe an den Landzungen beidseits, nur in der alten Bucht.
    pub landzungen: bool,
    /// Baumkronen über dem Land. Ohne Wald bleibt die Insel eine Wiese.
    kronen: Option<Arc<dyn Kronendach>>,
    /// Wo Laub liegt und wie feucht es ist. Ohne ist die Streu überall gleich.
    waldboden: Option<Arc<Waldboden>>,
    /// Ob der Bereich dem Spieler folgt.
    wandert: bool,
    /// Wo das Spiel beginnt, siehe [`Self::mit_anfang`].
    anfang: DVec2,
    /// Entsteht bei der ersten Frage. Ohne Höhenraster leer.
    landwind: Arc<OnceLock<Option<Landwind>>>,
}

/// Bisheriger Name. Neues heisst [`Landschaft`].
pub type Bucht = Landschaft;

impl Landschaft {
    /// Die alte Bucht aus einer Saat, Prüfwelt der Engine.
    #[must_use]
    pub fn neu(saat: u32) -> Self {
        let (form, bueschel) = Buchtform::neu(saat);
        Self {
            steine: form.steine(),
            form: Arc::new(form),
            bereich: Bereich::default(),
            bueschel,
            landzungen: true,
            kronen: None,
            waldboden: None,
            wandert: false,
            anfang: DVec2::ZERO,
            landwind: Arc::default(),
        }
    }

    /// Eine beliebige Form mit ihren Steinen im gerechneten Gebiet. Büschel
    /// kennt nur die alte Bucht.
    #[must_use]
    pub fn von(form: Arc<dyn Gelaende>) -> Self {
        Self::mit_bereich(form, IVec2::ZERO)
    }

    /// Ob sich im gerechneten Gebiet Erde als Erde graben lässt. An der Ankerbucht der Insel
    /// zeigt es die Wiese noch nicht, neben ihr gilt der Boden des Geländes.
    #[must_use]
    pub fn erde_im_gebiet(&self) -> bool {
        self.form.erde_im_gebiet() || !self.alte_bucht()
    }

    /// Dieselbe Landschaft, und der Bereich folgt dem Spieler. Ihre Felsen kommen und gehen
    /// mit ihm, darum steht am Anfang keiner fest.
    #[must_use]
    pub fn mitwandernd(self) -> Self {
        Self {
            wandert: true,
            steine: Vec::new(),
            ..self
        }
    }

    /// Dieselbe Landschaft, und das Spiel beginnt an diesem Ort. Darum herum liegt das Land
    /// für das erste Bild schon bereit.
    #[must_use]
    pub fn mit_anfang(self, anfang: DVec2) -> Self {
        Self { anfang, ..self }
    }

    #[must_use]
    pub fn anfang(&self) -> DVec2 {
        self.anfang
    }

    /// Ob der Bereich dem Spieler folgt. Ändert sich in einer Welt nie.
    #[must_use]
    pub fn wandert(&self) -> bool {
        self.wandert
    }

    /// Ob der Bereich fest an der Bucht um den Nullpunkt liegt, mit ihrer Brandung und ihrem
    /// alten Bestand an Kieseln. Sonst gilt überall, was die Insel vorgibt.
    #[must_use]
    pub fn alte_bucht(&self) -> bool {
        !self.wandert && self.bereich.ecke() == MITTIG
    }

    /// Nur was die Höhen brauchen, für Nebenfäden.
    #[must_use]
    pub fn nur_form(&self) -> Self {
        Self {
            form: self.form.clone(),
            bereich: self.bereich.clone(),
            steine: Vec::new(),
            bueschel: Vec::new(),
            landzungen: self.landzungen,
            kronen: None,
            waldboden: None,
            wandert: self.wandert,
            anfang: self.anfang,
            landwind: Arc::default(),
        }
    }

    /// Dasselbe, gerechnet wird so viele ganze Gebiete neben dem Nullpunkt. Jede Zelle liegt
    /// damit am selben Platz wie dort, und es gibt keine Naht.
    #[must_use]
    pub fn mit_bereich(form: Arc<dyn Gelaende>, gebiete: IVec2) -> Self {
        Self::mit_ecke(form, MITTIG + 16 * gebiete)
    }

    /// Dasselbe an einer beliebigen Ecke in Umzugsschritten. Dann liegt eine Naht im Feld, das
    /// verträgt nur, wer am Platz der Weltzelle rechnet.
    #[must_use]
    pub fn mit_ecke(form: Arc<dyn Gelaende>, ecke: IVec2) -> Self {
        let bereich = Bereich::bei(ecke);
        let mitte = bereich.mitte().as_dvec2();
        let halb = 0.5 * f64::from(GEBIET);
        let kachel = |v: DVec2| v / FELSKACHEL;
        let von = kachel(mitte - halb).floor().as_ivec2();
        let bis = kachel(mitte + halb).ceil().as_ivec2();
        let steine = (von.y..bis.y)
            .flat_map(|z| (von.x..bis.x).map(move |x| IVec2::new(x, z)))
            .flat_map(|k| form.felsen(k).to_vec())
            .filter(|f| (f.ort.xz() - mitte).abs().max_element() < halb)
            .zip(0..)
            .map(|(f, id)| Steinplatz {
                id,
                saat: f.saat,
                ort: f.ort.as_vec3(),
                lage: f.lage,
                groesse: f.groesse,
                lose: f.lose,
                wald: f.wald,
            })
            .collect();
        Self {
            form,
            bereich,
            steine,
            bueschel: Vec::new(),
            landzungen: false,
            kronen: None,
            waldboden: None,
            wandert: false,
            anfang: DVec2::ZERO,
            landwind: Arc::default(),
        }
    }

    /// Dieselbe Landschaft mit einem Kronendach. Boden und Gras richten sich danach.
    #[must_use]
    pub fn mit_kronen(self, dach: Arc<dyn Kronendach>) -> Self {
        Self {
            kronen: Some(dach),
            ..self
        }
    }

    #[must_use]
    pub fn kronen(&self) -> Option<&Arc<dyn Kronendach>> {
        self.kronen.as_ref()
    }

    /// Dieselbe Landschaft mit gerechnetem Waldboden. Pflanzen und Shader lesen ihn beide.
    #[must_use]
    pub fn mit_waldboden(self, boden: Arc<Waldboden>) -> Self {
        Self {
            waldboden: Some(boden),
            ..self
        }
    }

    #[must_use]
    pub fn waldboden(&self) -> Option<&Arc<Waldboden>> {
        self.waldboden.as_ref()
    }

    #[must_use]
    pub fn gelaende(&self) -> &Arc<dyn Gelaende> {
        &self.form
    }

    /// Wirkung des Lands auf den Wind. `None` in der alten Bucht.
    #[must_use]
    pub fn landwind(&self) -> Option<&Landwind> {
        self.landwind
            .get_or_init(|| Landwind::holen(&*self.form))
            .as_ref()
    }

    /// Wind `[x, z]` in m/s am Ort `[x, z]`, `hoehe` m über dem Boden, mit Lee und
    /// Kämmen. Für alles, was an einem Ort weht. `Wind::bei` allein kennt nur die
    /// offene See.
    #[must_use]
    pub fn wind_bei(&self, wind: &Wind, ort: [f64; 2], hoehe: f64) -> [f64; 2] {
        self.landwind()
            .map_or_else(|| wind.bei(ort, hoehe), |l| l.bei(wind, ort, hoehe))
    }

    /// Höhe der Sandoberfläche zu Beginn, überall auf der Welt abfragbar.
    #[must_use]
    pub fn sandhoehe(&self, p: Vec2) -> f32 {
        self.form.sandhoehe(p)
    }

    /// Höhe des festen Untergrunds unter dem Sand.
    #[must_use]
    pub fn grundhoehe(&self, p: Vec2) -> f32 {
        self.schichten(p)[0]
    }

    /// Dasselbe wie [`Self::grundhoehe`] und die Dicke des Losen darüber, in m. Fragt die Form
    /// nur einmal nach ihrer Oberfläche.
    #[must_use]
    pub fn schichten(&self, p: Vec2) -> [f32; 2] {
        let q = p.as_dvec2();
        // Wo das Gebiet noch keinen Fels zeigt, bliebe er unter Sand unsichtbar.
        let [sand, mut grund] = if self.erde_im_gebiet() {
            self.form.schichten(q).map(|h| h as f32)
        } else {
            [self.form.sandhoehe(p), self.form.grundhoehe(p)]
        };
        if !self.landzungen {
            grund = grund.max(sand - SANDTIEFE);
        }
        [grund, (sand - grund).max(0.0)]
    }
}

/// So dick liegt der Sand auf einer Insel höchstens über dem festen Grund, in m.
///
/// `sand` zählt die Schicht in Nanometern mit 32 Bit, mehr als 4,29 m passen nicht
/// hinein. Geprüft sind 3 m, siehe `dicke_schichten_kippen_nicht`. Der Rest bleibt
/// frei für Sand, den jemand aufschüttet. Die Pirateninsel hätte bis 3,7 m.
pub(crate) const SANDTIEFE: f32 = 3.0;

impl std::fmt::Debug for Landschaft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Landschaft")
            .field("form", &self.form.kennung())
            .field("steine", &self.steine.len())
            .field("bueschel", &self.bueschel.len())
            .finish()
    }
}
