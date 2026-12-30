// Walks a ray through the volumes for every pixel. Output: linear colour, and in alpha the
// distance to what the pixel shows, for the reprojection in `present.wgsl`.

const FAR: f32 = 60.0;

struct Hit {
    color: vec3f,
    distance: f32,
}

// Light of the flashes in the air: a faint glow everywhere, more around the strike.
fn flash_sky(dir: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < MAX_STRIKES; i++) {
        let flash = g.flashes[i];
        if (flash.position.w > 0.0) {
            let toward = max(dot(dir, normalize(flash.position.xyz - g.eye.xyz)), 0.0);
            sum += flash.color.rgb * flash.position.w * (0.012 + 0.07 * pow(toward, 20.0));
        }
    }
    return sum;
}

// Light of the flashes at a point of the cloud. It shines through thin parts and fades in
// thick ones, so that the bulges in front of a flash show as dark shapes.
fn flash_light(p: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < MAX_STRIKES; i++) {
        let flash = g.flashes[i];
        if (flash.position.w > 0.0) {
            let way = flash.position.xyz - p;
            let far = length(way);
            var cover = 0.0;
            for (var k = 1; k <= 4; k++) {
                cover += density(field(p + way * f32(k) * 0.2)) * 0.2;
            }
            let reach = 1.0 / (1.0 + far * far * 6.0);
            let through = exp(-cover * far * 4.5) + 0.3 * exp(-far * 1.7);
            sum += flash.color.rgb * flash.position.w * reach * through * 7.0;
        }
    }
    return sum;
}

fn sky(dir: vec3f) -> vec3f {
    let up = smoothstep(-0.02, 0.5, dir.y);
    let down = 1.0 - smoothstep(-0.35, 0.03, dir.y);
    var color = mix(mix(g.horizon.rgb, g.zenith.rgb, up), g.ground.rgb, down);

    // Thin, streaky veils, far away.
    let veil_uv = vec3f(dir.xz * 0.35 / (abs(dir.y) + 0.35), 0.3) * vec3f(0.6, 2.2, 1.0);
    let veil = textureSampleLevel(noise_tex, tiled, veil_uv + vec3f(g.forward.w * 0.0006), 0.0).a;
    color *= 1.0 + 0.45 * (veil - 0.5);

    let toward = max(dot(dir, g.sun_dir.xyz), 0.0);
    let glow = 0.055 * pow(toward, 6.0) + 0.1 * pow(toward, 48.0) + 0.5 * pow(toward, 900.0);
    let disc = smoothstep(0.99982, 0.99992, toward) * 6.0;
    return color + g.sun.rgb * (glow + disc) + flash_sky(dir);
}

// Henyey-Greenstein phase function, scaled so that even scattering is 1.
fn phase_lobe(cos_angle: f32, k: f32) -> f32 {
    return (1.0 - k * k) / pow(max(1.0 + k * k - 2.0 * k * cos_angle, 1e-3), 1.5);
}

// Sunlight that reaches a point behind `tau` of cloud and turns towards the eye. Each octave
// stands for light that bounced more often: weaker, but it gets further and forgets its
// direction. Octave 0 is the straight sunlight.
fn sunlight(tau: f32, cos_angle: f32, bounce: f32) -> f32 {
    let k = g.sun_dir.w;
    var sum = 0.0;
    var strength = 1.0;
    var reach = 1.0;
    var focus = 1.0;

    for (var i = 0; i < 4; i++) {
        let phase = mix(phase_lobe(cos_angle, k * focus), phase_lobe(cos_angle, -0.3 * focus), 0.35);
        sum += strength * phase * exp(-tau * reach);
        strength = select(strength * 0.5, 0.55 * bounce, i == 0);
        reach *= 0.32;
        focus *= 0.55;
    }

    return sum;
}

fn noise_offset(pixel: vec2f) -> f32 {
    let ign = fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
    return fract(ign + g.frame.z * 0.61803399);
}

