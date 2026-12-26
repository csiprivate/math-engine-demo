//! Stofftabelle für die Grafikkarte.

use crate::{Stoff, alle};
use bytemuck::{Pod, Zeroable};

/// Entspricht `Stoffwerte` in `grund.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Stoffdaten {
    farbe_rauheit: [f32; 4],
    /// w: Weg des Lichts im Stoff in mm.
    zweit_tiefe: [f32; 4],
    /// w: Art der Nässe.
    nass: [f32; 4],
    /// w: 1 bei Metall.
    durchlicht_metall: [f32; 4],
    /// x: Grundmuster, y: Nummer des Stoffs, zw: tiefe und hohe Lage des Musters in
    /// m als Bits einer Gleitkommazahl.
    muster: [u32; 4],
}

impl From<&Stoff> for Stoffdaten {
    fn from(s: &Stoff) -> Self {
        let a = &s.aussehen;
        let [tief, hoch] = s.muster.spanne_mm();
        let vier = |[r, g, b]: [f32; 3], w| [r, g, b, w];
        Self {
            farbe_rauheit: vier(a.farbe.rgb, a.rauheit.start),
            zweit_tiefe: vier(a.zweit.rgb, a.tiefe_mm),
            nass: a.naesse.daten(),
            durchlicht_metall: vier(a.durchlicht, f32::from(u8::from(a.metall))),
            muster: [
                s.muster as u32,
                u32::from(s.id as u16),
                (0.001 * tief).to_bits(),
                (0.001 * hoch).to_bits(),
            ],
        }
    }
}

impl Stoffdaten {
    /// Derselbe Eintrag als Ausdruck im Shader, wo ein Stoff schon beim Übersetzen feststeht.
    #[must_use]
    pub fn wgsl(&self) -> String {
        let vier = |[x, y, z, w]: [f32; 4]| format!("vec4f({x:?}, {y:?}, {z:?}, {w:?})");
        let [a, b, c, d] = [
            self.farbe_rauheit,
            self.zweit_tiefe,
            self.nass,
            self.durchlicht_metall,
        ]
        .map(vier);
        let [m, nr, tief, hoch] = self.muster;
        format!("Stoffwerte({a}, {b}, {c}, {d}, vec4u({m}u, {nr}u, {tief}u, {hoch}u))")
    }
}

/// Alle Stoffe, der Platz ist die Nummer von [`StoffId`].
#[must_use]
pub fn tabelle() -> Vec<Stoffdaten> {
    alle().map(Into::into).collect()
}
