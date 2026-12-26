//! Licht in geschlossenen Räumen: Schiffsbauch, Haus, Höhle.
//!
//! Ein Lichtraum ist eine dichte Innenform mit Öffnungen. In einem Raster, das mit ihm
//! fährt, steht je Ort, wie viel des Himmels durch die Öffnungen zu sehen ist und wo. Wo
//! keine Öffnung ist, kommt kein Himmelslicht hin. Einzelne Sonnenstrahlen kommen
//! weiterhin aus den Schattenkarten.
//!
//! Was hereinfällt, werfen die Wände mehrmals zurück. Dieses Licht gilt im ganzen Raum
//! gleich, es ist in kleinen Räumen das meiste.

use std::sync::Arc;

use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};

/// Angestrebte Kante einer Zelle in m.
const ZELLE: f32 = 0.25;
/// Mehr Zellen bekommt keine Achse, grosse Räume ändern sich auch langsamer.
const JE_ACHSE: f32 = 48.0;
/// Eine Öffnung zählt in Stücken von etwa dieser Kante in m, je Seite höchstens drei. Ein
/// ausgebrannter Rumpf hat Hunderte kleine Löcher, dort genügt je eines.
const STUECK: f32 = 0.5;
/// Ab so vielen ihrer grössten Kanten Abstand zählt eine Öffnung als ein Stück.
const FERN: f32 = 4.0;
/// So viele Fäden rechnen neue Öffnungen. Mitten im Brand hat das Spiel Wichtigeres zu tun,
/// und das Licht darf eine Sekunde später kommen.
const FAEDEN: usize = 2;

/// Luke, Niedergang, Fenster oder Loch, in den Achsen des Raums. Ein Parallelogramm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oeffnung {
    pub mitte: Vec3,
    /// Halbe Kanten.
    pub seiten: [Vec3; 2],
    /// Wie offen sie ist, 0 bis 1. Eine Gräting lässt etwa die Hälfte durch.
    pub offen: f32,
}

impl Oeffnung {
    /// Quadrat mit dieser Fläche in m², etwa ein Brandloch. `senkrechte` steht auf der Wand.
    #[must_use]
    pub fn quadrat(mitte: Vec3, senkrechte: Vec3, flaeche: f32, offen: f32) -> Self {
        let (a, b) = senkrechte.normalize_or(Vec3::Y).any_orthonormal_pair();
        let halb = 0.5 * flaeche.max(0.0).sqrt();
        Self {
            mitte,
            seiten: [a * halb, b * halb],
            offen,
        }
    }

    /// Stücke je Seite.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn stuecke(&self) -> [u8; 2] {
        self.seiten
            .map(|s| (2.0 * s.length() / STUECK).ceil().clamp(1.0, 3.0) as u8)
    }

    /// Fläche in m² mal Senkrechte.
    fn flaeche(&self) -> Vec3 {
        4.0 * self.seiten[0].cross(self.seiten[1])
    }
}

/// Form, Öffnungen und das fertige Raster eines Raums.
#[derive(Clone, Debug)]
pub struct Lichtraum {
    form: Arc<Baum>,
    /// Oberfläche der Form in m².
    waende: f32,
    /// Wie weit jeder Rasterpunkt von der Wand steht, innen negativ.
    abstand: Arc<[f32]>,
    ecke: Vec3,
    zelle: f32,
    zahl: [usize; 3],
    /// Anteil der Halbkugel, der ins Freie schaut, in w, xyz zeigt dorthin.
    sicht: Arc<[Vec4]>,
    /// Punkte im Raum und dicht vor seiner Wand. Die übrigen liest niemand.
    innen: Arc<[u32]>,
    /// Rauminhalt je Lage des Rasters von unten nach oben, in m³.
    lagen: Arc<[f32]>,
    /// Was jede Öffnung beiträgt. Kommt eine dazu, bleiben die anderen, wie sie sind.
    beitraege: Vec<Beitrag>,
    oeffnungen: Arc<[Oeffnung]>,
    /// Öffnungen je Wandfläche, als Senkrechten und als Summe.
    herein: Vec4,
    /// Was die Wände im Mittel zurückwerfen, je Farbe.
    wand: Vec3,
}

