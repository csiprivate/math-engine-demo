//! Seile und Tuch, die frei fallen, hängen, liegen und im Wind wehen.
//!
//! Punkte tragen die Masse, Bänder halten sie zusammen. Je Schritt fallen die Punkte erst
//! frei, dann rücken Bänder und Flächen sie zurecht, und ihr Tempo folgt aus dem Weg
//! (Müller und andere, «Position Based Dynamics», 2007). Damit sich eine lange Kette nicht
//! dehnt, kennt jeder Punkt auch den Weg bis zum nächsten Halt (Kim und andere, «Long Range
//! Attachments», 2012).
//!
//! Schwere, Luft, Wasser und feste Flächen kommen vom Aufrufer, siehe [`Umgebung`]. Hier
//! steht nichts über ein festes «oben».
//!
//! Was auf einer Fläche zur Ruhe kommt, schläft Punkt für Punkt und fährt mit ihr mit, ohne
//! zu rechnen. Ein Zipfel, der noch weht, hält darum nicht das ganze Tuch wach. Es weckt, was
//! an einem Punkt zieht, ihn durchtrennt, ihm die Fläche nimmt oder kippt, dazu Wasser und
//! stärkerer Wind.
//!
//! Vereinfacht: Lagen von Tuch und Seil stossen nicht aneinander, sie liegen nur
//! verschieden hoch. Was festhält, spürt keinen Zug.

use kern::raum::Vektor;

/// Wie oft die Bänder je Schritt nachgezogen werden.
const RUNDEN: usize = 6;
/// So weit voraus sucht ein Punkt nach Flächen, in m.
const SUCHT: f64 = 0.25;
/// So viele m bewegt er sich, bevor er wieder fragt: an einer Fläche und weitab davon.
/// Dazwischen gilt die Antwort von vorher, und die Fläche bewegt sich mit ihrem Träger.
const FRAGT: [f64; 2] = [0.05, 0.15];
/// Spätestens nach so vielen Schritten fragt er auch in Ruhe, denn eine Fläche kann
/// verbrennen.
const FRAGT_SPAETESTENS: usize = 64;
/// Strömt das Wasser schneller als das, in m/s, lässt es niemanden schlafen.
const STROEMT: f64 = 0.5;
/// Reibung auf festen Flächen [V].
const REIBUNG: f64 = 0.6;
/// Schneller als das wird kein Punkt, in m/s. Mehr wäre ein Fehler der Rechnung.
const SCHNELLSTENS: f64 = 40.0;
/// Wer so viele Schritte lang auf seiner Fläche nicht weiter als so viele m kommt, schläft.
const SCHLAEFT: (usize, f64) = (120, 0.015);
/// Jeden wievielten Schritt das für einen Punkt zählt.
const ZAEHLT: usize = 8;
/// Jeden wievielten Schritt ein schlafender Punkt nach Wind, Wasser und Fläche sieht.
const LAUSCHT: usize = 64;
/// So viele m über seine Länge hinaus darf ein Band an einem Schlafenden ziehen.
const ZERRT: f64 = 0.01;
/// So viel stärker als beim Einschlafen darf der Wind werden, in m/s.
const FRISCHT_AUF: f64 = 2.0;
/// So weit darf sich die Schwere seit dem Einschlafen neigen, als Sinus. Die Reibung hielte
/// mehr aus.
const KIPPT: f64 = 0.35;

/// Woraus etwas Weiches besteht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weichstoff {
    /// Masse je Angriffsfläche in kg/m²: bei Tuch je m², bei einem Seil je m Länge und
    /// Dicke.
    pub schwer: f64,
    /// Widerstandsbeiwert quer zur Fläche.
    pub widerstand: f64,
    /// Auftrieb unter Wasser als Vielfaches des Gewichts, über 1 schwimmt es.
    pub auftrieb: f64,
    /// Halbe Dicke in m, so weit bleibt die Mitte über festen Flächen.
    pub dick: f64,
}

/// Eine feste Fläche an einem Punkt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anlage {
    pub punkt: Vektor,
    /// Zeigt nach aussen, Länge 1.
    pub normale: Vektor,
    /// Tempo der Fläche.
    pub tempo: Vektor,
    /// Gehört sie zum Träger der Umgebung und bewegt sich mit ihm? Sonst steht sie fest.
    pub faehrt: bool,
}

