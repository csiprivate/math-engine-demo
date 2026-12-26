//! Licht: Himmel, Sonne, Schatten, indirektes Licht und Bildabschluss.
//!
//! Ablauf eines Bildes:
//!
//! 1. [`Licht::vorbereiten`]: Himmelstabellen nach Hillaire 2020, Wolken,
//!    Kugelfunktionen, eine Seite des Umgebungswürfels, Lage der Schattenstufen.
//! 2. [`Licht::schatten`]: drei feine Stufen in jedem Bild, vier grobe reihum.
//! 3. [`Licht::beleuchten`]: Sondenfeld, Sonnenmaske mit Halbschatten, nahes
//!    Rücklicht mit Bitmaske, Zusammensetzen, Wasserfilm mit Spiegelung, Dunst
//!    und Himmel.
//! 4. [`Licht::dunst_vor_wasser`]: gleich nach dem Wasser, das selbst keinen Dunst
//!    rechnet, und vor allem, was in der Luft davor liegt, etwa Regen.
//! 5. [`Licht::abschliessen`]: zeitliche Glättung, Belichtung, Schein, Tonwerte
//!    und Dither.
//!
//! Vom Bildpuffer wird erwartet: `farbe` enthält die Verdunkelung durch Nässe
//! bereits, `stoff.g` ist die Nässe. Ab 0,55 liegt ein Wasserfilm auf der
//! Fläche, ab 0,95 ist er geschlossen.
//!
//! Feste Grenzen: Das Sondenfeld reicht über das Gebiet, ausserhalb gilt
//! der offene Himmel mit mittlerem Boden. Nahes Rücklicht reicht 1,6 m,
//! Kontaktschatten 0,3 m, Spiegelbilder 14 m im Bild und danach das Relief mit
//! 64 mm. Was nie im Bild war, geht mit mittleren Farben in die Sonden ein.
//! Klippen ausserhalb des Gebiets verdecken dort nur den Himmel.

#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "Prüfung"))]

mod abschluss;
pub mod berg;
mod feuerkarte;
mod flaechen;
pub mod haufenfeld;
mod haufenform;
mod haufenkachel;
mod himmel;
pub mod kronen;
pub mod luft;
pub mod passat;
mod schatten;
mod sonden;
mod verbleib;
mod werk;

pub use luft::{Nachthimmel, Wetter};
pub use verbleib::VERBLEIB;

use abschluss::Abschluss;
use berg::{Berg, Hoehenraster};
use flaechen::Flaechen;
use glam::{Vec3Swizzles, Vec4, Vec4Swizzles};
use grafik::{Geraet, wgpu};
use himmel::{Himmel, Rundbild};
use kronen::{Kronen, Kronenfeld};
use luft::Eigen;
use passat::{Haufen, Passat};
use schatten::Schatten;
use sonden::Sonden;
use szene::{Bewegtes, BildDaten, Bildziele, LichtDaten, Oberflaeche, Szene};
use werk::Werk;

/// Wie das Gesehene auf die Anzeige kommt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Abbildung {
    /// Der Blick gewöhnt sich örtlich an hell und dunkel, alles bleibt erkennbar.
    #[default]
    Auge,
    /// Kennlinie, Streulicht und tiefe Schwärzen der Kamera, aber überall scharf, ohne
    /// Korn und Randabdunkelung. Helles und Dunkles wird leicht angeglichen.
    Klar,
    /// Eine Belichtung für das ganze Bild, mit Tonwertkurve, Schärfeebene,
    /// Streulicht, Randabdunkelung und Korn einer Kamera.
    Kamera,
}

/// Nachschärfen der geglätteten Kanten und Anteil des gestreuten Lichts.
const SCHAERFE: f32 = 0.22;
const SCHEIN: f32 = 0.025;
/// Streulicht im Objektiv einer Kamera.
const SCHEIN_KAMERA: f32 = 0.05;

