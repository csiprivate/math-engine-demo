//! Fertige Karte und Abfragen an beliebigen Orten.

use crate::bach::{self, Abflussfeld, Bach, Teich};
use crate::bachstueck::{self, Stromstelle};
use crate::boden::{BLOCKWERK, Bodenzelle, FELS, KORALLENSAND, VULKANSAND};
use crate::feinform;
use crate::felsen::{self, Ader, Felsplatz};
use crate::geroell::{self, Geroellboden};
use crate::gitter::{Gitter, Raster};
use crate::klima::{Klima, Klimaquelle, Wetterfelder};
use crate::kueste::{self, Uferlinie};
use crate::muendung::{self, Muendung};
use crate::rezept::Rezept;
use crate::zufall::{lagen, mischen, weich};
use crate::{Boden, Bodenart, BodenartId, Gelaende, Standort, Ufer, Umwelt};
use glam::{DVec2, IVec2, UVec2, Vec2, Vec3, Vec4, swizzles::Vec3Swizzles};
use kern::pruefsumme::Pruefsumme;
use std::sync::Arc;

mod ablage;
pub use ablage::holen_oder_erzeugen;

/// Ergebnis von [`crate::erzeugen`].
pub struct Karte {
    kennung: Pruefsumme,
    saat: u64,
    umwelt: Umwelt,
    boeden: Vec<Bodenart>,
    /// Oberfläche in m.
    hoehe: Gitter<f32>,
    boden: Gitter<Bodenzelle>,
    ufer: Uferlinie,
    wetter: Wetterfelder,
    seegang: Gitter<f32>,
    abfluss: Abflussfeld,
    baeche: Vec<Bach>,
    teiche: Vec<Teich>,
    /// Folgt aus Bächen und Teichen.
    muendungen: Vec<Muendung>,
    lichtungen: Vec<Vec<Vec3>>,
    adern: Vec<Ader>,
    /// Klima auf Meereshöhe in der Mitte des Blatts.
    klima: Klima,
    klima_oben: Klima,
}

/// Höhe über der Mitte, für die `klima_oben` gilt.
const OBEN: f64 = 100.0;

impl Karte {
    /// Offenes Land aus dem Rezept, mit unruhigem Rand.
    fn lichtung(&self, p: DVec2) -> f32 {
        let q = p.as_vec2();
        let mut rand = f32::MAX;
        for z in self.lichtungen.iter().flat_map(|l| l.windows(2)) {
            let (a, b) = (z[0].xz(), z[1].xz());
            let t = ((q - a).dot(b - a) / (b - a).length_squared().max(1e-9)).clamp(0.0, 1.0);
            rand = rand.min(q.distance(a.lerp(b, t)) - (z[0].y + (z[1].y - z[0].y) * t));
        }
        if rand > 30.0 {
            return 0.0;
        }
        weich(14.0, 0.0, rand + 14.0 * lagen(p, 40.0, 3, self.saat ^ 0xa3))
    }

    #[expect(clippy::too_many_arguments, reason = "nur hier zusammengesetzt")]
    pub(crate) fn neu(
        r: &Rezept,
        k: &dyn Klimaquelle,
        hoehe: Gitter<f32>,
        ufer: Uferlinie,
        wetter: Wetterfelder,
        seegang: Gitter<f32>,
        abfluss: Abflussfeld,
        baeche: Vec<Bach>,
        teiche: Vec<Teich>,
        boden: Gitter<Bodenzelle>,
    ) -> Self {
        let mut karte = Self::ohne_kennung(
            r, k, hoehe, ufer, wetter, seegang, abfluss, baeche, teiche, boden,
        );
        karte.kennung = karte.pruefsumme();
        karte
    }

    #[expect(clippy::too_many_arguments, reason = "wie `neu`")]
    fn ohne_kennung(
        r: &Rezept,
        k: &dyn Klimaquelle,
        hoehe: Gitter<f32>,
        ufer: Uferlinie,
        wetter: Wetterfelder,
        seegang: Gitter<f32>,
        abfluss: Abflussfeld,
        baeche: Vec<Bach>,
        teiche: Vec<Teich>,
        boden: Gitter<Bodenzelle>,
    ) -> Self {
        Self {
            kennung: Pruefsumme::default(),
            saat: r.saat,
            umwelt: r.umwelt,
            boeden: r.boeden.clone(),
            hoehe,
            boden,
            ufer,
            wetter,
            seegang,
            abfluss,
            muendungen: muendung::finden(&baeche, &teiche),
            baeche,
            teiche,
            lichtungen: r.lichtungen.clone(),
            adern: r.adern.clone(),
            klima: k.bei(r.blatt.mitte, 0.0),
            klima_oben: k.bei(r.blatt.mitte, OBEN),
        }
    }

