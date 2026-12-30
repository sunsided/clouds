//! Thunder, made from filtered noise while it plays.

use std::sync::mpsc::{Receiver, Sender, channel};

use game_toolkit::prelude::{Audio, AudioStream, PlayOptions, Rng, StreamHandle};

use crate::storm::Kind;

/// Samples per second.
const RATE: u16 = 32_000;
/// World units that the sound travels in a second. Far slower than in life, to tell the
/// distance of a strike by ear.
const SPEED: f32 = 2.4;
/// The most thunders at the same time. More only turn into noise.
const MAX_VOICES: usize = 6;
/// The longest thunder in seconds.
const MAX_LENGTH: f32 = 9.0;
/// Claps of one thunder.
const CLAPS: usize = 8;
/// Cracks of one thunder. Few enough to hear each one: many small ones sound like a broken
/// speaker.
const CRACKS: usize = 6;
/// How fast the limiter recovers, per second.
const RECOVERY: f32 = 4.0;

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
                .play_stream_with(Synth::new(receiver), u32::from(RATE), options)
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
    /// The sharp shocks at the start. Without strength for a muffled thunder.
    cracks: [Clap; CRACKS],
    /// When the strongest crack comes, and how strong it is.
    shock: (f32, f32),
    /// Strength and frequency in hertz of the blow that is felt more than heard.
    boom: (f32, f32),
    /// Strength and speed in hertz of the slow swell of the rumble.
    roll: (f32, f32),
    /// Two low-pass filters for the rumble, and one for the swell.
    low: [f32; 3],
    /// Two low-pass filters for the cracks, and one that takes away their bass.
    sharp: [f32; 3],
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
    /// Recent loudness, for the limiter.
    level: f32,
}

impl Synth {
    /// A silent synth that listens to `strikes`.
    fn new(strikes: Receiver<(Kind, f32)>) -> Self {
        Self {
            strikes,
            voices: Vec::with_capacity(MAX_VOICES),
            rng: Rng::new(77),
            level: 0.0,
        }
    }

