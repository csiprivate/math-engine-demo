//! Grundmuster für feste Oberflächen, dazu der Stoffkatalog aus [`stoffwerte`].
//!
//! Der Katalog kommt ohne Grafikkarte aus. Wer nur Werte braucht, nimmt
//! `stoffwerte` direkt. [`tabelle`] bringt das Aussehen auf die Grafikkarte.
//!
//! [`STOFFE_WGSL`] rechnet die Muster im Raum des Stoffs. Ein Schnitt zeigt
//! darum von selbst das Innere. Aufruf in einem Bildteil:
//!
//! 1. `StoffOrt` füllen: Ort und Normale im Stoff, Bildpunktgrösse in m, Saat,
//!    Alter, Nässe der Poren. Der Ort zählt ab dem Teil und nicht ab der Welt,
//!    sonst fehlen bei feinen Mustern die Nachkommastellen.
//! 2. `stoff_muster` für den Grundstoff, danach nach Bedarf `stoff_rost` und
//!    `stoff_bewuchs`. Jede Schicht dunkelt dabei nach ihrer eigenen Nässeart.
//! 3. `stoff_fertig` überträgt weggefiltertes Relief in die Rauheit.
//! 4. `stoff_normale` für das Relief.
//!
//! **Bildpunktgrösse.** Jedes Muster verschwindet, bevor eine Welle schmaler
//! als zwei Bildpunkte wird. Flecken und Linien gehen dabei in ihren
//! Flächenanteil über, die mittlere Farbe bleibt ungefähr gleich.
//!
//! **Übergang für `bauteilbild` und `fels`** (Vorschlag, dort ist nichts
//! geändert):
//!
//! 1. Neue Bauteile beziehen Farbe, Rauheit und Dichte aus dem Katalog. Ein
//!    `Stoffbild` lässt sich aus einem [`Stoff`] füllen, das Bild bleibt gleich.
//! 2. `bauteilbild::Muster` erhält einen Eintrag «Stoff», der `stoff_muster`
//!    ruft. Alte und neue Muster stehen nebeneinander, bis ein Blindvergleich
//!    entscheidet. Für Holz braucht `bauteile` zuerst die Lage im Stamm.
//! 3. `fels` übernimmt zuerst nur `stoff_bewuchs` und die Nässe, danach neue
//!    Gesteine über `gestein`. Granit, Sandstein und Basalt behalten ihre
//!    gebackenen Raummuster, sie sind schneller als Rauschen je Bildpunkt.
//! 4. `klang::Gestein` nimmt Dichte, Steifigkeit und `1 / verlust` als Güte aus
//!    dem Katalog, sobald eine Hörprobe die Werte bestätigt.
//! 5. Blankes Metall braucht eine eigene Kennung im Bildpuffer. Bis dahin
//!    zeigen Eisen und Kupfer nur ihre Beläge richtig.

pub mod laubkachel;
pub mod raummuster;

pub use laubkachel::Laubkachel;
pub use raummuster::Raummuster;
pub use stoffwerte::*;

/// Grundmuster. Braucht `szene::GEMEINSAM_WGSL` davor, dazu die beiden Bindungen
/// aus [`raummuster::bindungen_wgsl`], gefüllt mit [`Raummuster::bindungen`]. Alle Namen beginnen mit `stoff_`, `Stoff` oder
/// `STOFF_`.
pub const STOFFE_WGSL: &str = concat!(
    include_str!("wgsl/grund.wgsl"),
    include_str!("wgsl/tiefe.wgsl"),
    include_str!("wgsl/holz.wgsl"),
    include_str!("wgsl/rinde.wgsl"),
    include_str!("wgsl/stein.wgsl"),
    include_str!("wgsl/bau.wgsl"),
    include_str!("wgsl/metall.wgsl"),
    include_str!("wgsl/bewuchs.wgsl"),
    include_str!("wgsl/tuch.wgsl"),
    include_str!("wgsl/mauer.wgsl"),
    include_str!("wgsl/erdton.wgsl"),
    include_str!("wgsl/boden.wgsl"),
    include_str!("wgsl/moder.wgsl"),
    include_str!("wgsl/halmfarbe.wgsl"),
    include_str!("wgsl/wiese.wgsl"),
    include_str!("wgsl/zustand.wgsl"),
    include_str!("wgsl/muster.wgsl"),
    include_str!("wgsl/bauteil.wgsl"),
    include_str!("wgsl/film.wgsl"),
);

