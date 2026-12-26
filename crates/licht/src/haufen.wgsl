// Haufen- und Schichtwolken in der Ferne als Rundbild. Ueber der Bucht selbst
// bleibt der Himmel frei, die Sonne soll dort scheinen. Die Wolken sind weit weg und
// ziehen langsam, darum entsteht je Bild nur ein schmaler Streifen neu.

@group(3) @binding(7) var<storage, read> t_boden: array<vec4f, 2>;
@group(3) @binding(8) var aus_haufen: texture_storage_2d<rgba16float, write>;

const BASIS = 0.85;
const DECKE = 3.4;
const NAH_KM = 9.0;
const WEIT_KM = 70.0;

fn lagen3(p: vec3f, stufen: i32) -> f32 {
    var q = p;
    var summe = 0.0;
    var kraft = 0.5;
    for (var k = 0; k < stufen; k++) {
        summe += rauschen3(q).w * kraft;
        q = q * 2.17 + 11.3;
        kraft *= 0.5;
    }
    return summe;
}

// Was sich erst ueber viele Kilometer aendert. Strahlen zur Sonne reichen 1,6 km weit
// und uebernehmen die Werte ihres Ausgangspunkts.
struct Gegend { gruppe: f32, lage: f32, frisch: f32, nah: f32, basis: f32 }
fn gegend(p: vec2f) -> Gegend {
    let q = p + eigen.wolken.yz * 0.6;
    // Wetterlage ueber rund 40 km: ganze Himmelsrichtungen bleiben frei, anderswo
    // tuermt es sich. Ohne sie laege rundum ein gleich hohes Band.
    let lage = rauschen3(vec3f(q * 0.024, 31.7)).w;
    // Gruppen von rund 15 km, jede kondensiert in ihrer eigenen Hoehe.
    let gruppe = rauschen3(vec3f(q * vec2f(0.055, 0.085), 4.7)).w;
    let rand = NAH_KM + 9.0 * clamp(0.5 - 1.2 * rauschen3(vec3f(q * 0.035, 3.3)).w, 0.0, 1.0);
    return Gegend(gruppe, lage, smoothstep(-0.20, 0.30, lage), smoothstep(rand, rand + 6.0, length(p)),
        BASIS + 0.55 * gruppe);
}

// Zusaetzliche Hoehe eines Turms in km. Ohne Grenze wuchs aus jedem Hoechstwert des
// Rauschens ein spitzer Berg. Gesaettigt bleiben die Gipfel breit, und das Band
// liegt flach ueber dem Horizont.
fn aufwuchs(turm: f32) -> f32 { return 0.95 * (1.0 - exp(-1.5 * turm * turm)); }

// Dichte an einem Ort in km, h ueber dem Meer. Mit wenigen Stufen ohne die feinen Raender.
fn dichte(g: Gegend, p: vec2f, h: f32, stufen: i32) -> f32 {
    let q = p + eigen.wolken.yz * 0.6;
    let moeglich = 0.55 * g.gruppe + 0.75 * g.lage;
    // Das Rauschen der einzelnen Wolken bleibt unter 0,9. Wo das nicht reicht oder
    // die Hoehe nicht passt, entfaellt der teure Teil.
    if h > g.basis - 0.03 && g.nah > 0.0 && moeglich > -0.6 {
        // Einzelne Wolken von 2 bis 5 km.
        let einzeln = rauschen3(vec3f(q * vec2f(0.30, 0.36), 12.3)).w + 0.45 * rauschen3(vec3f(q * 0.85, 7.9)).w;
        // Hoeher reicht hier kein Turm, der Rest des Rauschens kann nur wenig dazugeben.
        let hoechstens = max(0.65 + 0.9 * einzeln, 0.0);
        if h > g.basis + 0.18 + (0.52 * hoechstens + 1.2 * aufwuchs(1.1 * hoechstens) * g.frisch) { return 0.0; }
        let menge = smoothstep(-0.05, 0.50, moeglich + 0.60 * einzeln) * g.nah * eigen.wolken.x * 1.7;
        // Flache Basis. Die meisten Wolken bleiben niedrig, wenige wachsen hoch.
        let turm = max(0.35 + 0.9 * einzeln + 0.35 * rauschen3(vec3f(q * 1.1, 2.1)).w, 0.0);
        let oben = g.basis + 0.15 + (0.45 * turm + aufwuchs(turm) * g.frisch) * min(menge, 1.0);
        let t = (h - g.basis) / (oben - g.basis);
        if menge > 0.0 && t < 1.15 {
            let profil = smoothstep(-0.03, 0.10, h - g.basis) * (1.0 - t * t);
            // Blumenkohl: die Raender quellen auf, statt zu fransen.
            let quell = lagen3(vec3f(q.x, h * 1.15, q.y) * 1.9, stufen);
            return smoothstep(0.0, 0.16, profil * (0.34 + 0.62 * menge) + 0.85 * quell - 0.36 - 0.10 * t) * 14.0;
        }
    }
    return 0.0;
}
// Duenne Schichtstreifen in wechselnder Hoehe, vor allem wo keine Haufen stehen.
fn schichtwolke(g: Gegend, p: vec2f, h: f32) -> f32 {
    let stark = smoothstep(20.0, 34.0, length(p)) * (1.0 - g.frisch) * eigen.wolken.x * 0.9;
    if stark <= 0.0 { return 0.0; }
    let q = p + eigen.wolken.yz * 0.6;
    let dick = 1.0 - smoothstep(0.0, 0.10, abs(h - 1.6 - 1.1 * rauschen3(vec3f(q * 0.03, 23.0)).w));
    if dick <= 0.0 { return 0.0; }
    let quell = lagen3(vec3f(q.x, h * 1.15, q.y) * 1.9, 2);
    return stark * dick * smoothstep(0.12, 0.55, rauschen3(vec3f(q * vec2f(0.035, 0.12), 17.0)).w + 0.35 * quell);
}

