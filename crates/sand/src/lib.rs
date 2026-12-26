//! Sand: veränderbarer Boden, Feuchte und Aussehen des Strands.
//!
//! Drei Ebenen greifen ineinander. Ein grobes Feld mit 32 mm führt Feuchte und
//! Abtrag im ganzen Gebiet. Um den Ort des Geschehens liegt ein Nahfeld mit
//! 1 mm und ganzzahliger Kornmenge. Rippeln und Körnung kommen beim Zeichnen
//! dazu, das Nahfeld übernimmt die Rippeln als echte Form.
//!
//! Jeder Körper der Physik wirkt im Nahfeld auf den Sand. Spuren gehen nie
//! verloren, ferne ruhen gepackt auf der Platte, siehe `spurlager`. Eine Sandschicht wird höchstens 4 m dick, was
//! darüber hinausginge, bleibt im Konto des Werkzeugs.
//!
//! Im Bildpuffer steht unter Nässe die Deckkraft des freien Wasserfilms. Die
//! Dunkelung durch volle Poren steckt schon in der Farbe.

#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "Prüfung"))]

mod abtrag;
mod aussehen;
mod bodenhoehe;
mod bodenlager;
mod fahnen;
mod gefuehrt;
mod grob;
mod holz;
mod klang;
mod koerner;
mod nachsorge;
mod nah;
mod netz;
mod netzhoehe;
mod rechnen;
mod riffel;
pub mod sohle;
mod spurablage;
mod spurlager;
mod spurpack;
mod spurregen;
mod umzug;
mod verbleib;
mod weltseite;
pub use nachsorge::Nachsorge;
pub use spurlager::Warten;
mod verwittern;

use aussehen::{Aussehen, Relief};
use bodenhoehe::Bodenhoehe;
use gefuehrt::Gefuehrt;
use glam::{Vec2, Vec3};
use grafik::{Geraet, teile::teil, wgpu};
use grob::Grob;
use holz::Holz;
use kern::zeit::Schritt;
use koerner::Koerner;
use nah::Nah;
use sohle::Sohle;
use szene::{
    BildDaten, BildPuffer, Oberflaeche, Szene,
    felder::{Eingriff, NAH},
};

/// Wie dicht der Sand liegt, in kg/m³.
fn sanddichte() -> f32 {
    stoffe::stoff(stoffe::StoffId::Korallensand)
        .koerper
        .dichte
        .start
}

/// Dasselbe als `SANDDICHTE` für Shader.
fn sanddichte_wgsl() -> String {
    format!("const SANDDICHTE = {:?};\n", sanddichte())
}

pub use aussehen::Kerne;
pub use klang::{Gezogen, RUTSCHUNGEN, Rutschung, Sandklang};
pub use nah::Bilanz;
pub use verbleib::VERBLEIB;

const SAAT: u32 = 41;

pub struct Sand {
    relief: Relief,
    grob: Grob,
    nah: Nah,
    aussehen: Aussehen,
    koerner: Koerner,
    holz: Holz,
    gefuehrt: Gefuehrt,
    /// Nur, wo es im Gebiet Erde gibt. Bisher fragt allein das Laub danach.
    bodenhoehe: Option<Bodenhoehe>,
    /// Jemand hat gegraben, seither lohnt sich der zweite Zug im Bild.
    gegraben: bool,
    /// Nummern von Spurseiten in alter Form, die aus dem Spielstand verschwinden sollen.
    alte_seiten: Vec<u32>,
    /// Was der nächste Umzug des Bereichs braucht.
    vorlauf: Option<umzug::Vorlauf>,
    lager: bodenlager::Bodenlager,
}

impl Sand {
    #[must_use]
    pub fn neu(g: &Geraet, szene: &Szene) -> Self {
        let erde = szene.bucht.erde_im_gebiet();
        Self::mit_kernen(g, szene, Kerne::neu(g, &szene.aufbau(), erde))
    }

    /// Wie [`Self::neu`] mit Shadern, die schon entstehen.
    #[must_use]
    pub fn mit_kernen(g: &Geraet, szene: &Szene, kerne: Kerne) -> Self {
        let relief = Relief::neu(g, SAAT);
        let grob = Grob::neu(g, szene, SAAT);
        let nah = Nah::neu(g, szene, &grob, &relief);
        nah.sohle_setzen(g, &Sohle::glatt());
        let aussehen = Aussehen::neu(g, szene, kerne, (&relief, &grob, &nah.bild));
        let koerner = Koerner::neu(g, szene, &grob, &nah.zustand);
        let holz = Holz::neu(g, szene, &nah.zustand);
        let gefuehrt = Gefuehrt::neu(g, szene, &nah.zustand);
        let bodenhoehe = grob.hat_erde.then(|| Bodenhoehe::neu(g, szene));
        Self {
            relief,
            grob,
            nah,
            aussehen,
            koerner,
            holz,
            gefuehrt,
            bodenhoehe,
            gegraben: false,
            alte_seiten: Vec::new(),
            vorlauf: None,
            lager: bodenlager::Bodenlager::neu(szene.bucht.gelaende().blatt()),
        }
    }

