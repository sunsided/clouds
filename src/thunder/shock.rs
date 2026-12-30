//! The crack of a close thunder, made as nature does it.
//!
//! Lightning is a jagged channel, hundreds of metres long. It heats the air at once, so each
//! piece of it sends out a shock wave at the same moment. The waves of the nearest pieces
//! arrive almost together: that is the crack. The other ones come later and crackle.

use std::f32::consts::TAU;

use game_toolkit::prelude::Rng;

use super::RATE_F32;
use crate::storm::Kind;

/// Metres that sound travels in a second.
const SOUND: f32 = 343.0;
/// Metres for one world unit. The camera starts about 5 units away.
const METRES: f32 = 13.0;
/// Metres between the two ears. Far more than on a head: it makes the thunder wide.
const EARS: f32 = 2.6;
/// Samples that a wave can be long.
const RING: usize = 2048;

/// The shock waves of one strike, for both ears.
pub(super) struct Shock {
    /// Left and right.
    ears: [Ear; 2],
}

/// What one ear hears.
struct Ear {
    /// The waves, the latest first.
    waves: Vec<Wave>,
    /// The sum of the waves that have started. It starts over at its end.
    ring: Vec<f32>,
    /// Samples since the first wave of the strike.
    now: usize,
}

/// One shock wave: a jump up, a straight way down, and a jump back.
#[derive(Clone, Copy)]
struct Wave {
    /// Samples after the first wave of the strike.
    start: f32,
    /// Samples of each jump. The air rounds off the jumps on a long way.
    jump: f32,
    /// Samples from the top to the bottom.
    fall: f32,
    /// Height.
    level: f32,
}

/// A piece of the channel, seen from the ears: where it is in metres, and its strength.
type Source = ([f32; 3], f32);

impl Shock {
    /// The waves of a strike at `distance` world units. `None` if the cloud swallows them.
    pub(super) fn new(kind: Kind, distance: f32, rng: &mut Rng) -> Option<Self> {
        let away = (distance * METRES).max(25.0);
        let sources = match kind {
            Kind::Ground => ground(away, rng),
            Kind::Crawler => crawler(away, rng),
            Kind::Internal | Kind::Skyward => return None,
        };

        let nearest = sources
            .iter()
            .map(|(at, _)| length(*at))
            .fold(f32::INFINITY, f32::min);
        let strokes = strokes(rng);
        let ears = [-0.5, 0.5].map(|side| Ear {
            waves: waves(&sources, &strokes, side * EARS, nearest, rng),
            ring: vec![0.0; RING],
            now: 0,
        });
        Some(Self { ears })
    }

    /// The next sample for each ear.
    pub(super) fn sample(&mut self) -> [f32; 2] {
        self.ears.each_mut().map(Ear::sample)
    }
}

impl Ear {
    /// Starts the waves that arrive now, and returns the sum of all.
    fn sample(&mut self) -> f32 {
        while let Some(wave) = self.waves.pop_if(|w| w.start <= index(self.now)) {
            let late = index(self.now) - wave.start;
            let samples = (0..RING).map(|i| wave.at(index(i) + late));
            for (i, value) in samples.take(wave.samples()).enumerate() {
                self.ring[(self.now + i) % RING] += value;
            }
        }

        let sum = std::mem::take(&mut self.ring[self.now % RING]);
        self.now += 1;
        sum
    }
}

impl Wave {
    /// The pressure `t` samples after its start.
    fn at(&self, t: f32) -> f32 {
        let middle = t - self.jump;
        let after = middle - self.fall;
        let shape = if middle < 0.0 {
            t / self.jump
        } else if after < 0.0 {
            1.0 - 2.0 * middle / self.fall
        } else {
            (after / self.jump - 1.0).min(0.0)
        };
        shape * self.level
    }

    /// Its length in samples, at most [`RING`].
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 1..=RING"
    )]
    fn samples(&self) -> usize {
        (2.0 * self.jump + self.fall + 1.0).clamp(1.0, 2048.0) as usize
    }
}

/// Turns pieces of the channel into the waves that arrive at an ear, `side` metres from the
/// middle. The first wave of the whole strike comes from `nearest` metres.
fn waves(
    sources: &[Source],
    strokes: &[(f32, f32)],
    side: f32,
    nearest: f32,
    rng: &mut Rng,
) -> Vec<Wave> {
    let mut waves = Vec::with_capacity(sources.len() * strokes.len());
    for ([x, y, z], strength) in sources {
        let way = length([*x, *y - side, *z]);
        let far = way / 200.0;
        let jump = 1.5 + 9.0 * far;
        let fall = RATE_F32 * 0.0045 * far.powf(0.4) * between(rng, 0.6, 1.6);
        // Steeper than in life, where it is 1: the nearest pieces are the crack.
        let level = strength / far.powf(1.7);

        waves.extend(strokes.iter().map(|(later, weight)| Wave {
            start: ((way - nearest) / SOUND + later).max(0.0) * RATE_F32,
            jump,
            fall,
            level: level * weight,
        }));
    }

    waves.sort_by(|a, b| b.start.total_cmp(&a.start));
    waves
}

