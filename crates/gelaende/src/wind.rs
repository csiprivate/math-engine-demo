//! Wie das Land den Wind verändert: Faktor und Ablenkung.
//!
//! Drei Wirkungen, alle aus der Form gerechnet, keine Strömungsrechnung:
//!
//! * Auf Kuppen und Kämmen weht es stärker, höchstens doppelt, in Mulden und
//!   vor Wänden schwächer.
//! * Hinter einem Kamm liegt ein Windschatten bis auf 0,3. Er füllt sich über
//!   rund 13 Kammhöhen wieder auf.
//! * Vor einem Berg biegt der Wind zur tieferen Seite aus.
//!
//! Die Zahlen stammen aus `docs/recherche/insel/insel-aufbau.md`, die Stärke
//! der Ablenkung ist geschätzt.

use crate::Gelaende;
use crate::gitter::{Gitter, Raster};
use crate::zufall::weich;
use glam::{DVec2, Vec2};
use kern::pruefsumme::Pruefsumme;

/// Kante einer Zelle in m, feiner ist die Rechnung ohnehin nicht.
const WEITE: f64 = 8.0;
/// So viele Zellen der Form fasst eine Zelle der Karte je Seite. Die Wirkung wird
/// über mehr als 16 m geglättet, feinere Werte enthielten nichts Neues.
const GROEBER: usize = 2;
/// Schritt gegen den Wind in m.
const SCHRITT: f64 = 16.0;
/// Nach so vielen Kammhöhen ist der Windschatten vorbei.
const KAMMHOEHEN: f32 = 13.0;

/// Wirkung des Lands auf den Wind an einem Ort, 10 m über dem Boden.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Windwirkung {
    /// Stärke im Verhältnis zur offenen See.
    pub faktor: f32,
    /// Drehung in rad, positiv von `+x` nach `+z`.
    pub ablenkung: f32,
}

impl Windwirkung {
    /// Dreht und stärkt einen Wind über der offenen See.
    #[must_use]
    pub fn auf(&self, wind: Vec2) -> Vec2 {
        Vec2::from_angle(self.ablenkung).rotate(wind) * self.faktor
    }
}

/// Gilt für eine Windrichtung. Dreht der Wind merklich, ist sie neu zu rechnen.
pub struct Windkarte {
    wind: Vec2,
    werte: Gitter<[f32; 2]>,
}

impl Windkarte {
    /// Zellen, die eine Karte über diesem Gelände hat. `None` ohne Höhenraster.
    #[must_use]
    pub fn raster(land: &dyn Gelaende) -> Option<Raster> {
        Some(
            land.hoehenraster()?
                .raster
                .mit_weite(WEITE)
                .groeber(GROEBER),
        )
    }

    /// `wind` ist der mittlere Wind über der offenen See, nur seine Richtung
    /// zählt.
    ///
    /// # Panics
    ///
    /// Ohne Höhenraster im Gelände.
    #[must_use]
    pub fn neu(land: &dyn Gelaende, wind: Vec2) -> Self {
        Windform::neu(land).karte(wind)
    }
    /// Richtung, für die die Karte gilt, Länge 1.
    #[must_use]
    pub fn windrichtung(&self) -> Vec2 {
        self.wind
    }

    /// `[Faktor, Ablenkung in rad]` in den Zellmitten, zum Hochladen.
    #[must_use]
    pub fn gitter(&self) -> &Gitter<[f32; 2]> {
        &self.werte
    }

    #[must_use]
    pub fn bei(&self, p: DVec2) -> Windwirkung {
        let (k, g) = self.werte.raster.vier(p);
        let mut summe = [0.0; 2];
        for (k, g) in k.iter().zip(g.to_array()) {
            let w = self.werte.werte[*k];
            summe[0] += w[0] * g;
            summe[1] += w[1] * g;
        }
        Windwirkung {
            faktor: summe[0],
            ablenkung: summe[1],
        }
    }

    #[must_use]
    pub fn kennung(&self) -> Pruefsumme {
        let bytes: Vec<u8> = self
            .werte
            .werte
            .as_flattened()
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect();
        Pruefsumme::von(1, &bytes)
    }
}

/// Was alle Windrichtungen über derselben Form gemeinsam haben. Mehrere Karten
/// entstehen damit viel schneller als einzeln.
pub struct Windform {
    form: Gitter<f32>,
    hang: Gitter<f32>,
    ring: Gitter<f32>,
    berg: Gitter<f32>,
    hoechste: f32,
    hoechste_nahe: Gitter<f32>,
}

/// Zellen je Seite einer Kachel in `hoechste_nahe`
const KACHEL: usize = 16;

impl Windform {
    /// # Panics
    ///
    /// Ohne Höhenraster im Gelände.
    #[must_use]
    pub fn neu(land: &dyn Gelaende) -> Self {
        let hoehen = land.hoehenraster().expect("Gelände mit Höhenraster");
        let r = hoehen.raster;
        let raster = r.mit_weite(WEITE);
        let meer = land.umwelt().meereshoehe as f32;
        // Über Wasser zählt der Wasserspiegel.
        let mut form = Gitter::aus(raster, |i, j| {
            (hoehen.linear(raster.ort(i, j)) - meer).max(0.0)
        });
        form.glaetten(8.0);
        let hoechste = form.werte.iter().copied().fold(0.0, f32::max);
        let geglaettet = |weite| {
            let mut g = form.clone();
            g.glaetten(weite);
            g
        };
        let [hang, ring, berg] = [32.0, 130.0, 110.0].map(geglaettet);
        let hoechste_nahe = Self::hoechste_nahe(&form);
        Self {
            form,
            hang,
            ring,
            berg,
            hoechste,
            hoechste_nahe,
        }
    }