    /// Turns loud parts down as a whole. To cut off their peaks would distort the bass.
    fn limit(&mut self, sample: f32, dt: f32) -> f32 {
        self.level = (self.level * (1.0 - RECOVERY * dt)).max(sample.abs());
        sample / self.level.max(1.0)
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
        // The gap between claps, the strength of the cracks, of the blow and of the swell.
        let (gap, crack, boom, roll) = match kind {
            // Muffled by the cloud: a long roll without a clear start.
            Kind::Internal => (pick(0.35, 0.8), 0.0, pick(0.0, 0.4), pick(0.6, 1.0)),
            // Runs along the cloud: several cracks, then a rattle.
            Kind::Crawler => (pick(0.12, 0.4), pick(0.4, 0.8), 0.1, pick(0.3, 0.8)),
            // Whip and blow.
            Kind::Ground => (
                pick(0.15, 0.6),
                pick(0.9, 1.4),
                pick(0.5, 0.9),
                pick(0.1, 0.7),
            ),
            // Far up in thin air: a deep sigh.
            Kind::Skyward => (pick(0.5, 1.0), 0.0, pick(0.3, 0.8), pick(0.5, 1.0)),
        };
        let slow_start = matches!(kind, Kind::Internal | Kind::Skyward);

        // Up to two weaker cracks can come before the strongest one.
        let strongest =
            [0, 0, 1, 2][usize::from(pick(0.0, 1.0) > 0.4) + usize::from(pick(0.0, 1.0) > 0.4)];
        let spread = if kind == Kind::Crawler { 2.0 } else { 1.0 };
        let mut time = 0.0;
        let mut shock = (0.0, 0.0);
        let cracks = std::array::from_fn(|i| {
            let main = i == strongest;
            let strength = crack * if main { 1.0 } else { pick(0.15, 0.6) };
            let fade = if main {
                pick(13.0, 24.0)
            } else {
                pick(22.0, 60.0)
            };
            let one = Clap {
                start: time,
                strength,
                fade,
            };
            if main {
                shock = (time, strength);
            }
            time += pick(0.025, 0.12) * spread;
            one
        });

        let mut start = shock.0;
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
            cracks,
            shock,
            boom: (boom, pick(34.0, 58.0)),
            roll: (roll, pick(2.0, 7.0)),
            low: [0.0; 3],
            sharp: [0.0; 3],
        }
    }

    /// The next sample. `noise` and `other` are white noise in `-1.0..=1.0`, `dt` is the length
    /// of a sample in seconds.
    fn sample(&mut self, noise: f32, other: f32, dt: f32) -> f32 {
        self.age += dt;
        if self.age < 0.0 {
            return 0.0;
        }

        let fade = (self.length - self.age).clamp(0.0, 1.0);
        (self.rumble(noise, other, dt) + self.crack(other, dt) + self.boom()) * fade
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
        let swell = (1.0 + depth * self.low[2] * (RATE_F32 / speed).sqrt() * 0.6).max(0.1);
        let gain = 0.55 * (RATE_F32 / (cutoff * 9.0)).sqrt();
        self.low[1] * claps * swell * gain * (0.5 + self.near) * 0.75
    }

    /// The cracks: noise that starts at once, and gets dull as its echoes come from further up
    /// the bolt. The strongest one also pushes the air.
    fn crack(&mut self, noise: f32, dt: f32) -> f32 {
        let (shock, strength) = self.shock;
        if strength <= 0.0 || self.age > 2.0 {
            return 0.0;
        }

        let level: f32 = self
            .cracks
            .iter()
            .filter(|crack| self.age >= crack.start)
            .map(|crack| {
                let t = self.age - crack.start;
                // Less than a millisecond: fast enough to be sharp, slow enough not to click.
                crack.strength * (t * 1500.0).min(1.0) * (-t * crack.fade).exp()
            })
            .sum();

        // It carries further than the rest of the high tones.
        let reach = self.near.sqrt();
        let since = (self.age - shock).max(0.0);
        let cutoff = 500.0 + 6500.0 * reach * (-since * 9.0).exp();
        let k = smoothing(cutoff, dt);
        self.sharp[0] += (noise - self.sharp[0]) * k;
        self.sharp[1] += (self.sharp[0] - self.sharp[1]) * k;
        self.sharp[2] += (self.sharp[1] - self.sharp[2]) * smoothing(160.0, dt);
        let snap = (self.sharp[1] - self.sharp[2]) * level * 2.1;

        let push = (since * 95.0 * std::f32::consts::TAU).sin() * (-since * 38.0).exp();
        (snap + push * strength * 0.6) * reach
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
const RATE_F32: f32 = 32_000.0;

impl AudioStream for Synth {
    fn fill(&mut self, out: &mut [f32]) {
        while let Ok((kind, distance)) = self.strikes.try_recv() {
            self.start(kind, distance);
        }

        for sample in out {
            let [noise, other] = [(); 2].map(|()| self.rng.next_f32() * 2.0 - 1.0);
            let sum: f32 = self
                .voices
                .iter_mut()
                .map(|voice| voice.sample(noise, other, 1.0 / RATE_F32))
                .sum();
            *sample = self.limit(sum, 1.0 / RATE_F32);
        }
        self.voices.retain(|voice| voice.age < voice.length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten seconds of thunder of a strike that is one second away.
    fn thunder(kind: Kind, seed: u64) -> Vec<f32> {
        let (sender, receiver) = channel();
        let mut synth = Synth::new(receiver);
        synth.rng = Rng::new(seed);
        sender.send((kind, SPEED)).expect("the synth listens");

        let mut out = vec![0.0; usize::from(RATE) * 11];
        synth.fill(&mut out);
        out
    }

    /// Every thunder must come late, be loud, stay in range, and end.
    #[test]
    fn thunder_arrives_rolls_and_ends() {
        for kind in Kind::ALL {
            for seed in 1..6 {
                let out = thunder(kind, seed);
                assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                let peaks: Vec<f32> = out
                    .chunks(usize::from(RATE))
                    .map(|second| second.iter().fold(0.0_f32, |max, s| max.max(s.abs())))
                    .collect();

                // It needs one second to arrive. Leave the last bit to the rounding.
                assert!(peaks[0] < 0.1, "{kind:?} {seed} {peaks:?}");
                let loudest = peaks.iter().copied().fold(0.0, f32::max);
                assert!(loudest > 0.2, "{kind:?} {seed} {peaks:?}");
                assert_eq!(peaks[10], 0.0, "{kind:?} {seed} {peaks:?}");
            }
        }
    }

    /// A strike to the ground must crack: it is loudest soon after it arrives, seen from where
    /// the camera starts.
    #[test]
    fn a_ground_strike_cracks_at_once() {
        for seed in 1..9 {
            let (sender, receiver) = channel();
            let mut synth = Synth::new(receiver);
            synth.rng = Rng::new(seed);
            sender.send((Kind::Ground, 5.3)).expect("the synth listens");
            let mut out = vec![0.0; usize::from(RATE) * 8];
            synth.fill(&mut out);

            let peak = |part: &[f32]| part.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
            let arrival = out.iter().position(|s| s.abs() > 0.01).expect("it is loud");
            let (start, rest) = out[arrival..].split_at(usize::from(RATE) / 3);
            assert!(peak(start) > 0.6, "{seed} {}", peak(start));
            assert!(
                peak(start) > 1.3 * peak(rest),
                "{seed} {} {}",
                peak(start),
                peak(rest)
            );
        }
    }
}