/// Schalter für Prüfprogramme, siehe [`Licht::pruefen_setzen`]. Im Spiel ist keiner gesetzt.
#[derive(Clone, Copy, Debug, Default)]
#[expect(clippy::struct_excessive_bools)]
pub struct Pruefschalter {
    /// Kein kurzer Schattenstrahl im Tiefenbild.
    pub ohne_kontakt: bool,
    pub ohne_schattenkarten: bool,
    /// Die Glättung behält ihren Verlauf auch, wenn sich die Sonnenmaske ändert.
    pub ohne_schattenwechsel: bool,
    /// Stand vor Dezember 2026: Zeigt die gemalte Normale weg, gilt das als Schatten.
    pub maske_nach_gemalter_normale: bool,
}

pub struct Licht {
    werk: Werk,
    himmel: Himmel,
    schatten: Schatten,
    feuerkarte: feuerkarte::Feuerkarte,
    /// Dazu, ob der Baustein es getrennt zeichnet.
    bewegt: Vec<(Bewegtes, bool)>,
    sonden: Sonden,
    flaechen: Flaechen,
    wetter: Wetter,
    /// Belichtungswert EV100, ohne Angabe folgt sie dem Bild.
    feste_belichtung: Option<f32>,
    gebacken: bool,
    stoffe_alt: bool,
    eigen: Eigen,
    /// Sonnenrichtung im letzten Bild.
    sonne: glam::Vec3,
    seite: usize,
    abbildung: Abbildung,
    /// Die Abbildung ist neu, die Belichtung springt einmal auf ihr Ziel.
    gewechselt: bool,
    /// Bilder seit dem letzten Schnitt.
    seit_schnitt: u32,
    abschluss: Abschluss,
    /// Fernes Licht über einer Landschaft, ohne Angabe gibt es keine.
    berg: Option<Berg>,
    berg_neu: bool,
    /// Im vorigen Bild brannte etwas, sein Feuerschein gilt noch.
    brannte: bool,
    /// Haufenwolken als Körper, ohne Angabe gibt es keine.
    haufen: Option<Haufen>,
    nachthimmel: Option<Nachthimmel>,
    /// Bleibt stehen, wenn die Wolken weg sind, sonst stockte das Bild, sobald sie
    /// wiederkommen.
    passat: Option<Passat>,
    kronen: Kronen,
    /// Sekunden, in denen Sonden und Belichtung noch schneller folgen, weil jemand
    /// Sonne oder Wolken verstellt.
    eilt: f32,
    /// Bilder, in denen die Wolken einer springenden Sonne noch in halben Runden folgen.
    springt: u8,
    /// Das ferne Rundbild zeigt noch den Himmel mit Haufenwolken oder den ohne.
    rundbild_fremd: bool,
}

/// So viel darf sich die Bedeckung je Bild ändern, bevor das langsame Licht eilt.
const RUCK: f32 = 0.004;
/// Ebenso die Sonne in rad/s. Ein Tag von 24 Stunden bleibt weit darunter.
const SONNENTEMPO: f32 = 0.02;
const EILE: f32 = 1.5;
/// Dreht sich die Sonne von einem Bild zum nächsten weiter als so viele rad, entsteht
/// das ganze Licht neu, sonst reihum.
const SPRUNG: f32 = 0.03;
/// Springt sie Bild für Bild, etwa am Regler, entsteht das Licht der Wolken nur beim ersten
/// Mal ganz. Danach folgen Schatten und Rundbild in Hälften, je eine in jedem zweiten Bild.
const SPRINGT: u8 = 4;

impl Abbildung {
    /// Die nächste Fassung, nach der letzten wieder die erste.
    #[must_use]
    pub fn naechste(self) -> Self {
        match self {
            Self::Auge => Self::Klar,
            Self::Klar => Self::Kamera,
            Self::Kamera => Self::Auge,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Auge => "Auge",
            Self::Klar => "Klar",
            Self::Kamera => "Kamera",
        }
    }
}

/// Nächste Bildnummer seit dem Schnitt. Sie läuft um, solange `f32` sie noch genau
/// trägt, und überspringt dabei die ersten 1024: 0 heisst Schnitt, und auf kleine
/// Zahlen reagieren Glättung und Belichtung wie auf ein frisches Bild. Beide Grenzen
/// sind durch 8 teilbar, die Sonden bleiben also in ihrer Reihenfolge.
fn weiter(seit_schnitt: u32) -> u32 {
    const UMLAUF: u32 = 1 << 20;
    if seit_schnitt + 1 < UMLAUF {
        seit_schnitt + 1
    } else {
        1024
    }
}

