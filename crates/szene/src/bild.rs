//! Kamera, Sonne und Bildpuffer.

use bytemuck::{Pod, Zeroable};
use glam::{
    IVec4, Mat4, UVec4, Vec2, Vec3, Vec4,
    camera::rh::{proj, view},
};
use grafik::{Geraet, textur::Textur, wgpu::TextureFormat};
use kern::zeit::{SCHRITTE_PRO_SEKUNDE, Schritt};

use crate::umgebung::Kartenwerte;
use crate::wind::Wind;

/// Tiefe mit umgekehrter Richtung: 1 an der nahen Ebene, 0 unendlich fern.
/// Vergleich beim Zeichnen: `Greater`.
pub const TIEFE_FORMAT: TextureFormat = TextureFormat::Depth32Float;
/// Schattenstufen der Sonne, Kantenlänge 4 m, dann jeweils doppelt bis 256 m.
pub const SCHATTEN_STUFEN: usize = 7;
/// Hinter den Stufen steht, was die Schattenkarte um ein Feuer braucht. Zur Auswahl ist das ein
/// Würfel von [`FEUERWEITE`] um das Feuer, von oben gesehen und unabhängig von der Sonne. Beim
/// Zeichnen steht dort der Blick aus dem Feuer.
pub const FEUERSICHT: usize = SCHATTEN_STUFEN;
/// Alle Sichten, die Schatten werfen lassen.
pub const SCHATTEN_SICHTEN: usize = SCHATTEN_STUFEN + 1;
/// Kante der Auswahl um ein Feuer in m. Wie in `gemeinsam.wgsl`.
pub const FEUERWEITE: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kamera {
    pub auge: Vec3,
    /// Drehung um die Hochachse. 0 blickt zum Meer (-z), positiv nach links.
    pub gier: f32,
    /// Neigung, positiv nach oben.
    pub nick: f32,
    /// Senkrechter Blickwinkel im Bogenmass.
    pub blickwinkel: f32,
}

impl Kamera {
    pub const NAH: f32 = 0.02;

    #[must_use]
    pub fn richtung(&self) -> Vec3 {
        let (sg, cg) = self.gier.sin_cos();
        let (sn, cn) = self.nick.sin_cos();
        Vec3::new(-sg * cn, sn, -cg * cn)
    }

