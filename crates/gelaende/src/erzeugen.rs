//! Vom Rezept zur Karte.

use crate::abfluss::{Flut, Landmaske};
use crate::bach;
use crate::boden;
use crate::feinform::ARTEN;
use crate::gitter::{Gitter, Raster, zeilenweise};
use crate::huegel;
use crate::karte::Karte;
use crate::klima::{self, Klimaquelle, Wetterfelder};
use crate::kueste::{self, Uferlinie};
use crate::rezept::{Abtrag, Rezept};
use crate::zufall::{kaemme, lagen, rauschen, weich, zufall};
use glam::{DVec2, Vec2, Vec3Swizzles};
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

/// Dauer der Abschnitte in der Reihenfolge, in der sie laufen.
pub type Zeiten = Vec<(&'static str, Duration)>;

/// Rechnet die Karte. Dauert für 2048² Zellen einige Sekunden, gehört also in
/// einen Nebenfaden.
///
/// # Panics
///
/// Wenn das Rezept nicht aufgeht: weniger als drei Uferpunkte, kein Gipfel,
/// zu wenige Bodenarten oder Land bis an den Rand des Blatts.
#[must_use]
pub fn erzeugen(r: &Rezept, k: &dyn Klimaquelle) -> Karte {
    erzeugen_mit_zeiten(r, k).0
}

/// Wie [`erzeugen`], dazu die Dauer der Abschnitte.
///
/// # Panics
///
/// Wie [`erzeugen`].
#[must_use]
pub fn erzeugen_mit_zeiten(r: &Rezept, k: &dyn Klimaquelle) -> (Karte, Zeiten) {
    pruefen(r);
    let mut uhr = Uhr::neu();
    let raster = r.blatt.raster();
    let ufer = Uferlinie::neu(&r.umriss, r.kai.as_ref(), raster, r.saat);
    uhr.ab("Uferlinie");

    let mut h = match &r.huegel {
        Some(land) => {
            let h = huegel::formen(r, land, &ufer, k);
            uhr.ab("Hügelland");
            h
        }
        None => berge_formen(r, &ufer, k, &mut uhr),
    };
    dome_setzen(r, &mut h);
    let schwemmland = kueste_formen(r, &mut h, &ufer);
    uhr.ab("Küste und Schwemmland");

    // Regen und Landweg zur fertigen Form.
    let standort = raster.groeber(4);
    let mut form = h.umgerastert(standort);
    form.glaetten(24.0);
    let wetter = klima::wetter(&form, raster.groeber(16), &r.klima, k);
    let abstand = Gitter::aus(standort, |i, j| ufer.karte.naechster(standort.ort(i, j))[1]);
    let seegang = kueste::seegang(&abstand, k.bei(r.blatt.mitte, 0.0).wind, raster.groeber(16));
    uhr.ab("Klima und Seegang");

    let (baeche, teiche, abfluss) = bach::legen(r, &mut h, &ufer, &wetter);
    uhr.ab("Bäche");

    let boeden = boden::legen(
        r,
        &h,
        &ufer,
        &wetter,
        &seegang,
        &schwemmland,
        (&abfluss, &baeche, &teiche),
    );
    uhr.ab("Böden");
    let karte = Karte::neu(
        r, k, h, ufer, wetter, seegang, abfluss, baeche, teiche, boeden,
    );
    uhr.ab("Standort und Prüfsumme");
    (karte, uhr.zeiten)
}

/// Vulkanberge aus Gipfeln und Graten mit kräftigem Abtrag.
fn berge_formen(r: &Rezept, ufer: &Uferlinie, k: &dyn Klimaquelle, uhr: &mut Uhr) -> Gitter<f32> {
    let raster = r.blatt.raster();
    let grob = raster.groeber(4);
    let alt = alte_kueste(ufer, grob);
    let rohform = Gitter::aus(grob, |i, j| {
        let p = grob.ort(i, j);
        rohhoehe(r, p, alt.bei(i, j))
    });
    let mut ruhig = rohform.clone();
    ruhig.glaetten(48.0);
    let wetter_grob = klima::wetter(&ruhig, raster.groeber(16), &r.klima, k);
    uhr.ab("Rohform und Regen");

    let mut h = heben_und_abtragen(r, &rohform, &alt, &wetter_grob, grob);
    let rippe = |tiefer, flanke, weit| Rippe {
        tiefer,
        flanke,
        weit,
    };
    rippen(r, &mut h, &alt, &rippe(0.0, 0.8, f32::MAX));
    uhr.ab("Abtrag grob");
    for (stufe, teiler) in [(1, 2), (2, 1)] {
        let fein = raster.groeber(teiler);
        h = verfeinern(r, &h, &alt, &wetter_grob, fein, stufe);
        uhr.ab(if stufe == 1 {
            "Abtrag mittel"
        } else {
            "Abtrag fein"
        });
    }

    grate_runden(&mut h);
    anpassen(r, &mut h);
    h
}

struct Uhr {
    seit: Instant,
    zeiten: Zeiten,
}

impl Uhr {
    fn neu() -> Self {
        Self {
            seit: Instant::now(),
            zeiten: Vec::new(),
        }
    }
    fn ab(&mut self, name: &'static str) {
        self.zeiten.push((name, self.seit.elapsed()));
        self.seit = Instant::now();
    }
}

fn pruefen(r: &Rezept) {
    assert!(r.umriss.punkte.len() >= 3, "der Umriss braucht drei Punkte");
    assert!(
        !r.gipfel.is_empty() || r.huegel.is_some(),
        "ein Gipfel oder Hügelland gibt die Höhe vor"
    );
    assert!(r.boeden.len() >= boden::PLAETZE, "Bodenarten fehlen");
    assert!(
        r.boeden.len() <= ARTEN,
        "{} Bodenarten, die Feinform unterscheidet {ARTEN}",
        r.boeden.len()
    );
    assert!(
        r.blatt.zellen.is_multiple_of(64) && r.blatt.zellen >= 256,
        "Zellen je Kante: Vielfaches von 64, mindestens 256"
    );
    let halb = r.blatt.kante * 0.5 - 100.0;
    let weit = |p: Vec2| (p.as_dvec2() - r.blatt.mitte).abs().max_element();
    assert!(
        r.umriss.punkte.iter().all(|p| weit(p.ort) < halb),
        "das Land reicht bis an den Rand des Blatts"
    );
}

/// Abstand zur alten Küste, bevor das Meer am Werk war. An Klippen lag sie
/// weiter draussen, hinter Stränden weiter im Land.
fn alte_kueste(ufer: &Uferlinie, raster: Raster) -> Gitter<f32> {
    let art = &ufer.art;
    let mut versatz = Gitter::aus(raster, |i, j| {
        let (f, k) = (art.fels.bei(i, j), art.klippe.bei(i, j));
        let strand = (1.0 - f - k).max(0.0);
        80.0 * k + 26.0 * f - 42.0 * strand
    });
    versatz.glaetten(32.0);
    Gitter::aus(raster, |i, j| {
        ufer.karte.naechster(raster.ort(i, j))[1] + versatz.bei(i, j)
    })
}

/// Weiche Vereinigung zweier Höhen.
fn vereinen(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (a - b) / k).clamp(0.0, 1.0);
    b + (a - b) * h + k * h * (1.0 - h)
}