    /// Über alles, was die Abfragen lesen. Zeile für Zeile als Bitmuster.
    fn pruefsumme(&self) -> Pruefsumme {
        let mut summen: Vec<u8> = Vec::new();
        let mut dazu = |name: u64, bytes: &[u8]| {
            summen.extend(Pruefsumme::von(name, bytes).0.to_le_bytes());
        };
        let zahlen = |w: &[f32]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
        dazu(1, &zahlen(&self.hoehe.werte));
        dazu(2, &zahlen(self.ufer.karte.werte.as_flattened()));
        dazu(3, &zahlen(&self.wetter.regen.werte));
        dazu(4, &zahlen(&self.wetter.landweg.werte));
        dazu(5, &zahlen(&self.seegang.werte));
        dazu(6, &zahlen(&self.abfluss.q.werte));
        dazu(7, &zahlen(&self.abfluss.ueber_wasser.werte));
        let boden: Vec<u8> = self
            .boden
            .werte
            .iter()
            .flat_map(|b| {
                let l = b.locker.to_le_bytes();
                [
                    b.art[0], b.art[1], b.mischung, b.rauheit, l[0], l[1], l[2], l[3],
                ]
            })
            .collect();
        dazu(8, &boden);
        for l in &self.lichtungen {
            let punkte: Vec<f32> = l.iter().flat_map(|p| p.to_array()).collect();
            dazu(13, &zahlen(&punkte));
        }
        for b in &self.baeche {
            let punkte: Vec<f32> = b
                .punkte
                .iter()
                .flat_map(|p| [p.ort.x, p.ort.y, p.spiegel, p.sohle, p.breite, p.abfluss])
                .collect();
            dazu(9, &zahlen(&punkte));
        }
        for t in &self.teiche {
            let w = [
                t.mitte.x, t.mitte.y, t.achse.x, t.achse.y, t.halb.x, t.halb.y, t.spiegel,
            ];
            dazu(11, &zahlen(&w));
        }
        for a in &self.adern {
            dazu(14, format!("{a:?}").as_bytes());
        }
        // Klima, Umwelt, Bodentabelle und Saat ändern Antworten, ohne die
        // Felder zu berühren.
        let rest = format!(
            "{:?} {:?} {:?} {:?} {}",
            self.klima, self.klima_oben, self.umwelt, self.boeden, self.saat
        );
        dazu(10, rest.as_bytes());
        Pruefsumme::von(0, &summen)
    }

    #[must_use]
    pub fn raster(&self) -> Raster {
        self.hoehe.raster
    }

    /// Höhen in den Zellmitten, zum Hochladen als Bild.
    #[must_use]
    pub fn hoehen(&self) -> &Gitter<f32> {
        &self.hoehe
    }

    /// Strecke und Abstand in den Zellmitten.
    #[must_use]
    pub fn uferkarte(&self) -> &Gitter<[f32; 2]> {
        &self.ufer.karte
    }

    #[must_use]
    pub fn bodenkarte(&self) -> &Gitter<Bodenzelle> {
        &self.boden
    }

    /// Geschlossene Uferlinie der Hauptinsel, das Land liegt rechts.
    #[must_use]
    pub fn uferlinie(&self) -> &[Vec2] {
        &self.ufer.linie
    }

    /// Umfang in m, gestreckt auf ein Vielfaches der Wiederholung im Rezept.
    #[must_use]
    pub fn umfang(&self) -> f32 {
        self.ufer.umfang
    }

    #[must_use]
    pub fn baeche(&self) -> &[Bach] {
        &self.baeche
    }

    #[must_use]
    pub fn teiche(&self) -> &[Teich] {
        &self.teiche
    }

    #[must_use]
    pub fn bodenarten(&self) -> &[Bodenart] {
        &self.boeden
    }

    /// Anteile von Fels und Klippe an der nächsten Küste, der Rest ist Strand.
    #[must_use]
    pub fn kuestenart(&self, p: DVec2) -> [f32; 2] {
        [&self.ufer.art.fels, &self.ufer.art.klippe].map(|g| g.linear(p).clamp(0.0, 1.0))
    }

