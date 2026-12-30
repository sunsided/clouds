//! The steps from bare spheres to the finished cloud. The film plays them in order.

use crate::cloud::Texture;
use crate::light::Light;
use crate::renderer::Mode;

/// What makes a stage special, next to its [`Mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Shows its mode as it is.
    Plain,
    /// The layers of spheres appear one after the other.
    Reveal,
    /// The cut moves from the front to the middle.
    Cut,
    /// No noise.
    Smooth,
    /// The noise layers appear one after the other.
    Roughen,
    /// Only straight sunlight.
    Straight,
    /// Straight sunlight on the left, all light on the right.
    Compare,
    /// The sun moves behind the cloud.
    Backlight,
}

/// One step on the way to the cloud.
pub struct Stage {
    /// Name in the list and headline of the card.
    pub title: &'static str,
    /// Second line of the card.
    pub subtitle: &'static str,
    /// Steps within the stage. The film highlights one after the other.
    pub chips: &'static [&'static str],
    /// What the renderer shows.
    pub mode: Mode,
    /// What else is special.
    pub effect: Effect,
    /// Seconds in the film.
    pub seconds: f32,
}

/// Index of the finished cloud in [`STAGES`].
pub const FINISHED: usize = STAGES.len() - 1;

/// All stages, in the order of the film.
pub const STAGES: [Stage; 11] = [
    Stage {
        title: "Stack the spheres",
        subtitle: "225 of them, in three layers",
        chips: &["Base", "Towers", "Edge"],
        mode: Mode::Spheres,
        effect: Effect::Reveal,
        seconds: 6.0,
    },
    Stage {
        title: "Melt them together",
        subtitle: "Distance field",
        chips: &[],
        mode: Mode::Surface,
        effect: Effect::Plain,
        seconds: 3.5,
    },
    Stage {
        title: "Cut it open",
        subtitle: "Rings of equal distance",
        chips: &[],
        mode: Mode::Section,
        effect: Effect::Cut,
        seconds: 5.0,
    },
    Stage {
        title: "Balloon animal?",
        subtitle: "Smooth, and much too clean",
        chips: &[],
        mode: Mode::Cloud,
        effect: Effect::Smooth,
        seconds: 3.5,
    },
    Stage {
        title: "Rough it up",
        subtitle: "Layered noise",
        chips: &["Big lumps", "Smaller", "Wisps"],
        mode: Mode::Cloud,
        effect: Effect::Roughen,
        seconds: 6.0,
    },
    Stage {
        title: "Save it as dots",
        subtitle: "2.9 million voxels",
        chips: &[],
        mode: Mode::Dots,
        effect: Effect::Plain,
        seconds: 4.0,
    },
    Stage {
        title: "Look inside it",
        subtitle: "Bright is thick, blue is thin",
        chips: &[],
        mode: Mode::Density,
        effect: Effect::Cut,
        seconds: 5.0,
    },
    Stage {
        title: "Check the sun",
        subtitle: "Straight light alone is too dark",
        chips: &[],
        mode: Mode::Cloud,
        effect: Effect::Straight,
        seconds: 4.0,
    },
    Stage {
        title: "Add the light back",
        subtitle: "Multiple scattering",
        chips: &["Straight sunlight", "With bounced light"],
        mode: Mode::Cloud,
        effect: Effect::Compare,
        seconds: 5.0,
    },
    Stage {
        title: "Light up the edges",
        subtitle: "Forward scattering",
        chips: &[],
        mode: Mode::Cloud,
        effect: Effect::Backlight,
        seconds: 6.0,
    },
    Stage {
        title: "Finished cloud",
        subtitle: "",
        chips: &[],
        mode: Mode::Cloud,
        effect: Effect::Plain,
        seconds: f32::INFINITY,
    },
];

/// `0.0..=1.0` for the part of a movement from `start` to `end` that is done at `x`, eased.
fn ease(x: f32, start: f32, end: f32) -> f32 {
    let t = ((x - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Stage {
    /// How much of the animation is over after `age` seconds, `0.0..=1.0`.
    pub fn progress(&self, age: f32) -> f32 {
        if self.seconds.is_finite() {
            // The last part of a stage stands still, so that one can look at it.
            (age / (self.seconds * 0.8)).min(1.0)
        } else {
            1.0
        }
    }

    /// How many layers of spheres are shown.
    pub fn reveal(&self, progress: f32) -> f32 {
        match self.effect {
            Effect::Reveal => progress * 3.0,
            _ => 3.0,
        }
    }

    /// Where the cut is. `chosen` is where the user wants it.
    pub fn cut(&self, progress: f32, chosen: f32) -> f32 {
        match self.effect {
            Effect::Cut => 1.0 + (chosen - 1.0) * ease(progress, 0.1, 1.0),
            _ => chosen,
        }
    }

    /// Where the picture is split, negative for no split.
    pub fn split(&self, progress: f32) -> f32 {
        match self.effect {
            Effect::Compare => 1.0 - 0.5 * ease(progress, 0.1, 0.7),
            _ => -1.0,
        }
    }

    /// The noise that this stage shows.
    pub fn texture(&self, progress: f32, texture: &Texture) -> Texture {
        let share = match (self.effect, self.mode) {
            (Effect::Smooth, _) | (_, Mode::Surface | Mode::Section) => [0.0; 3],
            (Effect::Roughen, _) => [
                ease(progress, 0.02, 0.3),
                ease(progress, 0.34, 0.62),
                ease(progress, 0.67, 1.0),
            ],
            _ => [1.0; 3],
        };

        Texture {
            lumps: texture.lumps * share[0],
            smaller: texture.smaller * share[1],
            wisps: texture.wisps * share[2],
            ..*texture
        }
    }

    /// The light that this stage shows.
    pub fn light(&self, progress: f32, light: &Light) -> Light {
        match self.effect {
            Effect::Straight => Light {
                bounce: 0.0,
                ..*light
            },
            Effect::Backlight => {
                let behind = Light {
                    azimuth: 0.12,
                    elevation: 0.24,
                    forward: 0.78,
                    ..*light
                };
                light.lerp(&behind, ease(progress, 0.0, 0.9))
            }
            _ => *light,
        }
    }
}