/// Verbogene Koordinaten, sonst bleiben Gipfel Kegel und Grate Striche. Der
/// Hauptgipfel bleibt trotzdem, wo er im Rezept steht.
fn verbogen(r: &Rezept, p: DVec2) -> Vec2 {
    let krumm = |p: DVec2, weite: f64, mass: f64, nr: u64| {
        DVec2::new(
            f64::from(lagen(p, weite, 2, r.saat ^ nr)),
            f64::from(lagen(p, weite, 2, r.saat ^ nr ^ 0xff)),
        ) * mass
    };
    let biegung = |p| krumm(p, 270.0, 75.0, 0x21) + krumm(p, 95.0, 20.0, 0x22);
    let gipfel = r.gipfel[0].ort.as_dvec2();
    let halten = (-p.distance_squared(gipfel) / 250_000.0).exp();
    (p + biegung(p) - biegung(gipfel) * halten).as_vec2()
}

/// Abstand zu einem Grat und dessen Höhe an der nächsten Stelle.
fn zum_grat(q: Vec2, g: &crate::rezept::Grat) -> (f32, f32) {
    let mut best = (f32::MAX, 0.0);
    for z in g.punkte.windows(2) {
        let (a, b) = (z[0].xz(), z[1].xz());
        let ab = b - a;
        let t = ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let d = q.distance(a + ab * t);
        if d < best.0 {
            best = (d, z[0].y + (z[1].y - z[0].y) * t);
        }
    }
    best
}

/// Form der Rippen, die [`rippen`] ins Land setzt.
struct Rippe {
    /// So viele Meter unter der Höhe im Rezept.
    tiefer: f32,
    /// Steilheit der Flanken gegen den steilsten Boden.
    flanke: f32,
    /// Weiter vom Kamm entfernt bleibt das Land, wie es ist, in m.
    weit: f32,
}

