// Schleier aus Regen und Gischt zwischen dem Auge und einem Ort. Setzt `gemeinsam.wgsl` und
// `licht.wgsl` voraus.
//
// Das ganze Bild bekommt ihn nach seiner Tiefe. Was danach durchscheinend darueber kommt,
// Flammen, Rauch, Staub, Glut und Funken, daempft sich hiermit selbst nach seiner eigenen
// Entfernung. Sonst deckte der Schleier vor dem Himmel zu, was nah davor brennt.

// Hoehe der Wolken, aus denen es regnet, in km.
const WOLKE_KM = 0.6;
// So viel Salzdunst je km traegt schon die Luft des Himmels, wie `LUFT_TRAEGT` im
// Spiel. Was darueber ist, liegt als Gischt dicht ueber dem Meer.
const LUFT_TRAEGT = 1.0;
const GISCHT_KM = 0.04;

// Im Orkan zerreisst der Wind die Tropfen zu Nebel.
fn zerstaeubt() -> f32 { return smoothstep(25.0, 60.0, length(bild.wind.xy)); }

// Weg durch die Gischt in km, wenn sie nach oben ausduennt.
fn gischtweg(hoehe_km: f32, steigt: f32, weit_km: f32) -> f32 {
    let x = max(weit_km * steigt / GISCHT_KM, -5.0);
    let mittel = select((1.0 - exp(-x)) / x, 1.0 - 0.5 * x, abs(x) < 0.01);
    return weit_km * exp(-max(hoehe_km, 0.0) / GISCHT_KM) * mittel;
}

// Salzdunst ueber dem der Luft.
fn schleier_gischt() -> f32 { return salzdunst(length(bild.wind.xy)) - LUFT_TRAEGT; }

// Optische Dicke bis `weit` m in Richtung `blick`. Nach oben endet der Regen an der Wolke,
// zur Seite am Rand der Regenzelle.
fn schleier_truebe(blick: vec3f, weit: f32, gischt: f32) -> f32 {
    var truebe = 0.0;
    if bild.regen.z > 0.0 {
        let bis = min(bild.regen.w, WOLKE_KM / max(blick.y, 0.01));
        truebe = bild.regen.z * (1.0 + 2.0 * zerstaeubt()) * min(weit * 0.001, bis);
    }
    if gischt > 0.0 {
        truebe += gischt * gischtweg(bild.auge_zeit.y * 0.001, blick.y, min(weit * 0.001, 10.0));
    }
    return truebe;
}

// Licht im Schleier: Unter der Wolke kommt es von ueberall, zur Sonne hin etwas mehr.
// `oben`: Einstrahlung des Himmels von oben durch PI.
fn schleier_licht(blick: vec3f, oben: vec3f) -> vec3f {
    let mu = max(dot(blick, bild.sonne_dt.xyz), 0.0);
    return oben * (0.55 + 0.35 * pow(mu, 6.0));
}

// Was vor einem Ort in der Welt steht: Licht und, wie viel hindurchkommt. Ohne Regen und
// Gischt (0, 0, 0, 1).
fn schleier_vor(ort: vec3f) -> vec4f {
    let gischt = schleier_gischt();
    if bild.regen.z <= 0.0 && gischt <= 0.0 { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let weg = ort - bild.auge_zeit.xyz;
    let weit = length(weg);
    let blick = weg / max(weit, 1e-4);
    let durch = exp(-schleier_truebe(blick, weit, gischt));
    let oben = himmel_einstrahlung(vec3f(0.0, 1.0, 0.0)) / PI;
    return vec4f(schleier_licht(blick, oben) * (1.0 - durch), durch);
}

// Legt ihn vor eine Farbe, die schon mit ihrer Deckung malgenommen ist.
fn verschleiert(farbe: vec4f, schleier: vec4f) -> vec4f {
    return vec4f(farbe.rgb * schleier.w + schleier.rgb * farbe.a, farbe.a);
}
