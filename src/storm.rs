//! Lightning: when it strikes, the path it takes, and how bright it is at each moment.

use std::f32::consts::TAU;

use game_toolkit::prelude::Rng;

use crate::cloud::{BASE_Y, Sphere};

/// The most pieces of one bolt.
const MAX_PIECES: usize = 480;
/// The most pieces that all visible bolts have together.
pub const MAX_SEGMENTS: usize = MAX_PIECES * MAX_STRIKES;
/// The most strikes at the same time. The shader has a fixed array.
pub const MAX_STRIKES: usize = 4;
/// Shortest pause between two softer flashes, in seconds. It keeps them below 3 per second.
const SOFT_PAUSE: f32 = 0.4;
/// Seconds that the leader needs to grow, before the first return stroke.
const LEADER_SECONDS: f32 = 0.11;
/// Part of [`LEADER_SECONDS`] that the leader needs for one channel.
const LEADER_WAY: f32 = 0.35;
/// Brightness of the leader, compared with a return stroke of strength 1.
const LEADER_LIGHT: f32 = 0.12;

/// The colour of a bolt close to the ground or the cloud, in linear RGB.
const VIOLET: [f32; 3] = [0.55, 0.62, 1.0];
/// The colour at the foot of a jet.
const JET: [f32; 3] = [0.2, 0.35, 1.0];
/// The colour at the top of a jet, where the air is thin.
const SPRITE: [f32; 3] = [1.0, 0.12, 0.22];

/// Where a strike goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A flash inside the cloud, without a visible bolt.
    Internal,
    /// Bolts that crawl over the outside of the cloud.
    Crawler,
    /// A bolt from the underside to the ground.
    Ground,
    /// A jet from the top of the cloud into the sky, blue below and red above.
    Skyward,
}

impl Kind {
    /// All kinds, in the order of the `--shot` option.
    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub const ALL: [Self; 4] = [Self::Internal, Self::Crawler, Self::Ground, Self::Skyward];

    /// A random kind. Most lightning stays inside the cloud.
    fn random(rng: &mut Rng) -> Self {
        match rng.next_f32() {
            x if x < 0.45 => Self::Internal,
            x if x < 0.65 => Self::Crawler,
            x if x < 0.87 => Self::Ground,
            _ => Self::Skyward,
        }
    }
}

/// One straight piece of a bolt, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Segment {
    /// Start in world units.
    from: [f32; 3],
    /// Half width of the bright channel at the start, in world units.
    from_width: f32,
    /// End in world units.
    to: [f32; 3],
    /// Half width at the end.
    to_width: f32,
    /// Colour of the glow in linear RGB.
    color: [f32; 3],
    /// Brightness.
    level: f32,
    /// Way along the bolt from its root, in world units. Places the fine kinks.
    way: f32,
}

/// A piece of a bolt that is ready to shine.
struct Piece {
    /// The piece at brightness 1.
    segment: Segment,
    /// When the leader gets here, `0.0..=1.0`.
    reached: f32,
    /// Whether it belongs to the main channel. Only that one lights up again.
    trunk: bool,
}

/// A new strike, for its thunder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    /// Where it went.
    pub kind: Kind,
    /// Where its light comes from, in world units.
    pub position: [f32; 3],
}

/// The light of a strike on the cloud, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Flash {
    /// Position in world units.
    pub position: [f32; 3],
    /// Strength. 0 is no flash.
    pub strength: f32,
    /// Colour in linear RGB. The fourth value is unused.
    pub color: [f32; 4],
}

/// One return stroke: its start in seconds, and its strength.
type Stroke = (f32, f32);

/// One lightning.
struct Strike {
    /// The bolt. Empty for a flash inside the cloud.
    pieces: Vec<Piece>,
    /// Where its light comes from.
    light: Flash,
    /// The return strokes, in order of time.
    strokes: Vec<Stroke>,
    /// Seconds since the leader started.
    age: f32,
    /// One slow, dim pulse in place of the flicker.
    soft: bool,
}

