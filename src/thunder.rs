//! Thunder, made while it plays: a rumble of filtered noise, the shock waves of the channel,
//! and their echo.

mod echo;
mod shock;

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};

use game_toolkit::prelude::{Audio, PlayOptions, Rng, StereoStream, StreamHandle};

use echo::Echo;
use shock::Shock;

use crate::storm::Kind;

/// Samples per second.
const RATE: u16 = 48_000;
/// World units that the sound travels in a second. Far slower than in life, to tell the
/// distance of a strike by ear.
const SPEED: f32 = 2.4;
/// The most thunders at the same time. More only turn into noise.
const MAX_VOICES: usize = 6;
/// The longest thunder in seconds.
const MAX_LENGTH: f32 = 9.0;
/// Claps of one thunder.
const CLAPS: usize = 8;
/// Loudness of the crack.
const CRACK: f32 = 0.05;
/// How fast the limiter recovers, per second.
const RECOVERY: f32 = 3.0;
/// Samples that the limiter looks ahead, to be ready before a crack arrives.
const AHEAD: usize = 144;

/// Plays thunder. Silent if there is no sound device.
pub struct Thunder {
    /// Tells the audio thread about strikes: their kind and distance in world units.
    strikes: Sender<(Kind, f32)>,
    /// Controls the volume. `None` without a sound device.
    handle: Option<StreamHandle>,
}

impl Thunder {
    /// Opens the sound. In a browser it starts after the first click of the user.
    pub fn new(audio: Option<&mut Audio>) -> Self {
        let (strikes, receiver) = channel();
        let handle = audio.and_then(|audio| {
            let options = PlayOptions::default().deferred();
            audio
                .play_stereo_stream_with(Synth::new(receiver), u32::from(RATE), options)
                .inspect_err(|e| log::warn!("no thunder: {e}"))
                .ok()
        });

        Self { strikes, handle }
    }

    /// Lets it thunder for a strike at `distance` world units, after the way of the sound.
    pub fn strike(&self, kind: Kind, distance: f32) {
        // A queued sound would play all missed thunder at once.
        if self.handle.as_ref().is_some_and(|h| !h.is_pending())
            && self.strikes.send((kind, distance)).is_err()
        {
            log::debug!("the thunder has stopped");
        }
    }

    /// Turns the sound off or on.
    pub fn set_muted(&self, muted: bool) {
        if let Some(handle) = &self.handle {
            handle.set_volume(if muted { 0.0 } else { 1.0 });
        }
    }
}

/// The character of a thunder. Each one is drawn at random around the kind of its strike.
struct Voice {
    /// Seconds since the sound arrived. Negative while it is on its way.
    age: f32,
    /// Seconds until it has faded away.
    length: f32,
    /// 1 for a strike next to the ear, towards 0 far away.
    near: f32,
    /// The claps that make up the rumble.
    claps: [Clap; CLAPS],
    /// Lowest cutoff of the rumble in hertz. Low is a heavy, distant thunder.
    dark: f32,
    /// How much of the high tones is there at the start, in hertz.
    bright: f32,
    /// The crack. `None` for a muffled thunder.
    shock: Option<Shock>,
    /// Strength and frequency in hertz of the blow that is felt more than heard.
    boom: (f32, f32),
    /// Strength and speed in hertz of the slow swell of the rumble.
    roll: (f32, f32),
    /// Two low-pass filters for the rumble, and one for the swell.
    low: [f32; 3],
}

/// One clap: the sound of one part of the bolt, which arrives at its own time.
#[derive(Clone, Copy)]
struct Clap {
    /// Seconds after the first clap.
    start: f32,
    /// Strength.
    strength: f32,
    /// How fast it fades, per second.
    fade: f32,
}

/// Makes the samples, on the audio thread.
struct Synth {
    /// Kinds and distances of new strikes.
    strikes: Receiver<(Kind, f32)>,
    /// The thunders that play or are on their way.
    voices: Vec<Voice>,
    /// Makes the noise.
    rng: Rng,
    /// The land around, shared by all thunders.
    echo: Echo,
    /// Recent loudness, for the limiter.
    level: f32,
    /// How much the limiter lets through.
    gain: f32,
    /// The next samples of the limiter.
    ahead: VecDeque<[f32; 2]>,
}

