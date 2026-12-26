//! Wasser: Strömung, Brandung, Schaum und Aussehen des Meers.
//!
//! Ein Flachwasserlöser bestimmt Menge und Strömung ([`loeser`]). Sein Seerand
//! und die offene See teilen sich dieselbe Dünung ([`seegang`]), kurze Wellen
//! kommen aus einem Spektrum ([`wellen`]).

#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "Prüfung"))]

mod abschnitte;
mod auge;
pub mod bach;
pub mod bachton;
mod brecher;
pub mod duenung;
mod eintauchen;
mod fern;
mod gischt;
mod kaustik;
pub mod kielwasser;
mod landkarte;
pub mod lange;
pub mod loeser;
mod meerfeld;
mod naht;
mod netz;
mod rechner;
pub mod rumpf;
pub mod rumpfwellen;
mod schaum;
pub mod seegang;
pub mod seewind;
mod suessfeld;
mod uferlage;
mod verbleib;
pub mod wellen;
pub mod windfolge;
mod wuerfel;

use abschnitte::Abschnitte;
pub use abschnitte::{ABSCHNITTE, Abschnittswerte, Ruecklauf, UFERSTUECKE};
pub use auge::Auge;
use auge::Augenmass;
use brecher::{BRECHER_LESEN_WGSL, Fronten, Gischtquelle};
pub use eintauchen::{Anprall, Einschlag};
use eintauchen::{EINSCHLAEGE, EINSCHLAG_WGSL, Eintauchen};
use fern::{Fern, Flaeche};
use gischt::Gischt;
use grafik::{
    Art, Geraet,
    teile::{rechenteil, teil},
    wgpu,
};
use kaustik::Kaustik;
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};
use kielwasser::{Bahn, Kielwasser};
use landkarte::{Flut, Landkarte, Wassernaehe};
use lange::{Meer, Randwellen};
use loeser::{Einstellung, Loeser, Untergrund};
use meerfeld::{Lage, Umzugsart, Umzugspaar};
use netz::{Einsatz, Netz};
use rumpf::{Ruempfe, Rumpf};
use schaum::{Quellen, Schaum, muster_backen};
use seegang::{SEEGANG_WGSL, Seegang};
use szene::{
    Aufbau, BildDaten, Bildziele, FELDER_WGSL, GEMEINSAM_WGSL, LICHT_WGSL, Szene, WASSERLICHT_WGSL,
    felder::GEBIET,
};
pub use verbleib::VERBLEIB;
use wellen::{WELLEN_LESEN_WGSL, Wellen};
use windfolge::{Wechsel, Windfolge};

pub const SAAT: u32 = 7;
/// Rauheit des Strands in s/m^(1/3).
const MANNING: f32 = 0.018;
/// Ecken je Wasserhaut, entspricht `RUND` mal `LAENGS` mal 6 in `krone.wgsl`.
const KRONE_ECKEN: u32 = 96 * 12 * 6;
/// Ecken von `rumpf_ecken` in rumpfspiegel.wgsl
const RUMPF_ECKEN: u32 = 24 * 24 * 6;

/// Stand der Wellen auf der offenen See.
#[derive(Clone, Copy, Debug)]
pub struct OffeneSee {
    takt: u32,
    lange: u32,
}

impl OffeneSee {
    /// Takt und Platz der langen Wellen so viele Schritte später. Die Höhen der langen
    /// bleiben dabei stehen, gedacht ist das für ein Paket Schritte im Vorlauf.
    #[must_use]
    pub fn nach(self, schritte: u64) -> [u32; 2] {
        let weiter = schritte * u64::from(loeser::TEILSCHRITTE) + u64::from(self.takt);
        #[expect(clippy::cast_possible_truncation)]
        let takt = (weiter % u64::from(seegang::UMLAUF)) as u32;
        [takt, self.lange]
    }
}

pub struct Wasser {
    pub loeser: Loeser,
    seegang: Seegang,
    wellen: Wellen,
    windfolge: Windfolge,
    randwellen: Randwellen,
    /// Platz der langen Wellen im letzten Schritt, siehe [`Randwellen::folgen`].
    lange: u32,
    netz: Netz,
    schaum: Schaum,
    fronten: Fronten,
    /// Gischt innen und ausserhalb des Gebiets.
    werfen: [Gischtquelle; 2],
    /// x der Kamera im letzten Bild.
    auge_x: f32,
    gischt: Gischt,
    eintauchen: Eintauchen,
    kaustik: Kaustik,
    kielwasser: Kielwasser,
    flaeche: Flaeche,
    /// Das Wasser ausserhalb des Gebiets.
    fern: Fern,
    schaumnetz: wgpu::TextureView,
    wuerfel: wgpu::TextureView,
    kerne: Kerne,
    augenmass: Augenmass,
    abschnitte: Abschnitte,
    /// Nur wo das Gelände ein Höhenraster hat
    landkarte: Option<Landkarte>,
    naehe: Wassernaehe,
    trocken: Trocken,
    rast: Rast,
    ruempfe: Ruempfe,
    /// Gerechnetes Bachstück, nur auf der Insel
    pub bach: Option<bach::Bach>,
    suessfeld: suessfeld::Suessfeld,
    meer: meerfeld::Meerfeld,
    /// Schaum, Muster, Fronten und Fläche ziehen mit dem Meer um.
    umzug: [Umzugspaar; 4],
    /// Körper in diesem Stück
    im_bach: Option<Eintauchen>,
}