impl Licht {
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene, groesse: [u32; 2]) -> Self {
        let werk = Werk::neu(g);
        let wetter = Wetter::default();
        Self {
            himmel: Himmel::neu(g, &werk, szene),
            schatten: Schatten::neu(szene),
            feuerkarte: feuerkarte::Feuerkarte::neu(g),
            bewegt: Vec::new(),
            sonden: Sonden::neu(g, &werk, szene),
            flaechen: Flaechen::neu(g, &werk, szene, groesse),
            eigen: Eigen::neu(&wetter),
            wetter,
            feste_belichtung: None,
            abbildung: Abbildung::default(),
            gewechselt: false,
            gebacken: false,
            stoffe_alt: true,
            sonne: glam::Vec3::ZERO,
            seite: 0,
            seit_schnitt: 0,
            abschluss: Abschluss::neu(g, &werk, szene, groesse),
            berg: None,
            haufen: None,
            nachthimmel: None,
            passat: None,
            kronen: Kronen::default(),
            eilt: 0.0,
            springt: 0,
            rundbild_fremd: false,
            berg_neu: false,
            brannte: false,
            werk,
        }
    }

    /// Gibt dem Licht eine Landschaft oder nimmt sie ihm. Die Himmelssicht entsteht
    /// dabei auf dem Prozessor, für 4 km in 4 m Zellen in einigen Zehntelsekunden.
    pub fn landschaft(&mut self, g: &Geraet, szene: &Szene, raster: Option<&Hoehenraster<'_>>) {
        let wolken = &self.himmel.wolken.ganz;
        self.berg = raster.map(|r| Berg::neu(g, &self.werk, szene, wolken, r));
        self.berg_neu = true;
    }

    /// Karten der Landschaft. Shader lesen sie über [`berg::wgsl`].
    #[must_use]
    pub fn berg(&self) -> Option<&Berg> {
        self.berg.as_ref()
    }

    /// Nach einer neuen Bildgrösse, Verläufe verfallen. Ist `fertig` grösser als
    /// `groesse`, rechnet die zeitliche Glättung hoch.
    pub fn groesse(&mut self, g: &Geraet, _szene: &Szene, groesse: [u32; 2], fertig: [u32; 2]) {
        self.flaechen.groesse(g, &self.werk, groesse);
        self.abschluss.groesse(g, fertig);
        self.brannte = false;
        self.seit_schnitt = 0;
    }

    /// Stellt Dunst, Wolken und Prüfhimmel um.
    pub fn wetter_setzen(&mut self, wetter: Wetter) {
        self.wetter = wetter;
        self.eigen = self.eigen.umgestellt(&wetter);
        self.stoffe_alt = true;
    }

    /// Hält die Belichtung auf einem Wert EV100 fest, etwa für Bildvergleiche.
    /// Voller Sonnenschein liegt bei 15. `None` misst wieder am Bild.
    pub fn belichtung_festhalten(&mut self, ev100: Option<f32>) {
        self.feste_belichtung = ev100;
    }

    /// Legt die Haufenwolken schon an, statt mit dem ersten Bild, das sie zeigt. Dessen
    /// Shader übersetzen so während des Aufbaus.
    pub fn haufen_vorsorgen(&mut self, g: &Geraet, szene: &Szene) {
        self.passat
            .get_or_insert_with(|| Passat::neu(g, &self.werk, szene, &self.himmel.haufen));
    }

    /// Mond und Sterne, gilt bis zum nächsten Aufruf. Ohne Angabe steht ein Vollmond der
    /// Sonne gegenüber.
    pub fn nachthimmel_setzen(&mut self, himmel: Nachthimmel) {
        self.nachthimmel = Some(himmel);
    }

    /// Lässt zum Prüfen einzelne Schritte weg, ab dem nächsten Bild.
    pub fn pruefen_setzen(&mut self, p: Pruefschalter) {
        let wert = |an| if an { 1.0 } else { 0.0 };
        self.eigen.pruefen = glam::Vec4::new(
            wert(p.ohne_kontakt),
            wert(p.ohne_schattenkarten),
            wert(p.ohne_schattenwechsel),
            wert(p.maske_nach_gemalter_normale),
        );
    }

    /// Wählt, ob das Bild wie mit dem Auge oder wie durch eine Kamera erscheint.
    pub fn abbildung_setzen(&mut self, abbildung: Abbildung) {
        self.gewechselt |= self.abbildung != abbildung;
        self.abbildung = abbildung;
    }

    /// Wie stark Schmerz den Blick des Spielers am Bildrand einengt, von 0 bis 1.
    pub fn schmerz_setzen(&mut self, schmerz: f32) {
        self.eigen.passat.z = schmerz.clamp(0.0, 1.0);
    }

    #[must_use]
    pub fn abbildung(&self) -> Abbildung {
        self.abbildung
    }

    /// Belichtung in Blendenstufen, ihr Ziel und die Schärfeebene in m, nur für
    /// Prüfungen. Hält die Karte an.
    ///
    /// # Errors
    /// Wenn sich der Speicher nicht lesen lässt.
    pub fn belichtung_lesen(&self, g: &Geraet) -> Result<[f32; 3], String> {
        let w: Vec<f32> = g.zuruecklesen(&self.abschluss.belichtung)?;
        Ok([
            (w[0] * self.eigen.sonne.w).log2(),
            w[1] + self.eigen.sonne.w.log2(),
            w[3],
        ])
    }

    /// Misst ab jetzt die eigenen Durchläufe einzeln, siehe [`Self::zeiten`].
    pub fn messen(&mut self, g: &Geraet) {
        self.werk.messen(g);
    }

    /// Fertige Messungen, je Bild die Durchläufe mit Millisekunden.
    pub fn zeiten(&mut self, g: &Geraet) -> Vec<Vec<(&'static str, f64)>> {
        self.werk.zeiten(g)
    }

    /// Was sich seit dem letzten Bild bewegt hat, gilt für das nächste
    /// [`Self::vorbereiten`]. Ohne diese Angabe hinken grobe Schattenstufen nach.
    /// `teilt` kommt aus [`Oberflaeche::teilt`].
    pub fn bewegtes(&mut self, liste: impl IntoIterator<Item = Bewegtes>, teilt: bool) {
        self.bewegt.extend(liste.into_iter().map(|b| (b, teilt)));
    }

    /// Mitte und Halbmesser wacher Steine und Hölzer. Liegt eines davon am Feuer, entstehen
    /// dessen Schatten im nächsten [`Self::vorbereiten`] neu, statt zu ruhen. Ohne Feuer
    /// kostet der Aufruf nichts.
    pub fn am_feuer_rollt(&mut self, kugeln: impl Iterator<Item = Vec4>) {
        self.feuerkarte.rollt(kugeln);
    }

    /// Einmal je Bild vor allem Zeichnen: füllt Schattenstufen in `daten`,
    /// Lichtdaten, Himmel und Umgebung.
    pub fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        daten: &mut BildDaten,
    ) {
        self.werk.messung_beginnen();
        let schnitt = daten.versatz_nr_schnitt.w > 0.5;
        // Ab hier heisst Sonne, was gerade führt. Bei Nacht ist das der Mond, und alles, was
        // `bild.sonne_dt` liest, wirft und zeigt sein Licht.
        let tagessonne = daten.sonne_dt.xyz();
        let aussen = Eigen::neu(&self.wetter).sonne.xyz();
        let nachts = luft::mond_fuehrt(tagessonne);
        let himmel = self
            .nachthimmel
            .unwrap_or_else(|| Nachthimmel::gegenueber(tagessonne));
        self.eigen.sterne = himmel.sterne.map(|a| a.extend(0.0));
        let am_tag = self.eigen.mit_sonne(aussen).sonne_am_boden(tagessonne);
        if nachts {
            daten.sonne_dt = himmel.mond.extend(daten.sonne_dt.w);
        }
        self.eigen = self.eigen.mit_sonne(
            aussen
                * if nachts {
                    luft::MOND * himmel.staerke()
                } else {
                    1.0
                },
        );
        self.eigen.neben = tagessonne.extend(if nachts { aussen.y } else { 0.0 });
        self.schatten
            .vorbereiten(daten, &szene.bucht, schnitt, &self.bewegt);
        self.feuerkarte
            .vorbereiten(g, daten, &szene.lichter, &self.bewegt);
        self.bewegt.clear();
        let sonne = daten.sonne_dt.xyz();
        let auge = daten.auge_zeit.xyz();
        let sicht = daten.proj_sicht_ruhig;
        let klar = self.eigen.sonne_am_boden(sonne);
        let [gerade, gestreut] = luft::durch_gischt(self.wetter.gischt, sonne.y);
        let am_boden = klar * gerade;
        self.eigen.gischt = (klar * gestreut * sonne.y.max(0.0)).extend(self.eigen.gischt.w);
        let belichtung = luft::grundbelichtung(
            am_tag,
            tagessonne,
            self.wetter.bedeckt.or(self.wetter.gleichhimmel),
        );
        self.eigen.ende = Vec4::new(
            self.eigen.sonne.w / belichtung,
            self.feste_belichtung
                .map_or(0.0, |ev| 1.0 / (1.2 * ev.exp2() * belichtung)),
            SCHAERFE,
            if self.abbildung == Abbildung::Auge {
                SCHEIN
            } else {
                SCHEIN_KAMERA
            },
        );
        self.eigen.kamera = match self.abbildung {
            Abbildung::Auge => Vec4::ZERO,
            Abbildung::Klar => Vec4::new(1.0, 0.0, 0.35, 2.8),
            Abbildung::Kamera => Vec4::new(1.0, 1.0, 0.15, 2.0),
        };
        if std::mem::take(&mut self.gewechselt) {
            self.eigen.kamera.x = if self.eigen.kamera.x > 0.5 { 2.0 } else { -2.0 };
        }
        self.eigen.sonne.w = belichtung;
        self.seit_schnitt = if schnitt {
            0
        } else {
            weiter(self.seit_schnitt)
        };
        #[expect(clippy::cast_precision_loss)]
        let bilder = self.seit_schnitt as f32;
        self.eigen.lauf.x = bilder;
        self.eigen.lauf.z = daten.versatz_nr_schnitt.z;
        self.eigen.lauf.w = daten.sonne_dt.w;
        let gedreht = self.sonne.distance(sonne);
        self.sonne = sonne;
        if schnitt {
            self.eilt = 0.0;
        } else if self.gebacken && gedreht > SONNENTEMPO * daten.sonne_dt.w {
            self.eilt = EILE;
        }
        self.eigen.passat.y = (self.eilt * 2.0).min(1.0);
        self.eigen.passat.w = f32::from(std::mem::take(&mut self.brannte) && !schnitt);
        self.eilt = (self.eilt - daten.sonne_dt.w).max(0.0);
        let zeit = daten.auge_zeit.w * 0.001;
        self.eigen.wolken.y = self.wetter.wind[0] * zeit;
        self.eigen.wolken.z = self.wetter.wind[1] * zeit;
        g.schreiben(&self.werk.eigen, &[self.eigen]);
        if let Some(f) = self.kronen.fuehren(auge.xz()) {
            let schreiben = |t: &wgpu::Texture, je: u32, bytes: &[u8]| {
                g.textur_schreiben(
                    t.as_image_copy(),
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(je * t.width()),
                        rows_per_image: Some(t.height()),
                    },
                    t.size(),
                );
            };
            schreiben(&szene.licht.kronen, 8, bytemuck::cast_slice(&f.offen));
            schreiben(&szene.licht.kronenboden, 4, bytemuck::cast_slice(&f.boden));
        }
        g.schreiben(
            &szene.licht.daten,
            &[LichtDaten {
                sonne: am_boden.extend(belichtung),
                himmel_sh: [Vec4::ZERO; 9],
                wolken: self.haufen.map_or(Vec4::ZERO, |h| {
                    let weg = h.weg.map(passat::auf_kachel);
                    Vec4::new(weg[0], weg[1], 1.0, 1.0 - h.bedeckung)
                }),
                kronen: self.kronen.lage,
            }],
        );
        let (gebacken, stoffe_alt) = (self.gebacken, self.stoffe_alt);
        // Eine Seite je Bild genügt, auch wenn jemand den Tag im Zeitraffer laufen lässt.
        // Alles auf einmal stockt, das lohnt nur bei einem Sprung.
        let gesprungen = gedreht > SPRUNG;
        let seiten = if schnitt || stoffe_alt || gesprungen {
            0..6
        } else {
            self.seite..self.seite + 1
        };
        self.seite = (self.seite + 1) % 6;
        let himmel = &self.himmel;
        let rundbild = if self.haufen.is_some() {
            Rundbild::Fremd
        // In der Dämmerung ändert schon ein Grad die Helligkeit um ein Mehrfaches.
        } else if !gebacken
            || std::mem::take(&mut self.rundbild_fremd)
            || (schnitt && (stoffe_alt || gedreht > 0.0))
        {
            Rundbild::Ganz
        // Beim Verstellen ändert sich die Luft mit jedem Bild. Alles neu wären jedes Mal 8 ms.
        } else if stoffe_alt {
            Rundbild::Eilig
        } else {
            Rundbild::Reihum
        };
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bildnummer = daten.versatz_nr_schnitt.z as u32;
        self.werk.abschnitt(befehle, "himmel", |w, b| {
            if !gebacken {
                himmel.backen(w, szene, b);
            }
            if stoffe_alt {
                himmel.stoffe_rechnen(w, szene, b);
            }
            himmel.rechnen(w, szene, b, seiten, rundbild, bildnummer);
        });
        if let Some(haufen) = &self.haufen {
            let passat = self
                .passat
                .get_or_insert_with(|| Passat::neu(g, &self.werk, szene, &self.himmel.haufen));
            // Erst im Bild nach dem Schnitt kennt das Himmelslicht die Wolken.
            let teile = if self.seit_schnitt < 2 || (gesprungen && self.springt == 0) {
                passat::TEILE
            } else if gesprungen || self.springt > 0 {
                passat::TEILE / 2
            } else if self.eilt > 0.0 {
                4
            } else {
                1
            };
            self.springt = if gesprungen {
                SPRINGT
            } else {
                self.springt.saturating_sub(1)
            };
            passat.auge = auge;
            passat.sicht = sicht;
            passat.vorbereiten(g, &mut self.werk, szene, befehle, haufen, teile);
        }
        if let Some(berg) = &mut self.berg {
            let ganz = std::mem::take(&mut self.berg_neu) || schnitt || gesprungen;
            self.werk.abschnitt(befehle, "bergschatten", |w, b| {
                berg.rechnen(g, w, szene, b, sonne, ganz);
            });
        }
        self.gebacken = true;
        self.stoffe_alt = false;
    }

    /// Zeichnet die Schattenkarten.
    pub fn schatten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        flaechen: &[&dyn Oberflaeche],
    ) {
        let schatten = &mut self.schatten;
        self.werk.abschnitt(befehle, "schattenstufen", |_, b| {
            schatten.zeichnen(g, szene, b, flaechen);
        });
        let feuerkarte = &mut self.feuerkarte;
        if feuerkarte.faellig() {
            self.werk.abschnitt(befehle, "feuerkarte", |_, b| {
                feuerkarte.zeichnen(g, szene, b, flaechen);
            });
        }
    }

    /// Holt die Horizonte zum Bereich der Szene nach. Nach einem weiten Umzug dauert das
    /// Zehntelsekunden, darum schon beim Laden rufen, sonst wartet das nächste Bild.
    pub fn nachziehen(&mut self, g: &Geraet, szene: &Szene) {
        self.sonden.nachziehen(g, szene);
    }

    /// Beleuchtet die Bildpuffer und zeichnet den Himmel nach `ziele.hell`.
    pub fn beleuchten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
    ) {
        self.sonden.nachziehen(g, szene);
        let (sonden, nr) = (&mut self.sonden, self.seit_schnitt);
        self.werk.abschnitt(befehle, "sonden", |w, b| {
            sonden.farben_merken(g, w, szene, b, ziele);
            sonden.laufen(g, w, szene, b, nr);
        });
        self.flaechen.beleuchten(
            g,
            &mut self.werk,
            szene,
            befehle,
            (&self.himmel, sonden, &self.feuerkarte),
            ziele,
        );
        self.brannte = !szene.lichter.is_empty();
        if let (Some(passat), true) = (&mut self.passat, self.haufen.is_some()) {
            let schein = self.flaechen.luftschein();
            passat.zeichnen(g, &mut self.werk, szene, befehle, schein, ziele);
        }
    }

    /// Schatten am Feuer: wie weich, 1 ist die wirkliche Breite der Flamme, und wie stark sie mit
    /// ihr tanzen, 0 bis 1.
    pub fn feuerschatten_setzen(&mut self, [weich, tanzt]: [f32; 2]) {
        (self.feuerkarte.weich, self.feuerkarte.tanzt) = (weich, tanzt);
    }

    #[must_use]
    pub fn feuerschatten(&self) -> [f32; 2] {
        [self.feuerkarte.weich, self.feuerkarte.tanzt]
    }

    /// Bäume und Büsche, die den Himmel verdecken. Das erste Fenster entsteht beim nächsten
    /// Bild und braucht einige Zehntelsekunden, spätere kommen aus dem Hintergrund.
    pub fn kronen_setzen(&mut self, feld: Option<Kronenfeld>) {
        self.kronen.setzen(feld);
    }

    /// Nimmt nach einem Brand Laub aus den Kronen, damit der Himmel den Boden erreicht.
    /// `weg` sagt je Ort in x und z, welcher Anteil des Laubs darüber fehlt, 0 bis 1, immer
    /// gegenüber dem ganzen Wald. Gefragt wird sofort, einmal je Feld von 2 m.
    ///
    /// Das neue Fenster rechnet im Hintergrund einige Zehntelsekunden auf allen Kernen.
    /// Darum nur bei merklicher Änderung rufen und höchstens alle paar Sekunden.
    pub fn kronen_lichten(&mut self, weg: impl Fn(glam::Vec2) -> f32) {
        self.kronen.lichten(weg);
    }

    /// Haufenwolken für dieses Bild. Ohne Angabe bleibt der Himmel, wie er ist.
    pub fn haufen_setzen(&mut self, haufen: Option<Haufen>) {
        // Ohne Bedeckung und Zellen gilt der bisherige Himmel.
        let haufen = haufen.filter(|h| h.bedeckung > 0.0);
        if haufen.is_some() != self.haufen.is_some() {
            // Das Rundbild wechselt seinen Inhalt.
            self.stoffe_alt = true;
            self.rundbild_fremd = true;
            if let Some(p) = &mut self.passat {
                p.vergessen();
            }
        }
        if let (Some(a), Some(b)) = (&haufen, &self.haufen)
            && (a.bedeckung - b.bedeckung).abs() > RUCK
        {
            self.eilt = EILE;
        }
        self.haufen = haufen;
        self.eigen.passat.x = if haufen.is_some() { 1.0 } else { 0.0 };
    }

    /// Legt den Dunst auf die Wasserfläche in `ziele.hell`.
    pub fn dunst_vor_wasser(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
    ) {
        self.abschluss.dunst_vor_wasser(
            g,
            &mut self.werk,
            szene,
            befehle,
            [&self.himmel.fern, self.flaechen.luftschein()],
            ziele,
        );
    }

    /// Glättung, Belichtung und Tonwerte von `ziele.hell` nach `ziele.fertig`.
    pub fn abschliessen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
    ) {
        self.abschluss.zeichnen(
            g,
            &mut self.werk,
            szene,
            befehle,
            (self.flaechen.verlauf(), &self.sonden),
            ziele,
        );
        self.werk.messung_abschliessen(befehle);
    }
}
