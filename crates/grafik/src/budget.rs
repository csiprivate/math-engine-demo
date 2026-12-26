//! Zu welchem Teil des Budgets eine gemessene Zeit oder ein Stück Kartenspeicher gehört
//! (docs/leistung.md). Was hier niemand kennt, steht im Protokoll unter «ohne Zuordnung»,
//! so fällt Neues auf.

use crate::Geraet;
use std::collections::BTreeMap;

/// Die Teile aus dem Plan `docs/recherche/leistung-und-speicher.md`, Abschnitt 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Teil {
    Boden,
    Pflanzen,
    Wasser,
    Licht,
    Himmel,
    Feuer,
    Bauten,
    Abschluss,
    Koerperschritt,
    Sandschritt,
    Wasserschritt,
    Spielstand,
    Ohne,
}

impl Teil {
    fn name(self) -> &'static str {
        match self {
            Self::Boden => "Boden, Sand, Fels",
            Self::Pflanzen => "Wald, Gras, Pflanzen",
            Self::Wasser => "Wasser",
            Self::Licht => "Licht, Schatten",
            Self::Himmel => "Himmel, Wolken, Regen",
            Self::Feuer => "Feuer, Rauch, Funken",
            Self::Bauten => "Schiffe, Bauten, lose Dinge",
            Self::Abschluss => "Abschluss, Anzeige, Bildziele",
            Self::Koerperschritt => "Schritt Körper",
            Self::Sandschritt => "Schritt Sand",
            Self::Wasserschritt => "Schritt Wasser",
            Self::Spielstand => "Spielstand",
            Self::Ohne => "ohne Zuordnung",
        }
    }
}

/// Dieser Abschnitt mischt mehrere Teile. Er zählt nach seinen feinen Zeiten.
const GEMISCHT: &str = "oberflaechen";
/// Was davon keine feine Zeit hat.
const REST: &str = "oberflaechen, Rest";

/// Abschnitte von [`crate::GpuMessung::abschnitt`].
fn abschnitt(name: &str) -> Teil {
    match name {
        "sand vorbereiten" | "land vorbereiten" | "fels vorbereiten" => Teil::Boden,
        "gras vorbereiten"
        | "wiese vorbereiten"
        | "zusätze vorbereiten"
        | "schritt gras"
        | "schritt saum"
        | "schritt wiese" => Teil::Pflanzen,
        "wasser" | "wasser vorbereiten" => Teil::Wasser,
        "beleuchten" | "schatten" => Teil::Licht,
        "himmel" | "regen" | "regenschleier" => Teil::Himmel,
        "flammen rechnen" | "flammen" | "flammen und rauch" | "rauch" | "glut" | "bodenglut"
        | "brandspuren" | "funken" | "staub" => Teil::Feuer,
        "holz vorbereiten" => Teil::Bauten,
        "abschluss" | "anzeige" | "wächter" => Teil::Abschluss,
        "schritt physik" | "schritt fels" | "schritt kiesel" => Teil::Koerperschritt,
        "schritt sand" => Teil::Sandschritt,
        "schritt wasser" => Teil::Wasserschritt,
        _ => Teil::Ohne,
    }
}

/// Teile der Oberflächen, siehe [`crate::teile::teil`]. `None` bei allem, was in einem
/// anderen Abschnitt liegt.
fn oberflaeche(name: &str) -> Option<Teil> {
    Some(match name {
        "sandlage" | "sanddecke" | "sanddecke farbe" | "sand" | "aushub" | "körner" | "fels"
        | "land" | "land kennung" => Teil::Boden,
        "gehölze" | "gehölze tiefe" | "gras" | "wiese" | "fundgut" => Teil::Pflanzen,
        "holz" | "bauteile" => Teil::Bauten,
        "nest" => Teil::Feuer,
        _ => return None,
    })
}