/// Im trockenen Gebiet rechnet nur noch jedes so vielte Paar von Schritten alles. Die
/// Felder tragen auch die Höhe des Bodens, und den gräbt jemand um.
const NACHSEHEN: u64 = 16;
/// So viele Schritte muss es trocken sein, bis der letzte Schaum sicher weg ist.
const ABGELAUFEN: u32 = 20 * SCHRITTE_PRO_SEKUNDE as u32;

/// Ob das Gebiet so hoch liegt, dass kein Wasser hineinkommt, etwa im Wald. Dann steht
/// überall Tiefe 0, und die Rechnung änderte nichts daran. Die See draussen hängt nur an
/// Takt und Seestand, beide zählen weiter.
#[derive(Default)]
struct Trocken {
    gilt: bool,
    /// Schritte, seit es gilt
    seit: u32,
    /// So viele Bilder muss die Fläche noch folgen. Sie steht doppelt da.
    flaeche: u8,
}

impl Trocken {
    fn zaehlen(&mut self) {
        self.seit = if self.gilt {
            self.seit.saturating_add(1)
        } else {
            0
        };
    }

    /// Ob dieser Schritt ausfallen darf
    fn ruht(&self, nr: Schritt) -> bool {
        self.seit > ABGELAUFEN && !(nr.0 / 2).is_multiple_of(NACHSEHEN)
    }
}

/// So weit reichen Gischt und Brecher über das gerechnete Meer hinaus, in m [E].
const UEBER_DEN_RAND: f32 = 10.0;
/// So viele Schritte braucht die ferne Brandung, bis sie die gerechnete im Klang ablöst.
const ABLOESEN: u16 = 240;

/// Das gerechnete Meer hält an, solange es niemand sieht und seine Wellen niemanden erreichen. Sein
/// Stand bleibt und läuft im selben Schritt weiter, in dem es wieder gebraucht wird.
struct Rast {
    /// Ob das Gerechnete im letzten Bild zu sehen war
    im_bild: bool,
    /// Schritte, bis sein Klang ganz an die ferne Brandung übergeben ist
    klang: u16,
}

impl Default for Rast {
    fn default() -> Self {
        Self {
            im_bild: true,
            klang: ABLOESEN,
        }
    }
}

impl Rast {
    /// `abseits`: Nichts Bewegtes berührt das Meer.
    fn schritt(&mut self, abseits: bool) {
        self.klang = if abseits && !self.im_bild {
            self.klang.saturating_sub(1)
        } else {
            (self.klang + 1).min(ABLOESEN)
        };
    }

    fn haelt_an(&self) -> bool {
        self.klang == 0
    }

    /// Anteil der gerechneten Wellen am Klang, 0 bis 1
    fn laut(&self) -> f32 {
        f32::from(self.klang) / f32::from(ABLOESEN)
    }
}

/// Näher am Wasser zeichnet es sich immer, in m. So weit fliegt auch die Gischt.
const UFERNAH: f32 = 40.0;

/// Alle Teile des Shaders, der die Wasserfläche zeichnet.
fn wasserbild_quellen() -> [String; 26] {
    [
        GEMEINSAM_WGSL.to_owned(),
        FELDER_WGSL.to_owned(),
        LICHT_WGSL.to_owned(),
        WASSERLICHT_WGSL.to_owned(),
        format!("const FEINE_STREUUNG = {:?};", wellen::FEINE_STREUUNG),
        SEEGANG_WGSL.to_owned(),
        include_str!("ort.wgsl").to_owned(),
        WELLEN_LESEN_WGSL.to_owned(),
        include_str!("wuerfel_feld.wgsl").to_owned(),
        BRECHER_LESEN_WGSL.to_owned(),
        include_str!("kielwasser_lesen.wgsl").to_owned(),
        include_str!("netz.wgsl").to_owned(),
        include_str!("schaumstoff.wgsl").to_owned(),
        include_str!("schaum_lesen.wgsl").to_owned(),
        include_str!("seeschaum.wgsl").to_owned(),
        include_str!("flammenspiegel.wgsl").to_owned(),
        include_str!("aussehen.wgsl").to_owned(),
        include_str!("film.wgsl").to_owned(),
        EINSCHLAG_WGSL.to_owned(),
        include_str!("krone.wgsl").to_owned(),
        include_str!("unterwasser.wgsl").to_owned(),
        include_str!("auge.wgsl").to_owned(),
        include_str!("rumpf.wgsl").to_owned(),
        include_str!("bordwand.wgsl").to_owned(),
        include_str!("rumpfspiegel.wgsl").to_owned(),
        schwimmkoerper::trocken::TROCKEN_WGSL.to_owned(),
    ]
}

/// Shader der Wasserfläche. Sie brauchen nur die Layouts der Szene und entstehen darum
/// vor ihr.
pub struct Kerne {
    modul: wgpu::ShaderModule,
    /// Netz mit Ruhelage und Tiefe, danach die Farbe je Bildpunkt.
    lage: grafik::Zeichenpipeline,
    bild: grafik::Zeichenpipeline,
    film: grafik::Zeichenpipeline,
    krone: grafik::Zeichenpipeline,
    unterwasser: grafik::Zeichenpipeline,
    wasserlinie: grafik::Zeichenpipeline,
    rumpf: grafik::Zeichenpipeline,
    eigen: wgpu::BindGroupLayout,
}

