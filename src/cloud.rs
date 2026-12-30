//! The shape of a cloud: spheres in three layers, and the noise that roughens them.

use game_toolkit::prelude::Rng;

/// Half the size of the box that holds the cloud, in world units.
pub const HALF_EXTENT: [f32; 3] = [2.4, 1.12, 1.08];
/// Spheres in the flat base layer.
const BASE_COUNT: u16 = 40;
/// Spheres in the towers.
const TOWER_COUNT: u16 = 145;
/// Small flat spheres around the rim of the base.
const EDGE_COUNT: u16 = 40;
/// Spheres in every cloud. The count never changes, so one cloud can morph into another.
pub const SPHERE_COUNT: u16 = BASE_COUNT + TOWER_COUNT + EDGE_COUNT;
/// Height of the flat underside, in world units.
pub const BASE_Y: f32 = -0.72;
/// The most towers a cloud can have.
pub const MAX_TOWERS: u8 = 9;

/// One ellipsoid of the cloud, as the shaders read it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Sphere {
    /// Center in world units.
    pub center: [f32; 3],
    /// Horizontal radius in world units. Always positive.
    pub radius: f32,
    /// Vertical radius as a fraction of [`Self::radius`].
    pub squash: f32,
    /// 0 for the base, 1 for the towers, 2 for the edge.
    pub layer: f32,
    /// Unused. WGSL needs a size that is a multiple of 16 bytes.
    pub pad: [f32; 2],
}

impl Sphere {
    /// Makes a sphere of `layer`, moved so that it stays inside the cloud's box.
    fn new(mut center: [f32; 3], radius: f32, squash: f32, layer: f32) -> Self {
        /// Room for the noise, which moves the surface outwards.
        const MARGIN: f32 = 0.1;
        let radius = radius.clamp(0.03, 0.9);

        for ((c, half), r) in
            center
                .iter_mut()
                .zip(HALF_EXTENT)
                .zip([radius, radius * squash, radius])
        {
            let limit = (half - MARGIN - r).max(0.0);
            *c = c.clamp(-limit, limit);
        }

        Self {
            center,
            radius,
            squash,
            layer,
            pad: [0.0; 2],
        }
    }

    /// Blends towards `other` by `t` in `0.0..=1.0`. The layer stays.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;

        Self {
            center: std::array::from_fn(|i| mix(self.center[i], other.center[i])),
            radius: mix(self.radius, other.radius),
            squash: mix(self.squash, other.squash),
            ..self
        }
    }
}

/// How the spheres are placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Selects one of the endless variations.
    pub seed: u16,
    /// Half width of the base, in world units.
    pub width: f32,
    /// Half depth of the base, in world units.
    pub depth: f32,
    /// Height of the highest tower above the base, in world units.
    pub height: f32,
    /// Number of towers, `1..=MAX_TOWERS`.
    pub towers: u8,
    /// Scale of the sphere radii.
    pub puff: f32,
    /// How far the top spreads sideways, as the anvil of a storm cloud. 0 is not at all.
    pub anvil: f32,
}

/// How the smooth shape becomes a cloud. Lengths are in world units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texture {
    /// Width of the smooth blend between spheres.
    pub blend: f32,
    /// Strength of the big lumps.
    pub lumps: f32,
    /// Strength of the smaller lumps.
    pub smaller: f32,
    /// Strength of the finest, ragged layer.
    pub wisps: f32,
    /// Depth over which the density rises from zero to full.
    pub softness: f32,
    /// Extinction per world unit at full density.
    pub extinction: f32,
}

/// A named starting point for a cloud.
pub struct CloudPreset {
    /// Name on the button.
    pub name: &'static str,
    /// Placement of the spheres.
    pub shape: Shape,
    /// Noise and density.
    pub texture: Texture,
    /// How often lightning strikes, `0.0..=1.0`. 0 is a calm cloud.
    pub lightning: f32,
}