/// All lightning of the cloud.
pub struct Storm {
    /// Decides everything. A seed repeats its storm.
    rng: Rng,
    /// The strikes that are still visible.
    strikes: Vec<Strike>,
    /// Seconds until the next strike.
    wait: f32,
    /// Seconds since the last strike.
    since_last: f32,
}

impl Storm {
    /// A quiet sky.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            strikes: Vec::new(),
            wait: 0.6,
            since_last: f32::INFINITY,
        }
    }

    /// Ends all lightning at once.
    pub fn clear(&mut self) {
        self.strikes.clear();
    }

    /// Advances by `dt` seconds. `rate` in `0.0..=1.0` says how often lightning strikes, 0 is
    /// never. Returns a new strike.
    pub fn update(&mut self, dt: f32, rate: f32, soft: bool, spheres: &[Sphere]) -> Option<Struck> {
        self.since_last += dt;
        for strike in &mut self.strikes {
            strike.age += dt;
        }
        self.strikes.retain(|strike| strike.rest() > 0.0);

        if rate <= 0.0 {
            return None;
        }
        self.wait -= dt;
        if self.wait > 0.0 {
            return None;
        }

        // From 8 seconds down to half a second, and never in a regular beat.
        let mean = 8.0 * (0.5_f32 / 8.0).powf(rate.min(1.0));
        self.wait = mean * between(&mut self.rng, 0.25, 1.75);
        let kind = Kind::random(&mut self.rng);
        self.strike(kind, soft, spheres)
    }

    /// Strikes now, with a random kind. See [`Self::strike`].
    pub fn strike_any(&mut self, soft: bool, spheres: &[Sphere]) -> Option<Struck> {
        let kind = Kind::random(&mut self.rng);
        self.strike(kind, soft, spheres)
    }

    /// Strikes now. Returns the strike, or `None` if there is no room for another strike or
    /// if a softer flash would follow too soon.
    pub fn strike(&mut self, kind: Kind, soft: bool, spheres: &[Sphere]) -> Option<Struck> {
        let too_soon = soft && self.since_last < SOFT_PAUSE;
        if self.strikes.len() >= MAX_STRIKES || too_soon || spheres.is_empty() {
            return None;
        }

        let strike = Strike::new(kind, soft, spheres, &mut self.rng);
        let position = strike.light.position;
        self.strikes.push(strike);
        self.since_last = 0.0;
        Some(Struck { kind, position })
    }

    /// Moves all strikes to their brightest moment, for a picture.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "only shots and tests use it")
    )]
    pub fn hold_peak(&mut self) {
        for strike in &mut self.strikes {
            strike.age = if strike.soft { 0.2 } else { LEADER_SECONDS };
        }
    }

    /// The light on the cloud. Unused places have strength 0.
    pub fn flashes(&self) -> [Flash; MAX_STRIKES] {
        std::array::from_fn(|i| {
            self.strikes
                .get(i)
                .map_or_else(Flash::default, |strike| Flash {
                    strength: strike.light.strength * strike.brightness(true),
                    ..strike.light
                })
        })
    }

    /// The visible bolts, at most [`MAX_SEGMENTS`] pieces, with their brightness as level.
    pub fn segments(&self) -> Vec<Segment> {
        self.strikes
            .iter()
            .flat_map(Strike::visible)
            .take(MAX_SEGMENTS)
            .collect()
    }
}

impl Strike {
    /// Makes a strike on a cloud. `spheres` must not be empty.
    fn new(kind: Kind, soft: bool, spheres: &[Sphere], rng: &mut Rng) -> Self {
        let (pieces, position, strength) = match kind {
            Kind::Internal => (Vec::new(), pick(spheres, 1.0, rng).center, 2.6),
            Kind::Crawler => crawler(spheres, rng),
            Kind::Ground => ground(spheres, rng),
            Kind::Skyward => skyward(spheres, rng),
        };
        let [r, g, b] = if kind == Kind::Skyward { JET } else { VIOLET };

        Self {
            pieces,
            light: Flash {
                position,
                strength: strength * between(rng, 0.7, 1.3),
                color: [r, g, b, 0.0],
            },
            strokes: strokes(rng),
            age: 0.0,
            soft,
        }
    }