/// Gänge aus zähem Gestein halten die Grate aufrecht. Sie tragen den Gipfel
/// und bleiben oben so breit, dass man darauf gehen kann.
fn rippen(r: &Rezept, h: &mut Gitter<f32>, alt: &Gitter<f32>, form: &Rippe) {
    let raster = h.raster;
    let steil = form.flanke * r.abtrag.hang[0].to_radians().tan();
    let vorher = &*h;
    *h = Gitter::aus(raster, |i, j| {
        let hier = vorher.bei(i, j);
        let d = alt.bei(i, j);
        if d <= 0.0 {
            return hier;
        }
        let p = raster.ort(i, j);
        let q = verbogen(r, p);
        let (mut hoch, mut nah) = (-500.0_f32, f32::MAX);
        for g in &r.grate {
            let (weg, kamm) = zum_grat(q, g);
            let rund = (weg * weg + 400.0).sqrt() - 20.0;
            // Niedrige Rücken trägt der Abtrag von selbst richtig ab.
            let kamm = kamm - 40.0 * weich(130.0, 50.0, kamm);
            hoch = vereinen(hoch, kamm - rund * steil, 6.0);
            nah = nah.min(weg);
        }
        // Auch Nebenberge stehen auf einem Schlot.
        for g in &r.gipfel[1..] {
            let weg = q.distance(g.ort);
            let rund = (weg * weg + 400.0).sqrt() - 20.0;
            hoch = vereinen(hoch, g.hoehe - rund * steil, 6.0);
            nah = nah.min(weg);
        }
        if hoch + 40.0 < hier || nah > form.weit {
            return hier;
        }
        // Buckel auf dem Kamm, Vorsprünge und Rinnen in der Flanke.
        let rinnen = kaemme(p, 42.0, 3, r.saat ^ 0x55) * weich(12.0, 45.0, nah);
        let unruhe = 14.0 * lagen(p, 105.0, 4, r.saat ^ 0x53) - 11.0 * rinnen;
        let neu = vereinen(
            hier,
            (hoch - form.tiefer + unruhe) * weich(-10.0, 120.0, d),
            5.0,
        );
        hier + (neu - hier) * weich(form.weit, 0.55 * form.weit, nah)
    });
}

/// Die Insel vor dem Abtrag: Gipfel, Grate und welliges Vorland.
fn rohhoehe(r: &Rezept, p: DVec2, d: f32) -> f32 {
    if d <= -80.0 {
        return 0.0;
    }
    let s = r.saat;
    let q = verbogen(r, p);
    let mut h = 0.0_f32;
    for g in &r.gipfel {
        let t = q.distance(g.ort) / g.radius;
        h = vereinen(h, g.hoehe * (-t.powf(1.3)).exp(), 14.0);
    }
    for g in &r.grate {
        // Hohe Rücken sind breiter als niedrige.
        let (weg, kamm) = zum_grat(q, g);
        let breite = g.breite * (0.45 + kamm / 180.0);
        let best = kamm * (-(weg / breite).powf(1.35)).exp();
        h = vereinen(h, best, 14.0);
    }
    let kuppen = lagen(p, 210.0, 5, s ^ 0x23) * (14.0 + 0.24 * h);
    let kuppen = kuppen + lagen(p, 88.0, 3, s ^ 0x25) * (7.0 + 0.06 * h);
    let vorland = 3.0 + 0.03 * d.clamp(0.0, 400.0);
    ((h + kuppen) * weich(-30.0, 170.0, d) + vorland).max(1.0)
}

/// Felder, die Abtrag und Hangwinkel an einem Ort bestimmen.
struct Gestein {
    /// Regen und Zufall, 1 ist der Normalfall.
    abtrag: Vec<f32>,
    /// Festigkeit des Gesteins ohne Schichten.
    haerte: Vec<f32>,
    /// Verbiegung der Schichten in m.
    biegung: Vec<f32>,
    /// Wie deutlich sich die Schichten zeigen, 0 bis 1.
    bank: Vec<f32>,
    /// Streuung des Hangwinkels von Zelle zu Zelle. Ohne sie zeichnen sich an
    /// steilen Hängen die acht Richtungen des Rasters ab.
    streuung: Vec<f32>,
    schichten: [f32; 64],
    steil: [f32; 2],
}

impl Gestein {
    fn neu(r: &Rezept, regen: &Gitter<f32>, raster: Raster) -> Self {
        let s = r.saat;
        let paare = Gitter::aus(raster, |i, j| {
            let p = raster.ort(i, j);
            // Auch das trockene Lee bekommt flache Rinnen.
            let nass = (regen.linear(p) / 1500.0).powf(1.6).max(0.3);
            // Hoch am Berg steht zähere Lava als im Vorland.
            let berg = r
                .gipfel
                .iter()
                .map(|g| (-(p.as_vec2().distance(g.ort) / g.radius).powi(2)).exp())
                .fold(0.0, f32::max);
            let nass = nass * (1.0 - 0.6 * berg);
            let fleck = (lagen(p, 120.0, 3, s ^ 0x41) * 0.9).exp();
            [
                nass * fleck,
                lagen(p, 130.0, 4, s ^ 0x42) * 1.5,
                lagen(p, 170.0, 4, s ^ 0x43) * 75.0,
                // Feuchter Wald hält den Boden auch an steileren Hängen.
                0.72 + 0.4 * zufall(i as i64, j as i64, s ^ 0x45)
                    + 0.20 * weich(0.8, 1.5, regen.linear(p) / 1500.0)
                    + 0.35 * lagen(p, 45.0, 3, s ^ 0x46),
                weich(0.0, 0.35, lagen(p, 75.0, 3, s ^ 0x47)),
            ]
        });
        let teil = |nr: usize| paare.werte.iter().map(|w| w[nr]).collect();
        let mut schichten = [0.0; 64];
        for (i, w) in schichten.iter_mut().enumerate() {
            *w = zufall(i as i64, 5, s ^ 0x44) * 2.0 - 1.0;
        }
        Self {
            abtrag: teil(0),
            haerte: teil(1),
            biegung: teil(2),
            streuung: teil(3),
            bank: teil(4),
            schichten,
            steil: r.abtrag.hang.map(|w| w.to_radians().tan()),
        }
    }