/// Raumwinkel einer ganz offenen Öffnung an jedem Punkt aus `innen`.
#[derive(Clone, Debug)]
struct Beitrag {
    mitte: Vec3,
    seiten: [Vec3; 2],
    winkel: Arc<[Vec4]>,
}

/// Ein Raum an seinem Platz in diesem Bild.
#[derive(Clone, Debug)]
pub struct Raumlage {
    /// Von den Achsen des Raums in die Welt, starr.
    pub lage: Mat4,
    pub raum: Arc<Lichtraum>,
}

impl Raumlage {
    /// Wie tief ein Ort der Welt im Raum liegt in m, draussen negativ, und die Richtung von
    /// der nächsten Wand weg. `None` weit draussen.
    #[must_use]
    pub fn wand(&self, p: Vec3) -> Option<(f32, Vec3)> {
        let (tief, hinein) = self.raum.wand(self.lage.inverse().transform_point3(p))?;
        Some((tief, self.lage.transform_vector3(hinein)))
    }

    /// Mitte des Raums in der Welt.
    #[must_use]
    pub fn mitte(&self) -> Vec3 {
        self.lage.transform_point3(self.raum.mitte())
    }

    /// Unter dem höchsten Punkt des Raums, über seiner Mitte, in der Welt.
    #[must_use]
    pub fn decke(&self) -> Vec3 {
        let r = &self.raum;
        self.lage.transform_point3(r.mitte().with_y(r.oben()))
    }

    /// Höhe des Raums in m.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn hoehe(&self) -> f32 {
        let leer = self.raum.lagen.iter().take_while(|v| **v <= 0.0).count();
        self.raum.oben() - self.raum.ecke.y - (leer as f32 - 0.5) * self.raum.zelle
    }

    /// Rauminhalt in m³, jede Lage gewichtet danach, wie weit sie unter der Decke liegt.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn volumen(&self, gewicht: impl Fn(f32) -> f32) -> f32 {
        let r = &self.raum;
        let unter = |j: usize| (r.oben() - r.ecke.y - j as f32 * r.zelle).max(0.0);
        let lagen = r.lagen.iter().enumerate();
        lagen.map(|(j, v)| v * gewicht(unter(j))).sum()
    }
}

impl Lichtraum {
    /// `form` ist die dichte Innenform aus Dreiecken in beliebigem Umlaufsinn, `wand` die
    /// mittlere Farbe der Wände, 0 bis 1. Dauert je nach Form bis zu einigen
    /// Zehntelsekunden.
    #[must_use]
    pub fn neu(form: &[[Vec3; 3]], oeffnungen: &[Oeffnung], wand: Vec3) -> Self {
        Self::mit_durchgaengen(form, &[], oeffnungen, wand)
    }

