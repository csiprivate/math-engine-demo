// Tropfen und Spruehnebel, 60-mal je Sekunde bewegt. Rein optisch, die
// Wassermenge aendern sie nicht.

struct Tropfen { ort: vec3f, leben: f32, tempo: vec3f, radius: f32 }
@group(0) @binding(0) var<storage, read_write> tropfen: array<Tropfen>;
// Das gerechnete Meer, Lage nach `meer_uv`, sonst wie `feld_wasser`
@group(0) @binding(1) var feld_meer: texture_2d<f32>;

const DT = 1.0 / 60.0;
// Mittlerer Wind und Weg der Boeen in diesem Schritt, wie `bild.wind`.
var<immediate> wind: vec4f;

@compute @workgroup_size(64) fn bewegen(@builtin(global_invocation_id) i: vec3u) {
    var t = tropfen[i.x];
    if t.leben <= 0.0 { return; }
    // Feiner Nebel bremst sofort ab, grosse Tropfen fliegen weit.
    let nebel = t.radius > 0.02;
    let bremse = select(0.25, 1.1, nebel);
    t.tempo.y -= 9.81 * DT * select(1.0, 0.55, nebel);
    // Die Luft bremst gegen den Wind am Ort, darum treibt der Nebel mit ihm davon.
    let luft = landwind(wind.xy, t.ort.xz, wind_feld(wind, t.ort.xz, max(t.ort.y, 0.2)));
    let gegen = t.tempo - vec3f(luft.x, 0.0, luft.y);
    t.tempo -= gegen * (1.0 - 1.0 / (1.0 + bremse * length(gegen) * DT));
    t.ort += t.tempo * DT;
    t.leben -= DT;
    if t.tempo.y < 0.0 {
        let v = vertreter(t.ort.xz);
        let uv = meer_uv(v.xz);
        var c: vec4f;
        if v.fern > 0.5 { c = textureLoad(feld_wasser_fern, vec2i(uv * 512.0), 0); }
        else { c = textureLoad(feld_meer, vec2i(uv * 1024.0), 0); }
        if t.ort.y < c.x + c.w { t.leben = 0.0; }
    }
    tropfen[i.x] = t;
}