/// Was von aussen auf etwas Weiches wirkt, je Ort in den Achsen des Aufrufers.
pub trait Umgebung {
    /// In m/s².
    fn schwere(&self, p: Vektor) -> Vektor;
    /// Tempo der Luft.
    fn wind(&self, p: Vektor) -> Vektor;
    /// Wie tief ein Ort unter Wasser liegt, in m, und das Tempo des Wassers. Darüber ist
    /// die Tiefe negativ.
    fn wasser(&self, p: Vektor) -> (f64, Vektor);
    /// Dichte der Luft und des Wassers in kg/m³. Ohne Luft ist die erste null.
    fn dichte(&self, p: Vektor) -> [f64; 2];
    /// Die nächste feste Fläche innerhalb von `weit`.
    fn flaeche(&self, p: Vektor, weit: f64) -> Option<Anlage>;
    /// Ein Ort in den Achsen des Trägers, auf dem es liegt, etwa eines Schiffs.
    fn hinein(&self, p: Vektor) -> Vektor {
        p
    }
    /// Der umgekehrte Weg.
    fn hinaus(&self, p: Vektor) -> Vektor {
        p
    }
}

/// Wie lange ein Punkt schon wo liegt.
#[derive(Clone, Copy, Debug, Default)]
struct Ruhe {
    /// In den Achsen des Trägers, wenn die Fläche fährt.
    ort: Vektor,
    faehrt: bool,
    schritte: usize,
    schlaeft: bool,
    /// Beim Einschlafen: Höhe über der Fläche in m, in Falten mehr als die Dicke, Wind gegen
    /// die Fläche in m/s, ob es nass war und wohin die Schwere
    /// zog, in den Achsen des Trägers.
    hoch: f64,
    wind: f64,
    nass: bool,
    schwere: Vektor,
}

/// Wo ein Punkt stand, als er nach Flächen fragte, fest und in den Achsen des Trägers, und
/// die Fläche samt einem Punkt darüber in denselben Achsen.
#[derive(Clone, Copy, Debug)]
struct Frage {
    fest: Vektor,
    im_traeger: Vektor,
    flaeche: [Vektor; 2],
}

/// Hält zwei Punkte zwischen `kurz` und `lang` Metern auseinander.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    a: usize,
    b: usize,
    kurz: f64,
    lang: f64,
    /// Trägt es das Ding, oder wehrt es sich nur gegen Knicke?
    traegt: bool,
}

/// Ein Seil oder ein Tuch.
#[derive(Clone, Debug)]
pub struct Weich {
    stoff: Weichstoff,
    ort: Vec<Vektor>,
    vorher: Vec<Vektor>,
    tempo: Vec<Vektor>,
    fest: Vec<bool>,
    /// Zuerst alle, die tragen.
    baender: Vec<Band>,
    /// So viele tragen.
    tragend: usize,
    anlage: Vec<Option<Anlage>>,
    /// Nächster Halt und Weg bis dorthin.
    leine: Vec<Option<(usize, f64)>>,
    leinen_alt: bool,
    /// Nachbarn, aus denen die Normale eines Tuchpunkts folgt. Leer bei einem Seil.
    kreuz: Vec<[usize; 4]>,
    ruhe: Vec<Ruhe>,
    /// Wann ein Punkt zuletzt nach Flächen fragte.
    gefragt: Vec<Option<Frage>>,
    takt: usize,
}

impl Weich {
    fn leer(stoff: Weichstoff, ort: Vec<Vektor>) -> Self {
        let zahl = ort.len();
        Self {
            stoff,
            vorher: ort.clone(),
            ort,
            tempo: vec![Vektor::NULL; zahl],
            fest: vec![false; zahl],
            baender: Vec::new(),
            tragend: 0,
            anlage: vec![None; zahl],
            leine: vec![None; zahl],
            leinen_alt: true,
            kreuz: Vec::new(),
            ruhe: vec![Ruhe::default(); zahl],
            gefragt: vec![None; zahl],
            takt: 0,
        }
    }

    fn band(&mut self, a: usize, b: usize, [kurz, lang]: [f64; 2], traegt: bool) {
        self.baender.push(Band {
            a,
            b,
            kurz,
            lang,
            traegt,
        });
    }