fn march_cloud(origin: vec3f, dir: vec3f, pixel: vec2f, bounce: f32) -> Hit {
    let background = sky(dir);
    let range = box_range(origin, dir);
    if (range.x >= range.y) {
        return Hit(background, FAR);
    }

    let cos_angle = dot(dir, g.sun_dir.xyz);
    let base_step = g.screen.w;
    let fine_strength = g.noise.z * 0.55;
    let extinction = g.body.y;
    var t = range.x + base_step * noise_offset(pixel);
    var light = vec3f(0.0);
    var clear = 1.0;
    var depth_sum = 0.0;

    for (var i = 0; i < 220; i++) {
        if (t > range.y || clear < 0.008) {
            break;
        }

        let p = origin + dir * t;
        var d = field(p);
        if (d > 0.05) {
            t += max(d * 0.7, base_step);
            continue;
        }

        // Detail finer than a voxel.
        let fine = textureSampleLevel(noise_tex, tiled, (p - g.wind.xyz * 1.3) * 2.9, 0.0).b;
        d += fine_strength * (0.5 - fine) * 1.6;

        // Longer steps where little of the light behind is left.
        let step = base_step * (1.0 + 2.0 * (1.0 - clear));
        let dense = density(d) * extinction;
        if (dense > 0.01) {
            let blocked = textureSampleLevel(light_tex, clamped, world_to_uvw(p), 0.0).rg * extinction;
            // The light volume is coarse: look at the last bit of the way again.
            let near = density(field(p + g.sun_dir.xyz * 0.035) + fine_strength * (0.5 - fine));
            let tau = max(blocked.x, 0.0) * 0.8 + near * extinction * 0.012;

            let height = saturate((p.y - g.body.z) / 1.6);
            let from_sky = mix(g.horizon.rgb, g.zenith.rgb, 0.45) * (0.25 + 0.75 * exp(-blocked.y * 0.22));
            let from_ground = g.ground.rgb * 0.5 * (1.0 - height) * (0.4 + 0.6 * exp(-abs(d) * 5.0));
            let ambient = (from_sky + from_ground) * g.zenith.w * mix(0.25, 1.0, bounce);
            let lit = g.sun.rgb * sunlight(tau, cos_angle, bounce) * 0.2 + ambient + flash_light(p);

            let kept = exp(-dense * step);
            let gain = clear * (1.0 - kept);
            light += lit * gain;
            depth_sum += t * gain;
            clear *= kept;
        }
        t += step;
    }

    let covered = 1.0 - clear;
    if (covered < 0.02) {
        return Hit(light + background * clear, FAR);
    }
    return Hit(light + background * clear, depth_sum / covered);
}

fn stage_background(uv: vec2f) -> vec3f {
    let q = uv * 2.0 - 1.0;
    return mix(vec3f(0.0022, 0.0105, 0.018), vec3f(0.0006, 0.0022, 0.0045), saturate(length(q) * 0.75));
}

fn normal_at(p: vec3f) -> vec3f {
    let e = vec2f(0.02, 0.0);
    return normalize(vec3f(
        field(p + e.xyy) - field(p - e.xyy),
        field(p + e.yxy) - field(p - e.yxy),
        field(p + e.yyx) - field(p - e.yyx),
    ) + 1e-5);
}

// A line of `width` (in world units) at every multiple of `spacing`, faded to stay smooth.
fn lines(x: f32, spacing: f32, width: f32, pixel: f32) -> f32 {
    let off = abs(fract(x / spacing + 0.5) - 0.5) * spacing;
    return 1.0 - smoothstep(width, width + pixel * 1.5, off);
}

// The point where the ray meets the cut, or -1.
fn cut_distance(origin: vec3f, dir: vec3f, range: vec2f) -> f32 {
    let t = (g.ground.w - origin.z) / select(dir.z, 1e-6, abs(dir.z) < 1e-6);
    return select(-1.0, t, t > range.x && t < range.y);
}