    /// Lavaströme und Tuff wechseln sich alle paar Meter ab. Harte Bänke
    /// stehen steiler, daraus werden Felsbänder am Hang.
    fn steilstens(&self, k: usize, h: f32) -> f32 {
        let lage = ((h + self.biegung[k] + 200.0) / 13.0).max(0.0);
        let (i, t) = (lage as usize, lage.fract());
        let (a, b) = (self.schichten[i % 64], self.schichten[(i + 1) % 64]);
        let schicht = a + (b - a) * t * t * (3.0 - 2.0 * t);
        let hart = weich(
            0.2,
            0.9,
            self.haerte[k] + 0.9 * self.bank[k] * schicht - 0.08,
        );
        let weich = self.steil[0] * (1.0 + 0.18 * self.haerte[k].clamp(-1.0, 0.5));
        (weich + (self.steil[1] - weich) * hart) * self.streuung[k]
    }
}

/// Ein Schritt mit Regen, Einschneiden und Nachrutschen.
fn schritt(
    h: &mut Gitter<f32>,
    land: &Landmaske,
    regen: &[f32],
    gestein: &Gestein,
    abtrag: &Abtrag,
    staerke: f32,
) {
    let (n, weite) = (h.raster.n, h.raster.weite as f32);
    let flut = Flut::neu(&h.werte, land, n, weite, |_| 1e-4);
    let flaeche = weite * weite / 1500.0;
    let q = flut.sammeln(f32::MAX, |k| regen[k] * flaeche);
    flut.abtragen(
        &mut h.werte,
        &q,
        |k| abtrag.staerke * staerke * gestein.abtrag[k],
        |k, hoch| gestein.steilstens(k, hoch),
    );
}

/// Setzt den höchsten Punkt auf die Höhe des ersten Gipfels.
fn anpassen(r: &Rezept, h: &mut Gitter<f32>) {
    let hoechster = h.werte.iter().copied().fold(1.0, f32::max);
    strecken(h, r.gipfel[0].hoehe / hoechster);
}

/// Streckt den oberen Teil des Bergs. Unten bleibt alles, wie es ist, sonst
/// würden auch flache Hänge steiler.
fn strecken(h: &mut Gitter<f32>, mass: f32) {
    let hoechster = h.werte.iter().copied().fold(1.0, f32::max);
    for w in h.werte.iter_mut().filter(|w| **w > 0.0) {
        *w *= 1.0 + (mass - 1.0) * weich(0.1, 1.0, *w / hoechster);
    }
}

fn heben_und_abtragen(
    r: &Rezept,
    roh: &Gitter<f32>,
    alt: &Gitter<f32>,
    wetter: &Wetterfelder,
    raster: Raster,
) -> Gitter<f32> {
    let a = &r.abtrag;
    let land = Landmaske::neu(alt.werte.iter().map(|d| *d > 0.0).collect(), raster.n);
    let gestein = Gestein::neu(r, &wetter.regen, raster);
    let tief = -a.tiefstand;
    let mut h = Gitter::aus(raster, |i, j| {
        if alt.bei(i, j) > 0.0 {
            let p = raster.ort(i, j);
            tief + (roh.bei(i, j) - tief) * a.anfang + 2.5 * lagen(p, 60.0, 3, r.saat ^ 0x51)
        } else {
            tief
        }
    });
    let regen = wetter.regen.umgerastert(raster);
    let hebend = (a.schritte[0] * 3 / 4).max(1);
    for s in 0..a.schritte[0] {
        if s < hebend {
            let hub = (1.0 - a.anfang) / hebend as f32;
            for (k, w) in h.werte.iter_mut().enumerate() {
                if land.land[k] {
                    *w += (roh.werte[k] - tief) * hub;
                }
            }
        }
        schritt(&mut h, &land, &regen.werte, &gestein, a, 1.0);
        kriechen(&mut h, &land, 0.05);
    }
    h
}