    /// Wie [`Self::neu`] für einen Raum aus mehreren Teilen, etwa Rumpf und Niedergang. An
    /// jedem Durchgang, einem Rechteck, gilt die Wand auf 20 cm genau als nicht da. Der
    /// Schacht setzt dort auf die Form auf, sein eigener Boden darf fehlen. `offen` zählt
    /// bei Durchgängen nicht.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn mit_durchgaengen(
        form: &[[Vec3; 3]],
        durchgaenge: &[Oeffnung],
        oeffnungen: &[Oeffnung],
        wand: Vec3,
    ) -> Self {
        let ecken = form.iter().flatten();
        let von = ecken.clone().fold(Vec3::MAX, |a, b| a.min(*b));
        let bis = ecken.fold(Vec3::MIN, |a, b| a.max(*b));
        let zelle = ZELLE.max((bis - von).max_element() / JE_ACHSE);
        // Eine Zelle Rand, damit auch der Abstand aussen stimmt.
        let ecke = von - zelle;
        let zahl = ((bis - von) / zelle)
            .to_array()
            .map(|n| n.max(0.0).ceil() as usize + 3);
        let mut raum = Self {
            form: Arc::new(Baum::neu(form, durchgaenge)),
            waende: form
                .iter()
                .map(|[a, b, c]| 0.5 * (b - a).cross(c - a).length())
                .sum(),
            abstand: Arc::new([]),
            ecke,
            zelle,
            zahl,
            sicht: Arc::new([]),
            innen: Arc::new([]),
            lagen: Arc::new([]),
            beitraege: Vec::new(),
            oeffnungen: Arc::new([]),
            herein: Vec4::ZERO,
            wand,
        };
        let alle: usize = zahl.iter().product();
        let kerne = std::thread::available_parallelism().map_or(4, usize::from);
        raum.abstand = verteilt(kerne, alle, |i| raum.form.wandabstand(raum.punkt(i))).into();
        let [nx, ny, _] = zahl;
        let mut lagen = vec![0.0; ny];
        for (i, _) in raum.abstand.iter().enumerate().filter(|(_, d)| **d < 0.0) {
            lagen[i / nx % ny] += zelle.powi(3);
        }
        raum.lagen = lagen.into();
        // Der Shader liest bis 9 cm vor der Wand und mischt dafür die Ecken einer Zelle.
        let weit = 0.09 + 3.0_f32.sqrt() * zelle;
        raum.innen = (0..)
            .zip(&*raum.abstand)
            .filter(|(_, d)| **d < weit)
            .map(|(i, _)| i)
            .collect();
        raum.mit(oeffnungen)
    }

    /// Derselbe Raum mit anderen Öffnungen, etwa nach einem durchgebrannten Loch.
    ///
    /// Rechnet nur, was neu ist oder anders liegt, auf zwei Fäden. Ändert sich bloss, wie
    /// weit etwas offen ist, kostet es fast nichts. Damit das gilt, muss es der zuletzt
    /// fertige Raum sein, nicht der vom Anfang.
    #[must_use]
    pub fn mit(&self, oeffnungen: &[Oeffnung]) -> Self {
        let bekannt = |o: &Oeffnung| {
            (self.beitraege.iter()).find(|b| b.mitte == o.mitte && b.seiten == o.seiten)
        };
        // Was nie offen war, braucht noch keinen Beitrag.
        let neue: Vec<_> = (oeffnungen.iter())
            .filter(|o| o.offen > 0.0 && bekannt(o).is_none())
            .collect();
        let punkte = self.innen.len();
        let gerechnet = verteilt(FAEDEN, neue.len() * punkte, |i| {
            let p = self.punkt(self.innen[i % punkte] as usize);
            winkel(&self.form, neue[i / punkte], p)
        });
        let mut frisch = neue.iter().zip(gerechnet.chunks(punkte.max(1)));
        let mut raum = self.clone();
        raum.beitraege = (oeffnungen.iter())
            .filter_map(|o| match bekannt(o) {
                Some(b) => Some(b.clone()),
                None if o.offen > 0.0 => frisch.next().map(|(o, w)| Beitrag {
                    mitte: o.mitte,
                    seiten: o.seiten,
                    winkel: w.into(),
                }),
                None => None,
            })
            .collect();
        let mut summe = vec![Vec4::ZERO; punkte];
        let mut beitrag = raum.beitraege.iter().peekable();
        for o in oeffnungen {
            let Some(b) = beitrag.next_if(|b| b.mitte == o.mitte && b.seiten == o.seiten) else {
                continue;
            };
            if o.offen > 0.0 {
                for (s, w) in summe.iter_mut().zip(&*b.winkel) {
                    *s += *w * o.offen;
                }
            }
        }
        let mut sicht = vec![Vec4::ZERO; self.abstand.len()];
        for (i, s) in self.innen.iter().zip(summe) {
            let anteil = s / std::f32::consts::TAU;
            sicht[*i as usize] = anteil / anteil.w.max(1.0);
        }
        raum.sicht = sicht.into();
        raum.oeffnungen = oeffnungen.into();
        let mitte = self.mitte();
        raum.herein = oeffnungen
            .iter()
            .map(|o| {
                let f = o.flaeche() * o.offen;
                // Die Senkrechte zeigt hinaus.
                let hinaus = if f.dot(o.mitte - mitte) < 0.0 { -f } else { f };
                hinaus.extend(f.length())
            })
            .sum::<Vec4>()
            / self.waende.max(1e-6);
        raum
    }

    #[expect(clippy::cast_precision_loss)]
    fn oben(&self) -> f32 {
        let j = self.lagen.iter().rposition(|v| *v > 0.0).unwrap_or(0);
        self.ecke.y + (j as f32 + 0.5) * self.zelle
    }

    /// So viele m² ganz schwarzer Wand schluckten gleich viel Licht wie Wände und Öffnungen.
    #[must_use]
    pub fn schluckt(&self) -> f32 {
        self.waende * (1.0 - self.wand.element_sum() / 3.0 + self.herein.w)
    }

    /// Alle Öffnungen, auch geschlossene.
    #[must_use]
    pub fn oeffnungen(&self) -> &[Oeffnung] {
        &self.oeffnungen
    }

    /// Wie tief `p` im Raum liegt in m, draussen negativ, und die Richtung von der Wand weg.
    /// Aus dem Raster gemischt. `None` weit draussen.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn wand(&self, p: Vec3) -> Option<(f32, Vec3)> {
        let q = (p - self.ecke) / self.zelle;
        let reicht = Vec3::from_array(self.zahl.map(|n| (n - 1) as f32));
        if !(q.cmpge(Vec3::ZERO).all() && q.cmplt(reicht).all()) {
            return None;
        }
        let ab = q.floor();
        let f = q - ab;
        let [x, y, z] = ab.to_array().map(|w| w as usize);
        let [nx, ny, _] = self.zahl;
        let mut tief = 0.0;
        let mut hinein = Vec3::ZERO;
        for j in 0..8_usize {
            let o = [j & 1, j >> 1 & 1, j >> 2];
            let hier = -self.abstand[x + o[0] + nx * (y + o[1] + ny * (z + o[2]))];
            let g = Vec3::from_array(std::array::from_fn(|i| {
                if o[i] == 0 { 1.0 - f[i] } else { f[i] }
            }));
            let s = Vec3::from_array(o.map(|o| if o == 0 { -1.0 } else { 1.0 }));
            tief += hier * g.x * g.y * g.z;
            hinein += hier * s * Vec3::new(g.y * g.z, g.x * g.z, g.x * g.y);
        }
        Some((tief, hinein.normalize_or(Vec3::NEG_Y)))
    }

    #[expect(clippy::cast_precision_loss)]
    fn punkt(&self, i: usize) -> Vec3 {
        let [nx, ny, _] = self.zahl;
        let q = Vec3::new(
            (i % nx) as f32,
            (i / nx % ny) as f32,
            (i / (nx * ny)) as f32,
        );
        self.ecke + q * self.zelle
    }

    fn mitte(&self) -> Vec3 {
        #[expect(clippy::cast_precision_loss)]
        let halb = Vec3::from_array(self.zahl.map(|n| (n - 1) as f32)) * 0.5;
        self.ecke + halb * self.zelle
    }
}