impl Kerne {
    #[must_use]
    pub fn neu(g: &Geraet, aufbau: &Aufbau) -> Self {
        let eigen = g.layout(
            "Wasserbild",
            &[
                Art::Uniform,
                Art::Lesen,
                Art::Textur,
                Art::Lesen,
                Art::Textur,
                Art::Textur,
                Art::TexturStapel,
                Art::TexturStapel,
                Art::Filter,
                Art::Textur,
                Art::Tiefe,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Uniform,
                Art::Textur,
                Art::Lesen,
                Art::Textur,
                Art::Textur,
                Art::Textur,
                Art::Uniform,
                Art::TexturRaum,
                Art::Textur,
                Art::Textur,
                // Platz 26 gehört dem Augenmass.
                Art::Uniform,
                Art::Textur,
                Art::Uniform,
                Art::Textur,
                Art::Textur,
                Art::Tiefe,
                Art::Textur,
                Art::Lesen,
                Art::Lesen,
                Art::Lesen,
            ],
        );
        let m = g.shader(
            "Wasserbild",
            &wasserbild_quellen().each_ref().map(String::as_str),
        );
        let layouts = [&aufbau.bild, &aufbau.felder, &aufbau.licht, &eigen];
        let lage = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["netz_ecken", "wasser_lage"],
            Einsatz::Lage,
        );
        let bild = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["film_ecken", "wasser_farbe"],
            Einsatz::Flaeche,
        );
        let film = Netz::pipeline(g, &m, &layouts, ["film_ecken", "film_farbe"], Einsatz::Film);
        let krone = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["krone_ecken", "krone_farbe"],
            Einsatz::Haut,
        );
        let unterwasser = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["film_ecken", "unterwasser_farbe"],
            Einsatz::Vollbild,
        );
        let wasserlinie = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["film_ecken", "wasserlinie_farbe"],
            Einsatz::Linse,
        );
        let rumpf = Netz::pipeline(
            g,
            &m,
            &layouts,
            ["rumpf_ecken", "rumpf_farbe"],
            Einsatz::Innen,
        );
        Self {
            modul: m,
            lage,
            bild,
            film,
            krone,
            unterwasser,
            wasserlinie,
            rumpf,
            eigen,
        }
    }
}

