//! Was die Grafikkarte zum Start über eine Insel wissen muss, ohne Karte gerechnet und
//! auf der Platte aufgehoben: Böden des ganzen Blatts, Ufer und die Ringe um den Ort, an
//! dem das Spiel beginnt. Die Ringe liegen in einer eigenen Datei, denn Welten auf derselben
//! Insel beginnen an verschiedenen Orten.

use crate::ringe::{Blatt, Stueck, anfangsringe, mitte_vor_dem_vorlauf, ringplaetze};
use crate::uferfeld::Uferwerte;
use gelaende::Gelaende;
use gelaende::gitter::{Gitter, Raster};
use glam::{DVec2, IVec2};
use kern::{pruefsumme::Pruefsumme, zwischenspeicher::Zwischenspeicher};

const ART: &str = "landwerte";
const ART_RINGE: &str = "anfangsringe";

pub(crate) struct Landwerte {
    pub blatt: Blatt,
    pub ufer: Uferwerte,
}

fn schluessel(form: &dyn Gelaende) -> Pruefsumme {
    let kennung = form.kennung().0.to_le_bytes();
    let teile = [
        &kennung[..],
        include_bytes!("landablage.rs"),
        include_bytes!("ringe.rs"),
        include_bytes!("uferfeld.rs"),
        // Die Kennung deckt die Felder einer Karte ab, nicht die Rechnung dazwischen.
        &gelaende::quelltext(),
    ];
    Pruefsumme::von(0, &teile.concat())
}

/// Dazu, wo die Ringe liegen. Ein anderer Anfang braucht andere.
fn schluessel_ringe(form: &dyn Gelaende, plaetze: &[(f64, IVec2, IVec2)]) -> Pruefsumme {
    let ecken: Vec<_> = plaetze.iter().map(|p| p.1.to_array()).collect();
    let land = schluessel(form).0.to_le_bytes();
    Pruefsumme::von(1, &[&land[..], bytemuck::cast_slice(&ecken)].concat())
}

fn liste<T: bytemuck::Pod>(bytes: &mut &[u8], zahl: usize) -> Option<Vec<T>> {
    let (vorn, rest) = bytes.split_at_checked(zahl * size_of::<T>())?;
    *bytes = rest;
    Some(bytemuck::pod_collect_to_vec(vorn))
}

/// Von der Platte, sonst gerechnet und für das nächste Mal abgelegt.
#[expect(clippy::disallowed_methods, reason = "Laden: Land der Welt")]
fn geholt<T>(
    art: &'static str,
    schluessel: Pruefsumme,
    auspacken: impl FnOnce(&[u8]) -> Option<T>,
    rechnen: impl FnOnce() -> Option<T>,
    packen: impl FnOnce(&T) -> Vec<u8>,
) -> Option<T> {
    let Some(speicher) = Zwischenspeicher::oeffnen() else {
        return rechnen();
    };
    if let Some(werte) = speicher.holen(art, schluessel).and_then(|b| auspacken(&b)) {
        return Some(werte);
    }
    let werte = rechnen()?;
    let bytes = packen(&werte);
    // Das Spiel wartet nicht auf die Platte.
    std::thread::spawn(move || {
        if let Err(e) = speicher.ablegen_statt_alter(art, schluessel, &bytes, 2) {
            eprintln!("Vom Land bleibt «{art}» nicht gespeichert: {e}");
        }
    });
    Some(werte)
}

fn ringe_packen(ringe: &[Stueck]) -> Vec<u8> {
    let mut aus = Vec::new();
    for r in ringe {
        aus.extend_from_slice(bytemuck::cast_slice(&r.hoehen));
        aus.extend_from_slice(r.boden.as_flattened());
        aus.extend_from_slice(&r.loses);
    }
    aus
}

