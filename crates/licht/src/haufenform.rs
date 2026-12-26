//! Formen der Haufenwolken, beim Anlegen auf dem Prozessor gerechnet.
//!
//! Jede Form besteht aus Kugeln in vier Grössen. Die kleineren sitzen auf den grösseren,
//! so entsteht der Blumenkohl ohne Rauschen. Abgelegt ist die Tiefe unter der Oberfläche
//! in m, bezogen auf eine Wolke von [`GROSS`] m Kante. Was mit dem Hauptkörper nicht
//! zusammenhängt, fällt weg, sonst schwebten lose Kügelchen daneben.

use glam::{IVec3, Vec3};
use std::f32::consts::TAU;

/// Kante, auf die sich alle Angaben in m beziehen.
pub const GROSS: f32 = 900.0;
/// Zellen einer Form entlang x, y und z.
pub const FORM: [usize; 3] = [96, 48, 96];
/// Saaten der Formen, unter sechzehn nach Augenschein ausgesucht: keine Würfel, keine
/// zwei getrennten Stücke, flache Unterseite.
const SAATEN: [u64; 8] = [2, 3, 7, 8, 11, 14, 15, 16];
pub const FORMEN: usize = SAATEN.len();
/// Kachel für die feinen Ränder, 96 m weit.
pub const RAND: usize = 64;
/// So viel liegt unter der Unterseite, als Anteil der Kante.
const UNTEN: f32 = 0.02;
/// Bereich der abgelegten Tiefe in m, wie in `passat.wgsl`.
const TIEF: [f32; 2] = [-48.0, 80.0];
const RAND_BEREICH: [f32; 2] = [-8.0, 72.0];

fn acht_bit(x: f32, [von, bis]: [f32; 2]) -> u8 {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = (((x - von) / (bis - von)).clamp(0.0, 1.0) * 255.0).round() as u8;
    b
}

struct Zufall(u64);
impl Zufall {
    #[expect(clippy::cast_precision_loss)]
    fn zahl(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / 16_777_216.0
    }
    fn um_null(&mut self) -> f32 {
        self.zahl() - 0.5
    }
}

#[expect(clippy::cast_precision_loss, clippy::cast_sign_loss)]
fn streuen(p: IVec3, saat: i32) -> Vec3 {
    let eins = |k: i32| {
        let mut h = (p.x.wrapping_mul(374_761_393)
            ^ p.y.wrapping_mul(668_265_263)
            ^ p.z.wrapping_mul(1_274_126_177)
            ^ (saat * 31 + k).wrapping_mul(-1_640_531_527)) as u32;
        h ^= h >> 15;
        h = h.wrapping_mul(0x85eb_ca6b);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
        (h >> 8) as f32 / 16_777_216.0
    };
    Vec3::new(eins(0), eins(1), eins(2))
}

/// 1 in der Mitte einer Zelle, am Rand dunkler. Kachelt nach `n` Zellen.
fn blase(p: Vec3, n: i32, saat: i32) -> f32 {
    let i = p.floor().as_ivec3();
    let mut d = 1.0_f32;
    for k in 0..27 {
        let z = i + IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
        let ort = z.as_vec3() + streuen(z.rem_euclid(IVec3::splat(n)), saat);
        d = d.min(ort.distance_squared(p));
    }
    1.0 - d.sqrt()
}
fn blasen(p: Vec3, n: i32, saat: i32) -> f32 {
    #[expect(clippy::cast_precision_loss)]
    let q = p * n as f32;
    let summe = blase(q * 2.0, 2 * n, saat) * 0.60
        + blase(q * 4.0, 4 * n, saat + 4) * 0.27
        + blase(q * 8.0, 8 * n, saat + 9) * 0.13;
    (summe - 0.2) / 0.55
}

/// Weiches Rauschen 0..1, kachelt nach `n` Zellen.
fn weich(p: Vec3, n: i32, saat: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    (0..8)
        .map(|k| {
            let e = IVec3::new(k & 1, k >> 1 & 1, k >> 2 & 1);
            let g = Vec3::select(e.cmpeq(IVec3::ONE), u, 1.0 - u).element_product();
            g * streuen((i.as_ivec3() + e).rem_euclid(IVec3::splat(n)), saat).x
        })
        .sum()
}
fn weich3(p: Vec3, n: i32, saat: i32) -> f32 {
    #[expect(clippy::cast_precision_loss)]
    let q = p * n as f32;
    weich(q, n, saat) * 0.5
        + weich(q * 2.0, 2 * n, saat + 1) * 0.3
        + weich(q * 4.0, 4 * n, saat + 2) * 0.2
}