impl Synth {
    /// A silent synth that listens to `strikes`.
    fn new(strikes: Receiver<(Kind, f32)>) -> Self {
        Self {
            strikes,
            voices: Vec::with_capacity(MAX_VOICES),
            rng: Rng::new(77),
            echo: Echo::new(),
            level: 0.0,
            gain: 1.0,
            ahead: VecDeque::from([[0.0; 2]; AHEAD]),
        }
    }

    /// Brings loud and quiet parts closer together, and keeps all below 1. It turns the volume
    /// down before a peak arrives: to cut off the peak would distort it.
    fn limit(&mut self, sample: [f32; 2]) -> [f32; 2] {
        let peak = sample[0].abs().max(sample[1].abs());
        self.level = (self.level * (1.0 - RECOVERY / RATE_F32)).max(peak);
        // Four times as loud comes out twice as loud.
        let loud = self.level.max(0.6);
        let goal = (0.6 / loud).sqrt().min(0.98 / loud);
        self.gain += (goal - self.gain) * smoothing(300.0, 1.0 / RATE_F32);

        self.ahead.push_back(sample);
        let now = self.ahead.pop_front().unwrap_or_default();
        now.map(|x| (x * self.gain).clamp(-1.0, 1.0))
    }

    /// Queues the thunder of a strike.
    fn start(&mut self, kind: Kind, distance: f32) {
        if self.voices.len() >= MAX_VOICES {
            return;
        }

        let voice = Voice::new(kind, distance, &mut self.rng);
        self.voices.push(voice);
    }
}

impl Voice {
    /// Draws the thunder of a strike at `distance` world units.
    fn new(kind: Kind, distance: f32, rng: &mut Rng) -> Self {
        let mut pick = |low: f32, high: f32| low + (high - low) * rng.next_f32();
        // The gap between claps, the strength of the blow and of the swell.
        let (gap, boom, roll) = match kind {
            // Muffled by the cloud: a long roll without a clear start.
            Kind::Internal => (pick(0.35, 0.8), pick(0.0, 0.4), pick(0.6, 1.0)),
            // Runs along the cloud: a crack, then a rattle.
            Kind::Crawler => (pick(0.12, 0.4), 0.1, pick(0.3, 0.8)),
            // Whip and blow.
            Kind::Ground => (pick(0.15, 0.6), pick(0.5, 0.9), pick(0.1, 0.7)),
            // Far up in thin air: a deep sigh.
            Kind::Skyward => (pick(0.5, 1.0), pick(0.3, 0.8), pick(0.5, 1.0)),
        };
        let slow_start = matches!(kind, Kind::Internal | Kind::Skyward);

        let mut start = 0.0;
        let claps = std::array::from_fn(|i| {
            let clap = Clap {
                start,
                strength: if i == 0 && !slow_start {
                    1.0
                } else {
                    pick(0.2, 0.95)
                },
                fade: pick(1.0, 3.2),
            };
            start += gap * pick(0.3, 1.8);
            clap
        });

        Self {
            age: -distance / SPEED,
            length: (start + 2.5).clamp(4.0, MAX_LENGTH),
            near: 1.0 / (1.0 + distance * distance * 0.12),
            claps,
            dark: pick(65.0, 150.0),
            bright: pick(700.0, 2400.0) * if slow_start { 0.3 } else { 1.0 },
            boom: (boom, pick(34.0, 58.0)),
            roll: (roll, pick(2.0, 7.0)),
            low: [0.0; 3],
            shock: Shock::new(kind, distance, rng),
        }
    }

    /// The next sample of the rumble, and of the crack for each ear. `noise` and `other` are
    /// white noise in `-1.0..=1.0`, `dt` is the length of a sample in seconds.
    fn sample(&mut self, noise: f32, other: f32, dt: f32) -> (f32, [f32; 2]) {
        self.age += dt;
        if self.age < 0.0 {
            return (0.0, [0.0; 2]);
        }

        let fade = (self.length - self.age).clamp(0.0, 1.0);
        let rumble = (self.rumble(noise, other, dt) + self.boom()) * fade;
        let crack = self.shock.as_mut().map_or([0.0; 2], Shock::sample);
        (rumble, crack.map(|x| x * CRACK * fade))
    }

