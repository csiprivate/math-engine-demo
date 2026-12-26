//! Zerlegt einen Durchlauf für Messungen in benannte Teile.
//!
//! Bausteine umschliessen ihre Aufrufe mit [`teil`]. Ohne laufende Messung
//! geschieht dort nichts weiter. Misst jemand, entstehen je Teil zwei
//! Zeitmarken und die Zahl der Shaderläufe. Die Karte zeichnet überlappend,
//! deshalb sind die Zeiten der Teile Näherungen, ihre Summe stimmt. Die Zahl der
//! Shaderläufe ist genau.

use crate::Geraet;
use std::cell::RefCell;
use wgpu::{Features, PipelineStatisticsTypes as Zaehlung};

const TEILE: u32 = 160;

/// Was die Karte zusätzlich können muss, damit [`beginnen`] misst.
pub const NOETIG: Features =
    Features::TIMESTAMP_QUERY_INSIDE_PASSES.union(Features::PIPELINE_STATISTICS_QUERY);

/// So viele Teile fasst ein Bild im Spiel. Was darüber liegt, zählt [`Fein::zu_viele`].
pub(crate) const TEILE_IM_SPIEL: u32 = 128;

struct Messung {
    marken: wgpu::QuerySet,
    platz: u32,
    /// Fehlen im Spiel, dort zählen nur die Zeiten.
    laeufe: Option<wgpu::QuerySet>,
    ergebnis: Option<wgpu::Buffer>,
    zu_viele: u64,
    namen: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teil {
    pub name: &'static str,
    pub ms: f64,
    /// Läufe des Bildpunktshaders, auch verdeckte und verworfene.
    pub laeufe: u64,
}

thread_local! {
    static LAUFEND: RefCell<Option<Messung>> = const { RefCell::new(None) };
}

/// Ab jetzt misst [`teil`] in diesem Faden. Falsch, wenn die Karte das nicht kann.
pub fn beginnen(g: &Geraet) -> bool {
    if !g.device.features().contains(NOETIG) {
        return false;
    }
    let fragen = |ty, count| {
        g.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("Teile"),
            ty,
            count,
        })
    };
    let m = Messung {
        marken: fragen(wgpu::QueryType::Timestamp, 2 * TEILE),
        platz: TEILE,
        laeufe: Some(fragen(
            wgpu::QueryType::PipelineStatistics(Zaehlung::FRAGMENT_SHADER_INVOCATIONS),
            TEILE,
        )),
        zu_viele: 0,
        ergebnis: Some(g.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Teile"),
            size: u64::from(3 * TEILE) * 8,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })),
        namen: Vec::new(),
    };
    LAUFEND.with(|l| *l.borrow_mut() = Some(m));
    true
}

/// Was [`entnehmen`] zurückgibt.
pub(crate) struct Fein {
    pub namen: Vec<&'static str>,
    pub zu_viele: u64,
}

/// Misst ab jetzt in diese Marken, ohne je zu warten. Falsch, wenn hier schon jemand mit
/// [`beginnen`] misst.
pub(crate) fn einsetzen(marken: &wgpu::QuerySet) -> bool {
    LAUFEND.with(|l| {
        let mut l = l.borrow_mut();
        let frei = l.is_none();
        if frei {
            *l = Some(Messung {
                marken: marken.clone(),
                platz: TEILE_IM_SPIEL,
                laeufe: None,
                ergebnis: None,
                zu_viele: 0,
                namen: Vec::new(),
            });
        }
        frei
    })
}

/// Beendet, was [`einsetzen`] begann.
pub(crate) fn entnehmen() -> Fein {
    let m = LAUFEND.with(|l| l.borrow_mut().take_if(|m| m.ergebnis.is_none()));
    m.map_or(
        Fein {
            namen: Vec::new(),
            zu_viele: 0,
        },
        |m| Fein {
            namen: m.namen,
            zu_viele: m.zu_viele,
        },
    )
}