    /// Seconds until the last light is gone.
    fn rest(&self) -> f32 {
        let last = self.strokes.last().map_or(0.0, |(start, _)| *start);
        last + 1.3 - self.age
    }

    /// Brightness now, about 1 at the start of a strong return stroke. Ends at exactly 0. The
    /// later strokes only run through the main channel, `trunk`.
    fn brightness(&self, trunk: bool) -> f32 {
        self.glow(trunk) * (self.rest() / 0.4).clamp(0.0, 1.0)
    }

    /// Brightness of the leader and the return strokes, which never fades completely.
    fn glow(&self, trunk: bool) -> f32 {
        if self.soft {
            // Rises within a fifth of a second and fades slowly.
            let rise = (self.age / 0.2).min(1.0);
            return 0.4 * rise * rise * (-(self.age - 0.2).max(0.0) * 4.0).exp();
        }
        if self.age < LEADER_SECONDS {
            return LEADER_LIGHT * self.age / LEADER_SECONDS;
        }

        self.strokes
            .iter()
            .take(if trunk { usize::MAX } else { 1 })
            .filter(|(start, _)| self.age >= *start)
            .map(|(start, strength)| {
                let t = self.age - start;
                strength * ((-t * 24.0).exp() + 0.16 * (-t * 4.5).exp())
            })
            .sum()
    }

    /// The pieces that the leader has reached, with their brightness.
    fn visible(&self) -> impl Iterator<Item = Segment> + '_ {
        let [trunk, branch] = [true, false].map(|trunk| self.brightness(trunk));
        let grown = if self.soft {
            1.0
        } else {
            self.age / LEADER_SECONDS
        };

        self.pieces
            .iter()
            .filter(move |piece| piece.reached <= grown)
            .map(move |piece| Segment {
                level: if piece.trunk { trunk } else { branch },
                ..piece.segment
            })
    }
}

/// The return strokes of one strike: a strong first one, then irregular flicker.
fn strokes(rng: &mut Rng) -> Vec<Stroke> {
    let count = rng.range_u32(1..6);
    let mut start = LEADER_SECONDS;

    (0..count)
        .map(|i| {
            let strength = if i == 0 { 1.0 } else { between(rng, 0.3, 1.1) };
            let stroke = (start, strength);
            start += between(rng, 0.045, 0.19);
            stroke
        })
        .collect()
}

/// A bolt with the position and the strength of its light.
type Bolt = (Vec<Piece>, [f32; 3], f32);

/// A channel of a bolt and how it branches.
#[derive(Clone, Copy)]
struct Channel {
    /// Start in world units.
    from: [f32; 3],
    /// End in world units.
    to: [f32; 3],
    /// It has `2^detail` pieces.
    detail: u8,
    /// Half width at the start, in world units.
    width: f32,
    /// Half width at the end, compared with the start.
    end: f32,
    /// When the leader gets to the start, `0.0..=1.0`.
    start: f32,
    /// Number of branches.
    branches: u8,
    /// Length of the longest branches, compared with the channel.
    reach: f32,
    /// How often branches branch again. Bounds the recursion of [`grow`].
    order: u8,
    /// Whether this is a main channel.
    trunk: bool,
}