    #[must_use]
    pub fn proj_sicht(&self, seitenverhaeltnis: f32) -> Mat4 {
        let sicht = view::look_to_mat4(self.auge, self.richtung(), Vec3::Y);
        // wgpu erwartet y nach oben und z in 0..1, also die DirectX-Fassung.
        proj::directx::perspective_infinite_reverse(self.blickwinkel, seitenverhaeltnis, Self::NAH)
            * sicht
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sonne {
    /// Zeigt von der Szene zur Sonne.
    pub richtung: Vec3,
}

impl Sonne {
    /// Höhe über dem Horizont und Richtung (0 über dem Meer, positiv nach
    /// rechts), beides in Grad.
    #[must_use]
    pub fn neu(hoehe: f32, azimut: f32) -> Self {
        let (sh, ch) = hoehe.to_radians().sin_cos();
        let (sa, ca) = azimut.to_radians().sin_cos();
        Self {
            richtung: Vec3::new(sa * ch, sh, -ca * ch),
        }
    }
}

/// Entspricht `Bild` in `gemeinsam.wgsl`, Feld für Feld.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BildDaten {
    /// Mit Bildversatz für die zeitliche Glättung.
    pub proj_sicht: Mat4,
    pub proj_sicht_invers: Mat4,
    /// Ohne Versatz, für Bewegungsvektoren.
    pub proj_sicht_ruhig: Mat4,
    pub proj_sicht_vorher: Mat4,
    pub schatten: [Mat4; SCHATTEN_SICHTEN],
    /// xyz Auge, w Simulationszeit in s.
    pub auge_zeit: Vec4,
    /// xyz Richtung zur Sonne, w Bilddauer in s.
    pub sonne_dt: Vec4,
    /// Breite, Höhe und deren Kehrwerte.
    pub aufloesung: Vec4,
    /// Versatz in Pixeln, Bildnummer, 1 bei ungültigem Vorbild (Schnitt).
    pub versatz_nr_schnitt: Vec4,
    /// x: je Bit eine Schattenstufe, die in diesem Bild neu entsteht. Bild 0, jeder
    /// Schnitt und jede neue Lage der Stufe setzen ihr Bit. Wer für nicht fällige
    /// Stufen Arbeit spart, darf sich allein darauf verlassen: [`Self::stufe_faellig`].
    /// y: Stufen, in denen Bewegtes für sich über Ruhendes gezeichnet wird, siehe
    /// [`crate::Schattenteil`].
    pub schatten_faellig: UVec4,
    /// [`crate::wind::Wind::daten`] zur Zeit des Bilds.
    pub wind: Vec4,
    /// Regen in mm/h, mittlerer Tropfendurchmesser in mm, Schwächung der Sicht je km und
    /// Weite des Regens in km. Die letzten beiden sind 0, wenn der Dunst sie trägt.
    pub regen: Vec4,
    /// Nässe durch Regen je Klasse aus [`crate::regen`]. Ohne Regen 0.
    pub nass: [Vec4; crate::regen::KLASSEN],
    /// x [`crate::trocken::Trockenheit`], 0,5 im gewöhnlichen Wetter, y Regen seit
    /// Beginn in mm, z Wasser im obersten Millimeter des Bodens in mm.
    pub boden: Vec4,
    /// Von der Welt in [`crate::Szene::regenkarte`], ganz 0 ohne Karte.
    pub regenkarte: Mat4,
    /// Fenster der [`crate::pfuetzen`]: Ecke und Kante in m, wie voll sie stehen. 0 ohne.
    pub pfuetzen: Vec4,
    /// Wie vollgesogen die Rinde von totem Holz ist, 0 bis 1: gesund im Schatten und in der
    /// Sonne, dann morsch ebenso.
    pub holz: Vec4,
    /// Wasser im Moos, 0 dürr bis 1 vollgesogen: xy im Schatten und in der Sonne. 0,55 im
    /// gewöhnlichen Wetter. z: wie voll hohle Strünke mit Regen stehen, 0 bis 1.
    pub moos: Vec4,
    /// [`crate::bereich::Bereich::daten`]
    pub bereich: IVec4,
    /// Umgebung in der Mitte des Bereichs: xyz Schwere in m/s², w Dichte der Luft in kg/m³.
    pub schwere_luft: Vec4,
    /// x Höhe des ruhenden Meers in m, y 1, wo es eines gibt, sonst 0. z halber Tidenhub,
    /// w Höhe der Dünung auf offener See, beides in m.
    pub meer: Vec4,
    /// xy: Wind am Auge in m/s, der den Regen mitnimmt, mit Land und Wald, ohne Böen.
    pub regenwind: Vec4,
}

impl BildDaten {
    /// `schatten` bleibt leer, der Baustein Licht füllt die Stufen.
    #[must_use]
    #[expect(clippy::cast_precision_loss)]
    pub fn neu(
        kamera: &Kamera,
        vorher: Option<&Self>,
        sonne: Sonne,
        [breite, hoehe]: [u32; 2],
        nr: u32,
        zeit: f32,
        dt: f32,
    ) -> Self {
        let mass = Vec2::new(breite as f32, hoehe as f32);
        let ruhig = kamera.proj_sicht(mass.x / mass.y);
        let i = nr % 16 + 1;
        let versatz = Vec2::new(halton(i, 2), halton(i, 3)) - 0.5;
        let schieben =
            Mat4::from_translation((versatz * 2.0 / mass * Vec2::new(1.0, -1.0)).extend(0.0));
        let proj_sicht = schieben * ruhig;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let schritt = Schritt((f64::from(zeit) * SCHRITTE_PRO_SEKUNDE as f64).round() as u64);
        // Wie auf der Insel, bis das Spiel die Umgebung am Ort einträgt.
        let karte = Kartenwerte::von_welt(&gelaende::Umwelt::erde());
        Self {
            proj_sicht,
            proj_sicht_invers: proj_sicht.inverse(),
            proj_sicht_ruhig: ruhig,
            proj_sicht_vorher: vorher.map_or(ruhig, |v| v.proj_sicht_ruhig),
            schatten: [Mat4::IDENTITY; SCHATTEN_SICHTEN],
            auge_zeit: kamera.auge.extend(zeit),
            sonne_dt: sonne.richtung.extend(dt),
            aufloesung: Vec4::new(mass.x, mass.y, mass.x.recip(), mass.y.recip()),
            versatz_nr_schnitt: Vec4::new(
                versatz.x,
                versatz.y,
                nr as f32,
                if vorher.is_none() { 1.0 } else { 0.0 },
            ),
            // Bis der Baustein Licht entschieden hat, gilt jede Stufe als fällig.
            schatten_faellig: UVec4::new((1 << SCHATTEN_STUFEN) - 1, 0, 0, 0),
            wind: Wind::kueste(schritt).daten(),
            regen: Vec4::ZERO,
            nass: [Vec4::ZERO; crate::regen::KLASSEN],
            boden: Vec4::X * 0.5,
            regenkarte: Mat4::ZERO,
            pfuetzen: Vec4::ZERO,
            holz: Vec4::ZERO,
            moos: Vec4::splat(0.55),
            bereich: crate::bereich::Bereich::default().daten(),
            schwere_luft: karte.schwere_luft,
            meer: karte.meer,
            regenwind: Wind::kueste(schritt).daten() * Vec4::new(1.0, 1.0, 0.0, 0.0),
        }
    }