/// Beide Arten von Durchlauf kennen dieselben Fragen, haben aber keinen gemeinsamen Typ.
macro_rules! gemessen {
    ($d:ident, $name:ident, $arbeit:ident) => {{
        let nr = LAUFEND.with(|l| {
            let mut l = l.borrow_mut();
            let m = l.as_mut()?;
            let nr = u32::try_from(m.namen.len()).ok().filter(|n| *n < m.platz);
            let Some(nr) = nr else {
                m.zu_viele += 1;
                return None;
            };
            m.namen.push($name);
            $d.write_timestamp(&m.marken, 2 * nr);
            if let Some(laeufe) = &m.laeufe {
                $d.begin_pipeline_statistics_query(laeufe, nr);
            }
            Some(nr)
        });
        let r = $arbeit($d);
        if let Some(nr) = nr {
            LAUFEND.with(|l| {
                if let Some(m) = l.borrow().as_ref() {
                    if m.laeufe.is_some() {
                        $d.end_pipeline_statistics_query();
                    }
                    $d.write_timestamp(&m.marken, 2 * nr + 1);
                }
            });
        }
        r
    }};
}

/// Führt `arbeit` aus und misst sie, falls eine Messung läuft. Teile dürfen nicht
/// ineinander liegen.
pub fn teil<R>(
    d: &mut wgpu::RenderPass<'_>,
    name: &'static str,
    arbeit: impl FnOnce(&mut wgpu::RenderPass<'_>) -> R,
) -> R {
    gemessen!(d, name, arbeit)
}

/// Wie [`teil`] für einen Rechendurchlauf. Shaderläufe zählt es dort keine.
pub fn rechenteil<R>(
    d: &mut wgpu::ComputePass<'_>,
    name: &'static str,
    arbeit: impl FnOnce(&mut wgpu::ComputePass<'_>) -> R,
) -> R {
    gemessen!(d, name, arbeit)
}

/// Nach allen Durchläufen des Bilds, vor `finish()`.
pub fn aufloesen(befehle: &mut wgpu::CommandEncoder) {
    LAUFEND.with(|l| {
        if let Some(m) = l.borrow().as_ref()
            && let (Some(laeufe), Some(ergebnis)) = (&m.laeufe, &m.ergebnis)
            && let n @ 1.. = u32::try_from(m.namen.len()).unwrap_or(0)
        {
            befehle.resolve_query_set(&m.marken, 0..2 * n, ergebnis, 0);
            befehle.resolve_query_set(laeufe, 0..n, ergebnis, u64::from(2 * TEILE) * 8);
        }
    });
}

/// Wartet auf die Karte und gibt die Teile des letzten Bilds zurück.
pub fn abholen(g: &Geraet) -> Result<Vec<Teil>, String> {
    let Some((namen, puffer)) = LAUFEND.with(|l| {
        let mut l = l.borrow_mut();
        let m = l.as_mut()?;
        let ergebnis = m.ergebnis.clone()?;
        Some((std::mem::take(&mut m.namen), ergebnis))
    }) else {
        return Ok(Vec::new());
    };
    if namen.is_empty() {
        return Ok(Vec::new());
    }
    let werte: Vec<u64> = g.zuruecklesen(&puffer)?;
    let (marken, laeufe) = werte.split_at(2 * TEILE as usize);
    let takt = g.takt() / 1e6;
    Ok(namen
        .into_iter()
        .zip(marken.as_chunks::<2>().0)
        .zip(laeufe)
        .map(|((name, m), laeufe)| {
            #[expect(clippy::cast_precision_loss)]
            let ms = m[1].saturating_sub(m[0]) as f64 * takt;
            Teil {
                name,
                ms,
                laeufe: *laeufe,
            }
        })
        .collect())
}

/// Beendet die Messung in diesem Faden.
pub fn beenden() {
    LAUFEND.with(|l| *l.borrow_mut() = None);
}