/// Bolts from the underside to far below the picture.
fn ground(spheres: &[Sphere], rng: &mut Rng) -> Bolt {
    let sphere = pick(spheres, 1.0, rng);
    let from = [sphere.center[0], BASE_Y + 0.12, sphere.center[2]];
    let to = [
        from[0] + between(rng, -0.8, 0.8),
        -3.4,
        from[2] + between(rng, -0.4, 0.4),
    ];

    let mut bolt = Vec::new();
    let trunk = Channel {
        from,
        to,
        detail: 7,
        width: between(rng, 0.008, 0.012),
        end: 0.6,
        start: 0.0,
        branches: 7,
        reach: 0.42,
        order: 1,
        trunk: true,
    };
    grow(&mut bolt, trunk, rng, &|_| VIOLET);
    (bolt, [from[0], BASE_Y + 0.02, from[2]], 1.1)
}

/// Bolts from the top of the cloud into the sky, which fan out and turn red.
fn skyward(spheres: &[Sphere], rng: &mut Rng) -> Bolt {
    let top = spheres
        .iter()
        .max_by(|a, b| a.center[1].total_cmp(&b.center[1]))
        .map_or([0.0; 3], |s| s.center);
    let height = between(rng, 0.9, 1.3);
    let to = [
        top[0] + between(rng, -0.3, 0.3),
        top[1] + height,
        top[2] + between(rng, -0.2, 0.2),
    ];
    let tint = |p: [f32; 3]| {
        let up = ((p[1] - top[1]) / height).clamp(0.0, 1.0);
        std::array::from_fn(|i| JET[i] + (SPRITE[i] - JET[i]) * up * up)
    };

    let mut bolt = Vec::new();
    let trunk = Channel {
        from: top,
        to,
        detail: 6,
        width: 0.011,
        end: 0.6,
        start: 0.0,
        branches: 12,
        reach: 0.6,
        order: 1,
        trunk: true,
    };
    grow(&mut bolt, trunk, rng, &tint);
    (bolt, top, 1.0)
}

/// Bolts that break out of a glowing core in the cloud, creep over its outside, and run dry.
///
/// They all begin at the light: a bolt that begins on the outside looks painted on.
fn crawler(spheres: &[Sphere], rng: &mut Rng) -> Bolt {
    // More often towards the front, where the camera starts.
    let angle = between(rng, -1.0, 1.0);
    let side = [angle.sin(), 0.0, angle.cos()];
    let core = outside(spheres, pick(spheres, 1.0, rng).center, side, 0.55);

    let mut bolt = Vec::new();
    let arms = rng.range_u32(2..4);
    let mut turn = between(rng, 0.0, TAU);
    for _ in 0..arms {
        let near = creep(spheres, core, side, turn, between(rng, 0.3, 0.6));
        turn += between(rng, -0.6, 0.6);
        let far = creep(spheres, near, side, turn, between(rng, 0.4, 0.9));
        turn += TAU / 3.0;

        let mut hop = Channel {
            from: core,
            to: near,
            detail: 5,
            width: 0.009,
            end: 0.7,
            start: 0.0,
            branches: 2,
            reach: 0.5,
            order: 1,
            trunk: true,
        };
        grow(&mut bolt, hop, rng, &|_| VIOLET);

        hop.from = near;
        hop.to = far;
        hop.width *= hop.end;
        hop.end = 0.1;
        hop.start = LEADER_WAY;
        hop.branches = 4;
        grow(&mut bolt, hop, rng, &|_| VIOLET);
    }

    (bolt, core, 1.5)
}

/// The point `way` further over the cloud from `from`, in the direction `turn` as seen from
/// `side`. Turns shorter where the cloud ends.
fn creep(spheres: &[Sphere], from: [f32; 3], side: [f32; 3], turn: f32, way: f32) -> [f32; 3] {
    let (up, across) = turn.sin_cos();
    let mut way = way;

    for _ in 0..4 {
        let to = [
            from[0] + side[2] * across * way,
            (from[1] + up * way * 0.7).max(BASE_Y + 0.12),
            from[2] - side[0] * across * way,
        ];
        let to = outside(spheres, to, side, 1.0);
        // Without cloud in front of the middle, `to` stays in the middle.
        if to[0] * side[0] + to[2] * side[2] > 0.1 {
            return to;
        }
        way *= 0.6;
    }

    from
}

