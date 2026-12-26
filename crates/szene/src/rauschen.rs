//! Reproduzierbares Rauschen für die Erzeugung auf der CPU.

/// Streut drei ganze Zahlen zu einer gleichverteilten Zahl in 0..1.
#[must_use]
pub fn zufall(x: i32, y: i32, saat: u32) -> f32 {
    let mut h = saat ^ x.cast_unsigned().wrapping_mul(0x8da6_b343);
    h ^= y.cast_unsigned().wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    #[expect(clippy::cast_precision_loss)]
    let wert = (h >> 8) as f32 / 16_777_216.0;
    wert
}

/// Glattes Rauschen in -1..1 mit einer Wellenlänge von rund 1.
#[must_use]
pub fn rauschen(x: f32, y: f32, saat: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    #[expect(clippy::cast_possible_truncation)]
    let (ix, iy) = (x0 as i32, y0 as i32);
    let weich = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let ecke = |dx: i32, dy: i32, ax: f32, ay: f32| {
        let w = zufall(ix + dx, iy + dy, saat) * std::f32::consts::TAU;
        w.cos() * ax + w.sin() * ay
    };
    let (u, v) = (weich(fx), weich(fy));
    let oben = ecke(0, 0, fx, fy) * (1.0 - u) + ecke(1, 0, fx - 1.0, fy) * u;
    let unten = ecke(0, 1, fx, fy - 1.0) * (1.0 - u) + ecke(1, 1, fx - 1.0, fy - 1.0) * u;
    (oben * (1.0 - v) + unten * v) * std::f32::consts::SQRT_2
}

/// Überlagertes Rauschen, jede Lage halb so gross und halb so stark.
#[must_use]
pub fn lagen(x: f32, y: f32, anzahl: u32, saat: u32) -> f32 {
    let (mut summe, mut staerke, mut mass) = (0.0, 0.5, 1.0);
    for i in 0..anzahl {
        summe += staerke * rauschen(x * mass, y * mass, saat.wrapping_add(i * 101));
        staerke *= 0.5;
        mass *= 2.03;
    }
    summe
}
