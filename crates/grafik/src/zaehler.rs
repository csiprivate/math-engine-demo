//! Liest Zähler der Shader für den Wächter, ohne je auf die Karte zu warten.
//!
//! Ein Baustein meldet mit [`Geraet::zaehlen`] ein Wort eines Puffers an und
//! hält die [`Zaehlung`] so lange, wie es seinen Puffer gibt. Der Ablauf bestellt
//! am Ende jedes Bilds alle Wörter auf einmal und holt sie einige Bilder später.

use crate::{Geraet, Rueckleser};
use kern::waechter::{Angabe, Folge, Stelle};
use std::{
    collections::VecDeque,
    sync::{Arc, MutexGuard, PoisonError, Weak},
};

/// Was ein Zähler bedeutet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zaehlart {
    /// Belegte Plätze. Entgangenes zählt der Shader an anderer Stelle.
    Belegt,
    /// Wahrer Bedarf je Bild. Was über dem Platz liegt, ist entgangen.
    Bedarf,
    /// Entgangene Einträge dieses Bilds, der Shader beginnt jedes Bild bei null.
    /// Fällt eine Kopie aus, fehlt das Bild in der Summe.
    JeBild,
    /// Fortlaufende Zahl entgangener Einträge, darf überlaufen.
    Fortlaufend,
}

struct Quelle {
    puffer: wgpu::Buffer,
    ab: u64,
    art: Zaehlart,
    stelle: Stelle,
}