/// Ruft `f` für 0 bis `alle` auf, verteilt auf so viele Fäden.
#[expect(
    clippy::disallowed_methods,
    reason = "Altbestand, Schritt 6: Lichtraum rechnen über `kern::aufgaben`"
)]
fn verteilt<T: Send>(faeden: usize, alle: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let je = alle.div_ceil(faeden.max(1)).max(1);
    std::thread::scope(|s| {
        let teile: Vec<_> = (0..alle)
            .step_by(je)
            .map(|von| {
                let f = &f;
                s.spawn(move || (von..(von + je).min(alle)).map(f).collect::<Vec<_>>())
            })
            .collect();
        let holen = |t: std::thread::ScopedJoinHandle<'_, Vec<T>>| {
            t.join()
                .unwrap_or_else(|fehler| std::panic::resume_unwind(fehler))
        };
        teile.into_iter().flat_map(holen).collect()
    })
}

/// Raumwinkel einer Öffnung in w, xyz ist er mal die Richtung.
fn winkel(form: &Baum, o: &Oeffnung, p: Vec3) -> Vec4 {
    let kante = 2.0 * o.seiten[0].length().max(o.seiten[1].length());
    let fern = o.mitte.distance_squared(p) > (FERN * kante).powi(2);
    let [na, nb] = if fern { [1, 1] } else { o.stuecke() };
    let f = o.flaeche() / (f32::from(na) * f32::from(nb));
    let schritt = |k: u8, n: u8| (f32::from(k) + 0.5) / f32::from(n) * 2.0 - 1.0;
    let mut summe = Vec4::ZERO;
    for k in 0..na * nb {
        let ziel = o.mitte + o.seiten[0] * schritt(k % na, na) + o.seiten[1] * schritt(k / na, nb);
        let weg = ziel - p;
        let d2 = weg.length_squared().max(1e-6);
        let r = weg / d2.sqrt();
        // Dicht vor der Öffnung füllt ein Stück höchstens die halbe Kugel.
        let winkel = f.dot(r).abs() / (d2 + f.length() / std::f32::consts::TAU);
        // Kurz vor der Öffnung endet die Prüfung, sie liegt selbst in der Wand.
        if winkel > 0.0 && !form.verdeckt(p, weg * 0.97) {
            summe += r.extend(1.0) * winkel;
        }
    }
    summe
}

