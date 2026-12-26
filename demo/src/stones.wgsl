// The boulders on the beach. No mesh file: a sphere, pushed around by noise.
struct Direct { level: u32, a: u32, b: u32, c: u32 }
struct Stone { center: vec4f, rotation: vec4f, half_size: vec4f }
var<immediate> direct: Direct;
@group(2) @binding(0) var<storage, read> stones: array<Stone>;

const AROUND = 96u;
const DOWN = 48u;

struct Out {
    @builtin(position) pos: vec4f,
    @location(0) world: vec3f,
    @location(1) local: vec3f,
    @location(2) @interpolate(flat) nr: u32,
}

fn turn(q: vec4f, v: vec3f) -> vec3f { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

// Distance of the surface from the middle, for a direction on the unit sphere.
fn shape(r: vec3f, seed: f32) -> f32 {
    let big = rauschen3(r * 1.3 + seed * 3.1).w;
    let mid = rauschen3(r * 3.1 + seed * 7.7).w;
    let small = rauschen3(r * 9.0 + seed).w;
    return 1.0 + 0.16 * big + 0.06 * mid + 0.012 * small;
}

fn surface(k: u32, r: vec3f) -> vec3f {
    let s = stones[k];
    return s.center.xyz + turn(s.rotation, r * s.half_size.xyz * shape(r, s.center.w));
}

fn direction(i: u32) -> vec3f {
    var corners = array<vec2u, 6>(vec2u(0, 0), vec2u(1, 0), vec2u(0, 1), vec2u(1, 0), vec2u(1, 1), vec2u(0, 1));
    let cell = vec2u((i / 6u) % AROUND, i / (6u * AROUND)) + corners[i % 6u];
    let a = f32(cell.x) / f32(AROUND) * 2.0 * PI;
    let b = f32(cell.y) / f32(DOWN) * PI;
    return vec3f(sin(b) * cos(a), cos(b), sin(b) * sin(a));
}

@vertex fn stone_vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> Out {
    let r = direction(i);
    let p = surface(k, r);
    return Out(bild.proj_sicht * vec4f(p, 1.0), p, r, k);
}

@vertex fn stone_shadow(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> @builtin(position) vec4f {
    return bild.schatten[direct.level] * vec4f(surface(k, direction(i)), 1.0);
}

@fragment fn stone_color(e: Out) -> BildAus {
    // Normal from the shape itself, so it stays sharp up close.
    let r = normalize(e.local);
    let side = normalize(cross(r, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(r.y) > 0.9)));
    let up = cross(r, side);
    let d = 0.004;
    let p = surface(e.nr, r);
    let x = surface(e.nr, normalize(r + side * d)) - p;
    let y = surface(e.nr, normalize(r + up * d)) - p;
    var n = normalize(cross(x, y));
    n *= sign(dot(n, e.world - stones[e.nr].center.xyz));

    let close = 1.0 - smoothstep(3.0, 18.0, distance(e.world, bild.auge_zeit.xyz));
    let patches = rauschen3(e.world * 2.3);
    let grain = rauschen3(e.world * 46.0);
    let speck = rauschen3(e.world * 160.0);
    n = normalize(n + patches.xyz * 0.05 + (grain.xyz * 0.10 + speck.xyz * 0.06) * close);

    // Dark and shiny up to where the waves reach.
    let wet = 1.0 - smoothstep(0.15, 0.55, e.world.y + 0.12 * patches.w);
    let tint = mix(vec3f(0.27, 0.25, 0.225), vec3f(0.36, 0.335, 0.30), 0.5 + 0.5 * patches.w);
    let color = tint * (1.0 + (0.22 * grain.w + 0.25 * speck.w) * close) * mix(1.0, 0.45, wet);
    return BildAus(vec4f(max(color, vec3f(0.02)), 1.0), okta_packen(n),
        vec4f(mix(0.88, 0.32, wet), wet, 0.0, 2.0 / 255.0), bewegung_von(e.world, e.world));
}
