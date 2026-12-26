//! Boden, den strömendes Wasser aufnimmt, mitträgt und wieder ablegt. So bricht ein Damm.

use crate::rechnen::Kern;
use grafik::{Art, Geraet, wgpu, wgpu::TextureFormat};
use szene::{
    bereich::Streifen,
    felder::{Felder, WASSER_N},
};

/// Was der Abtrag vom groben Feld braucht, in der Reihenfolge der Bindungen ab 7.
pub struct Boden<'a> {
    pub puffer: [&'a wgpu::Buffer; 7],
    pub erde: &'a grafik::textur::Textur,
    pub flaeche: &'a grafik::textur::Textur,
    pub filter: &'a wgpu::Sampler,
}

pub struct Abtrag {
    /// Boden im Wasser je Wasserzelle, in nm Schichtdicke einer Bodenzelle.
    pub schweb: wgpu::Buffer,
    /// Änderung, die noch nicht verbucht ist. Zwischen zwei Schritten steht hier nur etwas,
    /// wenn das Wasser gerade eine schlafende Kachel erreicht.
    #[cfg_attr(not(test), expect(dead_code))]
    pub zu: wgpu::Buffer,
    /// Was das Meer mitnahm, 64 Bit.
    #[cfg_attr(not(test), expect(dead_code))]
    pub hinaus: wgpu::Buffer,
    gruppe: wgpu::BindGroup,
    abtragen: Kern,
    tragen: Kern,
    setzen: Kern,
    absinken: Kern,
    klaeren: Kern,
}

impl Abtrag {
    pub fn neu(g: &Geraet, f: &Felder, b: &Boden<'_>) -> Self {
        let zellen = |name| g.speicher(name, u64::from(WASSER_N * WASSER_N) * 4);
        let schweb = zellen("Schwebstoff");
        let zu = zellen("Schwebstoff unterwegs");
        let hinaus = g.speicher("Schwebstoff hinaus", 8);
        let einzel = TextureFormat::R32Float;
        let mut arten = vec![
            Art::Textur,
            Art::Filter,
            Art::Textur,
            Art::Textur,
            Art::FeldBeides(einzel),
            Art::FeldBeides(einzel),
            Art::Feld(einzel),
            Art::Schreiben,
            Art::Lesen,
            Art::Lesen,
            Art::Lesen,
            Art::Schreiben,
            Art::Lesen,
        ];
        arten.extend([Art::Schreiben; 4]);
        let layout = g.layout("Abtrag", &arten);
        let mut teile: Vec<wgpu::BindingResource<'_>> = vec![
            (&f.wasser).into(),
            wgpu::BindingResource::Sampler(b.filter),
            b.erde.into(),
            (&f.grund).into(),
            (&f.sand).into(),
            b.flaeche.into(),
            (&f.schwebstoff).into(),
        ];
        let eigene = [&schweb, &zu, &hinaus];
        teile.extend(
            b.puffer
                .into_iter()
                .chain(eigene)
                .map(|p| p.as_entire_binding()),
        );
        let gruppe = g.gruppe("Abtrag", &layout, &teile);
        let m = g.shader(
            "Abtrag",
            &[
                szene::GEMEINSAM_WGSL,
                include_str!("zone.wgsl"),
                &crate::sanddichte_wgsl(),
                include_str!("abtrag.wgsl"),
            ],
        );
        let [abtragen, tragen, setzen, absinken, klaeren] =
            ["abtragen", "tragen", "setzen", "absinken", "klaeren"]
                .map(|name| Kern::neu(g, &m, name, &[&layout]));
        Self {
            schweb,
            zu,
            hinaus,
            gruppe,
            abtragen,
            tragen,
            setzen,
            absinken,
            klaeren,
        }
    }

    /// Nach dem groben Feld im selben Schritt, mit dessen Liste wacher Kacheln.
    pub fn schritt(
        &self,
        d: &mut wgpu::ComputePass<'_>,
        nr: u32,
        (wandert, bereich): (u32, [u32; 2]),
        schwere: f32,
        argumente: &wgpu::Buffer,
    ) {
        let direkt = [
            nr,
            wandert,
            bereich[0],
            bereich[1],
            0,
            0,
            schwere.to_bits(),
            0,
        ];
        let kern = match nr % 4 {
            0 => return,
            2 => &self.abtragen,
            _ => &self.tragen,
        };
        for k in [kern, &self.setzen] {
            k.starten_nach(d, &[&self.gruppe], direkt, argumente, 0);
        }
    }

    /// Was in diesem Streifen schwebt, legt sich auf den Boden. `s` zählt Bodenzellen.
    pub fn absinken(&self, d: &mut wgpu::ComputePass<'_>, s: &Streifen) {
        let [x, z] = s.platz.to_array();
        let direkt = [0, 0, 0, 0, x, z, 0, 0];
        let zellen = s.groesse.to_array();
        self.absinken
            .starten(d, &[&self.gruppe], direkt, zellen.map(|n| n.div_ceil(8)));
        self.klaeren
            .starten(d, &[&self.gruppe], direkt, zellen.map(|n| n.div_ceil(16)));
    }
}
