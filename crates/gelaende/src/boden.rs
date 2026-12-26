//! Bodenarten als Tabelle. Der Generator kennt nur Plätze, keine Stoffe.

use crate::bach::{Abflussfeld, Bach, Teich};
use crate::erzeugen::strandbreite;
use crate::gitter::Gitter;
use crate::klima::Wetterfelder;
use crate::kueste::{Uferlinie, meeresfels};
use crate::muendung;
use crate::rezept::Rezept;
use crate::zufall::{lagen, weich};
use glam::{DVec2, Vec4};

/// Feste Nummer aus dem Katalog `stoffe` (`StoffId`). Das Paket `stoffe`
/// hängt an der Grafikkarte, darum steht hier nur die Nummer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StoffNummer(pub u16);

/// Platz in [`crate::Rezept::boeden`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BodenartId(pub u8);

/// Wie ein Schritt auf dem Boden klingt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trittklang {
    Sand,
    Erde,
    Laub,
    Kies,
    Fels,
}

/// Kennwerte eines Bodens. Zahlen aus `docs/recherche/insel`, sonst geschätzt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bodenart {
    /// Böschungswinkel in Grad, trocken und nass.
    pub winkel: [f32; 2],
    /// Zusammenhalt in kPa bei Feldfeuchte.
    pub haftung: f32,
    /// Mittlere Korngrösse in mm.
    pub korn: f32,
    pub stoff: StoffNummer,
    pub tritt: Trittklang,
    /// Feinform: Tiefe der Rinnen in m, Anteil der Absätze, Menge der Blöcke
    /// und Höhe der Körnung in m. Alles geschätzt.
    pub fein: Vec4,
}

/// Bis zu zwei Bodenarten an einem Ort.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Boden {
    pub art: [BodenartId; 2],
    /// Anteil der zweiten Art, 0 bis 1.
    pub mischung: f32,
    /// Mächtigkeit des lockeren Bodens über dem festen Grund in m.
    pub locker: f32,
}

pub const KORALLENSAND: BodenartId = BodenartId(0);
pub const VULKANSAND: BodenartId = BodenartId(1);
pub const KIES: BodenartId = BodenartId(2);
pub const HUMUS: BodenartId = BodenartId(3);
pub const TROPENBODEN: BodenartId = BodenartId(4);
pub const STEINIGER_BODEN: BodenartId = BodenartId(5);
pub const BLOCKWERK: BodenartId = BodenartId(6);
pub const FELS: BodenartId = BodenartId(7);
/// Humus unter geschlossenem Wald, dicht mit Laub bedeckt. Der Generator legt ihn noch
/// nicht.
pub const WALDBODEN: BodenartId = BodenartId(8);
/// So viele Plätze muss eine Tabelle haben.
pub const PLAETZE: usize = 9;

/// Böden einer Vulkaninsel in der Reihenfolge der Plätze oben.
#[must_use]
pub fn vulkaninsel() -> Vec<Bodenart> {
    let art = |winkel, haftung, korn, stoff, tritt, fein: [f32; 4]| Bodenart {
        winkel,
        haftung,
        korn,
        stoff: StoffNummer(stoff),
        tritt,
        fein: Vec4::from_array(fein),
    };
    vec![
        art([36.0, 42.0], 0.0, 0.5, 6, Trittklang::Sand, [0.0; 4]),
        art([35.0, 41.0], 0.0, 0.6, 7, Trittklang::Sand, [0.0; 4]),
        art(
            [38.0, 38.0],
            0.0,
            30.0,
            0,
            Trittklang::Kies,
            [0.0, 0.0, 0.06, 0.03],
        ),
        art(
            [42.0, 34.0],
            8.0,
            0.05,
            11,
            Trittklang::Laub,
            [0.55, 0.0, 0.12, 0.10],
        ),
        art(
            [48.0, 32.0],
            15.0,
            0.004,
            9,
            Trittklang::Erde,
            [0.65, 0.0, 0.08, 0.09],
        ),
        art(
            [40.0, 35.0],
            5.0,
            12.0,
            9,
            Trittklang::Kies,
            [0.8, 0.3, 0.42, 0.12],
        ),
        art(
            [42.0, 41.0],
            0.0,
            500.0,
            1,
            Trittklang::Fels,
            [0.3, 0.0, 0.95, 0.12],
        ),
        art(
            [75.0, 75.0],
            500.0,
            1000.0,
            0,
            Trittklang::Fels,
            [0.8, 1.0, 0.15, 0.10],
        ),
        // Wie Humus. Wurzeln und Laub lassen keine Rinnen zu.
        art([42.0, 34.0], 8.0, 0.05, 11, Trittklang::Laub, [0.0; 4]),
    ]
}