/// Dreiecke in Kästen, damit ein Strahl nur die in seiner Nähe prüft.
#[derive(Debug)]
struct Baum {
    kaesten: Vec<Kasten>,
    dreiecke: Vec<[Vec3; 3]>,
    durchgaenge: Vec<Oeffnung>,
}

/// Seine Kinder folgen direkt, `weiter` ist der erste Kasten hinter ihnen allen.
#[derive(Debug)]
struct Kasten {
    von: Vec3,
    bis: Vec3,
    weiter: usize,
    /// Leer, wenn er Kinder hat.
    dreiecke: std::ops::Range<usize>,
}

impl Baum {
    fn neu(form: &[[Vec3; 3]], durchgaenge: &[Oeffnung]) -> Self {
        let mut baum = Self {
            kaesten: Vec::new(),
            dreiecke: form.to_vec(),
            durchgaenge: durchgaenge.to_vec(),
        };
        baum.zweig(0..form.len());
        baum
    }

    fn zweig(&mut self, teil: std::ops::Range<usize>) {
        const BLATT: usize = 4;
        let nr = self.kaesten.len();
        let ecken = self.dreiecke[teil.clone()].iter().flatten();
        let von = ecken.clone().fold(Vec3::MAX, |a, b| a.min(*b));
        let bis = ecken.fold(Vec3::MIN, |a, b| a.max(*b));
        let blatt = teil.len() <= BLATT;
        self.kaesten.push(Kasten {
            von: von - 1e-4,
            bis: bis + 1e-4,
            weiter: 0,
            dreiecke: if blatt { teil.clone() } else { 0..0 },
        });
        if !blatt {
            let achse = (bis - von).max_position();
            let ort = |d: &[Vec3; 3]| d[0][achse] + d[1][achse] + d[2][achse];
            self.dreiecke[teil.clone()].sort_by(|a, b| ort(a).total_cmp(&ort(b)));
            let mitte = usize::midpoint(teil.start, teil.end);
            self.zweig(teil.start..mitte);
            self.zweig(mitte..teil.end);
        }
        self.kaesten[nr].weiter = self.kaesten.len();
    }

