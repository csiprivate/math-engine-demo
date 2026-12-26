//! Fertige Karten auf der Platte, damit nur der erste Start sie rechnet.

use super::Karte;
use crate::bach::{Abflussfeld, Bach, Bachpunkt, Teich};
use crate::boden::Bodenzelle;
use crate::gitter::{Gitter, Raster};
use crate::klima::{Klimaquelle, Wetterfelder};
use crate::kueste::{Kuestenart, Uferlinie};
use crate::rezept::Rezept;
use bytemuck::{NoUninit, Pod};
use glam::{DVec2, Vec2};
use kern::{pruefsumme::Pruefsumme, zwischenspeicher::Zwischenspeicher};

const ART: &str = "karte";

/// Alles, wovon das Ergebnis abhängt: Rezept mit Saat, Klima und die Rechnung selbst.
fn schluessel(r: &Rezept, k: &(impl Klimaquelle + std::fmt::Debug)) -> Pruefsumme {
    let eingabe = format!("{r:?} {k:?}");
    Pruefsumme::von(0, &[eingabe.into_bytes(), crate::quelltext()].concat())
}

/// Wie [`crate::erzeugen`], nur liegt die Karte ab dem zweiten Mal auf der Platte.
///
/// # Panics
///
/// Wie [`crate::erzeugen`].
#[must_use]
pub fn holen_oder_erzeugen(r: &Rezept, k: &(impl Klimaquelle + std::fmt::Debug)) -> Karte {
    let Some(speicher) = Zwischenspeicher::oeffnen() else {
        return crate::erzeugen(r, k);
    };
    let schluessel = schluessel(r, k);
    let abgelegt = speicher.holen(ART, schluessel);
    if let Some(karte) = abgelegt.and_then(|b| auspacken(r, k, &b)) {
        return karte;
    }
    let karte = crate::erzeugen(r, k);
    speicher.nebenher_ablegen(ART, schluessel, packen(&karte), Some(2));
    karte
}

#[derive(Default)]
struct Schreiber(Vec<u8>);

impl Schreiber {
    fn liste<T: NoUninit>(&mut self, w: &[T]) {
        self.0.extend((w.len() as u64).to_le_bytes());
        self.0.extend_from_slice(bytemuck::cast_slice(w));
    }
    fn gitter<T: NoUninit>(&mut self, g: &Gitter<T>) {
        let r = g.raster;
        self.liste(&[r.n as f64, r.weite, r.ecke.x, r.ecke.y]);
        self.liste(&g.werte);
    }
}

struct Leser<'a>(&'a [u8]);

impl Leser<'_> {
    fn liste<T: Pod>(&mut self) -> Option<Vec<T>> {
        let (zahl, rest) = self.0.split_first_chunk::<8>()?;
        let zahl = usize::try_from(u64::from_le_bytes(*zahl)).ok()?;
        let (werte, rest) = rest.split_at_checked(zahl.checked_mul(size_of::<T>())?)?;
        self.0 = rest;
        Some(bytemuck::pod_collect_to_vec(werte))
    }
    fn gitter<T: Pod>(&mut self) -> Option<Gitter<T>> {
        let [n, weite, x, z] = self.liste::<f64>()?[..] else {
            return None;
        };
        let raster = Raster {
            n: n as usize,
            weite,
            ecke: DVec2::new(x, z),
        };
        let werte = self.liste()?;
        (werte.len() == raster.n * raster.n).then_some(Gitter { raster, werte })
    }
}