/// Längen und Orte stehen nicht dabei, sie folgen aus den Plätzen.
fn ringe_auspacken(plaetze: &[(f64, IVec2, IVec2)], mut bytes: &[u8]) -> Option<Vec<Stueck>> {
    let mut ringe = Vec::new();
    for (_, von, gross) in plaetze {
        let zellen = gross.element_product() as usize;
        ringe.push(Stueck {
            von: *von,
            gross: *gross,
            hoehen: liste(&mut bytes, zellen)?,
            boden: liste(&mut bytes, zellen)?,
            loses: liste(&mut bytes, zellen)?,
        });
    }
    bytes.is_empty().then_some(ringe)
}

/// `None` für die alte Bucht, für sie gibt es hier nichts zu holen.
fn raster(form: &dyn Gelaende) -> Option<Raster> {
    form.hoehenraster().map(|h| h.raster)
}

/// Die Ringe ohne das Blatt, vom feinsten an, für ein Spiel, das bei `anfang` beginnt. Leer
/// für ein Gelände ohne Höhenraster.
pub(crate) fn ringe_holen(form: &dyn Gelaende, anfang: DVec2) -> Vec<Stueck> {
    let Some(raster) = raster(form) else {
        return Vec::new();
    };
    let mitte = mitte_vor_dem_vorlauf(raster, anfang);
    let plaetze = ringplaetze(raster, mitte);
    let ringe = geholt(
        ART_RINGE,
        schluessel_ringe(form, &plaetze),
        |b| ringe_auspacken(&plaetze, b),
        || Some(anfangsringe(form, mitte)),
        |r| ringe_packen(r),
    );
    ringe.unwrap_or_default()
}

impl Landwerte {
    /// `None` für ein Gelände ohne Höhenraster.
    pub fn holen(form: &dyn Gelaende) -> Option<Self> {
        raster(form)?;
        geholt(
            ART,
            schluessel(form),
            |b| Self::auspacken(form, b),
            || Self::rechnen(form),
            Self::packen,
        )
    }

    #[expect(clippy::disallowed_methods, reason = "Laden: Land der Welt")]
    fn rechnen(form: &dyn Gelaende) -> Option<Self> {
        std::thread::scope(|s| {
            let ufer = s.spawn(|| Uferwerte::neu(form));
            Some(Self {
                blatt: Blatt::neu(form)?,
                ufer: ufer.join().expect("Uferwerte rechnen durch")?,
            })
        })
    }

    /// Längen stehen nicht dabei, sie folgen alle aus dem Raster des Geländes.
    fn packen(&self) -> Vec<u8> {
        let (blatt, u) = (&self.blatt, &self.ufer);
        let mut aus = blatt.boden.as_flattened().to_vec();
        aus.extend_from_slice(&blatt.loses);
        aus.extend_from_slice(bytemuck::cast_slice(&u.karte.werte));
        aus.extend_from_slice(u.art.werte.as_flattened());
        aus.extend_from_slice(u.schutz.werte.as_flattened());
        aus
    }

    fn auspacken(form: &dyn Gelaende, mut bytes: &[u8]) -> Option<Self> {
        fn gitter<T: bytemuck::Pod>(bytes: &mut &[u8], raster: Raster) -> Option<Gitter<T>> {
            let werte = liste(bytes, raster.n * raster.n)?;
            Some(Gitter { raster, werte })
        }
        let hoehen = form.hoehenraster()?;
        let raster = hoehen.raster;
        let zellen = raster.n * raster.n;
        let blatt = Blatt {
            raster,
            hoehen: hoehen.werte.clone(),
            boden: liste(&mut bytes, zellen)?,
            loses: liste(&mut bytes, zellen)?,
        };
        let [art, schutz] = Uferwerte::raster(raster);
        let ufer = Uferwerte {
            karte: gitter(&mut bytes, raster)?,
            art: gitter(&mut bytes, art)?,
            schutz: gitter(&mut bytes, schutz)?,
        };
        bytes.is_empty().then_some(Self { blatt, ufer })
    }
}
