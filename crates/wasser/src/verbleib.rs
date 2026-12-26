//! Was aus den Feldern und Puffern des Wassers beim Beenden wird.

use crate::{Wasser, seewind::Seewind, windfolge::Seestand};
use glam::IVec2;
use grafik::{
    Geraet,
    verbleib::{Angabe, Verbleib::*},
    wgpu,
};
use kern::zeit::Schritt;
use spielstand::{Bewahrt, Block, Blockart, Geladen, Quelle};
use szene::Szene;

pub const VERBLEIB: &[Angabe] = &[
    (
        &[
            "Einschläge",
            "Einschläge des Schritts",
            "Einschläge fern",
            "Eingetauchte Körper",
            "Gischt",
            "Gischt Zähler",
            "Kielwasser",
            "Kielwasser Luft",
            "Leer",
            "Löser Meldung",
            "Mittlere Strömung",
            "Schaumstand",
            "Schaumverschiebung",
            "Stösse",
            "Verdrängen Auftrag",
            "Verdrängen offen",
            "Verdrängtes Wasser",
            "Verdrängtes Wasser unterwegs",
            "Wasserfläche A",
            "Wasserfläche B",
            "Wassergefälle",
            "Wasserquellen",
            "Wasserstand A",
            "Wasserstand B",
            "Wellenfronten",
            "Wellenfronten geglättet",
            "Windwellen Zwischenstand",
            "Bachschaum Stand",
            "Bachton",
            "Ohne Zufluss",
            "Ohne Kacheln",
            "Ohne Bachtiefe",
            "Bachstand unterwegs",
            "Bachschaum unterwegs",
            "Bachsohle unterwegs",
            "Bachnaht",
            "Bachsteinhöhe unterwegs",
            "Süsswasser ringsum",
            "Bach mit Mündung",
            "Meergrund",
            "Meersand",
            "Meersohle",
            "Meerfeuchte",
            "Meerscheibe",
        ],
        Vergeht("Entscheid 8, bewegtes Wasser entsteht neu"),
    ),
    (&["Bachtiefe"], Bleibt(BACHTIEFE)),
    (
        &[
            "Abschnitte",
            "Bachzufluss",
            "Lange Wellen",
            "Seegang",
            "Spektrum A",
            "Spektrum B",
            "Wassernetz Ringe",
        ],
        Folgt("Saat und Seestand"),
    ),
    (
        &["Boden gestiegen", "Feuchte fern", "Sand fern"],
        Folgt("Felder des Sands"),
    ),
    (
        &[
            "Sohle fern",
            "Strand fern",
            "Bachgrund",
            "Bachüberhang",
            "Bachsand",
            "Bachfeuchte",
        ],
        Folgt("Form der Landschaft"),
    ),
    (
        &["Rümpfe", "Rümpfe Tafel", "Rümpfe Spiegel", "Schiffsbahnen"],
        Folgt("Zusätze"),
    ),
];

/// Die Wellen selbst entstehen neu, aber wie hoch die See geht, hängt am Wind der
/// letzten Minuten. Dazu der Takt des Lösers, aus dem die Phase der Wellen kommt: Wer
/// einer laufenden Runde beitritt, braucht denselben, sonst liegen die Berge bei jedem
/// woanders. Draussen zählt ein zweiter Löser jeden anderen Schritt, darum zwei Takte.
const SEE: Blockart = Blockart {
    kennung: 1070,
    fassung: 2,
    liest_ab: 2,
    name: "Der Seegang",
};

/// Gestautes Wasser braucht Minuten, bis es wieder steht. Darum bleibt die Tiefe des Bachs,
/// Tempo und Schaum entstehen in Sekunden neu.
const BACHTIEFE: u16 = 65;
const BACH: Blockart = Blockart {
    kennung: 1071,
    // Fassung 1 kannte nur ein festes Stück am Einlauf der Ankerbucht.
    fassung: 2,
    liest_ab: 1,
    name: "Der Bach",
};

impl Bewahrt<Szene> for Wasser {
    fn quellen(&self) -> Vec<Quelle<'_>> {
        let bach = self.bach.iter();
        bach.map(|b| Quelle::textur("Bachtiefe", BACHTIEFE, &b.tiefe))
            .collect()
    }

    fn abgleichen(
        &mut self,
        _: &Geraet,
        _: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        _: Schritt,
    ) -> bool {
        // Wo noch niemand war, steht kein Wasser, das man sichern könnte.
        if let Some(b) = self.bach.as_ref().filter(|b| b.eingelaufen()) {
            b.tiefe_ablegen(befehle);
        }
        true
    }

    fn bloecke(&self) -> Vec<Block> {
        let Seestand {
            see,
            alt,
            neu,
            kommt,
        } = self.seestand();
        let bach = self.bach.iter();
        let mut alle: Vec<_> = (bach.map(|b| {
            BACH.packen(|p| {
                for w in b.ecke().to_array() {
                    p.u32(w.cast_unsigned());
                }
                p.u8(b.eingelaufen().into());
            })
        }))
        .collect();
        alle.push(SEE.packen(|p| {
            for Seewind { mittel } in [see, alt, neu, kommt] {
                for w in mittel {
                    p.f64(w);
                }
            }
            p.u32(self.loeser.takt());
            p.u32(self.fern.loeser.takt());
        }));
        alle
    }

    fn blockarten(&self) -> Vec<Blockart> {
        // Wo kein Bach fliesst, fehlt er auch keinem Spielstand.
        std::iter::once(SEE)
            .chain(self.bach.iter().map(|_| BACH))
            .collect()
    }

    fn geladen(
        &mut self,
        g: &Geraet,
        _: &Szene,
        _: usize,
        geladen: &mut Geladen,
    ) -> Result<(), String> {
        let stand = SEE.lesen(geladen, |e| {
            let mut wind = || {
                Ok(Seewind {
                    mittel: [e.f64()?, e.f64()?],
                })
            };
            let stand = Seestand {
                see: wind()?,
                alt: wind()?,
                neu: wind()?,
                kommt: wind()?,
            };
            Ok((stand, [e.u32()?, e.u32()?]))
        });
        // Lief er beim Sichern noch ein, beginnt er damit von vorn.
        if let Some(b) = &mut self.bach
            && let Some(ecke) = BACH
                .lesen_ab(geladen, |e, fassung| {
                    if fassung < 2 {
                        e.u8()?;
                        return Ok(Some(IVec2::new(-33, 12)));
                    }
                    let ecke = IVec2::new(e.u32()?.cast_signed(), e.u32()?.cast_signed());
                    // Die ersten Stände enden hier und kannten nur den eingelaufenen Bach.
                    let fliesst = e.rest().is_empty() || e.u8()? != 0;
                    Ok(fliesst.then_some(ecke))
                })
                .flatten()
        {
            b.ecke_setzen(ecke);
            b.tiefe_setzen();
        }
        if let Some((stand, [nah, fern])) = stand {
            self.loeser.takt_stellen(nah);
            self.fern.loeser.takt_stellen(fern);
            self.seestand_setzen(geladen.schritt, stand);
            // Rechnet einige Zehntelsekunden, im ersten Schritt stünde das Bild so lange.
            self.spektren_nachladen(g);
        }
        Ok(())
    }
}