/// Rundet Kanten, wie es Boden auf Hängen tut.
fn kriechen(h: &mut Gitter<f32>, land: &Landmaske, mass: f32) {
    let alt = &*h;
    let n = h.raster.n;
    let neu = Gitter::aus(h.raster, |i, j| {
        let k = j * n + i;
        if !land.land[k] {
            return alt.werte[k];
        }
        let w = &alt.werte;
        let mittel = (w[k - 1] + w[k + 1] + w[k - n] + w[k + n]) * 0.25;
        w[k] + (mittel - w[k]) * 4.0 * mass
    });
    *h = neu;
}

/// Doppelte Auflösung: neue kleine Unebenheiten, in denen sich Rinnen bilden.
fn verfeinern(
    r: &Rezept,
    h: &Gitter<f32>,
    alt: &Gitter<f32>,
    wetter: &Wetterfelder,
    raster: Raster,
    stufe: usize,
) -> Gitter<f32> {
    let weite = raster.weite * 11.0;
    let abstand = alt.umgerastert(raster);
    let tief = -r.abtrag.tiefstand;
    let mut fein = Gitter::aus(raster, |i, j| {
        let p = raster.ort(i, j);
        if abstand.bei(i, j) <= 0.0 {
            return tief;
        }
        let hoch = h.kubisch(p) as f32;
        let steil = weich(4.0, 60.0, hoch);
        hoch + (0.15 + 0.4 * steil) * raster.weite as f32 * lagen(p, weite, 3, r.saat ^ 0x52)
    });
    let land = Landmaske::neu(abstand.werte.iter().map(|d| *d > 0.0).collect(), raster.n);
    let regen = wetter.regen.umgerastert(raster);
    let mut gestein = Gestein::neu(r, &wetter.regen, raster);
    for _ in 0..r.abtrag.schritte[stufe] {
        schritt(&mut fein, &land, &regen.werte, &gestein, &r.abtrag, 0.6);
        kriechen(&mut fein, &land, 0.04);
    }
    // Die Streuung des Hangwinkels hat ihren Dienst getan.
    kriechen(&mut fein, &land, 0.12);
    kriechen(&mut fein, &land, 0.12);
    // Was der Abtrag von den Graten genommen hat, kommt bis auf einige Meter
    // zurück. Die Scharten dazwischen bleiben.
    if stufe == 2 {
        let rippe = |tiefer, flanke, weit| Rippe {
            tiefer,
            flanke,
            weit,
        };
        rippen(r, &mut fein, &abstand, &rippe(8.0, 1.3, f32::MAX));
        // In die steilen Flanken der Rippen schneiden sich Rinnen. Zäher Fels
        // rutscht dabei nicht nach, sonst fielen die Kämme wieder ein.
        gestein.steil[0] = 47.0_f32.to_radians().tan();
        for _ in 0..3 {
            schritt(&mut fein, &land, &regen.werte, &gestein, &r.abtrag, 1.8);
        }
        // Zuletzt der Kamm selbst, nur wenige Meter breit.
        rippen(r, &mut fein, &abstand, &rippe(6.0, 1.5, 60.0));
        kriechen(&mut fein, &land, 0.12);
    }
    fein
}

/// Rundet scharfe Kämme zu Rücken von einigen Metern Breite. Dort läuft man,
/// auch wenn beide Flanken steil sind. Täler bleiben, wie sie sind.
fn grate_runden(h: &mut Gitter<f32>) {
    for streuung in [12.0, 6.0] {
        let mut glatt = h.clone();
        glatt.glaetten(streuung);
        for (h, g) in h.werte.iter_mut().zip(&glatt.werte).filter(|w| *w.0 > 0.0) {
            // Felskanten ragen weiter heraus und bleiben zum Teil stehen.
            let kuppe = (*h - g).clamp(0.0, 6.0);
            *h -= 0.9 * kuppe;
        }
    }
}

/// Wandebenen eines Felsdoms: Azimut von der Schulter aus in Grad, Abstand der
/// Wand von der Mitte in Halbmessern auf halber Höhe, Gefälle. Eine Seite ist
/// steil, die Schulterseite flach, wie bei den Pitons von St. Lucia.
const WAENDE: [[f32; 3]; 8] = [
    [8.0, 1.18, 1.05],
    [52.0, 1.02, 1.9],
    [97.0, 0.80, 3.6],
    [141.0, 0.88, 4.6],
    [183.0, 0.80, 5.2],
    [232.0, 0.90, 4.2],
    [281.0, 0.78, 3.2],
    [324.0, 1.00, 1.7],
];

/// Tiefe Klüfte: Azimut in Grad, Tiefe in m, halbe Breite in Halbmessern.
const KLUEFTE: [[f32; 3]; 4] = [
    [118.0, 17.0, 0.050],
    [161.0, 9.0, 0.030],
    [207.0, 21.0, 0.060],
    [303.0, 12.0, 0.045],
];