/// Ton feuchter Erde allein, für Krümel in der Luft. In [`STOFFE_WGSL`] schon enthalten.
pub const ERDTON_WGSL: &str = include_str!("wgsl/erdton.wgsl");

/// Farbe eines Grashalms allein, für Halme als Körper. In [`STOFFE_WGSL`] schon enthalten.
pub const HALMFARBE_WGSL: &str = include_str!("wgsl/halmfarbe.wgsl");

/// Grubenwand und Schüttung, `stoff_aushub`. Steht nach [`STOFFE_WGSL`] und nur in Shadern,
/// die Gegrabenes zeichnen: Aushub und Brand zusammen verteuerten im selben Shader auch
/// unberührten Boden um rund ein Drittel, gemessen mit `examples/kosten.rs`.
pub const AUSHUB_WGSL: &str = include_str!("wgsl/aushub.wgsl");

/// Kohle, Asche und Glut auf fertigem Boden, `stoff_brand_auf` und `stoff_brandglut`. Steht
/// nach [`STOFFE_WGSL`] und braucht [`AUSHUB_WGSL`] nicht.
pub const BRAND_WGSL: &str = include_str!("wgsl/brand.wgsl");

/// Bewuchs auf Fels am Meer, `stoff_kueste`, mit den Farben aus dem Katalog. Steht nach
/// [`STOFFE_WGSL`] und braucht `szene::FELDER_WGSL`.
#[must_use]
pub fn kueste_wgsl() -> String {
    let mut text = String::new();
    for (name, id) in [
        ("ALGE", StoffId::Rasenalge),
        ("POCKE", StoffId::Seepocke),
        ("KRUSTE", StoffId::SchwarzeKruste),
    ] {
        text += &format!(
            "const KUESTE_{name} = {};\n",
            Stoffdaten::from(stoff(id)).wgsl()
        );
    }
    text + include_str!("wgsl/kueste.wgsl")
}

const MUSTER_WGSL: &str = include_str!("wgsl/muster.wgsl");

/// Wie [`STOFFE_WGSL`], nur kennt `stoff_muster` allein die Nummern aus [`Muster`], zu
/// denen `welche` ja sagt. Jeder andere Stoff zeigt Farbe und Rauheit ohne Muster.
///
/// Der Treiber setzt alle Muster an jeder Stelle ein, die `stoff_muster` ruft. Mit dem
/// ganzen Katalog übersetzt er daran viele Sekunden.
#[must_use]
pub fn stoffe_wgsl_mit(welche: impl Fn(u32) -> bool) -> String {
    let kurz = nur_faelle(MUSTER_WGSL, |name| {
        let nummer = name.trim_end_matches('u').parse();
        welche(nummer.expect("Fälle in muster.wgsl sind Nummern"))
    });
    STOFFE_WGSL.replacen(MUSTER_WGSL, &kurz, 1)
}

/// Streicht aus WGSL jedes `case NAME:`, dessen Namen `behalten` ablehnt, mit seinem
/// Block. Er muss auf der Zeile des Namens beginnen und seine letzte allein füllen.
#[must_use]
pub fn nur_faelle(quelle: &str, behalten: impl Fn(&str) -> bool) -> String {
    let mut text = String::with_capacity(quelle.len());
    // Offene Klammern des Falls, der gerade wegfällt.
    let mut offen = 0;
    for zeile in quelle.split_inclusive('\n') {
        let name = (zeile.trim_start().strip_prefix("case ")).and_then(|r| r.split_once(':'));
        if offen == 0 && name.is_none_or(|(n, _)| behalten(n)) {
            text += zeile;
            continue;
        }
        offen += zeile.matches('{').count();
        offen -= zeile.matches('}').count();
    }
    text
}
