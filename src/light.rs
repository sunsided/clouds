//! The sun, the sky and how the light spreads inside the cloud.

/// All settings of the light. Colours are linear RGB and may be brighter than 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Compass direction of the sun in radians. 0 is behind the cloud, seen from the start.
    pub azimuth: f32,
    /// Angle of the sun above the horizon, in radians.
    pub elevation: f32,
    /// Colour and strength of the sunlight.
    pub sun: [f32; 3],
    /// Colour of the sky overhead.
    pub zenith: [f32; 3],
    /// Colour of the sky at the horizon.
    pub horizon: [f32; 3],
    /// Colour of the haze below the horizon, which also lights the underside.
    pub ground: [f32; 3],
    /// Strength of the light from the sky and the ground.
    pub ambient: f32,
    /// Strength of the light that bounced inside the cloud. 0 leaves the straight sunlight.
    pub bounce: f32,
    /// How strongly light keeps its direction when it scatters, `0.0..1.0`.
    pub forward: f32,
    /// Exposure of the picture.
    pub exposure: f32,
}

/// A named light.
pub struct LightPreset {
    /// Name on the button.
    pub name: &'static str,
    /// Its settings.
    pub light: Light,
}

/// The lights the app offers. The first one is the start light.
pub const PRESETS: [LightPreset; 7] = [
    LightPreset {
        name: "Golden hour",
        light: Light {
            azimuth: 1.45,
            elevation: 0.5,
            sun: [7.6, 4.7, 2.35],
            zenith: [0.06, 0.08, 0.19],
            horizon: [0.27, 0.19, 0.18],
            ground: [0.21, 0.155, 0.12],
            ambient: 0.8,
            bounce: 1.0,
            forward: 0.62,
            exposure: 1.0,
        },
    },
    LightPreset {
        name: "Backlit",
        light: Light {
            azimuth: 0.25,
            elevation: 0.3,
            sun: [7.4, 4.5, 2.2],
            zenith: [0.22, 0.15, 0.14],
            horizon: [0.42, 0.25, 0.15],
            ground: [0.17, 0.105, 0.07],
            ambient: 0.5,
            bounce: 0.8,
            forward: 0.76,
            exposure: 0.95,
        },
    },
    LightPreset {
        name: "Midday",
        light: Light {
            azimuth: 2.3,
            elevation: 1.0,
            sun: [4.9, 4.5, 4.0],
            zenith: [0.06, 0.19, 0.52],
            horizon: [0.34, 0.54, 0.8],
            ground: [0.26, 0.35, 0.45],
            ambient: 0.7,
            bounce: 1.0,
            forward: 0.6,
            exposure: 0.9,
        },
    },
    LightPreset {
        name: "Sunset",
        light: Light {
            azimuth: 1.35,
            elevation: 0.08,
            sun: [7.6, 2.5, 0.95],
            zenith: [0.06, 0.05, 0.17],
            horizon: [0.78, 0.26, 0.17],
            ground: [0.17, 0.08, 0.11],
            ambient: 0.7,
            bounce: 1.0,
            forward: 0.68,
            exposure: 1.0,
        },
    },
    LightPreset {
        name: "Overcast",
        light: Light {
            azimuth: 2.0,
            elevation: 1.2,
            sun: [1.7, 1.8, 1.95],
            zenith: [0.17, 0.2, 0.25],
            horizon: [0.32, 0.35, 0.39],
            ground: [0.13, 0.145, 0.165],
            ambient: 1.0,
            bounce: 1.0,
            forward: 0.4,
            exposure: 0.95,
        },
    },
    LightPreset {
        name: "Moonlight",
        light: Light {
            azimuth: 0.8,
            elevation: 0.65,
            sun: [0.62, 0.8, 1.2],
            zenith: [0.006, 0.011, 0.03],
            horizon: [0.028, 0.045, 0.085],
            ground: [0.012, 0.018, 0.032],
            ambient: 0.8,
            bounce: 1.0,
            forward: 0.7,
            exposure: 1.15,
        },
    },
    LightPreset {
        name: "Tempest",
        light: Light {
            azimuth: 1.1,
            elevation: 0.35,
            sun: [0.2, 0.25, 0.25],
            zenith: [0.004, 0.006, 0.010],
            horizon: [0.019, 0.031, 0.027],
            ground: [0.005, 0.008, 0.008],
            ambient: 0.7,
            bounce: 0.8,
            forward: 0.6,
            exposure: 1.15,
        },
    },
];

/// Index of the light for storm clouds in [`PRESETS`].
pub const TEMPEST: usize = PRESETS.len() - 1;

impl Light {
    /// Unit vector from the cloud to the sun.
    pub fn direction(&self) -> [f32; 3] {
        let (sin_azimuth, cos_azimuth) = self.azimuth.sin_cos();
        let (sin_elevation, cos_elevation) = self.elevation.sin_cos();

        [
            sin_azimuth * cos_elevation,
            sin_elevation,
            -cos_azimuth * cos_elevation,
        ]
    }

    /// Blends towards `other` by `t` in `0.0..=1.0`. The sun takes the short way round.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        use std::f32::consts::{PI, TAU};
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let mix3 = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| mix(a[i], b[i]));
        let turn = (other.azimuth - self.azimuth + PI).rem_euclid(TAU) - PI;

        Self {
            azimuth: self.azimuth + turn * t,
            elevation: mix(self.elevation, other.elevation),
            sun: mix3(self.sun, other.sun),
            zenith: mix3(self.zenith, other.zenith),
            horizon: mix3(self.horizon, other.horizon),
            ground: mix3(self.ground, other.ground),
            ambient: mix(self.ambient, other.ambient),
            bounce: mix(self.bounce, other.bounce),
            forward: mix(self.forward, other.forward),
            exposure: mix(self.exposure, other.exposure),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From 170 to -170 degrees the sun must cross 180, not run back through 0.
    #[test]
    fn the_sun_takes_the_short_way_round() {
        let from = Light {
            azimuth: 170_f32.to_radians(),
            ..PRESETS[0].light
        };
        let to = Light {
            azimuth: -170_f32.to_radians(),
            ..from
        };

        let half = from.lerp(&to, 0.5).azimuth.to_degrees();
        assert!((half - 180.0).abs() < 0.01, "{half}");
    }
}