impl Wasser {
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        Self::mit_kernen(g, szene, Kerne::neu(g, &szene.aufbau()))
    }

    /// Wie [`Self::neu`] mit Shadern, die schon entstehen.
    #[must_use]
    pub fn mit_kernen(g: &Geraet, szene: &Szene, kerne: Kerne) -> Self {
        let f = &szene.felder;
        let meer = meerfeld::Meerfeld::neu(g, szene);
        let [grund, sand, sohle, feuchte] = meer.boden(szene);
        let seegang = Seegang::neu(g, &szene.bucht, SAAT);
        let loeser = Loeser::neu(
            g,
            &Untergrund {
                grund,
                sand,
                hindernis: sohle,
                feuchte,
            },
            &seegang,
            &f.meer,
            &Einstellung {
                gebiet: GEBIET,
                manning: MANNING,
                sickern: 1.5e-4,
                seegang: true,
                takte: 1,
                zufluss: None,
                ueberhang: None,
                kacheln: None,
            },
        );
        let insel = szene.bucht.gelaende().hoehenraster().is_some();
        let windfolge = Windfolge::neu(SAAT, Meer::vor(&szene.bucht));
        let randwellen = Randwellen::neu(g, &seegang.lange, windfolge.lange.clone());
        let wellen = Wellen::neu(g, SAAT, &windfolge.lange);

        let flaeche = Flaeche::neu(g, &f.meer, sohle);
        let fern = Fern::neu(g, szene, &seegang, MANNING);

        let augenmass = Augenmass::neu(g, &kerne.modul);
        let gischt = Gischt::neu(g, szene);
        let mut eintauchen = Eintauchen::neu(g, f, &loeser, &gischt);
        let fronten = Fronten::neu(g, &f.meer, sohle);
        let werfen = [(&f.meer, &fronten), (&f.wasser_fern, &fern.fronten)]
            .map(|(wasser, fronten)| Gischtquelle::neu(g, szene, wasser, fronten, &gischt));
        let kaustik = Kaustik::neu(g, szene, &flaeche.spiegel, &flaeche.gefaelle, &wellen);
        let schaum = Schaum::neu(
            g,
            &Quellen {
                wasser: &f.meer,
                sohle,
                schaum: &f.schaum,
                einschlaege: &eintauchen.einschlaege,
            },
            &fronten.glatt,
        );
        eintauchen.spuren_in(g, &schaum.stand, &f.schaum);
        let kielwasser = Kielwasser::neu(g, &gischt);
        let abschnitte = Abschnitte::neu(g, &fronten.stand, &f.meer, &f.schaum);
        let bach = bach::Bach::neu(g, szene, &seegang);
        let im_bach = (bach.as_ref()).map(|b| eintauchen.im_bach(g, f, &b.loeser, &gischt));
        let umzug = [
            Umzugspaar::neu(g, &schaum.stand, Umzugsart::Schaum),
            Umzugspaar::neu(g, &schaum.muster, Umzugsart::Gleich),
            Umzugspaar::neu(g, &fronten.stand, Umzugsart::Fronten),
            Umzugspaar::neu(g, &flaeche.spiegel, Umzugsart::Gleich),
        ];
        Self {
            umzug,
            loeser,
            seegang,
            wellen,
            windfolge,
            randwellen,
            lange: 0,
            netz: Netz::neu(g, insel),
            schaum,
            fronten,
            werfen,
            auge_x: 0.0,
            gischt,
            eintauchen,
            kaustik,
            flaeche,
            fern,
            schaumnetz: muster_backen(g),
            wuerfel: wuerfel::textur(g),
            kielwasser,
            kerne,
            augenmass,
            abschnitte,
            landkarte: szene.bucht.gelaende().hoehenraster().map(Landkarte::neu),
            naehe: Wassernaehe::UEBERALL,
            trocken: Trocken::default(),
            rast: Rast::default(),
            ruempfe: Ruempfe::neu(g),
            bach,
            im_bach,
            suessfeld: suessfeld::Suessfeld::neu(g, szene),
            meer,
        }
    }

    /// Meldet, dass eine Welle einen stehenden Körper trifft oder er umfällt.
    pub fn treffen(&mut self, g: &Geraet, a: &Anprall) {
        self.eintauchen.treffen(g, a);
    }

    /// Mittlerer Wind `[x, z]` in m/s, dem die See ab dem nächsten Schritt folgt. Er
    /// muss je Schritt überall derselbe sein, sonst laufen die Wellen auseinander.
    pub fn wind_setzen(&mut self, mittel: [f64; 2]) {
        self.windfolge.luft = mittel;
    }

    /// Dünung und lange Wellen auf der Karte, für alles, was ausserhalb des Gebiets
    /// schwimmt. Wie man sie liest, steht in `szene::SEEGANG_WGSL`.
    #[must_use]
    pub fn offene_wellen(&self) -> [&wgpu::Buffer; 2] {
        [&self.seegang.puffer, &self.randwellen.puffer]
    }

    /// Wo diese Wellen nach dem letzten Schritt stehen.
    #[must_use]
    pub fn offene_see(&self) -> OffeneSee {
        OffeneSee {
            takt: self.loeser.takt(),
            // Das Bit für den halben Zeitschritt geht nur den Löser etwas an.
            lange: self.lange & !loeser::FEIN,
        }
    }

    /// Setzt den Seestand eines Spielstands oder Beitritts ein, der nach Schritt `nr`
    /// abgelesen wurde.
    pub fn seestand_setzen(&mut self, nr: Schritt, stand: windfolge::Seestand) {
        self.windfolge.setzen(nr, stand);
    }

    fn spektren_nachladen(&mut self, g: &Geraet) {
        if let Some(neu) = self.windfolge.nachladen() {
            self.wellen.laden(g, &neu);
        }
    }

    /// Woran die Höhen der kurzen Wellen gerade hängen, für Rumpf und Spielstand. Nach
    /// [`Self::schritt`] mit der Nummer n gilt der Stand für das Bild nach Schritt n.
    #[must_use]
    pub fn seestand(&self) -> windfolge::Seestand {
        self.windfolge.stand()
    }

    /// Ein Simulationsschritt von 1/120 s.
    pub fn schritt(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
    ) {
        self.spektren_nachladen(g);
        match self.windfolge.schritt(nr) {
            Wechsel::Nichts => {}
            Wechsel::Tauschen => self.wellen.wechseln(g, None),
            Wechsel::Nachladen(neu) => self.wellen.wechseln(g, Some(&neu)),
        }
        let lange = self.randwellen.folgen(g, &self.windfolge.stand(), nr);
        self.lange = lange;
        self.trocken.zaehlen();
        let suess = suessfeld::Suessfeld::gilt(szene);
        let lage = self.meer.beginnen(g, szene, befehle, nr);
        self.meer_umziehen(g, szene, befehle, lage);
        let (mitte, meerecke) = (self.meer.mitte(), self.meer.ecke());
        // Ein Schiff in der Nähe hält es wach, es wirft Wellen darin.
        let schiff = (self.ruempfe).nahe(self.meer.mitte(), 0.5 * GEBIET, UEBER_DEN_RAND);
        let frei = self.meer.abseits(szene) && !schiff;
        self.rast.schritt(frei);
        // Nach einem Umzug rechnet es einmal, dann stehen alle Felder am neuen Ort.
        let rast = self.rast.haelt_an() && lage == Lage::Bleibt;
        let ruht = !self.meer.rechnet() || rast || self.trocken.ruht(nr);
        if !ruht {
            self.trocken.flaeche = 2;
        }
        let mut d = befehle.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Wasserschritt"),
            timestamp_writes: None,
        });
        let zahl = szene.felder.koerperzahl();
        let mit_bach = self.bach.as_ref().is_some_and(bach::Bach::gezeigt);
        let bach_wach = self.bach.as_ref().is_some_and(bach::Bach::wach);
        let ecke = self.bach.as_ref().map(bach::Bach::ecke).unwrap_or_default();
        if let Some(koerper) = self.im_bach.as_ref().filter(|_| bach_wach) {
            rechenteil(&mut d, "schritt: körper im bach", |d| {
                koerper.nur_stossen(d, zahl, nr, self.loeser.takt(), ecke);
            });
        }
        // Ins ruhende Meer taucht nichts ein, sonst sammelten sich dort die Stösse.
        let weit_weg = glam::IVec2::splat(if rast { 4096 } else { 0 });
        self.eintauchen
            .rechnen(&mut d, zahl, nr, self.loeser.takt(), meerecke + weit_weg);
        if let Some(bach) = &mut self.bach
            && bach.wach()
            && !nr.0.is_multiple_of(2)
        {
            rechenteil(&mut d, "schritt: bach", |d| {
                bach.boden_folgen(d, &szene.bereich);
                bach.rechnen(d);
            });
        }
        if ruht {
            // Schiffe und Einschläge draussen auf See spritzen weiter.
            if nr.0.is_multiple_of(2) {
                self.gischt.rechnen(&mut d, szene, nr);
                self.kielwasser.spritzen(&mut d, nr);
            }
            drop(d);
            if suess {
                self.suessfeld.schritt(szene, befehle, nr, mit_bach);
            }
            if rast {
                // Die Felder bleiben stehen, nur die Uhr der See läuft weiter.
                self.meer.uebergeben(szene, befehle);
                self.loeser.nachzaehlen();
                if !nr.0.is_multiple_of(2) {
                    self.fern.loeser.nachzaehlen();
                }
            } else {
                self.felder_nachzaehlen(nr);
            }
            return;
        }
        rechenteil(&mut d, "schritt: löser", |d| {
            self.loeser.rechnen_mit(d, lange);
        });
        if nr.0.is_multiple_of(2) {
            self.gischt.rechnen(&mut d, szene, nr);
            self.kielwasser.spritzen(&mut d, nr);
            self.fronten.rechnen(&mut d, nr, mitte);
            // Wer mitten im Gebiet steht, sieht die Tropfen draussen nicht, und umgekehrt.
            let weit = (self.auge_x - mitte.x).abs();
            let draussen = weit > 8.0 && !self.auf_insel();
            for (quelle, nah) in self.werfen.iter().zip([weit < 75.0, draussen]) {
                if nah {
                    quelle.rechnen(&mut d, szene, nr, self.auge_x);
                }
            }
            self.schaum.rechnen(&mut d, self.loeser.takt(), mitte);
            self.eintauchen
                .spuren_ziehen(&mut d, nr, meerecke, self.schaum.aktuell);
        } else if self.auf_insel() {
            self.fern.loeser.nachzaehlen();
        } else {
            // Draussen im anderen Schritt. Bei einem Schritt je Bild fiele sonst alles
            // ins selbe Bild, und jedes zweite dauerte länger.
            self.fern.rechnen(&mut d, nr, lange);
        }
        drop(d);
        if suess {
            self.suessfeld.schritt(szene, befehle, nr, mit_bach);
        }
        self.meer.uebergeben(szene, befehle);
    }

    /// Zieht alles nach, was mit dem Meer rechnet, sobald dessen Boden am neuen Ort liegt.
    fn meer_umziehen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        lage: Lage,
    ) {
        let schritt = match lage {
            Lage::Bleibt => return,
            // Vom alten Ort bleibt nichts.
            Lage::Neu => glam::IVec2::splat(16),
            Lage::Umgezogen(schritt) => schritt,
        };
        self.loeser
            .lage_setzen(g, befehle, self.meer.mitte(), self.seegang.geeicht());
        if lage == Lage::Neu {
            self.loeser.neu_beginnen(befehle);
        } else {
            let je = szene::felder::WASSER_N.cast_signed() / 16;
            self.loeser.umziehen(befehle, schritt * je);
        }
        let aktuell = [
            self.schaum.aktuell,
            self.schaum.aktuell,
            self.fronten.aktuell,
            self.flaeche.aktuell,
        ];
        for (paar, aktuell) in self.umzug.iter().zip(aktuell) {
            paar.umziehen(befehle, schritt, aktuell);
        }
        let schaum = &self.schaum.stand[self.schaum.aktuell].textur;
        befehle.copy_texture_to_texture(
            schaum.as_image_copy(),
            szene.felder.schaum.textur.as_image_copy(),
            schaum.size(),
        );
        self.suessfeld.auffrischen();
        self.trocken = Trocken {
            flaeche: 2,
            ..Trocken::default()
        };
    }

    /// Was das Bild gerade vom gerechneten Meer zeigt: kleinstes x und z, grösstes x und z in m,
    /// dazu, wie weit es gilt, 0 bis 1. Dort meldet [`Self::abschnitte`] jede Welle.
    #[must_use]
    pub fn meer_im_bild(&self) -> ([f32; 4], f32) {
        self.meer.im_bild()
    }

    /// Wie [`Self::meer_im_bild`], aber so weit, wie seine Wellen einzeln klingen. Ruht es
    /// ausser Sicht, übernimmt die ferne Brandung.
    #[must_use]
    pub fn meer_im_ohr(&self) -> ([f32; 4], f32) {
        let (rand, gilt) = self.meer.im_bild();
        (rand, gilt * self.rast.laut())
    }

    /// Mitte des gerechneten Meers in m
    #[must_use]
    pub fn meer_mitte(&self) -> glam::Vec2 {
        self.meer.mitte()
    }

    /// Neben dem Gebiet einer Insel steht gleich die offene See, siehe `vertreter` in
    /// `felder.wgsl`. Das Feld für draussen liest dort niemand. Gerechnet warf es Gischt
    /// von Brechern, die es nicht gibt.
    fn auf_insel(&self) -> bool {
        self.landkarte.is_some()
    }

    /// Zählt einen Schritt, dessen Felder schon auf der Karte liegen. Gegenstück zu
    /// [`Self::schritt`] ohne Rechnung.
    pub fn nachzaehlen(&mut self, nr: Schritt) {
        self.windfolge.nachzaehlen(nr);
        self.felder_nachzaehlen(nr);
    }

    fn felder_nachzaehlen(&mut self, nr: Schritt) {
        self.loeser.nachzaehlen();
        let (fronten, schaum) = if nr.0.is_multiple_of(2) {
            (&mut self.fronten, &mut self.schaum)
        } else {
            self.fern.loeser.nachzaehlen();
            (&mut self.fern.fronten, &mut self.fern.schaum)
        };
        fronten.aktuell = 1 - fronten.aktuell;
        schaum.aktuell = 1 - schaum.aktuell;
    }

    /// Einmal je Bild vor den Oberflächen: Netze, Schaum, Kaustik.
    pub fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        daten: &BildDaten,
    ) {
        self.spektren_nachladen(g);
        self.auge_x = daten.auge_zeit.x;
        let rauh = self.windfolge.rauheit();
        let see = self.windfolge.see_im_bild();
        let Auge { tiefe, wasser, .. } = self.augenmass.auge;
        // Wer im Schiff sitzt, hat die See dicht um sich und manchmal über sich.
        let seitlich = if tiefe > -0.5 || self.ruempfe.auge.is_some() {
            std::f32::consts::PI
        } else {
            // Einzelne Kämme sind fast doppelt so hoch wie die kennzeichnende Welle und
            // schieben Punkte ebenso weit zur Seite. Taucht einer dicht neben dem Auge
            // auf, kommen sie auch von hinten.
            let hoch = lange::tiefengrenze(see.x.into(), wasser.max(1.0).into()) * f64::from(see.x);
            #[expect(clippy::cast_possible_truncation)]
            let versatz = 1.6 * hoch as f32;
            if versatz > -3.0 * tiefe {
                std::f32::consts::PI
            } else {
                (versatz / -tiefe).atan()
            }
        };
        let stau = self.windfolge.stau_im_bild();
        self.netz
            .ausrichten(g, daten, self.loeser.takt(), seitlich, rauh, (see, stau));
        let mut d = befehle.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Wasser vorbereiten"),
            timestamp_writes: None,
        });
        let (takt, anteil) = (self.loeser.takt(), self.windfolge.anteil());
        rechenteil(&mut d, "wasser: wellen", |d| {
            self.wellen.rechnen(d, takt, anteil);
        });
        let steht = self.trocken.gilt || self.rast.haelt_an();
        if self.meer.rechnet() && (!steht || self.trocken.flaeche > 0) {
            self.trocken.flaeche = self.trocken.flaeche.saturating_sub(1);
            rechenteil(&mut d, "wasser: spiegel", |d| {
                self.flaeche.rechnen(d);
                if self.landkarte.is_none() {
                    self.fern.flaeche.rechnen(d);
                }
            });
        }
        self.kielwasser.rechnen(&mut d);
        drop(d);
        self.naehe = Wassernaehe::UEBERALL;
        // Höchststand, Stau, dazu Kämme und Auflauf, beide reichlich
        #[expect(clippy::cast_possible_truncation)]
        let schwere = szene.bucht.gelaende().umwelt().schwere as f32;
        let flut = Flut::neu(
            3.0 + stau.grenze,
            self.windfolge.wellen_hoechstens(),
            schwere,
        );
        let hoch = flut.hoch();
        if let Some(l) = &mut self.landkarte {
            l.steigen(flut);
            let auge = daten.auge_zeit.truncate();
            self.naehe = l.naehe(auge, &daten.proj_sicht);
            self.naehe.im_bild |= self.naehe.weit < UFERNAH;
            // Lange Wellen schieben das Netz auch zur Seite.
            self.naehe.weit = (self.naehe.weit - hoch).max(0.0);
        }
        self.rast.im_bild = self.landkarte.is_none()
            || landkarte::quadrat_im_bild(
                &daten.proj_sicht,
                self.meer.mitte(),
                0.5 * GEBIET + UEBER_DEN_RAND,
                hoch,
            );
        let l = self.landkarte.as_ref();
        self.trocken.gilt = l.is_some_and(|l| l.trocken(self.meer.mitte(), 0.5 * GEBIET));
        let trocken = |mitte, halb| {
            let l = self.landkarte.as_ref();
            l.is_some_and(|l| l.trocken(mitte, halb))
        };
        self.kaustik.zeichnen(
            g,
            szene,
            befehle,
            daten,
            (self.flaeche.aktuell, self.meer.mitte()),
            trocken,
        );
        // Ruht das Meer, stehen seine letzten Wellen noch in den Feldern. Sie klängen sonst weiter.
        if self.rast.haelt_an() || !self.meer.rechnet() {
            self.abschnitte.vergessen();
        } else {
            self.abschnitte
                .bestellen(befehle, self.fronten.aktuell, self.meer.mitte());
        }
        if let Some(bach) = &mut self.bach
            && bach.wach()
        {
            bach.ton.bestellen(befehle);
        }
        self.eintauchen.melden(befehle);
        self.auge_messen(g, szene, befehle, daten);
    }

    fn auge_messen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        daten: &BildDaten,
    ) {
        if let Some(stand) = self.ruempfe.auge {
            self.augenmass.setzen(g, daten, stand);
            return;
        }
        let filter = || wgpu::BindingResource::Sampler(&self.wellen.filter);
        let f = &szene.felder;
        self.augenmass.rechnen(
            g,
            befehle,
            daten,
            [
                &[(0, szene.bilddaten.as_entire_binding())],
                &[
                    (0, (&f.grund).into()),
                    (1, (&f.sand).into()),
                    (6, (&f.ferne).into()),
                    (7, (&f.nah_hoehe).into()),
                    (9, f.nah_lage.as_entire_binding()),
                    (12, filter()),
                    (16, f.uferlinie.as_entire_binding()),
                    (18, (&f.duenen).into()),
                    (19, wgpu::BindingResource::TextureView(f.ringe.hoehen())),
                    (21, f.ringe.lage().as_entire_binding()),
                    (24, wgpu::BindingResource::TextureView(f.uferfeld.schutz())),
                    (29, wgpu::BindingResource::Sampler(&f.ring)),
                ],
                &[(4, filter())],
                &[
                    (0, self.netz.daten.as_entire_binding()),
                    (2, (&self.fern.fronten.glatt).into()),
                    (3, self.seegang.puffer.as_entire_binding()),
                    (4, self.flaeche.jetzt().into()),
                    (6, wgpu::BindingResource::TextureView(&self.wellen.hoehe)),
                    (8, filter()),
                    (12, (&self.fronten.glatt).into()),
                    (19, self.fern.flaeche.jetzt().into()),
                    (23, wgpu::BindingResource::TextureView(&self.wuerfel)),
                    (27, (&self.kielwasser.feld).into()),
                    (28, self.kielwasser.fenster.as_entire_binding()),
                ],
            ],
        );
    }

    /// Bahnen aller Schiffe, einmal je Bild vor [`Self::vorbereiten`].
    pub fn schiffe(&mut self, g: &Geraet, bahnen: &[&Bahn], auge: glam::Vec2) {
        self.kielwasser.setzen(g, bahnen, auge);
    }

    /// Hohlräume aller Schiffe, einmal je Bild vor [`Self::vorbereiten`].
    pub fn ruempfe(&mut self, g: &Geraet, ruempfe: &[Rumpf<'_>], daten: &BildDaten) {
        self.ruempfe.setzen(g, ruempfe, daten);
    }

    /// Falsch, wenn in diesem Bild sicher kein Wasser zu sehen ist. Dann darf
    /// [`Self::zeichnen`] ausfallen. Gilt nach [`Self::vorbereiten`].
    #[must_use]
    pub fn im_bild(&self) -> bool {
        self.naehe.im_bild
    }

    /// Kachelbares Netz aus Schaum und Blasen, siehe `schaumnetz.wgsl`.
    #[must_use]
    pub fn schaumnetz(&self) -> &wgpu::TextureView {
        &self.schaumnetz
    }

    /// Lage der Kamera zum Wasser, zwei bis drei Bilder alt. Kostet keine
    /// Wartezeit.
    #[must_use]
    pub fn auge(&self) -> Auge {
        self.augenmass.auge
    }

    /// Körper, die seit dem letzten Aufruf ins Wasser gefallen sind, zwei bis
    /// drei Bilder verzögert. Jeder kommt genau einmal.
    pub fn einschlaege(&mut self) -> Vec<Einschlag> {
        self.eintauchen.abholen()
    }

    /// Kennwerte der Wellenfronten für den Klang, um wenige Bilder verzögert.
    /// Kostet keine Wartezeit.
    #[must_use]
    pub fn abschnitte(&self) -> [Abschnittswerte; ABSCHNITTE] {
        let laut = self.meer_im_ohr().1;
        self.abschnitte.werte().map(|a| Abschnittswerte {
            breite: laut * a.breite,
            ..a
        })
    }

    /// Das zurückfliessende Wasser je Uferstück, ebenso verzögert.
    #[must_use]
    pub fn ruecklauf(&self) -> [Ruecklauf; UFERSTUECKE] {
        let laut = self.meer_im_ohr().1;
        self.abschnitte.ruecklauf().map(|r| Ruecklauf {
            breite: laut * r.breite,
            ..r
        })
    }

    /// Zeichnet das Netz und hält je Bildpunkt fest, welche Stelle vorn liegt.
    fn lage_zeichnen(
        &self,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
        eigen: &wgpu::BindGroup,
    ) {
        befehle.copy_texture_to_texture(
            // Hier steht schon, was vor dem Meer kommt, etwa der Spiegel einer Lagune. Ihr
            // Grund allein liesse das Meer durch.
            ziele.puffer.tiefe.textur.as_image_copy(),
            ziele.wasser_tiefe.textur.as_image_copy(),
            ziele.wasser_tiefe.textur.size(),
        );
        let leer = wgpu::Color {
            r: 1e9,
            g: 1e9,
            b: 0.0,
            a: 0.0,
        };
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Wasserlage"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &ziele.wasser_ruhe.sicht,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(leer),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &ziele.wasser_tiefe.sicht,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let gruppen = [
            &szene.bild_gruppe,
            &szene.felder.gruppe,
            &szene.licht.gruppe,
            eigen,
        ];
        for (i, gruppe) in (0..).zip(gruppen) {
            d.set_bind_group(i, gruppe, &[]);
        }
        teil(&mut d, "wasserlage", |d| {
            d.set_pipeline(&self.kerne.lage);
            self.netz.zeichnen(d, self.naehe.weit);
        });
    }

    /// Zeichnet das Wasser über die beleuchtete Szene in `ziele.hell`. Tiefe und
    /// Bewegung in `ziele.puffer` gehören danach zur Wasserfläche.
    pub fn zeichnen(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        ziele: &Bildziele,
    ) {
        let sicht = wgpu::BindingResource::TextureView;
        // Der erste Zug schreibt Ruhelage und Tiefe, die der zweite liest. Dieselbe
        // Textur darf ein Durchlauf nicht zugleich lesen, darum zwei Gruppen.
        let gruppe = |ruhe, tiefe| {
            g.gruppe(
                "Wasserbild",
                &self.kerne.eigen,
                &[
                    self.netz.daten.as_entire_binding(),
                    self.netz.ringe.as_entire_binding(),
                    (&self.fern.fronten.glatt).into(),
                    self.seegang.puffer.as_entire_binding(),
                    self.flaeche.jetzt().into(),
                    (&self.flaeche.gefaelle).into(),
                    sicht(&self.wellen.hoehe),
                    sicht(&self.wellen.neigung),
                    wgpu::BindingResource::Sampler(&self.wellen.filter),
                    (&ziele.hell_ohne_wasser).into(),
                    (&ziele.tiefe_ohne_wasser).into(),
                    (&self.schaum.muster[self.schaum.aktuell]).into(),
                    (&self.fronten.glatt).into(),
                    sicht(&self.schaumnetz),
                    (&ziele.puffer.normale).into(),
                    (&ziele.puffer.stoff).into(),
                    self.kaustik.daten.as_entire_binding(),
                    (&self.kaustik.karte).into(),
                    self.eintauchen.einschlaege.as_entire_binding(),
                    self.fern.flaeche.jetzt().into(),
                    (&self.fern.flaeche.gefaelle).into(),
                    (&self.fern.schaum.muster[self.fern.schaum.aktuell]).into(),
                    self.augenmass.stand.as_entire_binding(),
                    sicht(&self.wuerfel),
                    (&self.schaum.strom).into(),
                    (&self.fern.schaum.strom).into(),
                    self.netz.daten.as_entire_binding(),
                    (&self.kielwasser.feld).into(),
                    self.kielwasser.fenster.as_entire_binding(),
                    (&self.kielwasser.luft).into(),
                    ruhe,
                    tiefe,
                    (&ziele.flammenspiegel).into(),
                    self.ruempfe.lagen.as_entire_binding(),
                    self.ruempfe.grenzen.as_entire_binding(),
                    self.ruempfe.spiegel.as_entire_binding(),
                ],
            )
        };
        self.lage_zeichnen(
            szene,
            befehle,
            ziele,
            &gruppe(
                (&ziele.puffer.normale).into(),
                (&ziele.tiefe_ohne_wasser).into(),
            ),
        );
        let eigen = gruppe((&ziele.wasser_ruhe).into(), (&ziele.wasser_tiefe).into());
        let farben = [&ziele.hell.sicht, &ziele.puffer.bewegung.sicht].map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })
        });
        let gischtgruppe = self.gischt.gruppe(
            g,
            [
                &self.augenmass.stand,
                &self.ruempfe.lagen,
                &self.ruempfe.grenzen,
            ],
        );
        let mut d = befehle.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Wasser"),
            color_attachments: &farben,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &ziele.puffer.tiefe.sicht,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let gruppen = [
            &szene.bild_gruppe,
            &szene.felder.gruppe,
            &szene.licht.gruppe,
            &eigen,
        ];
        for (i, gruppe) in (0..).zip(gruppen) {
            d.set_bind_group(i, gruppe, &[]);
        }
        teil(&mut d, "wasserfilm", |d| {
            d.set_pipeline(&self.kerne.film);
            d.draw(0..3, 0..1);
        });
        // Der Stand ist einige Bilder alt, deshalb mit Vorsprung.
        let nah = self.augenmass.auge.tiefe > -0.5;
        if nah {
            d.set_pipeline(&self.kerne.unterwasser);
            d.draw(0..3, 0..1);
        }
        teil(&mut d, "wasserfläche", |d| {
            d.set_pipeline(&self.kerne.bild);
            d.draw(0..3, 0..1);
        });
        if self.ruempfe.nasse > 0 {
            teil(&mut d, "wasser im schiff", |d| {
                d.set_pipeline(&self.kerne.rumpf);
                d.draw(0..RUMPF_ECKEN, 0..self.ruempfe.nasse);
            });
        }
        teil(&mut d, "gischt", |d| {
            d.set_pipeline(&self.kerne.krone);
            d.draw(0..KRONE_ECKEN, 0..2 * EINSCHLAEGE);
            self.gischt.zeichnen(d, &gischtgruppe);
        });
        if nah {
            d.set_bind_group(3, &eigen, &[]);
            d.set_pipeline(&self.kerne.wasserlinie);
            d.draw(0..3, 0..1);
        }
    }
}
