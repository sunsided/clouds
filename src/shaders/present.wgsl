// Blends the new frame into the history, and shows the history in the window.

@fragment
fn fs_resolve(in: Screen) -> @location(0) vec4f {
    let pixel = vec2i(in.pos.xy);
    let now = textureLoad(scene_tex, pixel, 0);
    let weight = g.frame.w;
    if (weight >= 1.0) {
        return now;
    }

    // Where was this point in the last frame?
    let uv = in.pos.xy / g.frame.xy;
    let world = g.eye.xyz + view_ray(uv) * now.a;
    let from_prev = world - g.prev_eye.xyz;
    let z = max(dot(from_prev, g.prev_forward.xyz), 1e-3);
    let x = dot(from_prev, g.prev_right.xyz) / (z * g.eye.w);
    let y = dot(from_prev, g.prev_up.xyz) / (z * g.right.w);
    let prev_uv = vec2f(x, -y) * 0.5 + 0.5;
    if (any(prev_uv < vec2f(0.0)) || any(prev_uv > vec2f(1.0))) {
        return now;
    }

    var old = textureSampleLevel(history_tex, clamped, prev_uv, 0.0);

    // In motion the history may be wrong: keep it within what the neighbours show now.
    if (weight >= 0.1) {
        var mean = vec3f(0.0);
        var square = vec3f(0.0);
        let last = vec2i(g.frame.xy) - 1;
        for (var i = 0; i < 9; i++) {
            let at = clamp(pixel + vec2i(i % 3, i / 3) - 1, vec2i(0), last);
            let c = textureLoad(scene_tex, at, 0).rgb;
            mean += c / 9.0;
            square += c * c / 9.0;
        }
        let spread = sqrt(max(square - mean * mean, vec3f(0.0))) * 1.5 + 0.004;
        old = vec4f(clamp(old.rgb, mean - spread, mean + spread), old.a);
    }

    return mix(old, now, weight);
}

// Filmic curve (Narkowicz 2015, a fit of ACES). Linear in, linear out.
fn tonemap(x: vec3f) -> vec3f {
    return saturate(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14));
}

@fragment
fn fs_present(in: Screen) -> @location(0) vec4f {
    let uv = in.pos.xy / g.screen.xy;
    var color = textureSampleLevel(history_tex, clamped, uv, 0.0).rgb;

    if (mode() == MODE_CLOUD) {
        let q = uv - 0.5;
        color *= 0.8 * g.horizon.w * (1.0 - 0.35 * dot(q, q));
        if (g.up.w > 0.0) {
            color += bolt_light(uv);
        }
        color = tonemap(color);
    }

    // Half a step of noise hides the bands in smooth skies.
    let grain = fract(52.9829189 * fract(dot(in.pos.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
    color += grain * (sqrt(color) * 2.0 + 0.02) / 255.0;
    return vec4f(max(color, vec3f(0.0)), 1.0);
}