// The distance field: its surface with contour lines, and the rings inside on the cut.
fn march_surface(origin: vec3f, dir: vec3f, uv: vec2f) -> Hit {
    let background = stage_background(uv);
    var range = box_range(origin, dir);
    if (range.x >= range.y) {
        return Hit(background, FAR);
    }

    if (mode() == MODE_SECTION) {
        let t = cut_distance(origin, dir, range);
        let in_front = origin.z + dir.z * range.x > g.ground.w;
        if (t > 0.0 && in_front) {
            let d = field(origin + dir * t);
            let pixel = t * g.right.w * 2.0 / g.screen.y;
            if (d < 0.012) {
                // Divided by the slope, lines keep their width where the field is flat.
                let q = origin + dir * t;
                let slope = clamp(length(vec2f(
                    field(q + vec3f(0.02, 0.0, 0.0)) - field(q - vec3f(0.02, 0.0, 0.0)),
                    field(q + vec3f(0.0, 0.02, 0.0)) - field(q - vec3f(0.0, 0.02, 0.0)),
                )) / 0.04, 0.15, 1.0);
                let rings = lines(d, 0.055, 0.003 * slope, pixel * slope) * step(d, -0.02);
                let rim = 1.0 - smoothstep(0.008, 0.008 + pixel * 1.5, abs(d));
                let inside = mix(vec3f(0.0025, 0.014, 0.032), vec3f(0.008, 0.07, 0.16), saturate(-d * 2.2));
                let color = mix(inside, vec3f(0.16, 0.5, 0.75), rings);
                return Hit(mix(color, vec3f(1.0, 0.5, 0.16), rim), t);
            }
            range.x = t;
        } else if (in_front) {
            return Hit(background, FAR);
        }
    }

    var t = range.x;
    for (var i = 0; i < 160; i++) {
        let p = origin + dir * t;
        let d = field(p);
        if (d < 0.002) {
            let n = normal_at(p);
            let pixel = t * g.right.w * 2.0 / g.screen.y;
            let rim = pow(1.0 - saturate(-dot(n, dir)), 2.5);
            let lamp = saturate(dot(n, normalize(vec3f(0.35, 0.8, 0.45)))) * 0.75 + 0.25;
            let stripe = lines(p.y, 0.046, 0.0035, pixel) * lamp;
            let color = vec3f(0.006, 0.032, 0.05) * lamp + BLUE * rim * 0.5
                + vec3f(0.5, 0.56, 0.5) * stripe * 0.65;
            return Hit(color, t);
        }
        t += max(d * 0.75, 0.004);
        if (t > range.y) {
            break;
        }
    }
    return Hit(background, FAR);
}

// A thin slab of the density behind the cut, bright where the cloud is thick.
fn march_density(origin: vec3f, dir: vec3f, uv: vec2f, pixel: vec2f) -> Hit {
    let background = stage_background(uv);
    let range = box_range(origin, dir);
    let cut = cut_distance(origin, dir, range);
    if (range.x >= range.y || cut < 0.0) {
        return Hit(background, FAR);
    }

    const STEPS: i32 = 14;
    var amount = 0.0;
    for (var i = 0; i < STEPS; i++) {
        let p = origin + dir * (cut + (f32(i) + noise_offset(pixel)) * 0.007);
        let fine = textureSampleLevel(noise_tex, tiled, (p - g.wind.xyz * 1.3) * 2.9, 0.0).b;
        amount += density(field(p) * 0.22 + g.noise.z * 0.6 * (0.5 - fine)) / f32(STEPS);
    }

    let glow = mix(vec3f(0.02, 0.09, 0.3), vec3f(0.72, 0.84, 0.95), smoothstep(0.25, 1.0, amount));
    return Hit(mix(background, glow, smoothstep(0.0, 0.3, amount)), cut);
}

// Offset of this frame inside the pixel. The history averages them: free anti-aliasing.
fn subpixel() -> vec2f {
    return fract(vec2f(0.5) + g.frame.z * vec2f(0.75487766, 0.56984029)) - 0.5;
}

@fragment
fn fs_march(in: Screen) -> @location(0) vec4f {
    let uv = (in.pos.xy + subpixel()) / g.frame.xy;
    let origin = g.eye.xyz;
    let dir = view_ray(uv);

    var hit: Hit;
    switch mode() {
        case MODE_CLOUD: {
            let straight_only = uv.x < g.screen.z;
            hit = march_cloud(origin, dir, in.pos.xy, select(g.sun.w, 0.0, straight_only));
        }
        case MODE_SURFACE, MODE_SECTION: {
            hit = march_surface(origin, dir, uv);
        }
        case MODE_DENSITY: {
            hit = march_density(origin, dir, uv, in.pos.xy);
        }
        default: {
            hit = Hit(stage_background(uv), FAR);
        }
    }
    return vec4f(hit.color, hit.distance);
}
