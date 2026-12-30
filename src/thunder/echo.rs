//! The echo of the land: what turns a bang into a thunder.

use super::RATE_F32;

/// Lengths of the delays that smear a sound, in samples. They share no factor.
const SMEAR: [usize; 4] = [331, 757, 1409, 2203];
/// Lengths of the delays of the echo, in samples. They share no factor.
const DELAYS: [usize; 4] = [3911, 5237, 6793, 8087];
/// Seconds until the echo is 60 dB quieter.
const LASTS: f32 = 3.6;
/// Highest frequency that the hills and the air send back, in hertz.
const DULL: f32 = 1300.0;

/// Echoes in both ears.
pub(super) struct Echo {
    /// Smears each click into a rush, so that no single echo stands out.
    smear: [Delay; 4],
    /// The echo runs around in these.
    delays: [Delay; 4],
    /// A low-pass filter for each delay.
    low: [f32; 4],
}

/// The last samples of a sound.
struct Delay {
    /// The samples. The oldest is at `at`.
    samples: Vec<f32>,
    /// Where the next sample goes.
    at: usize,
}

impl Echo {
    /// Silence.
    pub(super) fn new() -> Self {
        Self {
            smear: SMEAR.map(Delay::new),
            delays: DELAYS.map(Delay::new),
            low: [0.0; 4],
        }
    }

    /// Adds `input` and returns the echo for each ear.
    pub(super) fn sample(&mut self, input: f32) -> [f32; 2] {
        let smeared = self.smear.iter_mut().fold(input, |sound, delay| {
            let old = delay.oldest();
            let new = sound + old * 0.62;
            delay.push(new);
            old - new * 0.62
        });

        let old = self.delays.each_ref().map(Delay::oldest);
        let half = old.iter().sum::<f32>() * 0.5;
        let k = 1.0 - (-std::f32::consts::TAU * DULL / RATE_F32).exp();
        for (i, delay) in self.delays.iter_mut().enumerate() {
            // Every delay feeds all of them, without gain.
            self.low[i] += (old[i] - half - self.low[i]) * k;
            delay.push(smeared + self.low[i] * delay.gain());
        }

        [old[0] - old[2], old[1] - old[3]]
    }
}

impl Delay {
    /// A silent delay of `length` samples.
    fn new(length: usize) -> Self {
        Self {
            samples: vec![0.0; length],
            at: 0,
        }
    }

    /// The sample that went in a full length ago.
    fn oldest(&self) -> f32 {
        self.samples[self.at]
    }

    /// Puts `sample` in place of the oldest one.
    fn push(&mut self, sample: f32) {
        self.samples[self.at] = sample;
        self.at = (self.at + 1) % self.samples.len();
    }

    /// How much is left after one round, to fade within [`LASTS`].
    fn gain(&self) -> f32 {
        let length = u16::try_from(self.samples.len()).unwrap_or(u16::MAX);
        0.001_f32.powf(f32::from(length) / RATE_F32 / LASTS)
    }
}