/// Setzt Felsdome auf das fertige Land. Wenige grosse, glatte Wände schneiden
/// sich in Kanten, dazu Simse, abgeplatzte Schalen, Klüfte und Schutt am Fuss.
fn dome_setzen(r: &Rezept, h: &mut Gitter<f32>) {
    let raster = h.raster;
    for (nr, dom) in (0_u64..).zip(&r.dome) {
        let s = r.saat ^ 0x90 ^ (nr << 32);
        let alt = &*h;
        let achse = dom.schulter.normalize_or(Vec2::X);
        *h = Gitter::aus(raster, |i, j| {
            let p = raster.ort(i, j);
            let hier = alt.bei(i, j);
            let q = p.as_vec2() - dom.ort;
            if q.length() > dom.radius * 5.0 || hier < 0.0 {
                return hier;
            }
            let gross = f64::from(dom.radius);
            let krumm = Vec2::new(lagen(p, 1.1 * gross, 3, s), lagen(p, 1.1 * gross, 3, s ^ 1));
            let q = q / dom.radius + krumm * 0.13;
            let q = Vec2::new(q.dot(achse), q.dot(achse.perp()));
            let winkel = q.y.atan2(q.x);
            // Glatte kleinste Höhe aller Wände, die Kanten sind leicht gerundet.
            let k = 0.075 * dom.hoehe;
            let mut summe = 0.0;
            for [azimut, weit, steil] in WAENDE {
                let n = Vec2::from_angle(azimut.to_radians());
                let wand = 0.5 * dom.hoehe + (weit - q.dot(n)) * dom.radius * steil;
                summe += (-(wand / k).clamp(-40.0, 40.0)).exp();
            }
            // Stumpfer Kopf, zur steilen Seite hin höher, mit Scharten im Grat.
            let kopf = dom.hoehe * (1.05 - 0.50 * (q + Vec2::new(0.24, 0.06)).length_squared())
                + 0.055 * dom.hoehe * lagen(p, 44.0, 3, s ^ 8);
            summe += (-(kopf / k).min(40.0)).exp();
            let mut hoch = -k * summe.ln();
            // Simse: Über eine Strecke wird die Wand flacher, darüber steiler. Sie
            // ziehen schräg um den Dom und reissen ab.
            let da = weich(-0.10, 0.35, lagen(p, 85.0, 2, s ^ 5));
            let folge = 0.36 * dom.hoehe;
            let phase = std::f32::consts::TAU
                * (hoch / folge + 0.55 * lagen(p, 150.0, 2, s ^ 6) + 0.12 * (winkel - 1.0).sin());
            hoch += 0.78 * da * folge / std::f32::consts::TAU * phase.sin();
            // Schalen: Platten von einigen Metern Dicke sind weggebrochen.
            let schale = lagen(p, 62.0, 2, s ^ 9);
            hoch -= 9.0 * weich(0.10, 0.16, schale) * weich(0.10, 0.45, hoch / dom.hoehe);
            for [azimut, tief, breit] in KLUEFTE {
                let mitte = azimut.to_radians() + 0.16 * lagen(p, 48.0, 3, s ^ 10);
                let ab = (winkel - mitte).sin() * q.length();
                if (winkel - mitte).cos() > 0.0 {
                    let rinne = (-(ab / breit).powi(2)).exp();
                    hoch -= 2.2 * tief * rinne * weich(0.25, 0.65, q.length());
                }
            }
            hoch += lagen(p, 15.0, 3, s ^ 3) * 1.6;
            // Schutthalde im Böschungswinkel, mal hoch, mal schmal.
            let am_fuss = WAENDE
                .iter()
                .map(|[azimut, weit, steil]| {
                    let n = Vec2::from_angle(azimut.to_radians());
                    q.dot(n) - weit - 0.5 * dom.hoehe / (steil * dom.radius)
                })
                .fold(f32::MIN, f32::max);
            let menge = weich(-0.40, 0.45, lagen(p, 90.0, 3, s ^ 7));
            let schutt = 7.0 + 21.0 * menge - 0.62 * dom.radius * am_fuss.max(-0.1);
            let schutt = schutt + 1.5 * lagen(p, 18.0, 3, s ^ 11);
            // Weich ins Umland auslaufend.
            let auf = hoch.max(schutt);
            hier + 3.0 * (1.0 + (auf / 3.0).min(60.0).exp()).ln()
        });
    }
}