/// Moves `point` along `side`: to the middle of the cloud for a `depth` of 0, to just outside
/// of its surface for 1.
fn outside(spheres: &[Sphere], point: [f32; 3], side: [f32; 3], depth: f32) -> [f32; 3] {
    let front = point[0] * side[0] + point[2] * side[2];
    let middle: [f32; 3] = std::array::from_fn(|i| point[i] - side[i] * front);
    let way = surface(spheres, middle, side);
    let way = if way > 0.0 { (way + 0.03) * depth } else { 0.0 };
    std::array::from_fn(|i| middle[i] + side[i] * way)
}

/// Adds a channel with its branches to `bolt`. `tint` is the colour at a point.
///
/// The recursion ends after [`Channel::order`] levels.
fn grow(
    bolt: &mut Vec<Piece>,
    channel: Channel,
    rng: &mut Rng,
    tint: &impl Fn([f32; 3]) -> [f32; 3],
) {
    let points = path(channel.from, channel.to, channel.detail, 0.17, rng);
    add_path(bolt, &points, channel, rng, tint);
    let length = distance(channel.from, channel.to);

    for _ in 0..channel.branches {
        let index = rng.range_usize(0..(points.len() * 4 / 5).max(1));
        let from = points[index];
        let along = distance(channel.from, from) / length.max(1e-3);
        // Most branches are short.
        let size = length * channel.reach * between(rng, 0.45, 1.0).powi(2);
        // Forward along the channel, but well to one side.
        let to = std::array::from_fn(|i| {
            let forward = (channel.to[i] - channel.from[i]) / length.max(1e-3);
            from[i] + (forward * 0.75 + between(rng, -0.8, 0.8)) * size
        });

        let branch = Channel {
            from,
            to,
            detail: channel.detail.saturating_sub(2).clamp(2, 5),
            width: channel.width * between(rng, 0.3, 0.6),
            // It fades to a hair.
            end: 0.1,
            start: (channel.start + along * LEADER_WAY).min(1.0),
            branches: if channel.order > 0 { 2 } else { 0 },
            reach: 0.6,
            order: channel.order.saturating_sub(1),
            trunk: false,
        };
        grow(bolt, branch, rng, tint);
    }
}

/// Adds the pieces of one channel. It gets thinner towards its end.
fn add_path(
    bolt: &mut Vec<Piece>,
    points: &[[f32; 3]],
    channel: Channel,
    rng: &mut Rng,
    tint: &impl Fn([f32; 3]) -> [f32; 3],
) {
    let step = 1.0 / f32::from(u16::try_from(points.len()).unwrap_or(u16::MAX));
    let width = |along: f32| channel.width * (1.0 + (channel.end - 1.0) * along);
    let mut along = 0.0;
    // Every channel has its own kinks.
    let mut way = between(rng, 0.0, 20.0);

    for pair in points.windows(2) {
        bolt.push(Piece {
            segment: Segment {
                from: pair[0],
                from_width: width(along),
                to: pair[1],
                to_width: width(along + step),
                color: tint(pair[0]),
                level: 1.0,
                way,
            },
            reached: (channel.start + along * LEADER_WAY).min(1.0),
            trunk: channel.trunk,
        });
        along += step;
        way += distance(pair[0], pair[1]);
    }
}

/// How far it is from `start` in the direction `side` to the outside of the last sphere.
fn surface(spheres: &[Sphere], start: [f32; 3], side: [f32; 3]) -> f32 {
    spheres
        .iter()
        .filter_map(|s| {
            let to: [f32; 3] = std::array::from_fn(|i| s.center[i] - start[i]);
            let along = to[0] * side[0] + to[1] * side[1] + to[2] * side[2];
            let aside = to[0] * to[0] + to[1] * to[1] + to[2] * to[2] - along * along;
            let half = s.radius * s.radius - aside;
            (half > 0.0).then(|| along + half.sqrt())
        })
        .fold(0.0, f32::max)
}