    /// Ein Seil durch diese Punkte. Es ist `lang` m lang, auch wenn die Punkte jetzt näher
    /// beisammen liegen.
    #[must_use]
    pub fn seil(stoff: Weichstoff, punkte: Vec<Vektor>, lang: f64) -> Self {
        let mut s = Self::leer(stoff, punkte);
        #[expect(clippy::cast_precision_loss)]
        let lang = lang / (s.ort.len().max(2) - 1) as f64;
        for i in 1..s.ort.len() {
            s.band(i - 1, i, [lang; 2], true);
        }
        // Ein Tau knickt nicht scharf.
        for i in 2..s.ort.len() {
            s.band(i - 2, i, [1.2 * lang, f64::INFINITY], false);
        }
        s.ordnen();
        s
    }

    /// Ein Tuch aus einem Raster von Punkten, `spalten` je Zeile. `da` nennt die Punkte, die
    /// es gibt, `lang` den Abstand zweier Punkte im glatten Tuch.
    #[must_use]
    pub fn tuch(
        stoff: Weichstoff,
        punkte: Vec<Vektor>,
        spalten: usize,
        da: &[bool],
        lang: impl Fn(usize, usize) -> f64,
    ) -> Self {
        let zeilen = punkte.len() / spalten.max(1);
        let mut t = Self::leer(stoff, punkte);
        let platz = |s: usize, z: usize| {
            (s < spalten && z < zeilen)
                .then_some(z * spalten + s)
                .filter(|i| da[*i])
        };
        for z in 0..zeilen {
            for s in 0..spalten {
                let Some(i) = platz(s, z) else {
                    t.fest[z * spalten + s] = true;
                    t.kreuz.push([z * spalten + s; 4]);
                    continue;
                };
                for n in [platz(s + 1, z), platz(s, z + 1)].into_iter().flatten() {
                    t.band(i, n, [lang(i, n); 2], true);
                }
                let schraeg = [
                    platz(s + 1, z + 1),
                    s.checked_sub(1).and_then(|s| platz(s, z + 1)),
                ];
                for n in schraeg.into_iter().flatten() {
                    let l = lang(i, n);
                    t.band(i, n, [0.75 * l, 1.06 * l], false);
                }
                for n in [platz(s + 2, z), platz(s, z + 2)].into_iter().flatten() {
                    t.band(i, n, [0.35 * lang(i, n), f64::INFINITY], false);
                }
                let oder = |n: Option<usize>| n.unwrap_or(i);
                t.kreuz.push([
                    oder(s.checked_sub(1).and_then(|s| platz(s, z))),
                    oder(platz(s + 1, z)),
                    oder(z.checked_sub(1).and_then(|z| platz(s, z))),
                    oder(platz(s, z + 1)),
                ]);
            }
        }
        t.ordnen();
        t
    }

    #[must_use]
    pub fn punkte(&self) -> &[Vektor] {
        &self.ort
    }

    /// Wo ein Punkt zwischen dem vorletzten (0) und dem letzten Schritt (1) steht.
    #[must_use]
    pub fn zwischen(&self, punkt: usize, anteil: f64) -> Vektor {
        self.vorher[punkt] + (self.ort[punkt] - self.vorher[punkt]) * anteil
    }

    /// Tempo aller Punkte beim Loslassen.
    pub fn anstossen(&mut self, tempo: impl Fn(Vektor) -> Vektor) {
        for (t, p) in self.tempo.iter_mut().zip(&self.ort) {
            *t = tempo(*p);
        }
    }

    /// Hält einen Punkt an einem Ort fest, der sich bewegen darf.
    pub fn halten(&mut self, punkt: usize, ort: Vektor) {
        self.leinen_alt |= !self.fest[punkt];
        self.fest[punkt] = true;
        self.wecken(punkt);
        self.vorher[punkt] = self.ort[punkt];
        self.ort[punkt] = ort;
    }

    pub fn loslassen(&mut self, punkt: usize) {
        self.leinen_alt |= self.fest[punkt];
        self.fest[punkt] = false;
    }

    /// Durchtrennt alle Bänder, für die `weg` gilt.
    pub fn trennen(&mut self, weg: impl Fn(usize, usize) -> bool) {
        let ruhe = &mut self.ruhe;
        let vorher = self.baender.len();
        self.baender.retain(|b| {
            let weg = weg(b.a, b.b);
            if weg {
                (ruhe[b.a], ruhe[b.b]) = Default::default();
            }
            !weg
        });
        if vorher != self.baender.len() {
            self.leinen_alt = true;
            self.ordnen();
        }
    }