    /// Wird Schattenstufe `i` in diesem Bild gezeichnet?
    #[must_use]
    pub fn stufe_faellig(&self, i: usize) -> bool {
        self.schatten_faellig.x >> i & 1 == 1
    }

    /// Kommt in Schattenstufe `i` in diesem Bild [`crate::Schattenteil::Bewegt`] dran?
    #[must_use]
    pub fn bewegt_faellig(&self, i: usize) -> bool {
        self.schatten_faellig.y >> i & 1 == 1
    }
}

#[expect(clippy::cast_precision_loss)]
fn halton(mut i: u32, basis: u32) -> f32 {
    let (mut wert, mut teil) = (0.0, 1.0);
    while i > 0 {
        teil /= basis as f32;
        wert += teil * (i % basis) as f32;
        i /= basis;
    }
    wert
}

/// Ziele des Durchlaufs für feste Oberflächen, in dieser Reihenfolge.
pub struct BildPuffer {
    /// Grundfarbe linear in rgb (sRGB-kodiert gespeichert), Umgebungsverdeckung in a.
    pub farbe: Textur,
    /// Normale in Weltkoordinaten, oktaedrisch in rg.
    pub normale: Textur,
    /// Rauheit, Nässe, Durchscheinen, Materialkennung / 255.
    pub stoff: Textur,
    /// Bildverschiebung zum Vorbild in Bildbreiten und -höhen.
    pub bewegung: Textur,
    pub tiefe: Textur,
    /// `stoff` nach dem ersten Zug der Oberflächen, siehe
    /// [`crate::Oberflaeche::farbe_zeichnen`].
    pub stoff_vorab: Textur,
    /// Als Tiefe, welcher Zug des Bodens einen Bildpunkt zeichnet, siehe
    /// [`crate::Oberflaeche::farbe_verteilt`]
    pub zug: Textur,
    /// Welches Dreieck vorn liegt, siehe [`crate::kennung`].
    pub kennung: Textur,
}

impl BildPuffer {
    pub const KENNUNG: TextureFormat = TextureFormat::R32Uint;
    pub const FORMATE: [TextureFormat; 4] = [
        TextureFormat::Rgba8UnormSrgb,
        TextureFormat::Rg16Float,
        TextureFormat::Rgba8Unorm,
        TextureFormat::Rg16Float,
    ];

