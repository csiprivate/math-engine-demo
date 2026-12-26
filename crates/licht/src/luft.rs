//! Lufthülle und Wetter: Stoffwerte, Sonne am Boden, eigene Werte der Shader.
//!
//! Mie und die Höhenprofile folgen Hillaire 2020. Gerechnet wird einfarbig bei
//! 610, 545 und 450 nm, dort gilt das Abklingen exakt. Die Matrix
//! [`BAND_NACH_SRGB`] macht aus den drei Werten sRGB. Wellenlängen und Matrix sind
//! an eine Rechnung mit 48 Wellenlängen angepasst (gemessenes Sonnenspektrum,
//! Ozonquerschnitte, Normalbeobachter 1931), über 24 Kombinationen aus Dunst und
//! Sonnenhöhe von 60° bis -3°. Mittlere Abweichung 0,75 % statt 4 % mit
//! unmittelbar gerechneten sRGB-Kanälen, die tiefe Sonne und Horizont zu grün
//! zeigten. Weiss ist die Sonne ausserhalb der Luft.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3, Vec4};

const ERDE: f32 = 6360.0;
const LUFT: f32 = 100.0;
/// Beleuchtungsstärke der Sonne ausserhalb der Luft in lx. Weiss, der
/// Weissabgleich liegt damit auf der ungefilterten Sonne.
pub const SONNE_AUSSEN: f32 = 128_000.0;
/// Wie in `luft.wgsl`.
const DUNST_FARBE: Vec3 = Vec3::new(0.883, 1.011, 1.272);
/// Von den drei Wellenlängen nach sRGB, spaltenweise. Die Zeilen haben die Summe 1.
pub const BAND_NACH_SRGB: Mat3 = Mat3::from_cols(
    Vec3::new(1.6138, -0.0884, -0.0179),
    Vec3::new(-0.6845, 1.1197, -0.0729),
    Vec3::new(0.0707, -0.0312, 1.0908),
);
/// Vollmond gegen Sonne, 14 Grössenklassen.
pub const MOND: f32 = 2.5e-6;
/// Sinus der Sonnenhöhe, unter dem der Mond die Führung übernimmt (-4°). Dort erreicht
/// die Sonne weder den Boden noch die Schleierwolken, der Wechsel fällt nicht auf.
const MOND_AB: f32 = -0.07;

/// Der Vollmond steht der Sonne ungefähr gegenüber. Er zieht etwas neben ihrer Bahn, wie
/// es der wirkliche mit bis zu 5° tut.
#[must_use]
pub fn mond(sonne: Vec3) -> Vec3 {
    let quer = Vec3::Y.cross(sonne).normalize_or(Vec3::X);
    (quer * 0.08 - sonne).normalize()
}

/// Mond und Sterne für dieses Bild, siehe `wetter::mond`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nachthimmel {
    pub mond: Vec3,
    /// 0 Neumond, 0,5 Vollmond.
    pub phase: f32,
    /// Achsen des Sternhimmels: Frühlingspunkt, 90° östlich davon, Nordpol.
    pub sterne: [Vec3; 3],
}

impl Nachthimmel {
    /// Vollmond ohne Kalender, für Prüfstände.
    #[must_use]
    pub fn gegenueber(sonne: Vec3) -> Self {
        Self {
            mond: mond(sonne),
            phase: 0.5,
            sterne: [Vec3::X, Vec3::Y, Vec3::Z],
        }
    }

    /// Stärke gegen den Vollmond. Ein Halbmond gibt nur rund ein Zehntel, denn seine
    /// Krater werfen Schatten.
    #[must_use]
    pub fn staerke(&self) -> f32 {
        (0.5 - 0.5 * (self.phase * std::f32::consts::TAU).cos()).powf(3.4)
    }
}

/// Ob bei diesem Sonnenstand der Mond die Schatten wirft.
#[must_use]
pub fn mond_fuehrt(sonne: Vec3) -> bool {
    sonne.y < MOND_AB
}

/// Halber Winkel der Sonnenscheibe im Bogenmass (0,2665°).
pub const SONNE_WINKEL: f32 = 0.004_651;

