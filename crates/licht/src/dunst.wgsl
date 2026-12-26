// Dunst zwischen Auge und Gegenstand. Erwartet t_filter und t_fern.
fn dunst_auftragen(l: vec3f, ort: vec3f) -> vec3f {
    let auge = bild.auge_zeit.xyz;
    let weg = distance(ort, auge) * 0.001;
    // Die erste Schicht der Tabelle liegt bei 7,8 m, davor waechst der Dunst linear.
    return l * dunst_durchlass(auge.y * 0.001, ort.y * 0.001, weg)
        + textureSampleLevel(t_fern, t_filter, fern_uvw(normalize(ort - auge), weg), 0.0).rgb
            * min(weg * 1000.0 / 7.8125, 1.0);
}