/// Schneidet Klippen, füllt Täler, legt Strände an und formt den Meeresboden.
/// Gibt die Mächtigkeit des Schwemmlands zurück.
fn kueste_formen(r: &Rezept, h: &mut Gitter<f32>, ufer: &Uferlinie) -> Gitter<f32> {
    let raster = h.raster;
    let (n, weite) = (raster.n, raster.weite as f32);
    let s = r.saat;
    let art = Gitter::aus(raster, |i, j| {
        let p = raster.ort(i, j);
        let d = ufer.karte.bei(i, j)[1];
        if d.abs() > 260.0 && d > 0.0 {
            return [0.0; 3];
        }
        [&ufer.art.fels, &ufer.art.klippe, &ufer.art.halde].map(|a| a.linear(p).clamp(0.0, 1.0))
    });
    let breite = strandbreite(ufer, raster, s);
    let strand = |k: usize| {
        let [f, c, _] = art.werte[k];
        weich(0.55, 0.2, f + c)
    };
    // Klippe und Felsküste begrenzen das alte Land, Strand gibt feste Höhen.
    let profil = Gitter::aus(raster, |i, j| {
        let k = j * n + i;
        let d = ufer.karte.werte[k][1];
        // Im Meer und tief im Land fragt niemand nach dem Strand.
        if d <= 0.0 || d > 130.0 {
            return [0.0, 0.0, 1.0];
        }
        let p = raster.ort(i, j);
        let krone = 1.1 + 0.7 * rauschen(p, 95.0, s ^ 0x61);
        // Die Kante der Berme springt vor und zurück.
        let kante = 21.0 + 5.0 * lagen(p, 33.0, 2, s ^ 0x69);
        let senke = weich(0.0, 0.35, lagen(p, 38.0, 2, s ^ 0x6a));
        let mass = 36.0 / breite.linear(p);
        let flach = krone.max(0.3) * (0.4 + 0.6 / mass).min(1.0);
        [
            strand(k),
            kueste::strandprofil(d.max(0.0) * mass, flach, kante, senke),
            mass,
        ]
    });
    let geschnitten = Gitter::aus(raster, |i, j| {
        let k = j * n + i;
        let d = ufer.karte.werte[k][1];
        let hoch = h.werte[k];
        if d <= 0.0 {
            return 0.0;
        }
        let [f, c, halde] = art.werte[k];
        let hart = 1.0 - profil.werte[k][0];
        if hart <= 0.0 || d > 130.0 {
            return hoch;
        }
        let p = raster.ort(i, j);
        let anteil = c / (f + c).max(1e-3);
        // Vorsprünge und Risse in der Wand, dazu waagrechte Bänke.
        let risse = kaemme(p, 24.0, 3, s ^ 0x62) * 3.0 - 1.2;
        let baenke = rauschen(
            DVec2::new(f64::from(hoch) * 2.0, 0.0) + p * 0.2,
            9.0,
            s ^ 0x63,
        );
        let grenze = kueste::felskante(
            (d + risse * anteil).max(0.3),
            anteil,
            halde,
            1.2 * baenke + 0.7 * lagen(p, 12.0, 3, s ^ 0x64),
        );
        let grenze = grenze + (1.0 - hart) * 400.0;
        hoch.min(grenze).max(0.25 * hart)
    });

    // Schwemmland steigt vom Strand mit dem Gefälle des Bachs an.
    let land: Vec<bool> = (0..n * n)
        .map(|k| {
            let d = ufer.karte.werte[k][1];
            d > 0.0 && !(profil.werte[k][0] > 0.5 && d * profil.werte[k][2] < 36.0)
        })
        .collect();
    let land = Landmaske::neu(land, n);
    let mut basis = geschnitten.werte.clone();
    for (k, w) in basis.iter_mut().enumerate() {
        let d = ufer.karte.werte[k][1];
        let [anteil, hoch, mass] = profil.werte[k];
        if d <= 0.0 {
            *w = 0.0;
        } else if anteil > 0.5 && d * mass < 36.0 {
            *w = hoch;
        }
    }
    let eben = Flut::neu(&basis, &land, n, weite, |_| 1e-4);
    let q = eben.sammeln(6000.0, |_| weite * weite);
    let gefaelle: Vec<f32> = q
        .iter()
        .map(|q| {
            (r.abtrag.talgefaelle * (90_000.0 / (q + 400.0)).powf(0.24))
                .clamp((0.6 * r.abtrag.talgefaelle).max(0.004), 0.13)
        })
        .collect();
    let flut = Flut::neu(&basis, &land, n, weite, |k| gefaelle[k]);
    let mut dicke = Gitter {
        raster,
        werte: flut
            .gefuellt
            .iter()
            .zip(&basis)
            .map(|(f, b)| f - b)
            .collect(),
    };
    let mut gefuellt = Gitter {
        raster,
        werte: flut.gefuellt.clone(),
    };
    faecher(
        &q,
        &mut gefuellt,
        &mut dicke,
        &land.land,
        r.abtrag.talgefaelle * 1.9 + 0.012,
    );
    // Schwemmland ist glatt, die Hänge daneben nicht.
    let glatt: Vec<(usize, f32)> = (dicke.werte.iter().enumerate())
        .map(|(k, d)| (k, weich(0.05, 0.8, *d)))
        .filter(|(_, anteil)| *anteil > 0.0)
        .collect();
    let mut neu = vec![0.0_f32; glatt.len()];
    for _ in 0..14 {
        let w = &gefuellt.werte;
        const STUECK: usize = 4096;
        zeilenweise(&mut neu, STUECK, |nr, stueck| {
            for (neu, (k, anteil)) in stueck.iter_mut().zip(&glatt[nr * STUECK..]) {
                let k = *k;
                let mittel = (w[k - 1] + w[k + 1] + w[k - n] + w[k + n]) * 0.25;
                *neu = w[k] + (mittel - w[k]) * 0.9 * anteil;
            }
        });
        for (neu, (k, _)) in neu.iter().zip(&glatt) {
            gefuellt.werte[*k] = *neu;
        }
    }

    let fertig = Gitter::aus(raster, |i, j| {
        let k = j * n + i;
        let d = ufer.karte.werte[k][1];
        let p = raster.ort(i, j);
        let [f, c, _] = art.werte[k];
        let mut hoch = if d > 0.0 {
            let wellen = lagen(p, 34.0, 3, s ^ 0x65) * 0.7 * weich(30.0, 70.0, d);
            let anteil = weich(0.3, 1.5, dicke.werte[k]);
            let land = gefuellt.werte[k] + wellen * anteil;
            let [strand, sand, mass] = profil.werte[k];
            // Bis zur Krone gilt der Strand, dahinter geht er ins Land über.
            let kern = strand * weich(50.0, 32.0, d * mass);
            land + (sand - land) * kern
        } else {
            let unruhe = lagen(p, 42.0, 3, s ^ 0x66) * 1.1 + 1.2 * rauschen(p, 190.0, s ^ 0x67);
            kueste::meeresboden(-d, f, c, unruhe).min(-0.02)
        };
        for fels in &r.meeresfelsen {
            if let Some(w) = kueste::meeresfels(p, fels, s) {
                hoch = hoch.max(w);
            }
        }
        if let Some(kai) = &r.kai {
            hoch = kueste::kaihoehe(p.as_vec2(), kai, hoch);
        }
        hoch
    });
    *h = fertig;
    dicke
}

