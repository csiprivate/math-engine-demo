//! Was aus den Feldern und Puffern des Sands beim Beenden wird. Einzelheiten stehen in
//! `docs/recherche/spielstand.md`.

use crate::{
    Sand,
    grob::EIGEN_N,
    nah::{Geladene, SPATEN_WORTE},
    spurlager::{self, FAECHER, PUNKTE},
};
use grafik::verbleib::{Angabe, Verbleib::*};
use grafik::{Geraet, wgpu};
use kern::zeit::Schritt;
use spielstand::{Bewahrt, Block, Blockart, Geladen, Maske, Quelle, Stueck};
use szene::{
    Szene,
    felder::{BODEN_N, WASSER_N},
};

const KORN: u16 = 10;
const NASS: u16 = 11;
const ZONE: u16 = 12;
const ERDE: u16 = 13;
const SPUREN: u16 = 14;
const SPATEN: u16 = 15;
const EIGEN: u16 = 16;
const SCHWEB: u16 = 17;
/// Korn, Auflage, Nässe, Uhren und Marken des Nahfelds
const NAHFELD: [u16; 5] = [18, 19, 20, 21, 22];

const SAND: Blockart = Blockart {
    kennung: 1020,
    // Seit 2 teilen sich die Seiten ihre Kacheln, seit 3 gibt es auch welche ausserhalb des
    // Bereichs um den Nullpunkt. Ältere Programme fänden sie nicht oder legten sie an eine
    // falsche Stelle und sollen den Stand darum nicht fortsetzen.
    fassung: 3,
    liest_ab: 1,
    name: "Die Spuren im Sand",
};
/// Je Stück eine Seite mit Spuren.
const SEITEN: u16 = 1022;
/// Dieselben, unverdichtet, aus Ständen bis zum Morgen des 24. Dezember 2026.
const ALTE_SEITEN: u16 = 1021;
/// Je Stück eine Bodenkachel ausserhalb des Bereichs.
const BODENKACHELN: u16 = 1023;

pub const VERBLEIB: &[Angabe] = &[
    (&["Korn grob"], Bleibt(KORN)),
    (&["Nässe grob"], Bleibt(NASS)),
    (&["Strandzone"], Bleibt(ZONE)),
    (&["Umgegrabene Erde"], Bleibt(ERDE)),
    (&["Spurfächer"], Bleibt(SPUREN)),
    (&["Eigene Kacheln"], Bleibt(EIGEN)),
    (&["Schwebstoff"], Bleibt(SCHWEB)),
    (
        &["Schwebstoff unterwegs", "Schwebstoff hinaus"],
        Vergeht("Bruchteil eines Schritts und ein Zähler für Prüfungen"),
    ),
    (
        &["Spuren", "Spuren grob", "Spurtafel"],
        Folgt("grobes Feld und Spurseiten"),
    ),
    (&["Korn nah"], Bleibt(NAHFELD[0])),
    (&["Stand nah"], Bleibt(NAHFELD[2])),
    (&["Kacheln nah"], Bleibt(NAHFELD[4])),
    // Beide Puffer tragen je einen zweiten Abschnitt, der eigens gesichert wird.
    (&["Korn nah"], Bleibt(NAHFELD[1])),
    (&["Kacheln nah"], Bleibt(NAHFELD[3])),
    (&["Spaten"], Bleibt(SPATEN)),
    (
        &["Konten", "Einträge je Körper", "Fächer je Körper"],
        Folgt("Nahfeld und Spaten"),
    ),
    (&["Sandfläche"], Folgt("grobes Feld")),
    (&["Nahfeld Zusatz", "Bodenhöhe"], Folgt("Nahfeld")),
    (
        &[
            "Ausgangsform",
            "Bodenart",
            "Sandart",
            "Felsgrund",
            "Grund",
            "Sandrelief roh",
            "Fahnen Reihe",
            "Fahnen Seiten",
            "Fahnen Steine",
        ],
        Folgt("Form der Landschaft"),
    ),
    (&["Lage von Brett und Stock"], Folgt("geführte Körper")),
    (&["Sohle"], Folgt("Schuh, den das Spiel nennt")),
    (
        &["Kacheln grob", "Kachelliste grob", "Kachelliste nah"],
        Folgt("nach dem Laden sind alle Kacheln wach"),
    ),
    (
        &["Fliegende Körner"],
        Vergeht("Körner in der Luft, nur im Bild"),
    ),
    (
        &[
            "Argumente grob",
            "Argumente leer",
            "Argumente nah",
            "Decken",
            "Kornfluss grob",
            "Leer",
            "Leere Liste",
            "Netzhöhe",
            "Netzhöhe Liste",
            "Netzhöhe Proben",
            "Netzhöhe Stand",
            "Netzstücke",
            "Spuraufträge",
            "Spurfächer Liste",
            "Spurregen Reste",
            "Spurregen zwischen",
            "Wandprüfung",
            "Werkzeug und Körper",
        ],
        Vergeht("Zwischenstand eines Schritts oder Bilds"),
    ),
];