/// The clouds the app offers. The first one is the start cloud.
pub const PRESETS: [CloudPreset; 8] = [
    CloudPreset {
        name: "Cumulus",
        shape: shape(7, [1.95, 0.7, 1.5], 5, 1.0, 0.0),
        texture: texture(0.045, [0.26, 0.14, 0.055], 0.085, 46.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Congestus",
        shape: shape(21, [1.15, 0.65, 1.72], 4, 1.05, 0.0),
        texture: texture(0.04, [0.18, 0.13, 0.05], 0.07, 60.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Thunderhead",
        shape: shape(4, [1.3, 0.7, 1.62], 3, 1.0, 1.0),
        texture: texture(0.06, [0.17, 0.11, 0.05], 0.08, 64.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Stratocumulus",
        shape: shape(12, [2.2, 0.85, 0.55], 9, 0.85, 0.0),
        texture: texture(0.05, [0.2, 0.14, 0.055], 0.1, 34.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Puff",
        shape: shape(3, [0.8, 0.5, 0.8], 2, 0.95, 0.0),
        texture: texture(0.05, [0.14, 0.1, 0.05], 0.08, 44.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Fractus",
        shape: shape(33, [1.9, 0.6, 0.8], 6, 0.8, 0.0),
        texture: texture(0.04, [0.34, 0.24, 0.1], 0.16, 20.0),
        lightning: 0.0,
    },
    CloudPreset {
        name: "Supercell",
        shape: shape(4, [1.45, 0.85, 1.72], 3, 1.15, 1.15),
        texture: texture(0.06, [0.24, 0.16, 0.06], 0.075, 90.0),
        lightning: 0.75,
    },
    CloudPreset {
        name: "Squall line",
        shape: shape(18, [2.2, 0.85, 1.05], 9, 1.15, 0.25),
        texture: texture(0.055, [0.3, 0.18, 0.075], 0.085, 80.0),
        lightning: 0.6,
    },
];

/// Makes a [`Shape`]. `size` is the half width, the half depth and the height.
const fn shape(seed: u16, size: [f32; 3], towers: u8, puff: f32, anvil: f32) -> Shape {
    Shape {
        seed,
        width: size[0],
        depth: size[1],
        height: size[2],
        towers,
        puff,
        anvil,
    }
}

/// Makes a [`Texture`]. `noise` is the strength of the three noise layers, coarse to fine.
const fn texture(blend: f32, noise: [f32; 3], softness: f32, extinction: f32) -> Texture {
    Texture {
        blend,
        lumps: noise[0],
        smaller: noise[1],
        wisps: noise[2],
        softness,
        extinction,
    }
}

/// A column of spheres that rises from the base.
#[derive(Clone, Copy, Default)]
struct Tower {
    /// Position of the axis on the ground plane.
    foot: [f32; 2],
    /// Height above the base.
    height: f32,
}

/// Places the spheres of `shape`. The same shape always gives the same spheres.
pub fn spheres(shape: &Shape) -> Vec<Sphere> {
    let mut rng = Rng::new(u64::from(shape.seed) + 1);
    let towers = towers(shape, &mut rng);
    let mut spheres = Vec::with_capacity(usize::from(SPHERE_COUNT));

    spheres.extend((0..BASE_COUNT).map(|i| base_sphere(shape, i, &mut rng)));
    spheres.extend((0..TOWER_COUNT).map(|i| tower_sphere(shape, &towers, i, &mut rng)));
    spheres.extend((0..EDGE_COUNT).map(|i| edge_sphere(shape, i, &mut rng)));

    spheres
}

/// A random number in `low..high`.
pub fn between(rng: &mut Rng, low: f32, high: f32) -> f32 {
    low + (high - low) * rng.next_f32()
}

/// Spreads the towers over the base. The first is the highest and stands near the middle.
fn towers(shape: &Shape, rng: &mut Rng) -> Vec<Tower> {
    let count = shape.towers.clamp(1, MAX_TOWERS);

    (0..count)
        .map(|i| {
            if i == 0 {
                return Tower {
                    foot: [between(rng, -0.3, 0.1) * shape.width, 0.0],
                    height: shape.height,
                };
            }

            // Alternate the sides, so that no cloud leans over.
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let out = (f32::from(i) + between(rng, -0.3, 0.3)) / f32::from(count);
            let falloff = 1.0 - 0.62 * out * (1.0 - 0.6 * flatness(shape));

            Tower {
                foot: [
                    side * out * 0.78 * shape.width,
                    between(rng, -0.5, 0.5) * shape.depth,
                ],
                height: shape.height * falloff * between(rng, 0.65, 1.0),
            }
        })
        .collect()
}

/// 1 for a layer that is much wider than high, 0 for a cloud as high as it is wide.
fn flatness(shape: &Shape) -> f32 {
    (1.0 - shape.height / shape.width).clamp(0.0, 1.0)
}

/// A wide, flat sphere of the base.
fn base_sphere(shape: &Shape, index: u16, rng: &mut Rng) -> Sphere {
    let along = (f32::from(index) + 0.5) / f32::from(BASE_COUNT) * 2.0 - 1.0;
    let room = (1.0 - along * along).max(0.0).sqrt();
    let radius = between(rng, 0.24, 0.4) * shape.puff * (0.55 + 0.45 * room);
    let center = [
        along * shape.width,
        BASE_Y + 0.12 + between(rng, 0.0, 0.1),
        between(rng, -1.0, 1.0) * room * shape.depth,
    ];

    Sphere::new(center, radius, 0.55, 0.0)
}

/// A sphere of one of the towers, smaller and closer to the axis the higher it sits.
fn tower_sphere(shape: &Shape, towers: &[Tower], index: u16, rng: &mut Rng) -> Sphere {
    // High towers get more spheres: draw two and keep the higher one.
    let a = towers[rng.range_usize(0..towers.len())];
    let b = towers[rng.range_usize(0..towers.len())];
    let tower = if index % 3 == 0 || a.height > b.height {
        a
    } else {
        b
    };

    // An anvil needs most of its spheres at the top.
    let up = rng.next_f32().powf(0.8 - 0.35 * shape.anvil);
    let top = up * up * up * shape.anvil;
    let angle = rng.next_f32() * std::f32::consts::TAU;
    let spread = (0.62 * (1.0 - 0.55 * up) + 0.45 * top) * rng.next_f32().sqrt();
    let radius = between(rng, 0.13, 0.31) * (1.0 - 0.25 * up + 0.35 * top) * shape.puff;
    let reach = tower.height.mul_add(0.5, 0.45) * shape.puff;
    let center = [
        tower.foot[0] + angle.cos() * spread * reach * (1.0 + 0.3 * top),
        BASE_Y + 0.15 + up * (tower.height - radius - 0.1).max(0.0),
        tower.foot[1] + angle.sin() * spread * reach,
    ];

    Sphere::new(center, radius, 1.0 - 0.35 * top, 1.0)
}

/// A small, flat sphere at the rim of the base.
fn edge_sphere(shape: &Shape, index: u16, rng: &mut Rng) -> Sphere {
    let turn = (f32::from(index) + rng.next_f32()) / f32::from(EDGE_COUNT);
    let angle = turn * std::f32::consts::TAU;
    let out = between(rng, 0.92, 1.12);
    let center = [
        angle.cos() * shape.width * out,
        BASE_Y + 0.08 + between(rng, 0.0, 0.18),
        angle.sin() * shape.depth * out,
    ];

    Sphere::new(center, between(rng, 0.07, 0.16) * shape.puff, 0.5, 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shaders have a fixed array, and the volume cuts off what lies outside its box.
    #[test]
    fn every_preset_fills_the_array_and_fits_the_box() {
        for preset in &PRESETS {
            for seed in 0..50 {
                let spheres = spheres(&Shape {
                    seed,
                    ..preset.shape
                });

                assert_eq!(spheres.len(), usize::from(SPHERE_COUNT), "{}", preset.name);
                for s in spheres {
                    let radii = [s.radius, s.radius * s.squash, s.radius];
                    for axis in 0..3 {
                        let end = s.center[axis].abs() + radii[axis];
                        assert!(end <= HALF_EXTENT[axis], "{}: {s:?}", preset.name);
                    }
                }
            }
        }
    }

    /// A seed names a cloud: it must give the same one again.
    #[test]
    fn a_seed_repeats_its_cloud() {
        let shape = PRESETS[0].shape;
        let other = Shape { seed: 99, ..shape };

        assert_eq!(spheres(&shape), spheres(&shape));
        assert_ne!(spheres(&shape), spheres(&other));
    }
}