    /// Ab jetzt drückt sich diese Sohle ab. Alte Abdrücke bleiben, wie sie sind.
    pub fn sohle_setzen(&self, g: &Geraet, sohle: &Sohle) {
        self.nah.sohle_setzen(g, sohle);
    }

    /// Formt Kolk und Sandfahne an den losen Steinen der Bucht und an `steine`,
    /// etwa Kieseln: Ort und halbe Länge in m. Nur vor dem ersten Schritt
    /// aufrufen, vorhandene Spuren gehen dabei verloren.
    ///
    /// Die Formen zählen als Spuren. Das Nahfeld rechnet dort selbst weiter, statt
    /// dem groben Feld auf das letzte Bit zu folgen.
    pub fn fahnen_setzen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        steine: impl Iterator<Item = (Vec3, f32)>,
    ) {
        let form = (&self.grob, &self.relief, &mut self.nah.bild);
        fahnen::eintragen(g, szene, form, steine);
    }

    /// Wie oft das Nahfeld bisher auf die Karte warten musste.
    #[must_use]
    pub fn warten(&self) -> Warten {
        self.nah.bild.spuren.warten
    }

    /// Wunschmitte des 1-mm-Nahfelds, etwa der Ort des nächsten Eingriffs. Das
    /// Feld folgt, sobald der Ort mehr als 0,55 m von seiner Mitte abweicht.
    pub fn nahfeld_setzen(&mut self, mitte: Vec2) {
        self.nah.setzen(mitte);
    }

    /// Ecke des feinen Felds aus dem Spielstand, bis [`Self::nahfeld_aufbauen`] es anlegt.
    #[must_use]
    pub fn geladene_ecke(&self) -> Option<Vec2> {
        self.nah.geladene_ecke()
    }

    /// Legt nach dem Laden eines Spielstands das Nahfeld an, sobald alle Steine liegen. Ohne
    /// diesen Aufruf geschieht es im nächsten Schritt.
    #[expect(clippy::cast_possible_truncation)]
    pub fn nahfeld_aufbauen(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
    ) {
        if self.nah.aufbauen(g, &szene.felder, befehle, nr.0 as u32)
            && let Some(e) = self.nah.ecke()
        {
            self.aussehen.netz.nahfeld(&szene.bereich, e, NAH);
        }
    }

    /// Zeigt Brett oder Stock am Zielpunkt, auch wenn der Spieler nicht drückt.
    /// Arbeiten sollen sie über `Felder::eingriff` mit derselben Art. Alles andere
    /// lässt sie verschwinden. Einmal je Bild aufrufen.
    pub fn halten(&self, g: &Geraet, werkzeug: Eingriff) {
        g.schreiben(&self.nah.halter, &[werkzeug]);
    }

    /// Ecke des feinen Felds in der Welt, solange es eines gibt.
    #[must_use]
    pub fn nahfeld(&self) -> Option<glam::Vec2> {
        self.nah.ecke()
    }

    /// Bestand und Konten des Nahfelds. Wartet auf die Grafikkarte, nur für
    /// Prüfungen. `None`, solange es kein Nahfeld gibt.
    pub fn bilanz(&self, g: &Geraet) -> Result<Option<Bilanz>, String> {
        self.nah.ecke().map(|_| self.nah.bilanz(g)).transpose()
    }

    /// Ecke des Nahfelds und je Millimeter die Höhe der obersten Sandfläche in m,
    /// NaN auf blankem Stein, dazu ihre Porenfeuchte, die Höhe des Bodens und die
    /// Dicke der Lage auf Stein. Wartet auf die Grafikkarte, nur für Prüfungen.
    #[expect(clippy::type_complexity)]
    pub fn oberflaeche_lesen(
        &self,
        g: &Geraet,
        szene: &Szene,
    ) -> Result<Option<([f32; 2], Vec<[f32; 4]>)>, String> {
        let Some(ecke) = self.nah.ecke() else {
            return Ok(None);
        };
        self.nah
            .oberflaeche_lesen(g, &szene.felder.nah_hoehe.textur)
            .map(|o| Some((ecke.to_array(), o)))
    }

    /// Geschüttete Menge und Rutschungen für den Klang. Der Stand ist einige
    /// Bilder alt, dafür wartet niemand auf ihn.
    #[must_use]
    pub fn klang(&self) -> &Sandklang {
        &self.nah.melder.stand
    }

    /// Höhe des Bodens in m samt Gruben, Haufen und Mulden, rund 8 m um das Auge im
    /// Raster von 6 cm. Einige Bilder alt, je nach Rechner verschieden. `None` weiter
    /// weg, vor der ersten Meldung und in Gebieten ohne Erde.
    #[must_use]
    pub fn boden_bei(&self, p: Vec2) -> Option<f32> {
        self.bodenhoehe.as_ref()?.hoehe(p)
    }

    /// Mitte und Halbmesser von allem, was seit der letzten Frage umgegraben wurde.
    pub fn umgegraben(&mut self) -> Option<(Vec2, f32)> {
        self.bodenhoehe.as_mut()?.wechsel()
    }

    /// Tiefste Grabung je Ort, zu lesen mit [`szene::GRABTIEFE_WGSL`].
    #[must_use]
    pub const fn umgegrabenes(&self) -> &wgpu::Buffer {
        &self.grob.misch
    }

    /// Tiefste Grabung an Orten, die der Bereich hinter sich liess, in m. `None`, solange es
    /// dort keine Grube gibt.
    #[must_use]
    pub fn gruben_dahinter(&self) -> Option<impl Fn(Vec2) -> f32 + '_> {
        (self.lager.hat_gruben()).then_some(|p| self.lager.tief(p))
    }

    /// Einmal zu rufen, sobald jemand zu graben beginnt.
    pub const fn graben(&mut self) {
        self.gegraben = true;
    }

    /// Rechnet auch ruhende Kacheln, zum Vergleich mit der Auswahl.
    pub fn alle_kacheln(&mut self, an: bool) {
        self.nah.alle = an;
    }

    /// Ein Simulationsschritt von 1/120 s.
    #[expect(clippy::cast_possible_truncation)]
    pub fn schritt(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        nr: Schritt,
    ) {
        // Der Zähler dient nur dem Takt und dem Würfeln, ein Überlauf schadet nicht.
        let nr = nr.0 as u32;
        self.lager.fuehren(szene.bereich.angekuendigt());
        self.vorlaufen(szene);
        self.grob.schritt(szene, befehle, nr, self.nah.grobe_ecke());
        if self.nah.schritt(g, szene, befehle, nr)
            && let Some(e) = self.nah.ecke()
        {
            self.aussehen.netz.nahfeld(&szene.bereich, e, NAH);
        }
        self.gefuehrt.eintragen(szene, befehle, nr);
    }
}