    /// Höchster Wert in jeder Kachel und ihren acht Nachbarn. Wer irgendwo in einer
    /// Kachel beginnt, findet auf einer Kachelbreite nichts Höheres.
    fn hoechste_nahe(form: &Gitter<f32>) -> Gitter<f32> {
        let raster = form.raster.groeber(KACHEL);
        let kachel = Gitter::aus(raster, |i, j| {
            (0..KACHEL * KACHEL)
                .map(|k| form.bei(i * KACHEL + k % KACHEL, j * KACHEL + k / KACHEL))
                .fold(0.0, f32::max)
        });
        let n = raster.n;
        Gitter::aus(raster, |i, j| {
            let mut m = 0.0_f32;
            for v in j.saturating_sub(1)..(j + 2).min(n) {
                for u in i.saturating_sub(1)..(i + 2).min(n) {
                    m = m.max(kachel.bei(u, v));
                }
            }
            m
        })
    }

    /// Karte für eine Windrichtung.
    #[must_use]
    pub fn karte(&self, wind: Vec2) -> Windkarte {
        let Self {
            form,
            hang,
            ring,
            berg,
            ..
        } = self;
        let raster = form.raster.groeber(GROEBER);
        let richtung = wind.normalize_or(Vec2::Y);
        let gegen = -richtung.as_dvec2();
        // Drei Strahlen gegen den Wind, damit der Schatten weich ausläuft.
        let strahlen = [-0.16, 0.0, 0.16].map(|w| DVec2::from_angle(w).rotate(gegen));

        let mut werte = Gitter::aus(raster, |i, j| {
            let p = raster.ort(i, j);
            // Kuppen gegenüber ihrer Umgebung: `1 + 2 h / L` mit L als halber
            // Breite des Hügels.
            let kuppe = (2.0 * (hang.linear(p) - ring.linear(p)) / 130.0).clamp(-0.45, 1.0);
            let hier = form.linear(p);
            let schatten: f32 = strahlen
                .iter()
                .map(|r| self.windschatten(p, *r, hier))
                .sum::<f32>()
                / 3.0;
            // Im Windschatten zählt die Mulde nicht noch einmal.
            let kuppe = kuppe.max(0.0) + kuppe.min(0.0) * (1.0 - schatten);
            let faktor = ((1.0 + kuppe) * (1.0 - 0.7 * schatten)).min(2.0);
            // Quer zum Wind bergab, im Verhältnis zur Steigung.
            let g = berg.gefaelle_bei(p);
            let quer = -g.dot(richtung.perp());
            [faktor, 0.6 * (1.1 * quer).tanh()]
        });
        // Am Rand des Schattens mischt sich die Luft.
        for nr in 0..2 {
            let mut g = Gitter {
                raster,
                werte: werte.werte.iter().map(|w| w[nr]).collect(),
            };
            g.glaetten(12.0);
            for (w, g) in werte.werte.iter_mut().zip(&g.werte) {
                w[nr] = *g;
            }
        }
        Windkarte {
            wind: richtung,
            werte,
        }
    }

    /// 0 frei bis 1 dicht hinter einem Kamm.
    fn windschatten(&self, p: DVec2, gegen: DVec2, hier: f32) -> f32 {
        // So viel Schutz gibt ein Kamm dieser Höhe im Abstand `s`. Sinkt mit dem
        // Abstand, steigt mit der Höhe.
        let schutz = |kamm: f32, s: f64| {
            // Unter rund 20 Grad liegt die Strömung an, dann gibt es keinen
            // Wirbel hinter dem Kamm.
            let steil = weich(0.12, 0.36, kamm / s as f32);
            weich(KAMMHOEHEN, 1.0, s as f32 / kamm) * (0.55 + 0.45 * steil)
        };
        let oben = self.hoechste - hier;
        let weit = f64::from(KAMMHOEHEN * oben);
        // Eine Zelle weniger, weil zwischen Zellen gemischt wird.
        let stueck = (KACHEL - 1) as f64 * self.form.raster.weite;
        let mut tief = 0.0_f32;
        let mut s = SCHRITT;
        while s < weit && schutz(oben, s) > tief {
            let ort = p + gegen * s;
            let (i, j) = self.hoechste_nahe.raster.zelle(ort);
            let nahe = self.hoechste_nahe.bei(i, j) - hier;
            let bis = s + stueck;
            // Was auf diesem Stück nicht mehr schützen kann, braucht keinen Blick.
            let lohnt = nahe > 2.0 && schutz(nahe, s) > tief;
            while s < weit && s < bis {
                if lohnt {
                    let kamm = self.form.linear(p + gegen * s) - hier;
                    if kamm > 2.0 {
                        tief = tief.max(schutz(kamm, s));
                    }
                }
                s += SCHRITT.max(s * 0.02);
            }
        }
        tief
    }
}