/// Starts in seconds and strengths of the return strokes. Some thunders crack twice.
fn strokes(rng: &mut Rng) -> Vec<(f32, f32)> {
    let more = [0, 0, 1, 1, 2][rng.range_usize(0..5)];
    let mut later = 0.0;

    std::iter::once((0.0, 1.0))
        .chain((0..more).map(|_| {
            later += between(rng, 0.07, 0.28);
            (later, between(rng, 0.25, 0.7))
        }))
        .collect()
}

/// A channel from the ground up into the cloud, `away` metres from the ears.
fn ground(away: f32, rng: &mut Rng) -> Vec<Source> {
    let height = between(rng, 1100.0, 2000.0);
    let mut sources = Vec::new();
    let trunk = Walk {
        from: [away, 0.0, 0.0],
        // It leans away, so that its foot is what cracks first.
        along: [between(rng, 0.0, 0.3), between(rng, -0.2, 0.2), 1.0],
        length: height,
        strength: 1.0,
    };
    trunk.add(&mut sources, rng);

    for _ in 0..rng.range_u32(5..11) {
        let (at, _) = sources[rng.range_usize(0..sources.len() / 2)];
        let branch = Walk {
            from: at,
            along: [between(rng, -1.0, 1.0), between(rng, -1.0, 1.0), -0.8],
            length: between(rng, 40.0, 260.0).min(at[2]),
            strength: between(rng, 0.2, 0.5),
        };
        branch.add(&mut sources, rng);
    }

    sources
}

/// A channel that runs past the ears in the height of the cloud.
fn crawler(away: f32, rng: &mut Rng) -> Vec<Source> {
    let turn = between(rng, 0.0, TAU);
    let along = [turn.cos(), turn.sin(), between(rng, -0.15, 0.15)];
    let length = between(rng, 900.0, 1700.0);
    let before = length * between(rng, 0.1, 0.5);
    let mut sources = Vec::new();

    // The cloud takes some of the sharpness, as the way is longer.
    let above = [away * 0.5, 0.0, away * 1.3];
    let trunk = Walk {
        from: std::array::from_fn(|i| above[i] - along[i] * before),
        along,
        length,
        strength: 0.8,
    };
    trunk.add(&mut sources, rng);
    sources
}

/// A jagged line of sources.
struct Walk {
    /// Start in metres.
    from: [f32; 3],
    /// Main direction.
    along: [f32; 3],
    /// Metres.
    length: f32,
    /// Strength for each metre, 1 for a main channel.
    strength: f32,
}

impl Walk {
    /// Walks the line in uneven steps and adds a source for each one.
    fn add(&self, sources: &mut Vec<Source>, rng: &mut Rng) {
        let mut at = self.from;
        let mut bend = [0.0_f32; 3];
        let mut walked = 0.0;

        while walked < self.length {
            let step = between(rng, 0.3, 2.2);
            // Bends last for some 50 metres. Where one runs across the view, its waves arrive
            // together as a clap.
            bend = bend.map(|b| b * 0.97 + between(rng, -0.28, 0.28));
            // The first metres are straight: their waves arrive as one.
            let straight = (walked / 40.0).min(1.0);
            let way: [f32; 3] = std::array::from_fn(|i| self.along[i] + bend[i] * straight);
            let size = length(way).max(1e-3);
            for (at, way) in at.iter_mut().zip(way) {
                *at += way / size * step;
            }
            walked += step;

            let fade = 1.0 - 0.6 * walked / self.length;
            sources.push((at, self.strength * step * fade * between(rng, 0.4, 1.6)));
        }
    }
}

/// The length of a vector.
fn length([x, y, z]: [f32; 3]) -> f32 {
    x.hypot(y).hypot(z)
}

/// A random number in `low..high`.
fn between(rng: &mut Rng, low: f32, high: f32) -> f32 {
    low + (high - low) * rng.next_f32()
}

/// A sample index as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "a thunder has fewer than 2^24 samples, exact in f32"
)]
fn index(i: usize) -> f32 {
    i as f32
}