/// Breite des Strands bis zur Krone in m. Lange Strände sind in der Mitte
/// breit und laufen an den Enden aus, Taschen bleiben schmal.
pub fn strandbreite(ufer: &Uferlinie, raster: Raster, saat: u64) -> Gitter<f32> {
    let grob = ufer.art.fels.raster;
    let mut sand = Gitter::aus(grob, |i, j| {
        1.0 - (ufer.art.fels.bei(i, j) + ufer.art.klippe.bei(i, j)).min(1.0)
    });
    sand.glaetten(56.0);
    Gitter::aus(raster.groeber(4), |i, j| {
        let p = grob.ort(i, j);
        let unruhe = 1.0 + 0.45 * lagen(p, 130.0, 2, saat ^ 0x68);
        ((7.0 + 40.0 * weich(0.25, 0.95, sand.bei(i, j))) * unruhe).clamp(6.0, 55.0)
    })
}

/// Wo ein Bach aus dem engen Tal tritt, lädt er ab. Von jedem Bachstück fällt
/// ein Kegel nach allen Seiten, im Tal verschwindet er in den Hängen.
fn faecher(q: &[f32], h: &mut Gitter<f32>, dicke: &mut Gitter<f32>, land: &[bool], neigung: f32) {
    let versatz = crate::abfluss::versatz(h.raster.n);
    let weite = h.raster.weite as f32;
    let mut offen: BinaryHeap<(u32, u32)> = (0..q.len())
        .filter(|k| land[*k] && q[*k] > 25_000.0 && dicke.werte[*k] > 0.3)
        .map(|k| (h.werte[k].max(0.0).to_bits(), k as u32))
        .collect();
    while let Some((hoch, k)) = offen.pop() {
        let (hoch, k) = (f32::from_bits(hoch), k as usize);
        if hoch < h.werte[k] {
            continue;
        }
        for (v, l) in versatz.iter().zip(crate::abfluss::LAENGE) {
            let m = k.wrapping_add_signed(*v);
            let kegel = hoch - neigung * l * weite;
            if land[m] && kegel > h.werte[m] + 0.01 {
                dicke.werte[m] += kegel - h.werte[m];
                h.werte[m] = kegel;
                offen.push((kegel.to_bits(), m as u32));
            }
        }
    }
}

/// Entlang eines Bachs in Tropen: Breite und Tiefe aus dem Einzugsgebiet.
pub fn bachbreite(q: f32) -> f32 {
    (0.0042 * q.sqrt()).clamp(0.3, 5.0)
}

/// Kachel und Unterplatz eines Zufallsorts, für alles, was verstreut wird.
pub fn streuort(kachel: (i64, i64), weite: f64, w: Vec2) -> DVec2 {
    (DVec2::new(kachel.0 as f64, kachel.1 as f64) + w.as_dvec2()) * weite
}
