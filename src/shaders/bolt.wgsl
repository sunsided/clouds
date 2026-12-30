// The bolts of lightning, drawn as light: first the hot channels, then their bloom. The
// present pass adds both before the tonemap, which burns the core white and keeps the colour
// of the rim.

@group(0) @binding(10) var bolt_tex: texture_2d<f32>;
@group(0) @binding(11) var bloom_tex: texture_2d<f32>;

struct Bolt {
    @builtin(position) pos: vec4f,
    @location(0) color: vec3f,
    // Along and across the piece, in world units from its start.
    @location(1) at: vec2f,
    // Length, half width at the start, half width at the end, way from the root of the bolt.
    @location(2) @interpolate(flat) shape: vec4f,
    // Brightness, size of a pixel in world units.
    @location(3) @interpolate(flat) light: vec2f,
    @location(4) distance: f32,
}

// How far the glow around the channel reaches, in half widths.
const REACH: f32 = 16.0;

@vertex
fn vs_bolt(
    @builtin(vertex_index) vertex: u32,
    @location(0) from_width: vec4f,
    @location(1) to_width: vec4f,
    @location(2) color_level: vec4f,
    @location(3) way: f32,
) -> Bolt {
    let end = f32(vertex & 1u);
    let side = f32((vertex >> 1u) & 1u) * 2.0 - 1.0;
    let span = to_width.xyz - from_width.xyz;
    let size = max(length(span), 1e-5);
    let along = span / size;

    let to_eye = g.eye.xyz - mix(from_width.xyz, to_width.xyz, end);
    let away = max(length(to_eye), 1e-3);
    // A piece that points at the camera has no side of its own.
    let across = cross(along, to_eye / away);
    let normal = across / max(length(across), 1e-3);
    let pixel = away * g.right.w * 2.0 / g.screen.y;
    let reach = max(from_width.w, to_width.w) * REACH + pixel * 3.0;

    // Longer than the piece at both ends: the glow is round there and hides the joints.
    let x = mix(-reach, size + reach, end);
    let world = from_width.xyz + along * x + normal * side * reach;
    return Bolt(
        project(world),
        color_level.rgb,
        vec2f(x, side * reach),
        vec4f(size, from_width.w, to_width.w, way),
        vec2f(color_level.w, pixel),
        away,
    );
}

// Smooth noise along a line, -1..1.
fn line_noise(x: f32) -> f32 {
    let i = floor(x);
    let t = x - i;
    let hash = fract(sin(vec2f(i, i + 1.0) * 127.1) * 43758.547);
    return mix(hash.x, hash.y, t * t * (3.0 - 2.0 * t)) * 2.0 - 1.0;
}

@fragment
fn fs_bolt(in: Bolt) -> @location(0) vec4f {
    let x = clamp(in.at.x, 0.0, in.shape.x);
    let width = mix(in.shape.y, in.shape.z, x / in.shape.x);
    // Finer kinks than the pieces have. They depend on the way only, so they join up.
    let way = in.shape.w + x;
    let kink = (line_noise(way * 26.0) + 0.4 * line_noise(way * 67.0)) * width * 1.1;
    let beyond = in.at.x - x;
    let far = length(vec2f(beyond, in.at.y - kink));
    // The glow is too wide to follow each kink.
    let around = length(vec2f(beyond, in.at.y));

    // A channel thinner than a pixel gets dimmer, not wider. Squared, as thin ones carry less
    // current, too: branches fade out at their tips.
    let core = max(width, in.light.y * 0.7);
    let thin = pow(min(width / core, 1.0), 2.0);
    let heat = 1.0 + 0.35 * line_noise(way * 17.0);
    let hot = exp(-pow(far / core, 2.0)) * thin * heat;
    let edge = max(1.0 - around / (max(in.shape.y, in.shape.z) * REACH), 0.0);
    let near = 1.0 / (1.0 + pow(around / (width * 2.2), 2.0)) * edge * edge * thin;

    // The cloud in front swallows the channel, but its glow still shines through.
    let depth = textureSampleLevel(history_tex, clamped, in.pos.xy / g.screen.xy, 0.0).a;
    let behind = max(in.distance - depth - 0.05, 0.0);
    let light = (mix(in.color, vec3f(1.0), 0.25) * hot * 20.0) * exp(-behind * 9.0)
        + in.color * near * 1.5 * exp(-behind * 4.0);
    return vec4f(light * in.light.x, 1.0);
}

// Samples on each side of a blurred pixel, and the reach of the blur in window heights.
const TAPS: i32 = 24;
const BLOOM: f32 = 0.13;

// Shrinks the channels to a quarter. Each sample is the mean of 2 x 2 pixels, so none is lost
// and thin channels do not leave stripes in the blur.
@fragment
fn fs_shrink(in: Screen) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(bolt_tex));
    let middle = in.pos.xy * 4.0;
    var sum = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let at = middle + vec2f(f32(i % 2), f32(i / 2)) * 2.0 - 1.0;
        sum += textureSampleLevel(bolt_tex, clamped, at / size, 0.0).rgb;
    }
    return vec4f(sum / 4.0, 1.0);
}

// Blurs along `axis`, which is as long as the blur reaches.
fn blur(uv: vec2f, axis: vec2f) -> vec4f {
    var sum = vec3f(0.0);
    for (var i = -TAPS; i <= TAPS; i++) {
        let t = f32(i) / f32(TAPS);
        sum += textureSampleLevel(bolt_tex, clamped, uv + axis * t, 0.0).rgb * exp(-t * t * 5.0);
    }
    return vec4f(sum / f32(TAPS), 1.0);
}

@fragment
fn fs_bloom_x(in: Screen) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(bolt_tex));
    return blur(in.pos.xy / size, vec2f(BLOOM * size.y / size.x, 0.0));
}

@fragment
fn fs_bloom_y(in: Screen) -> @location(0) vec4f {
    return blur(in.pos.xy / vec2f(textureDimensions(bolt_tex)), vec2f(0.0, BLOOM));
}

// All light of the bolts at `uv`.
fn bolt_light(uv: vec2f) -> vec3f {
    return textureSampleLevel(bolt_tex, clamped, uv, 0.0).rgb
        + textureSampleLevel(bloom_tex, clamped, uv, 0.0).rgb * 0.22;
}
