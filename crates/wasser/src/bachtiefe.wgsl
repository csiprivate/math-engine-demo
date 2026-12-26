// Wassertiefe des Bachs fuer den Spielstand. Tempo und Schaum entstehen in Sekunden neu, ein
// gestautes Becken braucht Minuten.

@group(0) @binding(0) var stand: texture_2d<f32>;
@group(0) @binding(1) var tiefe: texture_storage_2d<r32float, write>;
@group(1) @binding(0) var gespeichert: texture_2d<f32>;
@group(1) @binding(1) var neu: texture_storage_2d<rgba32float, write>;

// Auf Millimeter gerundet, und ohne den duennen Film auf nassen Steinen. So packt es sich gut.
@compute @workgroup_size(8, 8) fn ablegen(@builtin(global_invocation_id) i: vec3u) {
    let h = textureLoad(stand, i.xy, 0).x;
    textureStore(tiefe, i.xy, vec4f(select(0.0, round(h * 1000.0) / 1000.0, h >= 0.003), 0.0, 0.0, 0.0));
}

// `stand` haelt hier den frischen Beginn mit dem Boden von jetzt.
@compute @workgroup_size(8, 8) fn setzen(@builtin(global_invocation_id) i: vec3u) {
    let b = textureLoad(stand, i.xy, 0).w;
    textureStore(neu, i.xy, vec4f(textureLoad(gespeichert, i.xy, 0).x, 0.0, 0.0, b));
}