/// A jagged line of `2^depth + 1` points, made by moving midpoints aside again and again.
/// `jag` is the first movement as a fraction of the length.
fn path(from: [f32; 3], to: [f32; 3], depth: u8, jag: f32, rng: &mut Rng) -> Vec<[f32; 3]> {
    let length = distance(from, to);
    let mut points = vec![from, to];
    let mut reach = length * jag;

    for _ in 0..depth {
        let mut finer = Vec::with_capacity(points.len() * 2);
        for pair in points.windows(2) {
            let middle = std::array::from_fn(|i| {
                f32::midpoint(pair[0][i], pair[1][i]) + between(rng, -reach, reach) * 0.5
            });
            finer.extend([pair[0], middle]);
        }

        finer.push(to);
        points = finer;
        reach *= 0.56;
    }

    points
}

/// A random sphere of the towers. `layer` is the layer to take it from, if it has any.
fn pick(spheres: &[Sphere], layer: f32, rng: &mut Rng) -> Sphere {
    let mut sphere = spheres[rng.range_usize(0..spheres.len())];
    for _ in 0..8 {
        if (sphere.layer - layer).abs() < 0.5 {
            break;
        }
        sphere = spheres[rng.range_usize(0..spheres.len())];
    }

    sphere
}

/// A random number in `low..high`.
fn between(rng: &mut Rng, low: f32, high: f32) -> f32 {
    low + (high - low) * rng.next_f32()
}

/// The distance between two points.
pub fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::{HALF_EXTENT, PRESETS, spheres};

    /// The buffer has room for so many pieces, and a bolt must come out of the cloud.
    #[test]
    fn every_bolt_fits_and_starts_in_the_cloud() {
        for preset in &PRESETS {
            let spheres = spheres(&preset.shape);
            for seed in 1..60 {
                for kind in Kind::ALL {
                    let mut rng = Rng::new(seed);
                    let strike = Strike::new(kind, false, &spheres, &mut rng);

                    assert!(
                        strike.pieces.len() <= MAX_PIECES,
                        "{kind:?} {}",
                        strike.pieces.len()
                    );
                    if let Some(first) = strike.pieces.first().map(|p| p.segment) {
                        for (x, half) in first.from.iter().zip(HALF_EXTENT) {
                            assert!(x.abs() <= half + 0.1, "{kind:?} {first:?}");
                        }
                    }
                }
            }
        }
    }

    /// A seed repeats its storm.
    #[test]
    fn a_seed_repeats_its_storm() {
        let spheres = spheres(&PRESETS[0].shape);
        let run = |seed| {
            let mut storm = Storm::new(seed);
            storm.strike(Kind::Ground, false, &spheres);
            storm.hold_peak();
            storm.segments()
        };

        assert_ne!(run(5), []);
        assert_eq!(run(5), run(5));
        assert_ne!(run(5), run(6));
    }

    /// Softer flashes must stay below 3 per second, also when the user strikes in every frame.
    #[test]
    fn softer_flashes_are_rare_and_do_not_flicker() {
        let spheres = spheres(&PRESETS[0].shape);
        let mut storm = Storm::new(1);
        let total = |storm: &Storm| storm.flashes().iter().map(|f| f.strength).sum::<f32>();
        let mut rises = Vec::new();
        let mut last = 0.0;
        let mut rising = false;

        for frame in 0_u16..6000 {
            storm.update(0.01, 1.0, true, &spheres);
            storm.strike_any(true, &spheres);
            let now = total(&storm);
            if now > last && !rising {
                rises.push(frame);
            }
            rising = now > last;
            last = now;
        }

        assert!(rises.len() > 60, "the storm must go on");
        for window in rises.windows(4) {
            assert!(window[3] - window[0] >= 100, "4 flashes within a second");
        }
    }
}