/// Was nicht schon im Rezept und im Klima steht.
fn packen(k: &Karte) -> Vec<u8> {
    let mut s = Schreiber::default();
    s.liste(&k.kennung.0.to_le_bytes());
    s.gitter(&k.hoehe);
    let boden = k.boden.werte.iter().map(|b| {
        let l = b.locker.to_le_bytes();
        let [a, c] = b.art;
        [a, c, b.mischung, b.rauheit, l[0], l[1], l[2], l[3]]
    });
    s.gitter(&Gitter {
        raster: k.boden.raster,
        werte: boden.collect(),
    });
    let linie: Vec<[f32; 2]> = k.ufer.linie.iter().map(|p| p.to_array()).collect();
    s.liste(&linie);
    s.liste(&[k.ufer.umfang]);
    s.gitter(&k.ufer.karte);
    for g in [&k.ufer.art.fels, &k.ufer.art.klippe, &k.ufer.art.halde] {
        s.gitter(g);
    }
    for g in [&k.wetter.regen, &k.wetter.landweg, &k.seegang] {
        s.gitter(g);
    }
    let a = &k.abfluss;
    s.gitter(&a.zellen);
    for g in [&a.q, &a.neben_bach, &a.eindeutig, &a.ueber_wasser] {
        s.gitter(g);
    }
    s.liste(&[k.baeche.len() as u64]);
    for b in &k.baeche {
        s.liste(&[b.muendet_in.map_or(-1, i64::from), i64::from(b.dauernd)]);
        let punkte: Vec<[f32; 6]> = (b.punkte.iter())
            .map(|p| [p.ort.x, p.ort.y, p.spiegel, p.sohle, p.breite, p.abfluss])
            .collect();
        s.liste(&punkte);
    }
    let teiche: Vec<[f32; 7]> = (k.teiche.iter())
        .map(|t| {
            let [m, a, h] = [t.mitte, t.achse, t.halb];
            [m.x, m.y, a.x, a.y, h.x, h.y, t.spiegel]
        })
        .collect();
    s.liste(&teiche);
    s.0
}

fn auspacken(r: &Rezept, k: &dyn Klimaquelle, bytes: &[u8]) -> Option<Karte> {
    let mut l = Leser(bytes);
    let kennung = Pruefsumme(u128::from_le_bytes(l.liste()?.try_into().ok()?));
    let hoehe = l.gitter()?;
    let boden: Gitter<[u8; 8]> = l.gitter()?;
    let boden = Gitter {
        raster: boden.raster,
        werte: (boden.werte.iter())
            .map(|b| Bodenzelle {
                art: [b[0], b[1]],
                mischung: b[2],
                rauheit: b[3],
                locker: f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            })
            .collect(),
    };
    let linie = l.liste::<[f32; 2]>()?.into_iter().map(Vec2::from).collect();
    let [umfang] = l.liste()?[..] else {
        return None;
    };
    let ufer = Uferlinie {
        linie,
        umfang,
        karte: l.gitter()?,
        art: Kuestenart {
            fels: l.gitter()?,
            klippe: l.gitter()?,
            halde: l.gitter()?,
        },
    };
    let wetter = Wetterfelder {
        regen: l.gitter()?,
        landweg: l.gitter()?,
    };
    let seegang = l.gitter()?;
    let zellen = l.gitter()?;
    let abfluss = Abflussfeld {
        zellen,
        q: l.gitter()?,
        neben_bach: l.gitter()?,
        eindeutig: l.gitter()?,
        ueber_wasser: l.gitter()?,
    };
    let [zahl] = l.liste::<u64>()?[..] else {
        return None;
    };
    let mut baeche = Vec::new();
    for _ in 0..zahl {
        let [ziel, dauernd] = l.liste::<i64>()?[..] else {
            return None;
        };
        let punkte = l.liste::<[f32; 6]>()?.into_iter();
        baeche.push(Bach {
            punkte: punkte
                .map(|[x, y, spiegel, sohle, breite, abfluss]| Bachpunkt {
                    ort: Vec2::new(x, y),
                    spiegel,
                    sohle,
                    breite,
                    abfluss,
                })
                .collect(),
            muendet_in: u32::try_from(ziel).ok(),
            dauernd: dauernd != 0,
        });
    }
    let teiche = (l.liste::<[f32; 7]>()?.into_iter())
        .map(|[a, b, c, d, e, f, spiegel]| Teich {
            mitte: Vec2::new(a, b),
            achse: Vec2::new(c, d),
            halb: Vec2::new(e, f),
            spiegel,
        })
        .collect();
    if !l.0.is_empty() {
        return None;
    }
    let mut karte = Karte::ohne_kennung(
        r, k, hoehe, ufer, wetter, seegang, abfluss, baeche, teiche, boden,
    );
    karte.kennung = kennung;
    Some(karte)
}