    /// Wie viele Punkte gerade schlafen.
    #[must_use]
    pub fn schlafend(&self) -> usize {
        self.ruhe.iter().filter(|r| r.schlaeft).count()
    }

    fn wecken(&mut self, i: usize) {
        self.ruhe[i] = Ruhe::default();
    }

    /// Sieht nach, ob einen schlafenden Punkt etwas weckt.
    fn wird_wach(&self, i: usize, u: &impl Umgebung) -> bool {
        let (r, p) = (&self.ruhe[i], self.ort[i]);
        let Some(a) = u.flaeche(p, SUCHT) else {
            return true;
        };
        let (tief, stroemung) = u.wasser(p);
        let nass = tief > -self.stoff.dick;
        let stroemt = nass && (stroemung - a.tempo).laenge() > STROEMT;
        a.faehrt != r.faehrt
            || (p - a.punkt).punkt(a.normale) > r.hoch + 4.0 * self.stoff.dick + ZERRT
            || nass != r.nass
            || stroemt
            || (u.wind(p) - a.tempo).laenge() > r.wind + FRISCHT_AUF
            || richtung(u, p, r.faehrt).kreuz(r.schwere).laenge() > KIPPT
    }

    fn fragen(&mut self, i: usize, u: &impl Umgebung) {
        let p = self.ort[i];
        let a = u.flaeche(p, SUCHT);
        self.gefragt[i] = Some(Frage {
            fest: p,
            im_traeger: u.hinein(p),
            flaeche: a.map_or([Vektor::NULL; 2], |a| {
                [a.punkt, a.punkt + a.normale].map(|p| u.hinein(p))
            }),
        });
        self.anlage[i] = a;
    }

    /// Ob die letzte Antwort zur nächsten Fläche nicht mehr gilt. Sie gehört zum Träger oder
    /// zum festen Grund, darum zählt der Weg gegen beide.
    fn fragt(&self, i: usize, u: &impl Umgebung) -> bool {
        let Some(f) = self.gefragt[i] else {
            return true;
        };
        let p = self.ort[i];
        let gegen_grund = || (p - f.fest).laenge();
        let gegen_traeger = || (u.hinein(p) - f.im_traeger).laenge();
        let zu_weit = match &self.anlage[i] {
            Some(a) if a.faehrt => gegen_traeger() > FRAGT[0],
            Some(_) => gegen_grund() > FRAGT[0],
            None => gegen_grund() > FRAGT[1] || gegen_traeger() > FRAGT[1],
        };
        zu_weit || (i + self.takt).is_multiple_of(FRAGT_SPAETESTENS)
    }

    /// Weckt, woran ein Nachbar zieht, der nicht schläft.
    fn zerren(&mut self) {
        for b in &self.baender[..self.tragend] {
            let (a, c) = (self.ruhe[b.a].schlaeft, self.ruhe[b.b].schlaeft);
            if a != c && (self.ort[b.b] - self.ort[b.a]).laenge() > b.lang + ZERRT {
                self.ruhe[if a { b.a } else { b.b }] = Ruhe::default();
            }
        }
    }

    /// Zählt, wie lange ein wacher Punkt schon liegt, und lässt ihn einschlafen.
    fn einschlafen(&mut self, i: usize, u: &impl Umgebung) {
        let p = self.ort[i];
        let Some(a) = self.anlage[i] else {
            self.wecken(i);
            return;
        };
        let ort = if a.faehrt { u.hinein(p) } else { p };
        let r = &mut self.ruhe[i];
        if r.faehrt != a.faehrt || (ort - r.ort).laenge() > SCHLAEFT.1 {
            *r = Ruhe {
                ort,
                faehrt: a.faehrt,
                ..Ruhe::default()
            };
            return;
        }
        r.schritte += ZAEHLT;
        if r.schritte >= SCHLAEFT.0 {
            *r = Ruhe {
                ort,
                schlaeft: true,
                hoch: (p - a.punkt).punkt(a.normale).max(0.0),
                wind: (u.wind(p) - a.tempo).laenge(),
                nass: u.wasser(p).0 > -self.stoff.dick,
                schwere: richtung(u, p, a.faehrt),
                ..*r
            };
        }
    }

    fn ordnen(&mut self) {
        // Bleibt sonst in der Folge, sonst rechnete jede Fassung etwas anders.
        self.baender.sort_by_key(|b| !b.traegt);
        self.tragend = self.baender.partition_point(|b| b.traegt);
    }

