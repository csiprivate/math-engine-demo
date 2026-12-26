// Kohle, Asche und Glut am Boden. Gefuellt von szene::brandfeld.

@group(1) @binding(27) var brand_karte: texture_2d<f32>;
@group(1) @binding(41) var brand_ferne: texture_2d<f32>;

const BRAND_N = 1024;
const BRAND_KANTE = 0.25;
const BRAND_REICHT = 120.0;
const BRAND_FERN_KANTE = 4.0;
const BRAND_FERN_REICHT = 1900.0;

// x Kohle, y Asche, z Glut, je 0 bis 1, zwischen den Zellen gemischt. Bis `BRAND_REICHT` um
// `auge` aus Zellen von 25 cm, weiter weg aus dem Mittel ueber 4 m.
fn brand_bei(xz: vec2f, auge: vec2f) -> vec3f {
    let weit = distance(xz, auge);
    let nah = 1.0 - smoothstep(BRAND_REICHT - 15.0, BRAND_REICHT, weit);
    // Beide Karten laufen in sich um, `feld_ring` auch.
    var fern = vec3f(0.0);
    if nah < 1.0 && weit < BRAND_FERN_REICHT {
        fern = textureSampleLevel(brand_ferne, feld_ring, xz / (BRAND_FERN_KANTE * f32(BRAND_N)), 0.0).xyz
            * (1.0 - smoothstep(BRAND_FERN_REICHT - 200.0, BRAND_FERN_REICHT, weit));
    }
    // Flach gesehen verdecken Stoppeln und Reste die Asche dazwischen. Nah stehen sie als
    // Koerper da, weiter weg muss die Karte es wissen.
    let sichtbar = vec3f(1.0, mix(1.0, 0.2, smoothstep(0.5 * BRAND_REICHT, BRAND_REICHT - 15.0, weit)), 1.0);
    if nah <= 0.0 { return fern * sichtbar; }
    let q = xz / BRAND_KANTE - 0.5;
    let f = smoothstep(vec2f(0.0), vec2f(1.0), q - floor(q));
    let hier = textureSampleLevel(brand_karte, feld_ring, (floor(q) + f + 0.5) / f32(BRAND_N), 0.0).xyz;
    return mix(fern, hier, nah) * sichtbar;
}