/// Was sich am Himmel einstellen lässt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wetter {
    /// Streuung des Meeresdunsts am Boden je km. 0,02 ist sehr klar, 0,3 diesig.
    pub dunst: f32,
    /// Teil von `dunst`, der aus Meersalz besteht. Er trübt grau statt gelblich.
    pub salz: f32,
    /// Gischt über den Dunst hinaus je km am Boden. Im Sturm zeichnet sie das
    /// Wetterbild als Schleier, hier nimmt sie der Sonne ihr Licht.
    pub gischt: f32,
    /// Menge der Schleierwolken, 0 wolkenlos, 1 deutlich sichtbar.
    pub wolken: f32,
    /// Höhenwind in m/s entlang x und z.
    pub wind: [f32; 2],
    /// Prüfhimmel: überall gleiche Leuchtdichte in cd/m², keine Sonne.
    pub gleichhimmel: Option<f32>,
    /// Dicht bedeckter Himmel nach CIE ohne Sonne, Leuchtdichte im Zenit in cd/m². Zum
    /// Horizont hin fällt sie auf ein Drittel. Geht `gleichhimmel` vor.
    pub bedeckt: Option<f32>,
}

impl Wetter {
    /// Leuchtdichte im Zenit, wenn ein vorgegebener Himmel die Luft ersetzt.
    fn vorgabe(&self) -> Option<f32> {
        self.bedeckt.or(self.gleichhimmel)
    }
}

impl Default for Wetter {
    fn default() -> Self {
        Self {
            dunst: 0.06,
            salz: 0.0,
            gischt: 0.0,
            wolken: 0.55,
            wind: [14.0, 5.0],
            gleichhimmel: None,
            bedeckt: None,
        }
    }
}

/// Entspricht `Eigen` in `luft.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Eigen {
    pub rayleigh: Vec4,
    pub mie: Vec4,
    pub dunst: Vec4,
    pub ozon: Vec4,
    pub sonne: Vec4,
    pub wolken: Vec4,
    pub lauf: Vec4,
    pub ende: Vec4,
    pub passat: Vec4,
    pub kamera: Vec4,
    pub gischt: Vec4,
    pub neben: Vec4,
    pub sterne: [Vec4; 3],
    pub pruefen: Vec4,
}

impl Eigen {
    /// Nur Stoffwerte und Sonne, die Laufwerte setzt `Licht` je Bild.
    #[must_use]
    pub fn neu(w: &Wetter) -> Self {
        let sonne = if w.vorgabe().is_some() {
            Vec3::ZERO
        } else {
            Vec3::splat(SONNE_AUSSEN)
        };
        Self {
            rayleigh: Vec4::new(8.896e-3, 14.075e-3, 30.843e-3, 8.0),
            mie: Vec4::new(3.996e-3, 4.44e-3, 1.2, 0.8),
            dunst: Vec4::new(w.dunst, w.dunst * 1.03, 0.9, 0.87),
            ozon: Vec4::new(
                2.314e-3,
                1.768e-3,
                0.124e-3,
                if w.bedeckt.is_some() { 1.0 } else { 0.0 },
            ),
            sonne: sonne.extend(1.0),
            wolken: Vec4::new(w.wolken, 0.0, 0.0, 8.5),
            lauf: Vec4::new(0.0, w.vorgabe().unwrap_or(0.0), 0.0, 0.0),
            ende: Vec4::ZERO,
            passat: Vec4::ZERO,
            kamera: Vec4::ZERO,
            gischt: Vec4::new(0.0, 0.0, 0.0, (w.salz / w.dunst.max(1e-6)).clamp(0.0, 1.0)),
            neben: Vec4::ZERO,
            sterne: [Vec4::ZERO; 3],
            pruefen: Vec4::ZERO,
        }
    }

    /// Andere Luft im laufenden Bild. Die Belichtung des letzten Bilds bleibt, denn
    /// Verlauf, Sonden und Messung tragen sie noch. Ohne sie blitzt jedes Bild auf, in
    /// dem jemand am Wetter dreht.
    #[must_use]
    pub fn umgestellt(&self, w: &Wetter) -> Self {
        let neu = Self::neu(w);
        // Nur was am Wetter hängt. Neue Felder behalten so von selbst ihren Wert.
        Self {
            rayleigh: neu.rayleigh,
            mie: neu.mie,
            dunst: neu.dunst,
            ozon: neu.ozon,
            sonne: neu.sonne.truncate().extend(self.sonne.w),
            wolken: neu.wolken,
            gischt: self.gischt.truncate().extend(neu.gischt.w),
            lauf: self.lauf.with_y(neu.lauf.y),
            ..*self
        }
    }