    #[must_use]
    pub fn neu(g: &Geraet, breite: u32, hoehe: u32) -> Self {
        let ziel = |name, format| Textur::ziel(g, name, breite, hoehe, format);
        Self {
            farbe: ziel("Farbe", Self::FORMATE[0]),
            normale: ziel("Normale", Self::FORMATE[1]),
            stoff: ziel("Stoff", Self::FORMATE[2]),
            bewegung: ziel("Bewegung", Self::FORMATE[3]),
            tiefe: ziel("Tiefe", TIEFE_FORMAT),
            zug: ziel("Bodenzug", TIEFE_FORMAT),
            kennung: ziel("Kennung", Self::KENNUNG),
            stoff_vorab: Textur::neu(
                g,
                "Stoff vorab",
                [breite, hoehe, 1],
                Self::FORMATE[2],
                grafik::wgpu::TextureUsages::TEXTURE_BINDING
                    | grafik::wgpu::TextureUsages::COPY_DST,
            ),
        }
    }
}

/// Alle Bilder, die durch die Durchläufe eines Bildes wandern.
pub struct Bildziele {
    /// Bildpunkte, in denen Oberflächen, Licht und Wasser rechnen.
    pub groesse: [u32; 2],
    /// Bildpunkte des fertigen Bilds. Grösser als `groesse`, wenn die zeitliche
    /// Glättung hochrechnet, sonst gleich.
    pub fertig_groesse: [u32; 2],
    pub puffer: BildPuffer,
    /// Beleuchtete Szene in cd/m² × Belichtung.
    pub hell: Textur,
    /// Stand von `hell` und Tiefe ohne Wasser, für Brechung und Spiegelung.
    pub hell_ohne_wasser: Textur,
    /// Flammen an der See gespiegelt, ein Viertel so breit und hoch. Ohne Feuer leer.
    pub flammenspiegel: Textur,
    pub tiefe_ohne_wasser: Textur,
    /// Ruhelage der vordersten Wasserfläche je Bildpunkt und ihre Tiefe. Das Netz
    /// schreibt beides vorab, damit die Farbe nur einmal je Bildpunkt entsteht.
    pub wasser_ruhe: Textur,
    pub wasser_tiefe: Textur,
    /// Fertiges Bild für Anzeige und Aufnahme.
    pub fertig: Textur,
}

impl Bildziele {
    pub const HELL: TextureFormat = TextureFormat::Rgba16Float;
    pub const FERTIG: TextureFormat = TextureFormat::Rgba8UnormSrgb;
    pub const WASSER_RUHE: TextureFormat = TextureFormat::Rg32Float;

    #[must_use]
    pub fn neu(g: &Geraet, groesse: [u32; 2]) -> Self {
        Self::hochgerechnet(g, groesse, groesse)
    }

    /// Rechnet in `groesse` und zeigt in `fertig_groesse`.
    #[must_use]
    pub fn hochgerechnet(g: &Geraet, groesse: [u32; 2], fertig_groesse: [u32; 2]) -> Self {
        use grafik::wgpu::TextureUsages as V;
        let [b, h] = groesse;
        let alles = V::RENDER_ATTACHMENT | V::TEXTURE_BINDING | V::COPY_SRC | V::COPY_DST;
        let hell = |name| Textur::neu(g, name, [b, h, 1], Self::HELL, alles | V::STORAGE_BINDING);
        Self {
            groesse,
            fertig_groesse,
            puffer: BildPuffer::neu(g, b, h),
            hell: hell("Hell"),
            hell_ohne_wasser: hell("Hell ohne Wasser"),
            flammenspiegel: Textur::neu(
                g,
                "Flammen im Wasser",
                [b.div_ceil(4), h.div_ceil(4), 1],
                Self::HELL,
                V::RENDER_ATTACHMENT | V::TEXTURE_BINDING,
            ),
            tiefe_ohne_wasser: Textur::neu(g, "Tiefe ohne Wasser", [b, h, 1], TIEFE_FORMAT, alles),
            wasser_ruhe: Textur::ziel(g, "Wasser Ruhelage", b, h, Self::WASSER_RUHE),
            wasser_tiefe: Textur::neu(g, "Wasser Tiefe", [b, h, 1], TIEFE_FORMAT, alles),
            fertig: Textur::ziel(
                g,
                "Fertig",
                fertig_groesse[0],
                fertig_groesse[1],
                Self::FERTIG,
            ),
        }
    }
}