/// Mitte und Halbmesser, die Kante der Wolke ist 1.
type Kugel = (Vec3, f32);

/// Alle Kugeln und die Scheiben, auf denen die Türme stehen. Die Scheiben geben die
/// ebene Unterseite.
#[expect(clippy::cast_precision_loss)]
fn kugeln(saat: u64) -> [Vec<Kugel>; 2] {
    let mut z = Zufall(saat * 7919 + 13);
    for _ in 0..9 {
        z.zahl();
    }
    let mut lage = Vec::new();
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let tuerme = 5 + (z.zahl() * 4.0) as usize;
    let (sin, cos) = (z.zahl() * TAU).sin_cos();
    let mut turm = Vec::new();
    for i in 0..tuerme {
        let t = (i as f32 + 0.5) / tuerme as f32 * 2.0 - 1.0;
        let x = t * 0.27 + z.um_null() * 0.07;
        let quer = z.um_null() * 0.30 * (1.0 - t * t * 0.5);
        // In der Mitte stehen die grossen.
        let mitte = 1.0 - t * t;
        let r = 0.060 + 0.040 * z.zahl() + 0.055 * z.zahl() * mitte;
        let ort = Vec3::new(x * cos - quer * sin, 0.0, x * sin + quer * cos);
        turm.push((ort, r));
        lage.push((ort + Vec3::Y * r * 0.35, r * 1.15));
        let hoch = r * (0.6 + (0.7 + 1.2 * mitte) * z.zahl());
        let mut neben = |weit: f32| Vec3::new(z.um_null() * weit, 0.0, z.um_null() * 0.05);
        let oben = ort + Vec3::Y * hoch + neben(0.05);
        lage.push((oben, r * 0.85));
        if z.zahl() < 0.55 * mitte {
            let ort = ort + Vec3::Y * (hoch + r * 0.9);
            let mut neben = |weit: f32| Vec3::new(z.um_null() * weit, 0.0, z.um_null() * 0.05);
            lage.push((ort + neben(0.07), r * 0.62));
        }
    }
    let mut fuss = Vec::new();
    for (ort, r) in turm {
        fuss.push((ort, r * (1.25 + 0.35 * z.zahl())));
        if z.zahl() < 0.6 {
            // Ein flacher Lappen neben dem Turm.
            let (sin, cos) = (z.zahl() * TAU).sin_cos();
            let g = r * (0.6 + 0.5 * z.zahl());
            let ort = ort + Vec3::new(cos, 0.0, sin) * r * (1.0 + 0.6 * z.zahl());
            fuss.push((ort, g * 1.2));
            lage.push((ort + Vec3::Y * 0.015, g));
        }
    }
    let mut alle = lage.clone();
    for (zahl, anteil) in [(11, 0.50), (9, 0.48), (8, 0.48)] {
        let mut neu = Vec::new();
        for (mitte, radius) in &lage {
            for _ in 0..zahl {
                let d = Vec3::new(z.um_null(), z.um_null(), z.um_null()) * 2.0;
                if !(0.01..1.0).contains(&d.length_squared()) {
                    continue;
                }
                let mut d = d.normalize();
                d.y = d.y * 0.8 + 0.25;
                let r = radius * anteil * (0.6 + 0.75 * z.zahl());
                let ort = *mitte + d.normalize() * radius * (0.98 - 0.12 * z.zahl());
                if ort.y > -0.01 {
                    neu.push((ort, r));
                }
            }
        }
        alle.extend(&neu);
        lage = neu;
    }
    // Samt Rand muss alles auf das Blatt passen, eine Schnittkante fiele sofort auf.
    let weite = |k: &Kugel| k.0.x.abs().max(k.0.z.abs()) + k.1;
    let weit = alle.iter().chain(&fuss).map(weite).fold(0.0, f32::max);
    let mass = (0.43 / weit).min(1.0);
    [alle, fuss].map(|l| l.into_iter().map(|(m, r)| (m * mass, r * mass)).collect())
}

