//! Draws the cloud with fragment shaders only, so that it also runs on WebGL2.
//!
//! ```mermaid
//! flowchart LR
//!     spheres --> shape[smooth shape] --> field[rough field] --> light[light volume]
//!     noise --> field
//!     field --> march
//!     light --> march
//!     march --> resolve[blend with history] --> present[tonemap] --> window
//! ```
//!
//! The volumes are baked only when their inputs change. If only the wind moves, a few slices
//! are baked each frame. When nothing changes, the picture settles and the march stops.

use bytemuck::Zeroable;
use game_toolkit::prelude::wgpu;
use game_toolkit::prelude::{CustomPass, Frame, Graphics};

use crate::camera::{View, field_of_view};
use crate::cloud::{BASE_Y, HALF_EXTENT, SPHERE_COUNT, Sphere, Texture};
use crate::light::Light;
use crate::storm::{Flash, MAX_SEGMENTS, MAX_STRIKES, Segment};

mod gpu;

use gpu::{Pipelines, Targets, Volume, begin, bind, buffer, fill, sampler, shader};

/// Voxels of the shape and field volumes: 2.9 million cubes.
pub const VOLUME: [u32; 3] = [240, 112, 108];
/// Voxels of the light volume.
const LIGHT_VOLUME: [u32; 3] = [120, 56, 54];
/// Voxels along each side of the noise volume.
const NOISE_SIZE: u32 = 128;
/// The dots view shows one dot for this many voxels along each axis.
const DOT_STRIDE: u32 = 3;
/// Line segments of one wireframe ring.
const WIRE_SEGMENTS: u32 = 48;
/// Wireframe rings of one sphere.
const WIRE_RINGS: u32 = 16;
/// Slices of the field volume that one frame bakes while only the wind moves.
const FIELD_SLICES_PER_FRAME: u32 = 12;
/// Slices of the light volume that one frame bakes while only the wind moves.
const LIGHT_SLICES_PER_FRAME: u32 = 6;
/// Weight of a new frame while the picture moves.
const MOVING_WEIGHT: f32 = 0.12;
/// Weight of a new frame while lightning changes. The history would smear the flicker.
const FLASH_WEIGHT: f32 = 0.45;
/// Frames after which a still picture is finished.
const SETTLED_FRAMES: u16 = 160;
/// Format of the pictures and the noise: linear, brighter than white, filterable everywhere.
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Format of the distance volumes.
const DISTANCE: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

/// What the window shows. The numbers match the `MODE_` constants in `common.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The lit cloud in its sky.
    Cloud = 0,
    /// The spheres as wireframes.
    Spheres = 1,
    /// The surface of the distance field.
    Surface = 2,
    /// The distance field, cut open.
    Section = 3,
    /// The voxels as dots.
    Dots = 4,
    /// The density on a cut.
    Density = 5,
}

/// Everything that a frame shows.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    /// The camera.
    pub view: View,
    /// Sun, sky and scattering.
    pub light: Light,
    /// Noise and density.
    pub texture: Texture,
    /// The spheres. Only the first [`SPHERE_COUNT`] count.
    pub spheres: &'a [Sphere],
    /// How far the wind moved the noise, in world units.
    pub wind: [f32; 3],
    /// What to show.
    pub mode: Mode,
    /// Position of the cut on the z axis, in world units.
    pub cut: f32,
    /// How many layers of spheres are shown, `0.0..=3.0`. A fraction is a layer that grows.
    pub reveal: f32,
    /// Left of this part of the width only straight sunlight shows. Negative for no split.
    pub split: f32,
    /// Rendered pixels per window pixel along each axis, `0.25..=1.0`.
    pub scale: f32,
    /// Length of a step through the cloud, in world units.
    pub step: f32,
    /// Light of the lightning on the cloud.
    pub flashes: [Flash; MAX_STRIKES],
    /// The visible bolts. Only the first [`MAX_SEGMENTS`] count.
    pub bolts: &'a [Segment],
}

/// The uniform of all shaders. `common.wgsl` describes the fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    prev_eye: [f32; 4],
    prev_right: [f32; 4],
    prev_up: [f32; 4],
    prev_forward: [f32; 4],
    sun_dir: [f32; 4],
    sun: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    ground: [f32; 4],
    noise: [f32; 4],
    body: [f32; 4],
    wind: [f32; 4],
    frame: [f32; 4],
    screen: [f32; 4],
    flashes: [Flash; MAX_STRIKES],
}