    /// Jahresregen in mm.
    #[must_use]
    pub fn regen(&self, p: DVec2) -> f32 {
        self.wetter.regen.linear(p)
    }

    /// Einzugsgebiet in m², bezogen auf 1500 mm Regen.
    #[must_use]
    pub fn einzugsgebiet(&self, p: DVec2) -> f32 {
        self.abfluss.q.naechster(p)
    }

    pub(crate) fn uferabstand(&self, p: DVec2) -> f32 {
        self.ufer.karte.naechster(p)[1]
    }

    /// Bach an diesem Ort mit dem Abstand zur Bachmitte.
    fn bach_bei(&self, p: DVec2) -> Option<(bach::Bachpunkt, f32)> {
        let [b, nr] = self.abfluss.zellen.naechster(p);
        let bach = self.baeche.get(usize::from(b).checked_sub(1)?)?;
        Some(bach::naechster(bach, usize::from(nr) - 1, p.as_vec2()))
    }

    /// Tiefe in einer Lagune in m, am Ufer unter 0. `None` weitab von jeder.
    pub(crate) fn lagunentiefe(&self, p: DVec2) -> Option<f32> {
        self.teiche.iter().find_map(|t| {
            // 0,1 der Lage sind an der schmalen Seite gut ein Meter.
            let weg = (t.lage(p) - 1.3) * t.halb.min_element();
            neben_wasser((f64::from(t.spiegel) - self.form(p)) as f32, weg, 0.0)
        })
    }

    /// Wie der nächste Bach läuft. Ohne Bach steht alles auf 0.
    fn bachlauf(&self, p: DVec2) -> geroell::Bachlauf {
        let [b, nr] = self.abfluss.zellen.naechster(p);
        let bach = usize::from(b).checked_sub(1).map(|b| &self.baeche[b]);
        bach.map_or_else(Default::default, |b| bach::lauf(b, usize::from(nr) - 1))
    }

    /// Saat der Feinform, auch für den Shader.
    #[must_use]
    pub fn feinsaat(&self) -> u32 {
        mischen(0, 0, self.saat ^ 0xa1) as u32
    }

    /// Die vier Bodenzellen um einen Ort und ihre linearen Gewichte. Der Ort
    /// ist versetzt, damit Bodenarten an Rändern ineinandergreifen.
    fn bodenzellen(&self, zelle: IVec2, rest: Vec2, p: DVec2) -> ([Bodenzelle; 4], Vec4) {
        let p = p + feinform::versatz(zelle, rest, self.feinsaat()).as_dvec2();
        let (k, g) = self.boden.raster.vier(p);
        (k.map(|k| self.boden.werte[k]), g)
    }

    /// Oberfläche mit Feinform: Raster, Rinnen, Absätze, Blöcke, Bachbett.
    pub(crate) fn form(&self, p: DVec2) -> f64 {
        self.form_und_fein(p)[0]
    }

    /// Dasselbe, dann wie viel davon Feinform ist: unter 0 in Rinnen und Mulden. Zuletzt der
    /// Abstand zum nächsten Block aus Stein, in ihm unter 0.
    fn form_und_fein(&self, p: DVec2) -> [f64; 3] {
        let mut h = self.hoehe.kubisch(p);
        let mut nur_fein = 0.0;
        let mut block = f64::from(feinform::KEIN_BLOCK);
        // Am Wasser läuft die Feinform aus, sonst wandert die Uferlinie.
        let am_ufer = weich(0.0, 1.2, (h.abs()) as f32);
        if am_ufer > 0.0 {
            let (zelle, rest) = feinform::zerlegen(p);
            let (zellen, g) = self.bodenzellen(zelle, rest, p);
            let mut mass = Vec4::ZERO;
            for (z, g) in zellen.iter().zip(g.to_array()) {
                let [a, b] = z.art.map(|a| self.boeden[usize::from(a)].fein);
                let fein = a.lerp(b, f32::from(z.mischung) / 255.0);
                mass += fein * (g * am_ufer * f32::from(z.rauheit) / 255.0);
            }
            if mass != Vec4::ZERO {
                let hang = self.hoehe.gefaelle_bei(p);
                let saat = self.feinsaat();
                [nur_fein, block] =
                    feinform::feinform_und_block(zelle, rest, hang, h as f32, mass, saat)
                        .map(f64::from);
                h += nur_fein;
            }
        }
        if let Some((b, d)) = self.bach_bei(p) {
            let rand = weich(b.breite * 0.5 + 2.2, b.breite * 0.5 + 0.4, d)
                * self.abfluss.eindeutig.linear(p);
            let bett = f64::from(bach::bett(&b, d));
            // Im Meer gräbt der Bach nicht weiter. Höher legt er sein Bett nur an Land, in
            // einer Lagune läge sonst ein Damm quer durch das Wasser.
            if h > bett || self.uferabstand(p) > 0.0 {
                let hoeher = 0.3 * f64::from(muendung::eigenes_bett(&self.teiche, p));
                let h_neu = muendung::aufschuetten(&self.muendungen, p, h);
                let h = h_neu + (bett.min(h_neu + hoeher) - h_neu) * f64::from(rand);
                // Was der Bach forträgt, sind auch die Blöcke. Der grösste ist innen -1.35.
                return [h, nur_fein, block + 2.0 * f64::from(rand)];
            }
        }
        [
            muendung::aufschuetten(&self.muendungen, p, h),
            nur_fein,
            block,
        ]
    }