    /// Kürzester Weg durch die Bänder zum nächsten Halt.
    fn leinen_legen(&mut self) {
        self.leinen_alt = false;
        self.leine.fill(None);
        let mut nachbarn = vec![Vec::new(); self.ort.len()];
        for b in self.baender.iter().filter(|b| b.traegt) {
            nachbarn[b.a].push((b.b, b.lang));
            nachbarn[b.b].push((b.a, b.lang));
        }
        let mut offen: std::collections::VecDeque<usize> = (0..self.ort.len())
            .filter(|i| self.fest[*i] && !nachbarn[*i].is_empty())
            .collect();
        for i in &offen {
            self.leine[*i] = Some((*i, 0.0));
        }
        while let Some(i) = offen.pop_front() {
            let Some((halt, weg)) = self.leine[i] else {
                continue;
            };
            for (n, lang) in &nachbarn[i] {
                let neu = weg + lang;
                if self.leine[*n].is_none_or(|(_, alt)| neu < alt - 1e-9) {
                    self.leine[*n] = Some((halt, neu));
                    offen.push_back(*n);
                }
            }
        }
    }

    fn normale(&self, i: usize) -> Option<Vektor> {
        let [a, b, c, d] = *self.kreuz.get(i)?;
        let n = (self.ort[b] - self.ort[a]).kreuz(self.ort[d] - self.ort[c]);
        let lang = n.laenge();
        (lang > 1e-9).then(|| n * (1.0 / lang))
    }

    /// Tempo nach `dt` in einem Medium dieser Dichte, das sich mit `stroemung` bewegt.
    fn bremsen(&self, i: usize, v: Vektor, stroemung: Vektor, dichte: f64, dt: f64) -> Vektor {
        let gegen = stroemung - v;
        // Tuch steht nur quer zu seiner Fläche im Wind, längs streift er vorbei.
        let quer = match self.normale(i) {
            Some(n) => n * gegen.punkt(n) + gegen * 0.03,
            None => gegen,
        };
        let k = 0.5 * dichte * self.stoff.widerstand / self.stoff.schwer * quer.laenge() * dt;
        v + quer * (k / (1.0 + k))
    }

    /// Ein Schritt von `dt` Sekunden. Vorher setzt der Aufrufer mit [`Self::halten`], wo die
    /// festen Punkte jetzt sind.
    pub fn schritt(&mut self, u: &impl Umgebung, dt: f64) {
        if self.leinen_alt {
            self.leinen_legen();
        }
        self.takt += 1;
        for i in 0..self.ort.len() {
            if self.fest[i] {
                self.tempo[i] = (self.ort[i] - self.vorher[i]) * (1.0 / dt);
                continue;
            }
            let p = self.ort[i];
            let r = self.ruhe[i];
            if r.schlaeft {
                if (i + self.takt).is_multiple_of(LAUSCHT) && self.wird_wach(i, u) {
                    self.wecken(i);
                } else {
                    self.vorher[i] = p;
                    self.ort[i] = if r.faehrt { u.hinaus(r.ort) } else { r.ort };
                    self.tempo[i] = (self.ort[i] - p) * (1.0 / dt);
                    continue;
                }
            }
            let (tief, stroemung) = u.wasser(p);
            let [luft, wasser] = u.dichte(p);
            // Halb eingetaucht trägt es halb.
            let nass = (0.5 + 0.5 * tief / self.stoff.dick.max(0.02)).clamp(0.0, 1.0);
            let schwere = u.schwere(p) * (1.0 - nass * self.stoff.auftrieb);
            let mut v = self.tempo[i] + schwere * dt;
            v = self.bremsen(i, v, u.wind(p), luft * (1.0 - nass), dt);
            if nass > 0.0 {
                v = self.bremsen(i, v, stroemung, wasser * nass, dt);
                // Auch längs der Fläche nimmt das Wasser mit.
                v += (stroemung - v) * (2.0 * nass * dt).min(1.0);
            }
            let schnell = v.laenge();
            if schnell > SCHNELLSTENS {
                v = v * (SCHNELLSTENS / schnell);
            }
            self.vorher[i] = p;
            self.ort[i] = p + v * dt;
            if self.fragt(i, u) {
                self.fragen(i, u);
            } else if let (Some(a), Some(f)) = (&mut self.anlage[i], &self.gefragt[i])
                && a.faehrt
            {
                let [punkt, darueber] = f.flaeche.map(|p| u.hinaus(p));
                a.tempo = (punkt - a.punkt) * (1.0 / dt);
                a.normale = darueber - punkt;
                a.punkt = punkt;
            }
        }
        self.zerren();
        let frei: Vec<bool> = (self.fest.iter().zip(&self.ruhe))
            .map(|(fest, r)| !fest && !r.schlaeft)
            .collect();
        if !frei.contains(&true) {
            return;
        }
        // Zwischen zwei Schlafenden gibt es nichts zurechtzurücken.
        let baender: Vec<usize> = (self.baender.iter().enumerate())
            .filter(|(_, b)| frei[b.a] || frei[b.b])
            .map(|(k, _)| k)
            .collect();
        let tragend = baender.partition_point(|k| *k < self.tragend);
        self.nachziehen(&baender, &frei);
        for _ in 1..RUNDEN {
            self.nachziehen(&baender[..tragend], &frei);
        }
        self.anlegen(&frei, dt);
        for i in (0..self.ort.len()).filter(|i| frei[*i]) {
            self.tempo[i] = (self.ort[i] - self.vorher[i]) * (1.0 / dt);
            if (i + self.takt).is_multiple_of(ZAEHLT) {
                self.einschlafen(i, u);
            }
        }
    }