/// Owns all GPU resources of the cloud.
pub struct Renderer {
    /// The uniform buffer for [`Globals`].
    globals: wgpu::Buffer,
    /// The uniform buffer for the spheres.
    spheres: wgpu::Buffer,
    /// The buffer for the bolts.
    bolts: wgpu::Buffer,
    /// Repeating noise.
    noise: Volume,
    /// Distance to the blended spheres.
    shape: Volume,
    /// Distance to the surface after the noise.
    field: Volume,
    /// Cloud between each point and the sun, and the zenith.
    light: Volume,
    /// The pipelines for the picture.
    pipelines: Pipelines,
    /// Inputs of the march.
    march_inputs: wgpu::BindGroup,
    /// Inputs of the wireframe.
    wire_inputs: wgpu::BindGroup,
    /// Inputs of the dots.
    dots_inputs: wgpu::BindGroup,
    /// A sampler that stops at the edges.
    clamped: wgpu::Sampler,
    /// `None` until the first frame.
    targets: Option<Targets>,
    /// What the last frame showed, to find what changed.
    last: Globals,
    /// The spheres of the last frame.
    last_spheres: Vec<Sphere>,
    /// Frames since the last change.
    still_frames: u16,
    /// Counts marched frames. It wraps, as only its pattern matters.
    index: u16,
    /// The history that was written last.
    current: usize,
}