/// Wem Speicher gehört: nach der Datei, die ihn anlegte, sonst nach dem Namen.
fn speicher(name: &str, datei: Option<&str>) -> Teil {
    let datei = datei.unwrap_or_default().replace('\\', "/");
    let weg: Vec<_> = datei.split('/').collect();
    // Baut ein anderes Projekt die Engine mit, steht der ganze Weg davor.
    let paket = weg.iter().rposition(|w| *w == "src").unwrap_or(1);
    let (paket, letzte) = (weg[paket.saturating_sub(1)], weg.last().copied());
    match paket {
        "sand" | "fels" | "gelaende" | "landbild" | "stoffe" => Teil::Boden,
        "pflanzenbild" => Teil::Pflanzen,
        "wasser" => Teil::Wasser,
        "wetterbild" => Teil::Himmel,
        "feuerbild" => Teil::Feuer,
        "bauteilbild" => Teil::Bauten,
        "anzeige" => Teil::Abschluss,
        "physik" => Teil::Koerperschritt,
        "spielstand" => Teil::Spielstand,
        "licht" => match letzte.unwrap_or_default() {
            "himmel.rs" | "haufenfeld.rs" | "haufenform.rs" | "haufenkachel.rs" | "passat.rs"
            | "luft.rs" => Teil::Himmel,
            _ => Teil::Licht,
        },
        "szene" => match letzte.unwrap_or_default() {
            "bild.rs" => Teil::Abschluss,
            "bewuchs.rs" | "wiesenfeld.rs" | "kronen.rs" | "waldboden.rs" => Teil::Pflanzen,
            "licht.rs" | "lampen.rs" | "lichtraum.rs" => Teil::Licht,
            "uferfeld.rs" => Teil::Wasser,
            "regen.rs" => Teil::Himmel,
            "brandfeld.rs" => Teil::Feuer,
            _ if ["Wasser", "Schaum"].iter().any(|w| name.starts_with(w)) => Teil::Wasser,
            _ => Teil::Boden,
        },
        _ => unmittelbar(name),
    }
}

/// Grosses, das ohne die Helfer von [`Geraet`] entsteht.
fn unmittelbar(name: &str) -> Teil {
    // Das Licht legt viele Bilder paarweise an, sie heissen nach ihrem Zweck.
    let licht = [
        "Nahlicht",
        "Freie Richtung",
        "Flammen",
        "Sicht auf den Lichthof",
    ];
    if licht.iter().any(|w| name.starts_with(w)) {
        return Teil::Licht;
    }
    match name {
        "Kornmuster"
        | "Rauschmuster"
        | "Sandrelief"
        | "Nahfeld Neigungsstufen"
        | "Nahfeld Höhenstufen"
        | "Netzecken"
        | "Landecken"
        | "Landstücke"
        | "Stoffmuster"
        | "Neue Lage" => Teil::Boden,
        "Pflanzenindizes" | "Halmindizes" | "Fundgutindizes" | "Rinde" | "Waldrauschen"
        | "Laubkachel" | "Schnittecken" | "Schnittindizes" => Teil::Pflanzen,
        "Schaummuster" | "Würfelrauschen" | "Kaustik Ecken" | "Wassernetz Ecken" => Teil::Wasser,
        "Verlauf A" | "Verlauf B" | "Licht ohne Film" | "Offenheit" | "Sonnenmaske A"
        | "Sonnenmaske B" | "Glut" | "Schein hinab" | "Schein hinauf" | "Normale halb"
        | "Tiefe halb" | "Relief" => Teil::Licht,
        "Bauteilindizes" => Teil::Bauten,
        "Ladeband" | "Feine Zeitmarken" => Teil::Abschluss,
        _ => Teil::Ohne,
    }
}