    /// Rückt diese Bänder einmal zurecht. Nur freie Punkte geben nach.
    fn nachziehen(&mut self, baender: &[usize], frei: &[bool]) {
        for k in baender {
            let b = &self.baender[*k];
            let (frei_a, frei_b) = (frei[b.a], frei[b.b]);
            let weg = self.ort[b.b] - self.ort[b.a];
            let lang = weg.laenge();
            let soll = lang.clamp(b.kurz, b.lang.max(b.kurz));
            if soll == lang || lang < 1e-9 {
                continue;
            }
            // Knicke gibt der Stoff weich nach.
            let anteil = if b.traegt { 1.0 } else { 0.4 };
            let teilen = if frei_a && frei_b { 0.5 } else { 1.0 };
            let rueckt = weg * (anteil * teilen * (lang - soll) / lang);
            if frei_a {
                self.ort[b.a] += rueckt;
            }
            if frei_b {
                self.ort[b.b] = self.ort[b.b] - rueckt;
            }
        }
        for (i, frei) in frei.iter().enumerate() {
            let Some((halt, lang)) = self.leine[i].filter(|_| *frei) else {
                continue;
            };
            let weg = self.ort[i] - self.ort[halt];
            let weit = weg.laenge();
            if weit > lang {
                self.ort[i] = self.ort[halt] + weg * (lang / weit);
            }
        }
    }

    /// Hebt aus festen Flächen heraus, was darin steckt, und bremst es dort.
    fn anlegen(&mut self, frei: &[bool], dt: f64) {
        for (i, frei) in frei.iter().enumerate() {
            let Some(a) = self.anlage[i].filter(|_| *frei) else {
                continue;
            };
            // Lagen übereinander liegen verschieden hoch, sonst flimmerten sie ineinander.
            #[expect(clippy::cast_precision_loss)]
            let lage = self.stoff.dick * (1.0 + 2.0 * ((i * 7 % 11) as f64 / 11.0));
            let frei = (self.ort[i] - a.punkt).punkt(a.normale) - lage;
            if frei >= 0.0 {
                continue;
            }
            self.ort[i] += a.normale * -frei;
            // Reibung: höchstens so viel Weg, wie der Druck hergibt.
            let weg = self.ort[i] - self.vorher[i] - a.tempo * dt;
            let quer = weg - a.normale * weg.punkt(a.normale);
            let gleitet = quer.laenge();
            let haelt = REIBUNG * -frei;
            // Fast ruhend haftet es ganz.
            let bremst = if gleitet <= haelt.max(0.02 * dt) {
                1.0
            } else {
                haelt / gleitet
            };
            self.ort[i] = self.ort[i] - quer * bremst;
        }
    }
}

/// Wohin die Schwere an einem Ort zieht, Länge 1, auf Wunsch in den Achsen des Trägers.
fn richtung(u: &impl Umgebung, p: Vektor, im_traeger: bool) -> Vektor {
    let g = u.schwere(p);
    let g = if im_traeger {
        u.hinein(p + g) - u.hinein(p)
    } else {
        g
    };
    g * (1.0 / g.laenge().max(1e-9))
}