    fn verdeckt(&self, von: Vec3, weg: Vec3) -> bool {
        let kehr = weg
            .map(|w| {
                if w.abs() < 1e-9 {
                    1e-9_f32.copysign(w)
                } else {
                    w
                }
            })
            .recip();
        let mut i = 0;
        while let Some(k) = self.kaesten.get(i) {
            let (a, b) = ((k.von - von) * kehr, (k.bis - von) * kehr);
            let (hinein, hinaus) = (a.min(b).max_element(), a.max(b).min_element());
            if hinein > hinaus || hinaus < 0.0 || hinein > 1.0 {
                i = k.weiter;
                continue;
            }
            if (self.dreiecke[k.dreiecke.clone()].iter())
                .filter_map(|d| treffer(d, von, weg))
                .any(|t| t > 1e-3 && t < 1.0 && !self.im_durchgang(von + weg * t))
            {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Ob an dieser Stelle der Form in Wirklichkeit keine Wand steht.
    fn im_durchgang(&self, p: Vec3) -> bool {
        const DICK: f32 = 0.2;
        self.durchgaenge.iter().any(|d| {
            let weg = p - d.mitte;
            let [a, b] = d.seiten;
            weg.dot(a).abs() <= a.length_squared()
                && weg.dot(b).abs() <= b.length_squared()
                && weg.dot(a.cross(b).normalize_or_zero()).abs() <= DICK
        })
    }

    /// Abstand zur Wand, innen negativ. Innen ist, wer aus den meisten von sieben schiefen
    /// Richtungen ungerade viele Wände trifft. Ein Strahl allein irrt an Kanten.
    fn wandabstand(&self, p: Vec3) -> f32 {
        let wand = (self.dreiecke.iter())
            .map(|d| naechster(d, p))
            .filter(|n| !self.im_durchgang(*n));
        // Im Durchgang selbst ist die nächste Wand sein Rand.
        let rand = self.durchgaenge.iter().flat_map(|d| {
            let [a, b] = d.seiten;
            [(a, b), (-a, b), (b, a), (-b, a)]
                .map(|(zu, laengs)| auf_strecke(d.mitte + zu - laengs, d.mitte + zu + laengs, p))
        });
        let weit = (wand.chain(rand))
            .map(|n| n.distance_squared(p))
            .fold(f32::MAX, f32::min)
            .sqrt();
        let stimmen = (0..7_u8)
            .filter(|k| {
                let a = f32::from(*k) * 2.399_963 + 0.37;
                let y = (f32::from(*k) + 0.5) / 3.5 - 1.0;
                let quer = (1.0 - y * y).sqrt();
                let r = Vec3::new(a.cos() * quer, y, a.sin() * quer);
                let wie_oft = (self.dreiecke.iter())
                    .filter_map(|d| treffer(d, p, r))
                    .filter(|t| *t > 0.0 && !self.im_durchgang(p + r * *t))
                    .count();
                wie_oft % 2 == 1
            })
            .count();
        if stimmen > 3 { -weit } else { weit }
    }
}

/// Nächster Punkt der Strecke von `a` nach `b`.
fn auf_strecke(a: Vec3, b: Vec3, p: Vec3) -> Vec3 {
    let e = b - a;
    a + e * ((p - a).dot(e) / e.length_squared().max(1e-18)).clamp(0.0, 1.0)
}

/// Wo `von + t * weg` das Dreieck trifft.
fn treffer([a, b, c]: &[Vec3; 3], von: Vec3, weg: Vec3) -> Option<f32> {
    let (e, f) = (b - a, c - a);
    let p = weg.cross(f);
    let det = e.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = von - a;
    let u = s.dot(p) / det;
    let q = s.cross(e);
    let v = weg.dot(q) / det;
    let drin = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
    drin.then(|| f.dot(q) / det)
}

/// Nächster Punkt eines Dreiecks.
fn naechster([a, b, c]: &[Vec3; 3], p: Vec3) -> Vec3 {
    let (e, f) = (b - a, c - a);
    let n = e.cross(f);
    let n2 = n.length_squared();
    if n2 > 1e-18 {
        let w = p - a;
        let v = w.cross(f).dot(n) / n2;
        let u = e.cross(w).dot(n) / n2;
        if v >= 0.0 && u >= 0.0 && u + v <= 1.0 {
            return a + e * v + f * u;
        }
    }
    [
        auf_strecke(*a, *b, p),
        auf_strecke(*b, *c, p),
        auf_strecke(*c, *a, p),
    ]
    .into_iter()
    .min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p)))
    .unwrap_or(*a)
}