    /// The claps, dull from the air and from the clouds on their way.
    fn rumble(&mut self, noise: f32, other: f32, dt: f32) -> f32 {
        let claps: f32 = self
            .claps
            .iter()
            .filter(|clap| self.age >= clap.start)
            .map(|clap| {
                let t = self.age - clap.start;
                clap.strength * (t * 40.0).min(1.0) * (-t * clap.fade).exp()
            })
            .sum();

        let cutoff = self.dark + self.bright * self.near * (-self.age * 3.0).exp();
        let k = smoothing(cutoff, dt);
        self.low[0] += (noise - self.low[0]) * k;
        self.low[1] += (self.low[0] - self.low[1]) * k;

        // Slow noise swells the rumble. A low cutoff takes away energy, so it needs more gain.
        let (depth, speed) = self.roll;
        self.low[2] += (other - self.low[2]) * smoothing(speed, dt);
        let swell = (1.0 + depth * self.low[2] * (RATE_F32 / speed).sqrt() * 0.6).clamp(0.1, 1.9);
        let gain = 0.55 * (RATE_F32 / (cutoff * 9.0)).sqrt();
        self.low[1] * claps * swell * gain * (0.5 + self.near) * 0.75
    }

    /// A deep tone that falls, for the blow of a close strike.
    fn boom(&self) -> f32 {
        let (strength, pitch) = self.boom;
        let t = self.age - self.claps[0].start;
        if t < 0.0 {
            return 0.0;
        }

        // The phase of a tone that falls from twice `pitch` to `pitch`.
        let turns = pitch * (t + (1.0 - (-t * 6.0).exp()) / 6.0);
        let shape = (t * 60.0).min(1.0) * (-t * 2.6).exp();
        (turns * std::f32::consts::TAU).sin() * shape * strength * (0.15 + self.near) * 0.6
    }
}

/// How far a low-pass filter with `cutoff` hertz moves in one sample of `dt` seconds.
fn smoothing(cutoff: f32, dt: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * cutoff * dt).exp()
}

/// [`RATE`] as a float.
const RATE_F32: f32 = 48_000.0;

impl StereoStream for Synth {
    fn fill(&mut self, out: &mut [[f32; 2]]) {
        while let Ok((kind, distance)) = self.strikes.try_recv() {
            self.start(kind, distance);
        }

        for sample in out {
            let [noise, other] = [(); 2].map(|()| self.rng.next_f32() * 2.0 - 1.0);
            let mut dry = [0.0; 2];
            let mut echo = 0.0;
            for voice in &mut self.voices {
                let (rumble, [left, right]) = voice.sample(noise, other, 1.0 / RATE_F32);
                dry[0] += rumble + left;
                dry[1] += rumble + right;
                echo += rumble * 0.12 + (left + right) * 0.07;
            }

            let wet = self.echo.sample(echo);
            *sample = self.limit([dry[0] + wet[0], dry[1] + wet[1]]);
        }
        self.voices.retain(|voice| voice.age < voice.length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of thunder of one strike, after its way through the air. The louder ear.
    fn thunder(kind: Kind, distance: f32, seed: u64, seconds: usize) -> Vec<f32> {
        let (sender, receiver) = channel();
        let mut synth = Synth::new(receiver);
        synth.rng = Rng::new(seed);
        synth.start(kind, distance);
        synth.voices[0].age = 0.0;
        drop(sender);

        let mut out = vec![[0.0; 2]; usize::from(RATE) * seconds];
        synth.fill(&mut out);
        out.iter().map(|[l, r]| l.abs().max(r.abs())).collect()
    }

    /// The loudest sample.
    fn peak(part: &[f32]) -> f32 {
        part.iter().copied().fold(0.0, f32::max)
    }

    /// Every thunder must be loud, stay in range, and end.
    #[test]
    fn thunder_rolls_and_ends() {
        for kind in Kind::ALL {
            for seed in 1..5 {
                let out = thunder(kind, 2.4, seed, 15);
                assert!(out.iter().all(|s| s.is_finite() && *s <= 1.0));
                assert!(peak(&out) > 0.2, "{kind:?} {seed} {}", peak(&out));

                let end = peak(&out[usize::from(RATE) * 14..]);
                assert!(end < 0.003, "{kind:?} {seed} {end}");
            }
        }
    }

    /// A strike to the ground must crack: it is loudest soon after it arrives, seen from where
    /// the camera starts.
    #[test]
    fn a_ground_strike_cracks_at_once() {
        for seed in 1..9 {
            let out = thunder(Kind::Ground, 5.3, seed, 6);
            let (start, rest) = out.split_at(usize::from(RATE) / 2);
            assert!(peak(start) > 0.5, "{seed} {}", peak(start));
            assert!(
                peak(start) > 1.3 * peak(rest),
                "{seed} {} {}",
                peak(start),
                peak(rest)
            );
        }
    }
}