    /// Wie viel von diesem Boden Fels ist. An steilen Hängen kommt er durch die Erde, wie
    /// im Bild des Lands. Blöcke zählen hier nicht, siehe [`Gelaende::felsanteil`].
    fn fels_im(&self, b: &Boden, p: DVec2) -> f32 {
        let fels = |a: BodenartId| f32::from(u8::from(a == FELS || a == BLOCKWERK));
        let sand = |a: BodenartId| f32::from(u8::from(a == KORALLENSAND || a == VULKANSAND));
        let mischen = |f: &dyn Fn(BodenartId) -> f32| {
            f(b.art[0]) * (1.0 - b.mischung) + f(b.art[1]) * b.mischung
        };
        let da = mischen(&fels);
        let erde = 1.0 - da - mischen(&sand);
        if erde <= 0.0 {
            return da;
        }
        // Am Fuss und an der Kante einer Wand zählt schon ihre Steigung.
        let ringsum = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y].map(|r| r * 1.5);
        let steil = (ringsum.iter().chain([&DVec2::ZERO]))
            .map(|r| self.hoehe.gefaelle_bei(p + *r).length())
            .fold(0.0, f32::max);
        da + erde * weich(0.85, 1.40, steil)
    }

    /// Hangrichtung und Steilheit über rund 4 m.
    fn hang(&self, p: DVec2) -> Vec2 {
        let e = 2.0;
        let h = |x: f64, z: f64| self.hoehe.kubisch(p + DVec2::new(x, z));
        Vec2::new(
            ((h(e, 0.0) - h(-e, 0.0)) / (2.0 * e)) as f32,
            ((h(0.0, e) - h(0.0, -e)) / (2.0 * e)) as f32,
        )
    }

    fn salz(&self, p: DVec2, abstand: f32) -> f32 {
        if abstand <= 0.0 {
            return 1.0;
        }
        // Gegen den Wind bis zur Brandung, höchstens so nah wie das Ufer.
        let weg = self.wetter.landweg.linear(p).max(abstand);
        let kraft = self.ufer(p).kraft.max(0.15);
        let nah = 0.8 * (-abstand / 30.0).exp() * (0.4 + 0.6 * (-(weg - abstand) / 60.0).exp());
        // Der lange Anteil ist kürzer als in der Recherche, siehe insel-plan.
        kraft * (nah + 0.06 * (-weg / 800.0).exp())
    }
}

/// Sonnenstände über Tag und Jahr auf 15° Nord, dahinter ihr Gewicht. `-z` ist
/// Osten, `-x` Norden.
const SONNE: [[f32; 3]; 7] = [
    [0.05, 0.42, -0.906],
    [0.10, 0.77, -0.63],
    [0.16, 0.96, -0.23],
    [0.16, 0.96, 0.23],
    [0.10, 0.77, 0.63],
    [0.05, 0.42, 0.906],
    [-0.12, 0.99, 0.0],
];

/// So steil reicht ein Block unter die Erde hinab.
const BLOCKFLANKE: f64 = 3.0;
/// So weit neben dem Bett kennt [`Gelaende::suesswasser`] noch die Höhe über dem Wasser.
const UFERRAND: f32 = 3.0;
/// So weit läuft ein Bach unter dem Meer weiter.
const MUENDUNG: f32 = 10.0;

