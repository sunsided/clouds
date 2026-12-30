// Fills the volumes, one slice per draw: noise, smooth shape, rough field, light.

fn hash3(p: vec3i) -> vec3f {
    var v = vec3u(p) * vec3u(1664525u, 1013904223u, 2246822519u) + vec3u(1013904223u, 1664525u, 3266489917u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3f(v >> vec3u(8u)) / 16777216.0;
}

fn wrap(p: vec3i, period: i32) -> vec3i {
    return ((p % period) + period) % period;
}

// Bumps around random points: 1 on a point, 0 far from all. `p` is in 0..1 and repeats.
fn bumps(p: vec3f, period: i32, salt: i32) -> f32 {
    let q = p * f32(period);
    let cell = vec3i(floor(q));
    var nearest = 1.0;

    for (var i = 0; i < 27; i++) {
        let c = cell + vec3i(i % 3, (i / 3) % 3, i / 9) - 1;
        let d = vec3f(c) + hash3(wrap(c, period) + salt) - q;
        nearest = min(nearest, dot(d, d));
    }

    return 1.0 - sqrt(nearest);
}

// Smooth gradient noise, about 0..1.
fn gradient_noise(p: vec3f, period: i32, salt: i32) -> f32 {
    let q = p * f32(period);
    let cell = vec3i(floor(q));
    let f = fract(q);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var sum = 0.0;

    for (var i = 0; i < 8; i++) {
        let corner = vec3i(i & 1, (i >> 1u) & 1, i >> 2u);
        let slope = hash3(wrap(cell + corner, period) + salt) * 2.0 - 1.0;
        let w = mix(1.0 - u, u, vec3f(corner));
        sum += w.x * w.y * w.z * dot(slope, f - vec3f(corner));
    }

    return sum * 0.8 + 0.5;
}

@fragment
fn fs_noise(in: Screen) -> @location(0) vec4f {
    let p = vec3f(in.pos.xy, f32(in.layer) + 0.5) / NOISE_SIZE;
    let coarse = bumps(p, 5, 0) * 0.65 + bumps(p, 11, 50) * 0.35;
    let middle = bumps(p, 8, 100) * 0.6 + bumps(p, 17, 150) * 0.4;
    let fine = bumps(p, 10, 200) * 0.4 + bumps(p, 21, 250) * 0.35
        + gradient_noise(p, 24, 300) * 0.25;
    let smooth_noise = gradient_noise(p, 4, 350) * 0.6 + gradient_noise(p, 9, 400) * 0.4;
    return vec4f(coarse, middle, fine, smooth_noise);
}

fn ellipsoid(p: vec3f, s: Sphere) -> f32 {
    let radii = s.center_radius.w * vec3f(1.0, s.squash_layer.x, 1.0);
    let q = (p - s.center_radius.xyz) / radii;
    let k = length(q);
    return k * (k - 1.0) / max(length(q / radii), 1e-4);
}

@fragment
fn fs_shape(in: Screen) -> @location(0) vec4f {
    let p = voxel_position(in, VOLUME);
    let blend = g.noise.w;

    // An exponential smooth minimum does not depend on the order of the spheres.
    var sum = 0.0;
    for (var i = 0u; i < SPHERE_COUNT; i++) {
        sum += exp(-ellipsoid(p, spheres[i]) / blend);
    }
    var d = -blend * log(max(sum, 1e-35));

    // Cut the underside flat, with a soft rim.
    let floor_d = g.body.z - p.y;
    let h = saturate(0.5 + 0.5 * (floor_d - d) / 0.12);
    d = mix(d, floor_d, h) + 0.12 * h * (1.0 - h);

    return vec4f(d, 0.0, 0.0, 1.0);
}

@fragment
fn fs_field(in: Screen) -> @location(0) vec4f {
    let p = voxel_position(in, VOLUME);
    let d = textureLoad(shape_tex, vec3i(vec2i(in.pos.xy), i32(in.layer)), 0).r;
    let q = p - g.wind.xyz;

    let warp = textureSampleLevel(noise_tex, tiled, q * 0.31, 0.0).a - 0.5;
    let w = q + warp * vec3f(0.35, 0.2, -0.3);
    let lumps = textureSampleLevel(noise_tex, tiled, w * 0.33, 0.0).r;
    let smaller = textureSampleLevel(noise_tex, tiled, w * 0.71 + 0.37, 0.0).g;
    let wisps = textureSampleLevel(noise_tex, tiled, w * 1.35 + 0.71, 0.0).b;

    // The underside stays calmer than the towers.
    let calm = mix(0.45, 1.0, smoothstep(0.0, 0.5, p.y - g.body.z));
    var rough = d + calm * (g.noise.x * (0.52 - lumps) + g.noise.y * (0.5 - smaller) * 1.3)
        + g.noise.z * (0.45 - wisps) * 1.8;

    // Close the cloud before the box cuts it.
    let inside = HALF - abs(p);
    rough = max(rough, 0.05 - min(inside.x, min(inside.y, inside.z)));

    return vec4f(rough, 0.0, 0.0, 1.0);
}

// Cloud between `p` and the outside along `dir`: density times length.
fn thickness(p: vec3f, dir: vec3f, first: f32, growth: f32, count: i32) -> f32 {
    let end = box_range(p, dir).y;
    var t = 0.0;
    var step = first;
    var sum = 0.0;

    for (var i = 0; i < count; i++) {
        let mid = t + step * 0.5;
        if (mid > end) {
            break;
        }
        sum += density(field(p + dir * mid)) * step;
        t += step;
        step *= growth;
    }

    return sum;
}

@fragment
fn fs_light(in: Screen) -> @location(0) vec4f {
    let p = voxel_position(in, LIGHT_VOLUME);
    let to_sun = thickness(p, g.sun_dir.xyz, 0.02, 1.07, 34);
    let to_sky = thickness(p, vec3f(0.0, 1.0, 0.0), 0.05, 1.22, 9);
    return vec4f(to_sun, to_sky, 0.0, 1.0);
}
