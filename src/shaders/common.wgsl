// Shared by all stages. `renderer.rs` prepends the constants HALF, VOLUME, LIGHT_VOLUME,
// NOISE_SIZE, SPHERE_COUNT and DOT_STRIDE, and joins all files into one module.

// The light of a lightning. A strength of 0 is no flash.
struct Flash {
    position: vec4f,     // w: strength
    color: vec4f,
}

struct Globals {
    eye: vec4f,          // w: tangent of half the horizontal field of view
    right: vec4f,        // w: tangent of half the vertical field of view
    up: vec4f,           // w: 1 if there are bolts
    forward: vec4f,      // w: seconds, for the sky
    prev_eye: vec4f,
    prev_right: vec4f,
    prev_up: vec4f,
    prev_forward: vec4f,
    sun_dir: vec4f,      // w: how much light keeps its direction
    sun: vec4f,          // w: strength of the bounced light
    zenith: vec4f,       // w: strength of the ambient light
    horizon: vec4f,      // w: exposure
    ground: vec4f,       // w: z of the cut
    noise: vec4f,        // lumps, smaller, wisps, blend
    body: vec4f,         // softness, extinction, y of the underside, mode
    wind: vec4f,         // xyz: how far the wind moved the noise, w: layers shown (0..3)
    frame: vec4f,        // render size, frame index, weight of the new frame
    screen: vec4f,       // window size, x of the split (0..1, below 0: none), march step
    flashes: array<Flash, MAX_STRIKES>,
}

struct Sphere {
    center_radius: vec4f,
    squash_layer: vec4f,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<uniform> spheres: array<Sphere, SPHERE_COUNT>;
@group(0) @binding(2) var clamped: sampler;
@group(0) @binding(3) var tiled: sampler;
@group(0) @binding(4) var noise_tex: texture_3d<f32>;
@group(0) @binding(5) var shape_tex: texture_3d<f32>;
@group(0) @binding(6) var field_tex: texture_3d<f32>;
@group(0) @binding(7) var light_tex: texture_3d<f32>;
@group(0) @binding(8) var scene_tex: texture_2d<f32>;
@group(0) @binding(9) var history_tex: texture_2d<f32>;

const PI: f32 = 3.14159265;

const MODE_CLOUD: i32 = 0;
const MODE_SPHERES: i32 = 1;
const MODE_SURFACE: i32 = 2;
const MODE_SECTION: i32 = 3;
const MODE_DOTS: i32 = 4;
const MODE_DENSITY: i32 = 5;

const ORANGE: vec3f = vec3f(1.0, 0.52, 0.19);
const BLUE: vec3f = vec3f(0.12, 0.42, 0.72);

struct Screen {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) layer: u32,
}

// A triangle that covers the target. A bake draws one instance per slice of its volume.
@vertex
fn vs_screen(@builtin(vertex_index) i: u32, @builtin(instance_index) layer: u32) -> Screen {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Screen(vec4f(xy * 2.0 - 1.0, 0.0, 1.0), layer);
}

fn mode() -> i32 {
    return i32(g.body.w);
}

fn world_to_uvw(p: vec3f) -> vec3f {
    return p / (2.0 * HALF) + 0.5;
}

// Center of the voxel that a bake pass writes.
fn voxel_position(in: Screen, size: vec3f) -> vec3f {
    return (vec3f(in.pos.xy, f32(in.layer) + 0.5) / size * 2.0 - 1.0) * HALF;
}

fn field(p: vec3f) -> f32 {
    return textureSampleLevel(field_tex, clamped, world_to_uvw(p), 0.0).r;
}

// Density in 0..1 at the signed distance `d` to the rough surface.
fn density(d: f32) -> f32 {
    let x = saturate(-d / g.body.x);
    return x * x * (3.0 - 2.0 * x);
}

// Distances along the ray at which it enters and leaves the box of the cloud.
fn box_range(origin: vec3f, dir: vec3f) -> vec2f {
    let inv = 1.0 / select(dir, vec3f(1e-6), abs(dir) < vec3f(1e-6));
    let a = (-HALF - origin) * inv;
    let b = (HALF - origin) * inv;
    let near = min(a, b);
    let far = max(a, b);
    return vec2f(max(max(near.x, near.y), max(near.z, 0.0)), min(far.x, min(far.y, far.z)));
}

// Direction of the ray through `uv` (0..1, from the top left).
fn view_ray(uv: vec2f) -> vec3f {
    let ndc = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return normalize(g.forward.xyz + g.right.xyz * ndc.x * g.eye.w + g.up.xyz * ndc.y * g.right.w);
}