/// Neben dem Bett sinkt die grösste Tiefe rasch unter 0: Wo das Land hinter der Böschung
/// wieder fällt, steht kein Wasser. `weg` zählt ab dem Rand des Betts.
fn neben_wasser(tiefe: f32, weg: f32, see: f32) -> Option<f32> {
    if weg > UFERRAND || see > MUENDUNG {
        None
    } else if weg > 0.0 {
        Some(tiefe.min(0.25 - 0.35 * weg))
    } else {
        Some(tiefe)
    }
}

impl Gelaende for Karte {
    fn kennung(&self) -> Pruefsumme {
        self.kennung
    }

    fn hoehe(&self, p: DVec2) -> f64 {
        self.form(p)
    }

    fn fest(&self, p: DVec2) -> f64 {
        self.form(p) - f64::from(self.boden(p).locker)
    }

    fn felsanteil(&self, p: DVec2) -> f32 {
        // Das Feld für das Bild hat Zellen von 25 cm. Neben dem Block reicht der Stein flach
        // unter der Erde weiter, so weit gilt er hier mit.
        let block = weich(0.32, 0.22, self.form_und_fein(p)[2] as f32);
        if block >= 1.0 {
            return 1.0;
        }
        self.fels_im(&self.boden(p), p).max(block)
    }

    fn schichten(&self, p: DVec2) -> [f64; 2] {
        let [h, fein, block] = self.form_und_fein(p);
        let b = self.boden(p);
        let fels = self.fels_im(&b, p);
        let mut dick = b.locker;
        if fels > 0.0 {
            // In Mulden sammelt es sich, auf flachem Fels auch daneben. Zum Rand läuft es
            // dünn aus. Steiler als sein Schüttwinkel liegt nichts.
            let steil = self.hoehe.gefaelle_bei(p).length();
            let flach = weich(0.45, 0.12, steil);
            let bleibt = (0.16 * flach - 0.14 - fein as f32).max(0.0) * weich(0.80, 0.50, steil);
            dick += (bleibt.min(dick) - dick) * weich(0.25, 0.60, fels);
        }
        // Ein Block ist bis zum Fuss blank, daneben fällt er unter der Erde weiter ab.
        [h, h - f64::from(dick).min(BLOCKFLANKE * block.max(0.0))]
    }

    fn boden(&self, p: DVec2) -> Boden {
        let (zelle, rest) = feinform::zerlegen(p);
        let (z, g) = self.bodenzellen(zelle, rest, p);
        let arten = z.map(|z| UVec2::new(z.art[0].into(), z.art[1].into()));
        let mischung = Vec4::from_array(z.map(|z| f32::from(z.mischung) / 255.0));
        let (a, b, mischung) =
            feinform::bodenwahl(arten, mischung, g, zelle, rest, self.feinsaat());
        Boden {
            art: [a, b].map(|a| BodenartId(a as u8)),
            mischung,
            locker: g.dot(Vec4::from_array(z.map(|z| z.locker))),
        }
    }

    fn standort(&self, p: DVec2) -> Standort {
        let h = self.form(p) as f32;
        let hang = self.hang(p);
        let ufer = self.ufer(p);
        let regen = self.regen(p);
        let ueber = self.abfluss.ueber_wasser.linear(p);
        let boden = self.boden(p);
        let feuchte = regen / 1500.0 + 0.8 * (-ueber / 2.5).exp() * weich(0.6, 0.1, hang.length());
        // Monate, in denen ein Vierteljahr weniger bringt, als verdunstet.
        let verdunstung = self.klima.verdunstung * 0.25;
        let jahr: f32 = self.klima.regen.iter().sum();
        let trockenzeit = self
            .klima
            .regen
            .iter()
            .map(|r| 3.0 * weich(verdunstung, verdunstung * 0.5, r / jahr * regen))
            .sum();
        let normale = Vec3::new(-hang.x, 1.0, -hang.y).normalize();
        let sonne = |n: Vec3| -> f32 { SONNE.iter().map(|s| n.dot(Vec3::from(*s)).max(0.0)).sum() };
        let tide = self.umwelt.tide;
        let ueber_meer = h - self.umwelt.meereshoehe as f32;
        let nass = self.spiegel(p).is_some_and(|s| s > f64::from(h));
        let oben = h / OBEN as f32;
        Standort {
            feuchte,
            trockenzeit,
            salz: self.salz(p, ufer.abstand),
            tiefe: boden.locker,
            // Der Grundwasserspiegel steigt zum Hügel hin flacher als dieser.
            grundwasser: (0.7 * ueber).min(ueber_meer.max(0.0)),
            flut: if nass && ufer.abstand > 0.0 {
                1.0
            } else if ufer.abstand < 60.0 {
                weich(tide, -tide, ueber_meer)
            } else {
                0.0
            },
            sonne: sonne(normale) / sonne(Vec3::Y),
            neigung: hang.length().atan().to_degrees(),
            stoerung: weich(0.75, 1.05, hang.length())
                * weich(0.1, 0.35, lagen(p, 70.0, 3, self.saat ^ 0xa2)),
            lichtung: self.lichtung(p),
            temperatur: self.klima.temp_mittel
                + (self.klima_oben.temp_mittel - self.klima.temp_mittel) * oben,
        }
    }