/// Angemeldeter Zähler. Fällt sie weg, wird er nicht mehr gelesen.
#[must_use = "ohne sie wird der Zähler nicht gelesen"]
pub struct Zaehlung(#[expect(dead_code)] Arc<Quelle>);

/// Quelle und bei fortlaufenden Zählern ihr letzter Stand.
struct Gelesen {
    quelle: Weak<Quelle>,
    letzter: u32,
}

#[derive(Default)]
pub(crate) struct Zaehlerleser {
    quellen: Vec<Gelesen>,
    leser: Option<(Rueckleser, usize)>,
    /// Je Bestellung, welche Quelle in welchem Wort steht.
    unterwegs: VecDeque<Arc<[Weak<Quelle>]>>,
    /// Belegung der nächsten Bestellung. Leer, wenn sie neu zu bilden ist.
    plan: Option<Arc<[Weak<Quelle>]>>,
    ausgefallen: Option<Stelle>,
}

impl Zaehlerleser {
    fn plan(&mut self) -> Arc<[Weak<Quelle>]> {
        self.quellen.retain(|q| q.quelle.strong_count() > 0);
        let quellen = &self.quellen;
        self.plan
            .take_if(|p| p.len() != quellen.len() || p.iter().any(|q| q.strong_count() == 0));
        self.plan
            .get_or_insert_with(|| quellen.iter().map(|q| q.quelle.clone()).collect())
            .clone()
    }

    fn bestellen(&mut self, g: &Geraet, befehle: &mut wgpu::CommandEncoder) {
        let plan = self.plan();
        if plan.is_empty() {
            return;
        }
        if self.leser.as_ref().is_none_or(|(_, n)| *n < plan.len()) {
            let platz = plan.len().next_power_of_two().max(32);
            self.unterwegs.clear();
            self.leser = Some((Rueckleser::neu(g, "Zähler lesbar", platz as u64 * 4), platz));
        }
        let Some((leser, _)) = &mut self.leser else {
            return;
        };
        let bestellt = leser.bestellen_mit(befehle, |b, ziel| {
            for (q, nach) in plan.iter().zip((0..).step_by(4)) {
                if let Some(q) = q.upgrade() {
                    b.copy_buffer_to_buffer(&q.puffer, q.ab, ziel, nach, 4);
                }
            }
        });
        if bestellt {
            self.unterwegs.push_back(plan);
        } else {
            self.ausgefallen
                .get_or_insert_with(|| {
                    g.waechter.stelle(
                        Angabe {
                            name: "grafik/zählerkopien",
                            einheit: "Bilder",
                            folge: Folge::Vertagt,
                            fest_weil: Some("mehr als drei Bilder sind selten unterwegs"),
                        },
                        0,
                        0,
                    )
                })
                .entgangen(1);
        }
    }

    fn abholen(&mut self) {
        let Some((leser, _)) = &mut self.leser else {
            return;
        };
        leser.abholen(|werte: &[u32], seit| {
            // Eine gescheiterte Kopie kommt nie an, ihre Belegung fällt mit weg.
            let mut plan = None;
            for _ in 0..seit {
                plan = self.unterwegs.pop_front();
            }
            for (q, wert) in plan.iter().flat_map(|p| p.iter()).zip(werte) {
                let Some(gelesen) = self.quellen.iter_mut().find(|g| g.quelle.ptr_eq(q)) else {
                    continue;
                };
                let Some(q) = q.upgrade() else { continue };
                let n = u64::from(*wert);
                match q.art {
                    Zaehlart::Belegt => q.stelle.belegt(n),
                    Zaehlart::Bedarf => q.stelle.bedarf(n),
                    Zaehlart::JeBild => q.stelle.entgangen(n),
                    Zaehlart::Fortlaufend => {
                        q.stelle.entgangen(zuwachs(gelesen.letzter, *wert));
                        gelesen.letzter = *wert;
                    }
                }
            }
        });
    }
}

/// Zuwachs eines Zählers, der überlaufen oder neu beginnen darf.
fn zuwachs(alt: u32, neu: u32) -> u64 {
    let mehr = neu.wrapping_sub(alt);
    u64::from(if mehr > u32::MAX / 2 { neu } else { mehr })
}

impl Geraet {
    fn zaehlerleser(&self) -> MutexGuard<'_, Zaehlerleser> {
        self.zaehlerleser
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Meldet das Wort bei Byte `ab` von `puffer` an. Der Puffer braucht
    /// `COPY_SRC`, wie jeder aus [`Self::speicher`].
    pub fn zaehlen(
        &self,
        puffer: &wgpu::Buffer,
        ab: u64,
        art: Zaehlart,
        stelle: &Stelle,
    ) -> Zaehlung {
        let quelle = Arc::new(Quelle {
            puffer: puffer.clone(),
            ab,
            art,
            stelle: stelle.clone(),
        });
        self.zaehlerleser().quellen.push(Gelesen {
            quelle: Arc::downgrade(&quelle),
            letzter: 0,
        });
        Zaehlung(quelle)
    }

    /// Legt eine Stelle an und liest für sie das Wort bei Byte `ab`. `bytes` ist
    /// der Speicher ihrer Plätze.
    pub fn zaehlstelle(
        &self,
        angabe: Angabe,
        [platz, bytes]: [u64; 2],
        puffer: &wgpu::Buffer,
        ab: u64,
        art: Zaehlart,
    ) -> Zaehlung {
        let stelle = self.waechter.stelle(angabe, platz, bytes);
        self.zaehlen(puffer, ab, art, &stelle)
    }

    /// Bestellt alle Zähler, einmal am Ende jedes Bilds.
    pub fn zaehler_bestellen(&self, befehle: &mut wgpu::CommandEncoder) {
        self.zaehlerleser().bestellen(self, befehle);
    }

    /// Gibt angekommene Zähler an den Wächter, einmal je Bild.
    #[expect(
        clippy::disallowed_methods,
        reason = "Altbestand, Schritt 3d: nur der Warteposten der Karte fragt nach"
    )]
    pub fn zaehler_abholen(&self) {
        let _ = self.nachsehen();
        self.zaehlerleser().abholen();
    }

    /// Liest alle Zähler jetzt und wartet darauf, nur für Prüfungen. Danach zählt
    /// [`kern::waechter::Waechter::mangel`] alles bis hierher. Zähler, die jedes
    /// Bild neu beginnen, zeigen dabei nur das letzte.
    ///
    /// # Errors
    /// Wenn die Karte nicht antwortet.
    #[expect(
        clippy::disallowed_methods,
        reason = "Prüfwerkzeug: wartet auf die Zähler"
    )]
    pub fn zaehler_nachlesen(&self) -> Result<(), String> {
        self.abwarten()?;
        self.zaehlerleser().abholen();
        let mut b = self.device.create_command_encoder(&Default::default());
        self.zaehler_bestellen(&mut b);
        self.sofort_einreichen([b.finish()]);
        self.abwarten()?;
        self.zaehlerleser().abholen();
        Ok(())
    }
}