/// Das grobe Feld trägt alle Mengen. Das Nahfeld gibt seine vor dem Schnitt dorthin ab und
/// seine Form in die Fächer, nach dem Laden entsteht es wie nach einem Umzug. Was der Spieler
/// darin verändert hat, kommt genau zurück, sonst liefe an Steinen mit jedem Laden Sand herab.
impl Bewahrt<Szene> for Sand {
    fn quellen(&self) -> Vec<Quelle<'_>> {
        let grob = |name, kennung, p| Quelle::raster(name, kennung, p, 0, [BODEN_N; 2]);
        let faecher = &self.nah.bild.spuren.faecher.punkte;
        #[expect(clippy::cast_possible_truncation)]
        let hoehe = PUNKTE * FAECHER as u32;
        // Was Wellen und Wetter allein verändern, entsteht nach dem Laden von selbst neu.
        let eigen = Maske {
            puffer: &self.grob.eigen,
            ab: 0,
            kante: BODEN_N / EIGEN_N,
        };
        let mut alle = vec![
            Quelle::raster(
                "Bearbeitete Stellen",
                EIGEN,
                &self.grob.eigen,
                0,
                [EIGEN_N; 2],
            ),
            grob("Gruben und Haufen", KORN, &self.grob.korn).mit_geltung(eigen),
            grob("Nasser Sand", NASS, &self.grob.nass).mit_geltung(eigen),
            Quelle::textur("Rippeln", ZONE, &self.grob.zone).mit_geltung(eigen),
            grob("Umgegrabene Erde", ERDE, &self.grob.misch),
            Quelle::raster(
                "Boden im Wasser",
                SCHWEB,
                &self.grob.abtrag.schweb,
                0,
                [WASSER_N; 2],
            ),
            Quelle::raster("Spuren", SPUREN, faecher, 0, [PUNKTE, hoehe]),
            Quelle::reihe(
                "Sand auf dem Spaten",
                SPATEN,
                &self.nah.spaten,
                1,
                SPATEN_WORTE,
                0,
                SPATEN_WORTE,
            ),
        ];
        alle.extend(self.nah.quellen(NAHFELD));
        alle
    }

    fn bloecke(&self) -> Vec<Block> {
        vec![SAND.packen(|p| {
            p.u8(self.nah.ecke_mm().is_some().into());
            for x in self.nah.ecke_mm().into_iter().flatten() {
                p.ganz(x.into());
            }
            self.nah.bild.spuren.packen(p);
        })]
    }

    fn stuecke(&mut self) -> Vec<Stueck> {
        let alte = std::mem::take(&mut self.alte_seiten).into_iter();
        let mut alle = self.nah.bild.spuren.stuecke(SEITEN);
        alle.extend(alte.map(|nr| Stueck::weg(ALTE_SEITEN, nr)));
        alle.extend(self.lager.stuecke(BODENKACHELN));
        alle
    }

    /// Die Maske zuerst, sonst stimmten die Summen der Felder nicht, für die sie gilt.
    fn stufen(&self) -> Vec<Vec<u16>> {
        let mut zweite = vec![KORN, NASS, ZONE, ERDE, SPUREN, SPATEN, SCHWEB];
        zweite.extend(NAHFELD);
        vec![vec![EIGEN], zweite]
    }

    fn blockarten(&self) -> Vec<Blockart> {
        vec![SAND]
    }

    #[expect(clippy::cast_possible_truncation)]
    fn abgleichen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
    ) -> bool {
        self.lager.ruht() && self.nah.abgleichen(g, &szene.bereich, befehle, nr.0 as u32)
    }

    #[expect(clippy::cast_possible_truncation)]
    fn geladen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        stufe: usize,
        geladen: &mut Geladen,
    ) -> Result<(), String> {
        if stufe == 0 {
            self.nah.laden_beginnen(g);
            // Ältere Stände wissen nicht, was der Spieler bearbeitet hat. Dann gilt alles.
            if geladen.hat_feld(KORN) && !geladen.hat_feld(EIGEN) {
                let alle = vec![1_u32; (EIGEN_N * EIGEN_N) as usize];
                g.schreiben(&self.grob.eigen, &alle);
                for kennung in [KORN, NASS, ZONE] {
                    geladen.summe_vergessen(kennung);
                }
            }
            return Ok(());
        }
        let unlesbar = self.lager.laden(&geladen.stuecke(BODENKACHELN));
        if unlesbar > 0 {
            let hinweis = format!("{unlesbar} Kacheln Boden sind unlesbar und beginnen neu");
            geladen.hinweise.push(hinweis);
        }
        let stuecke = geladen.stuecke(SEITEN);
        let alte_seiten = geladen.stuecke(ALTE_SEITEN);
        self.alte_seiten = alte_seiten.iter().map(|s| s.0).collect();
        let spuren = SAND.lesen_ab(geladen, |e, _| {
            let ecke = if e.u8()? == 0 {
                None
            } else {
                Some([e.ganz()? as i32, e.ganz()? as i32])
            };
            let spuren = spurlager::Geladen::lesen(e)?;
            Ok((ecke, spuren))
        });
        if spuren.is_none() {
            let nummern = stuecke.iter().map(|s| s.0);
            self.nah.bild.spuren.vergessen(nummern);
        }
        let spuren = spuren.map(|(ecke, spuren)| Geladene {
            ecke,
            spuren,
            seiten: stuecke,
            alte_seiten,
        });
        // Ältere Stände kennen nur die Spuren.
        let genau = geladen.hat_feld(NAHFELD[4]);
        let nr = geladen.schritt.0 as u32;
        self.nah
            .herstellen(g, szene, &self.grob, nr, spuren, genau)?;
        self.gegraben = true;
        if let Some(b) = &mut self.bodenhoehe {
            b.neu_beginnen();
        }
        Ok(())
    }
}