/// So viele Worte zu 16 Byte hat ein Kopf, siehe `raum_bei` in `licht.wgsl`.
const KOPF: usize = 7;

/// Worte vor den Rastern, nur sie ändern sich beim Fahren.
pub(crate) const fn koepfe(raeume: usize) -> usize {
    1 + KOPF * raeume
}

/// Alle Räume, wie `licht.wgsl` sie liest. Das erste Wort trägt ihre Zahl. `raster` fügt
/// ihre Punkte an.
pub(crate) fn packen(raeume: &[Raumlage], raster: bool) -> Vec<[u32; 4]> {
    let zu = |v: Vec4| v.to_array().map(f32::to_bits);
    let zahl = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let mut aus = vec![[zahl(raeume.len()), 0, 0, 0]];
    let mut ab = koepfe(raeume.len());
    for Raumlage { lage, raum } in raeume {
        let hinein = lage.inverse().transpose();
        let hinaus = lage.transform_vector3(raum.herein.xyz());
        // Jede Wand wirft zurück, was die anderen ihr geben, ausser durch die Öffnungen.
        let bleibt = (1.0 - raum.herein.w).max(0.0);
        let hall = raum.wand / (Vec3::ONE - raum.wand.min(Vec3::splat(0.95)) * bleibt);
        aus.extend([
            zu(hinein.x_axis),
            zu(hinein.y_axis),
            zu(hinein.z_axis),
            zu(raum.ecke.extend(raum.zelle)),
            [
                zahl(raum.zahl[0]),
                zahl(raum.zahl[1]),
                zahl(raum.zahl[2]),
                zahl(ab),
            ],
            zu(hinaus.extend(raum.herein.w)),
            zu(hall.extend(0.0)),
        ]);
        ab += raum.sicht.len();
    }
    for Raumlage { raum, .. } in raeume.iter().filter(|_| raster) {
        aus.extend(raum.sicht.iter().zip(&*raum.abstand).map(|(s, d)| {
            let paar = |a: f32, b: f32| {
                let fest = |x: f32| {
                    #[expect(clippy::cast_possible_truncation)]
                    let n = (x.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                    u32::from(n.cast_unsigned())
                };
                fest(a) | fest(b) << 16
            };
            [paar(s.x, s.y), paar(s.z, s.w), d.to_bits(), 0]
        }));
    }
    aus
}

/// Quader um den Ursprung mit den halben Kanten `h`, eine Form für [`Lichtraum::neu`].
#[must_use]
pub fn quader(h: Vec3) -> Vec<[Vec3; 3]> {
    let e = |i: u8| {
        let z = |b: u8| if i >> b & 1 == 0 { -1.0 } else { 1.0 };
        h * Vec3::new(z(0), z(1), z(2))
    };
    [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|[a, b, c, d]| [[e(*a), e(*b), e(*c)], [e(*a), e(*c), e(*d)]])
    .collect()
}