fn phase_wolke(c: f32) -> f32 { return mix(phase_mie(c, -0.15), phase_mie(c, 0.78), 0.62); }

@compute @workgroup_size(8, 8) fn haufen_backen(@builtin(global_invocation_id) i: vec3u,
        @builtin(num_workgroups) gruppen: vec3u) {
    let mass = textureDimensions(aus_haufen);
    var p = i.xy;
    // Ein Teilauftrag wandert mit der Bildnummer durch das Rundbild, jedes vierte Bild.
    if gruppen.x * 8u < mass.x { p.x += (u32(eigen.lauf.z) / 4u % (mass.x / (gruppen.x * 8u))) * gruppen.x * 8u; }
    let r = haufen_richtung((vec2f(p) + 0.5) / vec2f(mass));
    let flach = length(r.xz);
    let quer = r.xz / flach;
    let steil = r.y / flach;
    // Die Erdkruemmung senkt ferne Wolken zum Horizont hin.
    let sonne = bild.sonne_dt.xyz;
    let klar = textureSampleLevel(t_oben, t_filter, oben_uv(r), 0.0).rgb;
    let phase = phase_wolke(dot(r, sonne));
    let rund = (t_boden[0].rgb / PI) * 0.75;
    let am_boden = (t_boden[0].rgb + t_boden[1].rgb) * vec3f(0.07, 0.08, 0.09) / PI;
    var licht_summe = vec3f(0.0);
    var frei = 1.0;
    var schleier = 0.0;
    let versatz = zufall3(vec3i(vec3u(p, 5u))).x;
    let n = 144;
    var vorher = NAH_KM;
    var ort: Gegend;
    var ort_nr = -1;
    for (var k = 1; k <= n; k++) {
        let bis = NAH_KM * pow(WEIT_KM / NAH_KM, f32(k) / f32(n));
        let schritt = bis - vorher;
        let t = vorher + schritt * versatz;
        vorher = bis;
        let h = steil * t + t * t / (2.0 * ERDE);
        if h > DECKE { break; }
        let xz = quer * t;
        if h < BASIS - 0.45 { continue; }
        // Die Gegend aendert sich langsam, jeder vierte Schritt genuegt.
        if ort_nr < 0 || k >= ort_nr + 4 { ort = gegend(xz); ort_nr = k; }
        // Ab 25 km ist die feinste Stufe kleiner als ein Bildpunkt.
        let d = dichte(ort, xz, h, select(4, 3, t > 25.0)) + schichtwolke(ort, xz, h);
        if d <= 0.0 { continue; }
        var tau = 0.0;
        var weg = 0.0;
        for (var s = 0; s < 4; s++) {
            let l = 0.09 * pow(2.1, f32(s));
            weg += l * 0.5;
            tau += dichte(ort, xz + sonne.xz * weg, h + sonne.y * weg, 2) * l;
            weg += l * 0.5;
        }
        // Mehrfach gestreutes Licht dringt tiefer ein und verliert seine Richtung.
        let direkt = exp(-tau) * phase + 0.42 * exp(-tau * 0.22) * mix(0.0796, phase, 0.35)
            + 0.30 * exp(-tau * 0.05) * 0.0796;
        let hoch = clamp((h - BASIS) / 1.0, 0.0, 1.0);
        let quelle = nach_farbe(sonne_hier(h, sonne.y)) * eigen.sonne.rgb * eigen.sonne.w * direkt + rund * (0.35 + 0.5 * hoch) + am_boden * (1.0 - hoch);
        let durch_luft = dunst_durchlass(auge_hoehe(), h, t);
        let teil = frei * (1.0 - exp(-d * schritt * 1.6));
        licht_summe += quelle * durch_luft * teil;
        schleier += teil * (1.0 - dot(durch_luft, vec3f(0.3333)));
        frei -= teil;
        if frei < 0.01 { break; }
    }
    // rgb kommt zum Himmel hinzu, a bleibt vom Himmel uebrig. Luft vor der Wolke
    // zaehlt als uebriger Himmel.
    textureStore(aus_haufen, p, vec4f(licht_summe, clamp(frei + schleier, 0.0, 1.0)));
}