#[derive(Default)]
struct Posten {
    ms: f64,
    bytes: u64,
    /// Woraus er besteht: Name und ms, Name und Bytes
    zeiten: Vec<(&'static str, f64)>,
    stuecke: BTreeMap<String, u64>,
}

/// Verteilt mittlere Zeiten je Bild und Belegungen auf die Teile. `fein` sind die Zeiten
/// in den Durchläufen, im Mittel über die Bilder, die so gemessen wurden.
fn verteilen(
    karte: &[(&'static str, f64)],
    fein: &[(&'static str, f64)],
    belegt: impl Iterator<Item = (String, Teil, u64)>,
) -> BTreeMap<Teil, Posten> {
    let mut alle = BTreeMap::<Teil, Posten>::new();
    let mut dazu = |teil, name, ms| {
        let p = alle.entry(teil).or_default();
        p.ms += ms;
        p.zeiten.push((name, ms));
    };
    for &(name, ms) in karte {
        if name != GEMISCHT {
            dazu(abschnitt(name), name, ms);
            continue;
        }
        let mut rest = ms;
        for &(name, ms) in fein {
            if let Some(teil) = oberflaeche(name) {
                dazu(teil, name, ms);
                rest -= ms;
            }
        }
        dazu(Teil::Ohne, REST, rest);
    }
    for (name, teil, bytes) in belegt {
        let p = alle.entry(teil).or_default();
        p.bytes += bytes;
        *p.stuecke.entry(name).or_default() += bytes;
    }
    alle
}

/// Darunter nennt eine Zeile keinen einzelnen Abschnitt, in ms. Gezählt ist er trotzdem.
pub const NENNENSWERT: f64 = 0.05;
/// Dasselbe für Speicher.
const NENNENSWERT_MIB: u64 = 32;

fn zeile(teil: Teil, mut p: Posten) -> String {
    p.zeiten.sort_by(|a, b| b.1.total_cmp(&a.1));
    let zeiten = (p.zeiten.iter().filter(|z| z.1.abs() >= NENNENSWERT))
        .map(|(name, ms)| format!("{name} {ms:.2}"));
    let mut stuecke: Vec<_> = p.stuecke.into_iter().collect();
    stuecke.sort_by_key(|s| std::cmp::Reverse(s.1));
    // Unbekanntes soll jemand zuordnen können, darum steht dort auch Kleines.
    let ab = if teil == Teil::Ohne {
        1
    } else {
        NENNENSWERT_MIB
    };
    let stuecke = (stuecke.iter().map(|(name, b)| (name, b >> 20)))
        .filter(|s| s.1 >= ab)
        .map(|(name, mib)| format!("{name} {mib} MiB"));
    let darin: Vec<_> = zeiten.chain(stuecke).collect();
    format!(
        "leistung/teil: {}: Karte {:.2} ms, {} MiB ({})",
        teil.name(),
        p.ms,
        p.bytes >> 20,
        darin.join(", ")
    )
}

/// Feine Zeiten ausserhalb der Oberflächen, etwa im Wasser und in den Schatten. Sie stecken
/// in ihren Abschnitten und zählen darum nicht noch einmal.
fn uebrige(fein: &[(&'static str, f64)]) -> Option<String> {
    let mut z = fein.to_vec();
    z.retain(|(name, ms)| oberflaeche(name).is_none() && *ms >= NENNENSWERT);
    z.sort_by(|a, b| b.1.total_cmp(&a.1));
    let namen: Vec<_> = (z.iter().map(|(name, ms)| format!("{name} {ms:.2}"))).collect();
    (!z.is_empty()).then(|| format!("leistung/darin: {}", namen.join(", ")))
}

/// Je Teil eine Zeile fürs Protokoll.
#[must_use]
pub fn zeilen(
    g: &Geraet,
    karte: &[(&'static str, f64)],
    fein: &[(&'static str, f64)],
) -> Vec<String> {
    let bericht = g.device.generate_allocator_report();
    let belegt = bericht.into_iter().flat_map(|b| b.allocations);
    let belegt = belegt.map(|a| {
        let teil = speicher(&a.name, g.herkunft(&a.name));
        (a.name, teil, a.size)
    });
    let alle = verteilen(karte, fein, belegt);
    let teile = alle.into_iter().map(|(teil, p)| zeile(teil, p));
    teile.chain(uebrige(fein)).collect()
}