/// Tiefe unter der Oberfläche in m, Zelle für Zelle.
#[expect(clippy::cast_precision_loss)]
fn form_rechnen(saat: u64, verbiegen: &[Vec3]) -> Vec<f32> {
    const BLOCK: usize = 4;
    let [kugeln, fuss] = kugeln(saat);
    let [nx, ny, nz] = FORM;
    let mitte = |x: usize, y: usize, z: usize| {
        Vec3::new(
            (x as f32 + 0.5) / nx as f32 - 0.5,
            (y as f32 + 0.5) / nx as f32 - UNTEN,
            (z as f32 + 0.5) / nz as f32 - 0.5,
        )
    };
    let mut werte = vec![0.0; nx * ny * nz];
    let halb = BLOCK as f32 * 0.5 / nx as f32;
    for bz in (0..nz).step_by(BLOCK) {
        for by in (0..ny).step_by(BLOCK) {
            for bx in (0..nx).step_by(BLOCK) {
                // Nur Kugeln, die in diesem Block überhaupt die äusserste sein können.
                let kern = [bx, by, bz].map(|b| b + BLOCK / 2);
                let ort = mitte(kern[0], kern[1], kern[2])
                    + verbiegen[kern[0] + nx * (kern[1] + ny * kern[2])];
                // Halbe Diagonale, dazu was sich die Verbiegung im Block ändert.
                let weit = halb * 2.2 + 0.02;
                let tiefe = |k: &(Vec3, f32)| k.1 - k.0.distance(ort);
                let beste = kugeln.iter().map(tiefe).fold(-9.0, f32::max);
                let nahe: Vec<_> = kugeln
                    .iter()
                    .filter(|k| tiefe(k) >= beste - 2.0 * weit)
                    .collect();
                for z in bz..bz + BLOCK {
                    for y in by..by + BLOCK {
                        for x in bx..bx + BLOCK {
                            let i = x + nx * (y + ny * z);
                            // Wirbel verbiegen die Kugeln, sonst erkennt man sie.
                            let p = mitte(x, y, z) + verbiegen[i];
                            let d = nahe.iter().map(|k| k.1 - k.0.distance(p));
                            let scheibe = fuss.iter().map(|(m, r)| {
                                let weg = (p - *m).with_y(0.0).length();
                                ((r - weg) * 0.8).min(0.065 - p.y)
                            });
                            werte[i] = d.chain(scheibe).fold(-1.0, f32::max) * GROSS;
                        }
                    }
                }
            }
        }
    }
    zusammenhalten(&mut werte);
    werte
}

/// Wie weit jede Zelle für alle Formen verschoben liest.
#[expect(clippy::cast_precision_loss)]
fn verbiegen() -> Vec<Vec3> {
    let [nx, ny, nz] = FORM;
    let eine = |i: usize| {
        let p = Vec3::new((i % nx) as f32, (i / nx % ny) as f32, (i / nx / ny) as f32);
        let p = p / nx as f32 * GROSS;
        let w = |weite: f32, saat: i32| weich3(p / weite, 3, saat) - 0.5;
        // Die Unterseite bleibt eben.
        let hoch = (p.y / 120.0).clamp(0.0, 1.0);
        Vec3::new(
            w(420.0, 3) * 70.0 + w(130.0, 23) * 26.0,
            (w(420.0, 43) * 50.0 + w(130.0, 63) * 22.0) * hoch,
            w(420.0, 83) * 70.0 + w(130.0, 103) * 26.0,
        ) / GROSS
    };
    let schicht = nx * ny;
    gleichzeitig(nz, |z| (z * schicht..(z + 1) * schicht).map(eine).collect())
}

