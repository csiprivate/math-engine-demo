// Vier Verkleinerungsstufen beider Wellenbilder in einem Durchlauf.

@group(0) @binding(0) var hoehe: texture_2d_array<f32>;
@group(0) @binding(1) var neigung: texture_2d_array<f32>;
@group(0) @binding(2) var h1: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(3) var n1: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(4) var h2: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var n2: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(6) var h3: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(7) var n3: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(8) var h4: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(9) var n4: texture_storage_2d_array<rgba16float, write>;

var<workgroup> mh: array<vec4f, 256>;
var<workgroup> mn: array<vec4f, 256>;

fn speichern(stufe: u32, p: vec2u, s: u32, h: vec4f, n: vec4f) {
    switch stufe {
        case 1u: { textureStore(h1, p, s, h); textureStore(n1, p, s, n); }
        case 2u: { textureStore(h2, p, s, h); textureStore(n2, p, s, n); }
        case 3u: { textureStore(h3, p, s, h); textureStore(n3, p, s, n); }
        default: { textureStore(h4, p, s, h); textureStore(n4, p, s, n); }
    }
}

@compute @workgroup_size(16, 16)
fn stufen(@builtin(global_invocation_id) i: vec3u, @builtin(local_invocation_id) l: vec3u,
        @builtin(local_invocation_index) nr: u32) {
    let p = i.xy * 2u;
    var h = vec4f(0.0);
    var n = vec4f(0.0);
    for (var k = 0u; k < 4u; k++) {
        let q = p + vec2u(k & 1u, k >> 1u);
        h += 0.25 * textureLoad(hoehe, q, i.z, 0);
        n += 0.25 * textureLoad(neigung, q, i.z, 0);
    }
    mh[nr] = h;
    mn[nr] = n;
    if all(i.xy < textureDimensions(h1)) { speichern(1u, i.xy, i.z, h, n); }
    for (var s = 2u; s <= 4u; s++) {
        workgroupBarrier();
        let schritt = 1u << (s - 1u);
        if any(l.xy % schritt != vec2u(0u)) { continue; }
        let d = schritt / 2u;
        h = 0.25 * (mh[nr] + mh[nr + d] + mh[nr + 16u * d] + mh[nr + 17u * d]);
        n = 0.25 * (mn[nr] + mn[nr + d] + mn[nr + 16u * d] + mn[nr + 17u * d]);
        mh[nr] = h;
        mn[nr] = n;
        speichern(s, i.xy / schritt, i.z, h, n);
    }
}