    fn verlust(&self, h: f32) -> Vec3 {
        self.rayleigh.truncate() * (-h / self.rayleigh.w).exp()
            + Vec3::splat(self.mie.y * (-h / self.mie.z).exp())
            + DUNST_FARBE.lerp(Vec3::ONE, self.gischt.w) * self.dunst.y * (-h / self.dunst.z).exp()
            + self.ozon.truncate() * (1.0 - (h - 25.0).abs() / 15.0).max(0.0)
    }

    /// Durchlass von der Höhe `h` in km bis zum Rand der Luft, `mu` ist der
    /// Sinus der Höhe über dem Horizont. Je Wellenlänge, nicht in sRGB.
    #[must_use]
    pub fn durchlass(&self, h: f32, mu: f32) -> Vec3 {
        let (r, h, mu) = (f64::from(ERDE), f64::from(h), f64::from(mu));
        let kante = r + f64::from(LUFT);
        let weg = -(r + h) * mu
            + (kante * kante - (r + h) * (r + h) * (1.0 - mu * mu))
                .max(0.0)
                .sqrt();
        let mut tau = Vec3::ZERO;
        let mut vorher = 0.0;
        for k in 1..=400 {
            let t = weg * (f64::from(k) / 400.0).powi(2);
            let m = 0.5 * (t + vorher);
            let hoehe = ((r + h).powi(2) + m * m + 2.0 * (r + h) * m * mu).sqrt() - r;
            #[expect(clippy::cast_possible_truncation)]
            let (hoehe, teil) = (hoehe as f32, (t - vorher) as f32);
            tau += self.verlust(hoehe.max(0.0)) * teil;
            vorher = t;
        }
        (-tau).exp()
    }

    /// Dieselbe Luft unter einer anderen Quelle, `aussen` in lx ausserhalb der Luft.
    #[must_use]
    pub fn mit_sonne(mut self, aussen: Vec3) -> Self {
        self.sonne = aussen.extend(self.sonne.w);
        self
    }

    /// Sonne senkrecht zum Strahl auf Meereshöhe in lx je Farbkanal.
    #[must_use]
    pub fn sonne_am_boden(&self, sonne: Vec3) -> Vec3 {
        let ueber_rand = ((sonne.y / SONNE_WINKEL + 1.0) * 0.5).clamp(0.0, 1.0);
        self.sonne.truncate()
            * (BAND_NACH_SRGB * self.durchlass(0.002, sonne.y.max(0.0))).max(Vec3::ZERO)
            * (ueber_rand * ueber_rand * (3.0 - 2.0 * ueber_rand))
    }
}

/// Höhe in km, in der die Gischt auf ein e-tel ausdünnt, wie `GISCHT_KM` im Wetterbild.
const GISCHT_HOCH: f32 = 0.04;

/// Durchlass der Gischt für die Sonne und Anteil, der daneben gestreut am Boden ankommt.
/// Tropfen streuen stark nach vorn und schlucken fast nichts.
#[must_use]
pub fn durch_gischt(je_km: f32, sonne_y: f32) -> [f32; 2] {
    let tau = je_km * GISCHT_HOCH / sonne_y.max(0.05);
    let gerade = (-tau).exp();
    let alles = 1.0 / (1.0 + 0.75 * (1.0 - 0.85) * tau);
    [gerade, (alles - gerade).max(0.0)]
}
/// Grundbelichtung bei EV 2
const NACHTS: f32 = 1.0 / (1.2 * 4.0);

/// Grundbelichtung aus der Lichtmenge am Boden. Sie hält die gespeicherten
/// Werte im Bereich von `Rgba16Float`. Die Feinanpassung an das Bild rechnet
/// der Abschluss.
///
/// Bei Nacht endet sie bei EV 2: Eine Flamme mit 20 000 cd/m² und der Sand daneben
/// müssen neben dem Sternenlicht Platz haben. Den Rest regelt das Auge.
#[must_use]
pub fn grundbelichtung(sonne_boden: Vec3, richtung: Vec3, gleichhimmel: Option<f32>) -> f32 {
    if let Some(l) = gleichhimmel {
        return (0.5 / l.max(1e-3)).min(NACHTS);
    }
    let gruen = Vec3::new(0.2126, 0.7152, 0.0722);
    // Der klare Himmel gibt grob ein Zehntel dessen, was die Luft der Sonne nimmt,
    // auch wenn die Sonne schon unter dem Horizont steht.
    let direkt = sonne_boden.dot(gruen) * (0.35 + 0.65 * richtung.y.max(0.0));
    let himmel = 14_000.0 * ((richtung.y + 0.10) / 0.35).clamp(1e-4, 1.0).powi(2);
    (2.6 / (direkt + himmel)).min(NACHTS)
}