impl Oberflaeche for Sand {
    fn vorbereiten(
        &mut self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        daten: &BildDaten,
    ) {
        self.nah.melder.abholen(g);
        if let Some(b) = &mut self.bodenhoehe {
            b.abholen(g, szene);
            self.gegraben |= b.gegraben;
            b.fragen(
                szene,
                befehle,
                Vec2::new(daten.auge_zeit.x, daten.auge_zeit.z),
            );
        }
        self.nah.vorbereiten(befehle);
        self.aussehen.vorbereiten(
            g,
            szene,
            befehle,
            (&self.relief, &self.grob, &self.nah.bild),
            daten,
            self.gegraben,
        );
        self.koerner.vorbereiten(szene, befehle);
        self.holz.vorbereiten(szene, befehle);
    }

    fn zeichnen(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>) {
        self.aussehen.zeichnen(szene, durchlauf);
        teil(durchlauf, "körner", |d| self.koerner.zeichnen(d));
        teil(durchlauf, "holz", |d| self.holz.zeichnen(d, None));
    }

    fn farbe_verteilt(
        &self,
        g: &Geraet,
        szene: &Szene,
        befehle: &mut wgpu::CommandEncoder,
        puffer: &BildPuffer,
    ) {
        self.aussehen.farbe_verteilt(g, szene, befehle, puffer);
    }

    fn schatten(&self, szene: &Szene, durchlauf: &mut wgpu::RenderPass<'_>, stufe: u32) {
        teil(durchlauf, "schatten: sand", |d| {
            self.aussehen.schatten(szene, d, stufe);
            self.holz.zeichnen(d, Some(stufe));
        });
    }
}