    fn ufer(&self, p: DVec2) -> Ufer {
        kueste::ufer_bei(&self.ufer.karte, &self.seegang, self.ufer.umfang, p)
    }

    fn kuestenart(&self, p: DVec2) -> [f32; 2] {
        Karte::kuestenart(self, p)
    }

    fn spiegel(&self, p: DVec2) -> Option<f64> {
        let h = self.form(p);
        let meer = self.umwelt.meereshoehe;
        if let Some(tiefe) = self.suesswasser(p).filter(|t| *t > 0.0) {
            return Some((h + f64::from(tiefe)).max(meer));
        }
        // Mulden im Land unter dem Meeresspiegel gibt es nicht.
        (h < meer).then_some(meer)
    }

    fn suesswasser(&self, p: DVec2) -> Option<f32> {
        let h = self.form(p);
        let bach = self.bach_bei(p).and_then(|(b, d)| {
            // An der Mündung sinkt der Spiegel unter das Meer, das ihn dort zudeckt.
            let see = (-self.uferabstand(p)).max(0.0);
            let tiefe = (f64::from(b.spiegel) - h) as f32 - 0.08 * see;
            neben_wasser(tiefe, d - b.breite, see)
        });
        let teich = self.lagunentiefe(p);
        match (bach, teich) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }

    fn gewaesser(&self) -> Vec<(Vec2, f32)> {
        let baeche = self.baeche.iter().flat_map(|b| {
            b.punkte.iter().enumerate().map(|(i, p)| {
                let weiter = b.punkte.get(i + 1).map_or(0.0, |q| q.ort.distance(p.ort));
                (p.ort, p.breite + UFERRAND + weiter)
            })
        });
        let teiche = self.teiche.iter();
        baeche
            .chain(teiche.map(|t| (t.mitte, 1.8 * t.halb.max_element() + UFERRAND)))
            .collect()
    }

    fn bachstrom(&self) -> Vec<Vec<Stromstelle>> {
        bachstueck::stromstellen(self, &self.baeche)
    }

    fn felsen(&self, kachel: IVec2) -> Arc<[Felsplatz]> {
        felsen::in_kachel(self, kachel, self.saat)
    }

    fn umwelt(&self) -> &Umwelt {
        &self.umwelt
    }

    fn adern(&self) -> &[Ader] {
        &self.adern
    }

    fn geroell(&self, p: DVec2) -> Geroellboden {
        let art = Karte::kuestenart(self, p);
        let mut b = geroell::vom_boden(self.boden(p), self.ufer(p), art);
        if let Some((bach, d)) = self.bach_bei(p) {
            geroell::am_bach(
                &mut b,
                (&bach, d),
                &self.bachlauf(p),
                p,
                self.uferabstand(p),
                muendung::eigenes_bett(&self.teiche, p),
            );
        }
        geroell::im_delta(&mut b, muendung::delta(&self.muendungen, p), p);
        b
    }

    fn am_lauf(&self, p: DVec2) -> bool {
        self.abfluss.zellen.naechster(p)[0] > 0 || muendung::delta(&self.muendungen, p) > 0.0
    }

    #[expect(clippy::cast_possible_truncation)]
    fn zulauf(&self, p: DVec2) -> f32 {
        self.einzugsgebiet(p) / self.abfluss.q.raster.weite as f32
    }

    fn hoehenraster(&self) -> Option<&Gitter<f32>> {
        Some(&self.hoehe)
    }
}
