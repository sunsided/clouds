// The wireframe spheres and the voxel dots, added on top of the dark stage.

struct Glow {
    @builtin(position) pos: vec4f,
    @location(0) color: vec3f,
    @location(1) corner: vec2f,
}

// Rings of latitude, then of longitude, and the segments of each ring. See `renderer.rs`.
const LATITUDES: u32 = 11u;

fn project(p: vec3f) -> vec4f {
    let v = p - g.eye.xyz;
    let z = dot(v, g.forward.xyz);
    return vec4f(dot(v, g.right.xyz) / g.eye.w, dot(v, g.up.xyz) / g.right.w, z * 0.5, z);
}

@vertex
fn vs_wire(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Glow {
    let ring = vertex / (WIRE_SEGMENTS * 2u);
    let turn = f32((vertex / 2u) % WIRE_SEGMENTS + vertex % 2u) / f32(WIRE_SEGMENTS) * 2.0 * PI;
    let s = spheres[instance];

    var n: vec3f;
    if (ring < LATITUDES) {
        let latitude = (f32(ring) + 1.0) / f32(LATITUDES + 1u) * PI;
        n = vec3f(sin(latitude) * cos(turn), cos(latitude), sin(latitude) * sin(turn));
    } else {
        let longitude = f32(ring - LATITUDES) / f32(WIRE_RINGS - LATITUDES) * PI;
        n = vec3f(sin(turn) * cos(longitude), cos(turn), sin(turn) * sin(longitude));
    }

    // The newest layer grows and glows orange, older ones are blue.
    let age = g.wind.w - s.squash_layer.y;
    let grow = smoothstep(0.0, 0.6, age);
    let radii = s.center_radius.w * vec3f(1.0, s.squash_layer.x, 1.0) * grow;
    let hot = 1.0 - smoothstep(1.0, 1.25, age);
    let world = s.center_radius.xyz + n * radii;
    let facing = 0.35 + 0.65 * smoothstep(-0.4, 1.0, dot(n, normalize(g.eye.xyz - world)));
    let color = mix(BLUE * 0.75, ORANGE, hot) * facing * 0.2 * step(0.001, grow);
    return Glow(project(world), color, vec2f(0.0));
}

@fragment
fn fs_wire(in: Glow) -> @location(0) vec4f {
    return vec4f(in.color, 1.0);
}

@vertex
fn vs_dot(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Glow {
    let grid = vec3u(VOLUME) / DOT_STRIDE;
    let cell = vec3u(instance % grid.x, (instance / grid.x) % grid.y, instance / (grid.x * grid.y));
    let voxel = cell * DOT_STRIDE + DOT_STRIDE / 2u;
    let amount = density(textureLoad(field_tex, vec3i(voxel), 0).r);
    let p = ((vec3f(voxel) + 0.5) / VOLUME * 2.0 - 1.0) * HALF;

    let corner = vec2f(f32(vertex & 1u), f32((vertex >> 1u) & 1u)) * 2.0 - 1.0;
    let size = 0.5 * f32(DOT_STRIDE) * 2.0 * HALF.x / VOLUME.x * amount;
    let world = p + (g.right.xyz * corner.x + g.up.xyz * corner.y) * size;

    let patch_noise = textureSampleLevel(noise_tex, tiled, p * 0.35, 0.0).a;
    let warm = smoothstep(0.52, 0.62, patch_noise);
    let pale = 1.0 - smoothstep(0.38, 0.48, patch_noise);
    let tint = mix(mix(BLUE, vec3f(0.5, 0.65, 0.75), pale), ORANGE * 0.8, warm);
    // Only the shell: thousands of dots behind each other would turn white.
    let depth = saturate(-textureLoad(field_tex, vec3i(voxel), 0).r / 0.3);
    let color = tint * mix(0.42, 0.03, sqrt(depth)) * step(0.02, amount);
    return Glow(project(world), color, corner);
}

@fragment
fn fs_dot(in: Glow) -> @location(0) vec4f {
    let r = length(in.corner);
    return vec4f(in.color * (1.0 - smoothstep(0.25, 0.75, r)), 1.0);
}
