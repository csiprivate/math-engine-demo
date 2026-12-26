
// --- Auswahl ------------------------------------------------------------------

// Oberflaeche eines Stoffs, schon nass nach `o.nass`. Nummern wie `Muster` in
// stoff.rs. `stoffe_wgsl_mit` streicht Faelle, darum steht jeder auf eigenen Zeilen.
fn stoff_muster(s: Stoffwerte, o: StoffOrt) -> StoffFlaeche {
    let farbe = s.farbe_rauheit.rgb;
    let zweit = s.zweit_tiefe.rgb;
    let rauheit = s.farbe_rauheit.a;
    let metall = s.durchlicht_metall.w;
    var f: StoffFlaeche;
    switch s.muster.x {
        case 0u: { f = stoff_koernig(o, farbe, zweit, rauheit); }
        case 1u: { f = stoff_holz(o, farbe, zweit, rauheit, STOFF_EICHE); }
        case 2u: { f = stoff_holz(o, farbe, zweit, rauheit, STOFF_KIEFER); }
        case 3u: { f = stoff_holz(o, farbe, zweit, rauheit, STOFF_TROPENHOLZ); }
        case 4u: { f = stoff_palmholz(o, farbe, zweit, rauheit); }
        case 5u: { f = stoff_borke(o, farbe, zweit, rauheit, STOFF_RIPPEN); }
        case 6u: { f = stoff_borke(o, farbe, zweit, rauheit, STOFF_PLATTEN); }
        case 7u: { f = stoff_rinde_glatt(o, farbe, zweit, rauheit); }
        case 8u: { f = stoff_korallenkalk(o, farbe, zweit, rauheit); }
        case 9u: { f = stoff_stricklava(o, farbe, zweit, rauheit); }
        case 10u: { f = stoff_blasenstein(o, farbe, zweit, rauheit); }
        case 11u: { f = stoff_putz(o, farbe, zweit, rauheit); }
        case 12u: { f = stoff_moertel(o, farbe, zweit, rauheit); }
        // Rost und Gruenspan saugen, das Metall darunter nicht.
        case 13u: { return stoff_eisen(o, farbe, rauheit, metall, 1.0); }
        case 14u: { return stoff_kupfer(o, farbe, zweit, rauheit, metall, 1.0); }
        // Loser Belag als eigener Stoff: dasselbe Muster ohne blankes Metall.
        case 18u: {
            let unten = StoffFlaeche(zweit, rauheit, 0.0, 0.0, 0.0);
            return stoff_rost(unten, o, mix(0.45, 0.75, o.alter), 0.5);
        }
        case 19u: {
            var alt = o;
            alt.alter = mix(0.85, 1.0, o.alter);
            return stoff_kupfer(alt, vec3f(0.090, 0.040, 0.025), vec3f(0.090, 0.040, 0.025), rauheit, 0.0, 1.0);
        }
        case 20u: { return stoff_eisen(o, farbe, rauheit, metall, 0.0); }
        case 21u: { return stoff_kupfer(o, farbe, zweit, rauheit, metall, 0.0); }
        case 15u: { f = stoff_holz(o, farbe, zweit, rauheit, STOFF_GRAUHOLZ); }
        case 16u: { f = stoff_holz(o, farbe, zweit, rauheit, STOFF_TREIBHOLZ); }
        case 17u: { f = stoff_palmstamm(o, farbe, zweit, rauheit); }
        case 22u: { f = stoff_tauwerk(o, farbe, zweit, rauheit); }
        case 23u: { f = stoff_segeltuch(o, farbe, zweit, rauheit); }
        case 24u: { f = stoff_leder(o, farbe, zweit, rauheit); }
        case 25u: { f = stoff_palmdach(o, farbe, zweit, rauheit); }
        case 26u: { f = stoff_ziegel(o, farbe, zweit, rauheit); }
        case 27u: { f = stoff_mauer(o, farbe, zweit, rauheit, 0); }
        case 28u: { f = stoff_mauer(o, farbe, zweit, rauheit, 1); }
        case 29u: { f = stoff_mauer(o, farbe, zweit, rauheit, 2); }
        case 30u: { f = stoff_granit(o, farbe, zweit, rauheit); }
        case 31u: { f = stoff_basalt(o, farbe, zweit, rauheit); }
        // Boeden und Sande werden nach eigener Regel nass, Laub auch glaenzend.
        case 32u: { return stoff_boden(o, StoffBoden(0.0, 0.70, 0.30, 0.003, 0.0, 0.0)); }
        case 33u: { return stoff_boden(o, StoffBoden(0.0, 0.02, 1.00, 0.003, 0.0, 0.0)); }
        case 34u: { return stoff_boden(o, StoffBoden(0.0, 0.60, 0.40, 0.003, 1.0, 0.0)); }
        case 35u: { return stoff_sand(o, StoffSand(0.0, 0.35, 0.0006, STOFF_KORALLE)); }
        case 36u: { return stoff_sand(o, StoffSand(1.0, 0.05, 0.0006, STOFF_KORALLE)); }
        case 37u: { return stoff_sand(o, StoffSand(0.0, 1.00, 0.0020, STOFF_KORALLE)); }
        case 38u: { f = stoff_kiesel(o, farbe, zweit, rauheit, step(2.0 * farbe.b, farbe.r)); }
        case 39u: { return stoff_pyrit(o, farbe, zweit, rauheit); }
        default: { f = StoffFlaeche(farbe, rauheit, 0.0, metall, 0.0); }
    }
    f.farbe = stoff_nass(s, f.farbe, o.nass);
    return f;
}