/// Rechnet `zahl` Teile auf mehreren Kernen und reiht sie aneinander.
#[expect(
    clippy::disallowed_methods,
    reason = "Altbestand, Schritt 6: Formen der Wolken über `kern::aufgaben`"
)]
fn gleichzeitig<T: Send>(zahl: usize, teil: impl Fn(usize) -> Vec<T> + Sync) -> Vec<T> {
    let teil = &teil;
    let kerne = std::thread::available_parallelism().map_or(4, usize::from);
    let je = zahl.div_ceil(kerne);
    std::thread::scope(|s| {
        let laeufe: Vec<_> = (0..zahl)
            .step_by(je)
            .map(|ab| s.spawn(move || (ab..(ab + je).min(zahl)).flat_map(teil).collect::<Vec<_>>()))
            .collect();
        laeufe
            .into_iter()
            .flat_map(|l| match l.join() {
                Ok(werte) => werte,
                Err(fehler) => std::panic::resume_unwind(fehler),
            })
            .collect()
    })
}

/// Behält nur, was in der Tiefe mit dem grössten Stück zusammenhängt, samt drei Zellen
/// Saum. Alles andere rückt unter die Oberfläche.
#[expect(clippy::cast_precision_loss)]
fn zusammenhalten(werte: &mut [f32]) {
    let [nx, ny, _] = FORM;
    let schritte = [1, nx, nx * ny];
    // Unten nagen die Fetzen tiefer als oben die Blasen.
    let ab = |i: usize| {
        let hoehe = ((i / nx % ny) as f32 / nx as f32 - UNTEN) * GROSS;
        24.0 - 16.0 * (hoehe / 70.0).clamp(0.0, 1.0)
    };
    // Am Rand des Blatts steht nie Wolke, darum genügt ein Schritt ohne Randprüfung.
    let nachbarn = |i: usize| {
        schritte
            .into_iter()
            .flat_map(move |s| [i.checked_sub(s), Some(i + s)])
            .flatten()
            .filter(|j| *j < FORM.iter().product())
    };
    let mut stueck = vec![0_usize; werte.len()];
    let mut bestes = (0, 0);
    let mut nr = 0;
    for start in 0..werte.len() {
        if stueck[start] != 0 || werte[start] < ab(start) {
            continue;
        }
        nr += 1;
        let mut zahl = 0;
        let mut offen = vec![start];
        stueck[start] = nr;
        while let Some(i) = offen.pop() {
            zahl += 1;
            for j in nachbarn(i) {
                if stueck[j] == 0 && werte[j] >= ab(j) {
                    stueck[j] = nr;
                    offen.push(j);
                }
            }
        }
        bestes = bestes.max((zahl, nr));
    }
    let mut nah: Vec<bool> = stueck.iter().map(|s| *s == bestes.1 && nr > 0).collect();
    for _ in 0..3 {
        let vorher = nah.clone();
        for i in (0..nah.len()).filter(|i| vorher[*i]) {
            for j in nachbarn(i) {
                nah[j] = true;
            }
        }
    }
    for (w, nah) in werte.iter_mut().zip(nah) {
        if !nah {
            *w = w.min(-12.0);
        }
    }
}

/// Alle Formen übereinander entlang z, 8 Bit je Zelle.
pub fn formen() -> Vec<u8> {
    let verbiegen = verbiegen();
    gleichzeitig(FORMEN, |f| {
        let werte = form_rechnen(SAATEN[f], &verbiegen);
        werte.into_iter().map(|d| acht_bit(d, TIEF)).collect()
    })
}

/// Kachel für die feinen Ränder: Abzug in m, oben durch Blasen, unten durch Fetzen.
#[expect(clippy::cast_precision_loss)]
pub fn rand() -> Vec<[u8; 2]> {
    let zeile = |z: usize| {
        (0..RAND * RAND).map(move |i| {
            let p = Vec3::new((i % RAND) as f32, (i / RAND) as f32, z as f32) + 0.5;
            let p = p / RAND as f32;
            // Unter 8 m liegt nichts, der Strahl liefe darüber hinweg und das Bild griesste.
            let klein =
                (blase(p * 6.0, 6, 31) * 0.68 + blase(p * 12.0, 12, 35) * 0.32 - 0.2) / 0.55;
            let oben = (1.0 - blasen(p, 1, 5)) * 17.0 + (1.0 - klein) * 9.0 - 6.0;
            let unten = (weich3(p, 2, 2) * 1.4 - 0.2) * 70.0 - 6.0;
            [acht_bit(oben, RAND_BEREICH), acht_bit(unten, RAND_BEREICH)]
        })
    };
    gleichzeitig(RAND, |z| zeile(z).collect())
}