impl Renderer {
    /// Builds all pipelines and volumes. The first frame fills the volumes.
    pub fn new(gfx: &Graphics) -> Self {
        let device = gfx.device();
        let module = shader(device);
        let globals = buffer(
            device,
            "globals",
            size_of::<Globals>(),
            wgpu::BufferUsages::UNIFORM,
        );
        let spheres = buffer(
            device,
            "spheres",
            usize::from(SPHERE_COUNT) * size_of::<Sphere>(),
            wgpu::BufferUsages::UNIFORM,
        );
        let bolts = buffer(
            device,
            "bolts",
            MAX_SEGMENTS * size_of::<Segment>(),
            wgpu::BufferUsages::VERTEX,
        );
        let clamped = sampler(device, wgpu::AddressMode::ClampToEdge);
        let tiled = sampler(device, wgpu::AddressMode::Repeat);

        let global = (0, globals.as_entire_binding());
        let clamp = (2, wgpu::BindingResource::Sampler(&clamped));
        let tile = (3, wgpu::BindingResource::Sampler(&tiled));

        let make = |entry, size, format, inputs: &[(u32, wgpu::BindingResource<'_>)]| {
            Volume::new(device, &module, entry, size, format, inputs)
        };
        let noise = make("fs_noise", [NOISE_SIZE; 3], HDR, &[]);
        let shape = make(
            "fs_shape",
            VOLUME,
            DISTANCE,
            &[global.clone(), (1, spheres.as_entire_binding())],
        );
        let noise_view = (4, wgpu::BindingResource::TextureView(&noise.view));
        let field = make(
            "fs_field",
            VOLUME,
            DISTANCE,
            &[
                global.clone(),
                tile.clone(),
                noise_view.clone(),
                (5, wgpu::BindingResource::TextureView(&shape.view)),
            ],
        );
        let field_view = (6, wgpu::BindingResource::TextureView(&field.view));
        let light = make(
            "fs_light",
            LIGHT_VOLUME,
            HDR,
            &[global.clone(), clamp.clone(), field_view.clone()],
        );

        let pipelines = Pipelines::new(device, &module, gfx.surface_format());
        let march_inputs = bind(
            device,
            &pipelines.march,
            &[
                global.clone(),
                clamp,
                tile.clone(),
                noise_view.clone(),
                field_view.clone(),
                (7, wgpu::BindingResource::TextureView(&light.view)),
            ],
        );
        let wire_inputs = bind(
            device,
            &pipelines.wire,
            &[global.clone(), (1, spheres.as_entire_binding())],
        );
        let dots_inputs = bind(
            device,
            &pipelines.dots,
            &[global, tile, noise_view, field_view],
        );

        Self {
            noise,
            shape,
            field,
            light,
            pipelines,
            march_inputs,
            wire_inputs,
            dots_inputs,
            globals,
            spheres,
            bolts,
            clamped,
            targets: None,
            last: Globals::zeroed(),
            last_spheres: Vec::new(),
            still_frames: 0,
            index: 0,
            current: 0,
        }
    }

    /// Draws `scene` over the whole window.
    pub fn draw(&mut self, gfx: &mut Graphics, frame: &mut Frame, scene: &Scene<'_>) {
        let window = gfx.window_size();
        frame.custom(gfx, |pass| self.record(pass, window, scene));
    }

    /// Records all passes of a frame.
    fn record(&mut self, pass: &mut CustomPass<'_>, window: (u32, u32), scene: &Scene<'_>) {
        let resized = self.fit_targets(pass.device, window, scene.scale);
        let mut globals = self.globals(window, scene);
        self.mark_stale(&globals, scene.spheres);

        let cut = resized || differ(&globals.body[3..], &self.last.body[3..]);
        let changed = self.is_stale() || comparable(&globals) != comparable(&self.last);
        self.still_frames = if changed {
            0
        } else {
            self.still_frames.saturating_add(1)
        };
        globals.frame[3] = if cut {
            1.0
        } else if globals.flashes != self.last.flashes {
            FLASH_WEIGHT
        } else if changed {
            MOVING_WEIGHT
        } else {
            1.0 / (f32::from(self.still_frames) + 8.0)
        };

        pass.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        if self.last_spheres != scene.spheres {
            let count = scene.spheres.len().min(usize::from(SPHERE_COUNT));
            pass.queue.write_buffer(
                &self.spheres,
                0,
                bytemuck::cast_slice(&scene.spheres[..count]),
            );
            self.last_spheres = scene.spheres.to_vec();
        }

        let bolts = &scene.bolts[..scene.bolts.len().min(MAX_SEGMENTS)];
        if !bolts.is_empty() {
            pass.queue
                .write_buffer(&self.bolts, 0, bytemuck::cast_slice(bolts));
        }

        self.bake(pass.encoder);
        if self.still_frames < SETTLED_FRAMES {
            self.march(pass.encoder);
        }
        if !bolts.is_empty() {
            self.draw_bolts(pass.encoder, bolts.len());
        }
        self.present(pass, scene.mode);
        self.last = globals;
    }

    /// Makes the picture-sized textures if the size changed. Returns whether it did.
    fn fit_targets(&mut self, device: &wgpu::Device, window: (u32, u32), scale: f32) -> bool {
        let size = [scaled(window.0, scale), scaled(window.1, scale)];
        if self
            .targets
            .as_ref()
            .is_some_and(|t| t.size == size && t.window == [window.0.max(1), window.1.max(1)])
        {
            return false;
        }

        self.targets = Some(Targets::new(
            device,
            size,
            [window.0.max(1), window.1.max(1)],
            &self.pipelines,
            &self.globals,
            &self.clamped,
        ));
        true
    }

    /// Packs `scene` for the shaders. The weight of the frame is still 0.
    fn globals(&self, window: (u32, u32), scene: &Scene<'_>) -> Globals {
        let size = self.targets.as_ref().map_or([1, 1], |t| t.size);
        let window = [pixels(window.0), pixels(window.1)];
        let [tan_x, tan_y] = field_of_view(window[0] / window[1]);
        let View {
            eye,
            right,
            up,
            forward,
        } = scene.view;
        let Scene { light, texture, .. } = scene;

        Globals {
            eye: with_w(eye, tan_x),
            right: with_w(right, tan_y),
            up: with_w(up, if scene.bolts.is_empty() { 0.0 } else { 1.0 }),
            // The veils in the sky drift with the wind.
            forward: with_w(forward, scene.wind[0] * 20.0),
            prev_eye: self.last.eye,
            prev_right: self.last.right,
            prev_up: self.last.up,
            prev_forward: self.last.forward,
            sun_dir: with_w(light.direction(), light.forward),
            sun: with_w(light.sun, light.bounce),
            zenith: with_w(light.zenith, light.ambient),
            horizon: with_w(light.horizon, light.exposure),
            ground: with_w(light.ground, scene.cut),
            noise: [texture.lumps, texture.smaller, texture.wisps, texture.blend],
            body: [
                texture.softness,
                texture.extinction,
                BASE_Y,
                f32::from(scene.mode as u8),
            ],
            wind: with_w(scene.wind, scene.reveal),
            frame: [pixels(size[0]), pixels(size[1]), f32::from(self.index), 0.0],
            screen: [window[0], window[1], scene.split, scene.step],
            flashes: scene.flashes,
        }
    }

    /// Finds the volumes whose inputs changed since the last frame.
    fn mark_stale(&mut self, now: &Globals, spheres: &[Sphere]) {
        let last = &self.last;
        let blend_changed = differ(&now.noise[3..], &last.noise[3..]);

        if blend_changed || self.last_spheres != spheres {
            self.shape.stale = self.shape.depth;
            self.field.stale = u32::MAX;
        }
        if differ(&now.noise, &last.noise) {
            self.field.stale = u32::MAX;
        }
        if self.field.stale == u32::MAX
            || differ(&now.sun_dir[..3], &last.sun_dir[..3])
            || differ(&now.body[..1], &last.body[..1])
        {
            self.light.stale = u32::MAX;
        }
        if differ(&now.wind[..3], &last.wind[..3]) {
            // `max` keeps a full bake that is already due.
            self.field.stale = self.field.stale.max(self.field.depth);
        }
    }

    /// Whether a volume still shows old inputs.
    fn is_stale(&self) -> bool {
        [&self.noise, &self.shape, &self.field, &self.light]
            .iter()
            .any(|v| v.stale > 0)
    }

    /// Bakes what is stale: all of it, or a few slices if only the wind moved.
    fn bake(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.noise.bake(encoder, u32::MAX);
        self.shape.bake(encoder, u32::MAX);

        if self.field.bake(encoder, FIELD_SLICES_PER_FRAME) {
            self.light.stale = self.light.stale.max(self.light.depth);
        }
        self.light.bake(encoder, LIGHT_SLICES_PER_FRAME);
    }

    /// Marches a new frame and blends it into the history.
    fn march(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(targets) = &self.targets else {
            return;
        };

        let read = self.current;
        let write = 1 - read;
        fill(
            encoder,
            "march",
            &targets.scene,
            &self.pipelines.march,
            &self.march_inputs,
        );
        fill(
            encoder,
            "resolve",
            &targets.history[write],
            &self.pipelines.resolve,
            &targets.resolve[read],
        );

        self.current = write;
        // Small numbers keep the sub-pixel pattern exact in 32-bit floats.
        self.index = (self.index + 1) % 1024;
    }

    /// Draws `count` pieces of lightning, and blurs them for their bloom.
    fn draw_bolts(&self, encoder: &mut wgpu::CommandEncoder, count: usize) {
        let Some(targets) = &self.targets else {
            return;
        };

        let mut pass = begin(encoder, "bolts", &targets.channels);
        pass.set_pipeline(&self.pipelines.bolt);
        pass.set_bind_group(0, &targets.bolt[self.current], &[]);
        pass.set_vertex_buffer(0, self.bolts.slice(..));
        pass.draw(0..4, 0..u32::try_from(count).unwrap_or(0));
        drop(pass);

        for i in 0..targets.blur.len() {
            fill(
                encoder,
                "bloom",
                &targets.blurred[i],
                &self.pipelines.bloom[i],
                &targets.blur[i],
            );
        }
    }

    /// Shows the history in the window, with the overlay of the stage.
    fn present(&self, pass: &mut CustomPass<'_>, mode: Mode) {
        let Some(targets) = &self.targets else {
            return;
        };

        let mut rp = pass.begin_render_pass("present");
        rp.set_pipeline(&self.pipelines.present);
        rp.set_bind_group(0, &targets.present[self.current], &[]);
        rp.draw(0..3, 0..1);

        match mode {
            Mode::Spheres => {
                rp.set_pipeline(&self.pipelines.wire);
                rp.set_bind_group(0, &self.wire_inputs, &[]);
                rp.draw(
                    0..WIRE_RINGS * WIRE_SEGMENTS * 2,
                    0..u32::from(SPHERE_COUNT),
                );
            }
            Mode::Dots => {
                let dots = VOLUME.iter().map(|n| n / DOT_STRIDE).product();
                rp.set_pipeline(&self.pipelines.dots);
                rp.set_bind_group(0, &self.dots_inputs, &[]);
                rp.draw(0..4, 0..dots);
            }
            Mode::Cloud | Mode::Surface | Mode::Section | Mode::Density => {}
        }
    }
}

/// `globals` without what changes in every frame, to see whether the picture is the same.
fn comparable(globals: &Globals) -> Globals {
    Globals {
        prev_eye: [0.0; 4],
        prev_right: [0.0; 4],
        prev_up: [0.0; 4],
        prev_forward: [0.0; 4],
        frame: [0.0; 4],
        ..*globals
    }
}

/// Whether two inputs differ in any bit. A copied setting is exact, so no tolerance is needed.
fn differ(a: &[f32], b: &[f32]) -> bool {
    bytemuck::cast_slice::<_, u8>(a) != bytemuck::cast_slice::<_, u8>(b)
}

/// Extends a vector by a fourth value.
fn with_w(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

/// A texture size as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "texture sizes are far below 2^24, exact in f32"
)]
fn pixels(size: u32) -> f32 {
    size as f32
}

/// `size` times `scale`, at least 1.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the result is positive and at most `size`: the scale is clamped to 0..=1"
)]
fn scaled(size: u32, scale: f32) -> u32 {
    ((pixels(size) * scale.clamp(0.0, 1.0)).round() as u32).max(1)
}