/// Boden einer Zelle in der Karte.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bodenzelle {
    pub art: [u8; 2],
    /// Anteil der zweiten Art, 255 ist alles.
    pub mischung: u8,
    /// Stärke der Feinform, 255 ist voll.
    pub rauheit: u8,
    pub locker: f32,
}

/// Bestimmt Bodenart, Mächtigkeit und Unebenheit aus Form, Wasser und Regen.
pub(crate) fn legen(
    r: &Rezept,
    h: &Gitter<f32>,
    ufer: &Uferlinie,
    wetter: &Wetterfelder,
    seegang: &Gitter<f32>,
    schwemmland: &Gitter<f32>,
    (abfluss, baeche, teiche): (&Abflussfeld, &[Bach], &[Teich]),
) -> Gitter<Bodenzelle> {
    let raster = h.raster;
    let muendungen = muendung::finden(baeche, teiche);
    let s = r.saat;
    let breite = strandbreite(ufer, raster, s);
    // Steilheit der Umgebung: Unter Wänden liegt Schutt.
    let grob = raster.groeber(4);
    let mut wand = Gitter::aus(grob, |i, j| {
        let (x, y) = raster.zelle(grob.ort(i, j));
        weich(0.75, 1.3, h.gefaelle(x, y).length())
    });
    wand.glaetten(10.0);
    // Nur wo ein Felsen im Meer oder sein Sockel den Grund überragt.
    let am_meeresfels = |p| {
        r.meeresfelsen
            .iter()
            .any(|f| meeresfels(p, f, s).is_some_and(|w| w > -3.0))
    };
    Gitter::aus(raster, |i, j| {
        let p = raster.ort(i, j);
        let hoch = h.bei(i, j);
        let d = ufer.karte.bei(i, j)[1];
        // Weit draussen liegt überall Sand. `streu` bleibt unter 1 und reicht allein
        // nicht für Fels, siehe Meeresgrund unten.
        if d < -110.0 && !am_meeresfels(p) {
            return zelle(KORALLENSAND, FELS, 0.0, 0.0, 3.02);
        }
        let steil = h.gefaelle(i, j).length();
        let hart = (ufer.art.fels.linear(p) + ufer.art.klippe.linear(p)).clamp(0.0, 1.0);
        let streu = lagen(p, 28.0, 4, s ^ 0x81);
        let strand = weich(0.6, 0.3, hart + 0.12 * streu);
        let dicke = schwemmland.bei(i, j);

        // Auf Bank und Vorfeld des Kais bleibt der Fels glatt.
        let am_kai = r
            .kai
            .as_ref()
            .is_some_and(|kai| p.as_vec2().distance(kai.ort) < 0.5 * kai.laenge + 18.0);
        let fein = if am_kai { 0.15 } else { 1.0 };

        if d <= 0.0 {
            // Meeresgrund: Sand, vor Felsküsten blanker Fels und Blöcke.
            let fels = weich(0.45, 0.8, hart * weich(110.0, 20.0, -d) + 0.35 * streu);
            let fels = if am_meeresfels(p) { 1.0 } else { fels };
            if ufer.art.halde.linear(p) * weich(34.0, 10.0, -d) > 0.45 {
                return zelle(BLOCKWERK, FELS, 0.3, 0.9, 1.0);
            }
            return zelle(
                KORALLENSAND,
                FELS,
                fels,
                0.6 * fels * fein,
                3.0 * (1.0 - fels) + 0.02,
            );
        }
        let grobe = lagen(p, 140.0, 3, s ^ 0x82);
        // Der Regen ändert sich am Grat auf kurzem Weg. Ein verbogener Ort löst
        // diese Linie in Flecken auf.
        let krumm = DVec2::new(grobe.into(), lagen(p, 120.0, 3, s ^ 0x83).into());
        let regen = wetter.regen.linear(p + krumm * 150.0) / 1500.0;
        // Strand bis hinter die Krone. In Nischen zwischen Fels ist er dunkel.
        let sand =
            strand * weich(1.7, 1.1, (d + 16.0 * streu) / breite.linear(p)) * weich(5.5, 4.0, hoch);
        let hinterland = |ab: f32| (ab + 0.3 * dicke.min(6.0)).min(4.0);
        // Bachbett und Kiesbänke daneben, 1 im Bett. Die Kiesel selbst streut `geroell`.
        let bankrand = 0.8 + 1.8 * (streu + 0.2);
        let bach = weich(bankrand + 0.7, bankrand - 0.7, abfluss.neben_bach.bei(i, j))
            * muendung::eigenes_bett(teiche, p);
        // Vor der Mündung in eine Lagune liegt ein Delta aus Kies auf hellem Sand.
        let delta = muendung::delta(&muendungen, p);
        if delta > 0.02 && delta > bach {
            return zelle(KORALLENSAND, KIES, delta, 0.4, 0.9);
        }
        // Im stehenden Wasser setzt sich Sand ab. Erde beginnt erst am Ufer und greift dort
        // ausgefranst hinein.
        if let Some(spiegel) = muendung::teichspiegel(teiche, p) {
            let grund = weich(0.24, 0.04, hoch - spiegel + 0.16 * streu);
            if grund > 0.0 && bach <= 0.5 {
                return zelle(TROPENBODEN, KORALLENSAND, grund, 0.6, 0.9);
            }
        }
        if bach > 0.5 && sand <= 0.5 {
            // Fels nur, wo das Bett steil ist und der Bach ihn freispült.
            let fels = weich(0.35, 0.75, steil + 0.25 * streu);
            return zelle(KIES, BLOCKWERK, fels, 0.5, 0.6 + 0.6 * sand);
        }
        if sand > 0.5 {
            let dunkel = weich(0.10, 0.35, hart + 0.1 * grobe) * 0.9;
            let kraft = seegang.linear(p);
            let tief = (1.2 + 0.05 * d + 1.2 * (1.0 - kraft)).min(3.8);
            // Durch den Strand läuft der Bach über Sand mit Kies.
            if 0.8 * bach > dunkel {
                return zelle(KORALLENSAND, KIES, 0.8 * bach, 1.0, tief);
            }
            return zelle(KORALLENSAND, VULKANSAND, dunkel, 1.0, tief);
        }
        let halde = ufer.art.halde.linear(p) * weich(46.0, 26.0, d + 20.0 * streu);
        if halde > 0.45 {
            return zelle(
                BLOCKWERK,
                FELS,
                0.15 + 0.25 * weich(0.0, 0.5, streu),
                1.0,
                1.4,
            );
        }
        let kuestenfels = weich(26.0, 6.0, d + 22.0 * streu) * weich(0.35, 0.6, hart);
        // Wurzeln und Regen halten Boden bis rund 60 Grad, erst darüber steht
        // die Wand nackt.
        let nackt = weich(1.55, 2.1, steil + 0.35 * streu).max(kuestenfels);
        if nackt > 0.5 {
            let schutt = weich(0.85, 0.35, steil) * weich(-0.1, 0.4, streu + 0.25);
            return zelle(FELS, BLOCKWERK, schutt, fein, 0.03 + 0.3 * schutt);
        }
        let halde = wand.linear(p) * weich(1.0, 0.5, steil);
        if halde + 0.35 * streu > 0.42 {
            let mit = if regen > 1.1 { HUMUS } else { STEINIGER_BODEN };
            return zelle(BLOCKWERK, mit, 0.45, 1.0, 0.9);
        }
        // Erde: im Regen Humus, auf trockenen Hängen und Rücken steinig, auf
        // alten flachen Hängen roter Tropenboden.
        let tief = hinterland(0.30 + 1.55 * weich(0.95, 0.15, steil));
        let nass = regen
            + 0.35 * grobe
            + 0.35 * streu
            + 0.3 * weich(6.0, 0.5, abfluss.ueber_wasser.bei(i, j));
        let humus = weich(0.85, 1.25, nass);
        let stein = weich(0.25, 0.75, steil + 0.3 * streu);
        let trocken = if stein > 0.5 {
            STEINIGER_BODEN
        } else {
            TROPENBODEN
        };
        let sandig =
            strand * weich(2.8, 1.6, (d + 20.0 * streu) / breite.linear(p)) * weich(8.0, 4.0, hoch);
        if sandig > 0.4 {
            return zelle(TROPENBODEN, KORALLENSAND, 0.5 * sandig, 1.0, tief);
        }
        if humus > 0.5 {
            zelle(HUMUS, trocken, 1.0 - humus, 1.0, tief)
        } else {
            zelle(trocken, HUMUS, humus, 1.0, tief)
        }
    })
}

/// `rauheit` ist die Stärke der Feinform, 0 bis 1.
fn zelle(a: BodenartId, b: BodenartId, mischung: f32, rauheit: f32, locker: f32) -> Bodenzelle {
    let byte = |w: f32| (w.clamp(0.0, 1.0) * 255.0).round() as u8;
    // Die häufigere Art steht vorn.
    let (a, b, m) = if mischung > 0.5 {
        (b, a, 1.0 - mischung)
    } else {
        (a, b, mischung)
    };
    Bodenzelle {
        art: [a.0, b.0],
        mischung: byte(m),
        rauheit: byte(rauheit),
        locker: locker.max(0.0),
    }
}
