//! Small helpers around wgpu: volumes, picture targets, pipelines and bind groups.

use game_toolkit::prelude::wgpu;

use super::{
    DOT_STRIDE, HALF_EXTENT, HDR, LIGHT_VOLUME, NOISE_SIZE, SPHERE_COUNT, VOLUME, WIRE_RINGS,
    WIRE_SEGMENTS,
};
use crate::storm::{MAX_STRIKES, Segment};

/// Binding number and resource, see `common.wgsl`.
pub(super) type Input<'a> = (u32, wgpu::BindingResource<'a>);

/// A 3D texture that a pipeline fills slice by slice.
pub(super) struct Volume {
    /// The voxels.
    texture: wgpu::Texture,
    /// The pipeline draws a slice here, then it is copied into the volume. To draw into the
    /// volume needs `depth_slice`, which wgpu 30 does not pass on to WebGPU in the browser.
    slice: wgpu::Texture,
    /// View of [`Self::slice`] for drawing.
    slice_view: wgpu::TextureView,
    /// View for reading.
    pub(super) view: wgpu::TextureView,
    /// Writes one slice for each instance drawn.
    pub(super) pipeline: wgpu::RenderPipeline,
    /// Inputs of the pipeline.
    pub(super) inputs: wgpu::BindGroup,
    /// Number of slices.
    pub(super) depth: u32,
    /// The slice that the next bake starts with.
    pub(super) next: u32,
    /// Slices that still show old inputs.
    pub(super) stale: u32,
    /// Name of the pass in GPU debuggers.
    pub(super) label: &'static str,
}

/// The textures that have the size of the picture, and the bind groups that hold them.
pub(super) struct Targets {
    /// Size in pixels.
    pub(super) size: [u32; 2],
    /// The newest marched frame.
    pub(super) scene: wgpu::TextureView,
    /// The blended picture. One is read while the other is written.
    pub(super) history: [wgpu::TextureView; 2],
    /// For the resolve pass that reads the history with the same index.
    pub(super) resolve: [wgpu::BindGroup; 2],
    /// For the present pass that shows the history with the same index.
    pub(super) present: [wgpu::BindGroup; 2],
    /// Size of the window in pixels.
    pub(super) window: [u32; 2],
    /// The channels of lightning, as large as the window.
    pub(super) channels: wgpu::TextureView,
    /// The channels at a quarter of the size, blurred along x, and along both axes.
    pub(super) blurred: [wgpu::TextureView; 3],
    /// The inputs of the passes that fill [`Self::blurred`].
    pub(super) blur: [wgpu::BindGroup; 3],
    /// For the bolts in front of the history with the same index.
    pub(super) bolt: [wgpu::BindGroup; 2],
}

/// The pipelines that draw pictures.
pub(super) struct Pipelines {
    /// Marches rays through the volumes.
    pub(super) march: wgpu::RenderPipeline,
    /// Blends a frame into the history.
    pub(super) resolve: wgpu::RenderPipeline,
    /// Tonemaps the history into the window.
    pub(super) present: wgpu::RenderPipeline,
    /// Adds the wireframe spheres.
    pub(super) wire: wgpu::RenderPipeline,
    /// Draws the channels of lightning.
    pub(super) bolt: wgpu::RenderPipeline,
    /// Shrinks the channels, blurs them along x, then along y.
    pub(super) bloom: [wgpu::RenderPipeline; 3],
    /// Adds the voxel dots.
    pub(super) dots: wgpu::RenderPipeline,
}

impl Volume {
    /// Makes a volume of `size` voxels that the fragment shader `entry` fills.
    pub(super) fn new(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        entry: &'static str,
        size: [u32; 3],
        format: wgpu::TextureFormat,
        inputs: &[Input<'_>],
    ) -> Self {
        let make = |size, dimension, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(entry),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = make(
            size,
            wgpu::TextureDimension::D3,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let slice = make(
            [size[0], size[1], 1],
            wgpu::TextureDimension::D2,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let pipeline = fullscreen(device, module, entry, format);

        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            slice_view: slice.create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
            slice,
            inputs: bind(device, &pipeline, inputs),
            pipeline,
            depth: size[2],
            next: 0,
            stale: size[2],
            label: entry,
        }
    }

    /// Bakes stale slices, at most `budget` of them. A volume that is stale by `u32::MAX`
    /// bakes in full. Returns whether it baked something.
    pub(super) fn bake(&mut self, encoder: &mut wgpu::CommandEncoder, budget: u32) -> bool {
        let count = if self.stale == u32::MAX {
            self.stale = self.depth;
            self.depth
        } else {
            self.stale.min(budget)
        };

        for _ in 0..count {
            self.bake_slice(encoder, self.next);
            self.next = (self.next + 1) % self.depth;
        }

        self.stale -= count;
        count > 0
    }

    /// Draws one slice and copies it into the volume.
    fn bake_slice(&self, encoder: &mut wgpu::CommandEncoder, z: u32) {
        let mut pass = begin(encoder, self.label, &self.slice_view);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.inputs, &[]);
        // The shader reads the slice from the instance index.
        pass.draw(0..3, z..z + 1);
        drop(pass);

        let mut target = self.texture.as_image_copy();
        target.origin.z = z;
        encoder.copy_texture_to_texture(self.slice.as_image_copy(), target, self.slice.size());
    }
}

impl Targets {
    /// Makes the textures for a picture of `size` pixels.
    pub(super) fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        window: [u32; 2],
        pipelines: &Pipelines,
        globals: &wgpu::Buffer,
        clamped: &wgpu::Sampler,
    ) -> Self {
        let picture = |label, size: [u32; 2]| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent([size[0], size[1], 1]),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let scene = picture("scene", size);
        let history = [picture("history 0", size), picture("history 1", size)];

        // The channels are sharp in the window also if the cloud is coarser.
        let channels = picture("bolts", window);
        let small = window.map(|n| n.div_ceil(4));
        let blurred = ["shrunk", "bloom x", "bloom"].map(|label| picture(label, small));
        let blur = |i: usize, from| {
            let inputs = [
                (2, wgpu::BindingResource::Sampler(clamped)),
                (10, wgpu::BindingResource::TextureView(from)),
            ];
            bind(device, &pipelines.bloom[i], &inputs)
        };
        let blur = [
            blur(0, &channels),
            blur(1, &blurred[0]),
            blur(2, &blurred[1]),
        ];

        let inputs = |old| picture_inputs(globals, clamped, old);
        let resolve = history.each_ref().map(|old| {
            let mut inputs = inputs(old);
            inputs.push((8, wgpu::BindingResource::TextureView(&scene)));
            bind(device, &pipelines.resolve, &inputs)
        });
        let present = history.each_ref().map(|new| {
            let mut inputs = inputs(new);
            inputs.push((10, wgpu::BindingResource::TextureView(&channels)));
            inputs.push((11, wgpu::BindingResource::TextureView(&blurred[2])));
            bind(device, &pipelines.present, &inputs)
        });
        let bolt = history
            .each_ref()
            .map(|new| bind(device, &pipelines.bolt, &inputs(new)));

        Self {
            size,
            scene,
            history,
            resolve,
            present,
            window,
            channels,
            blurred,
            blur,
            bolt,
        }
    }
}

/// The inputs that the resolve and the present pass share. `old` is the history they read.
fn picture_inputs<'a>(
    globals: &'a wgpu::Buffer,
    clamped: &'a wgpu::Sampler,
    old: &'a wgpu::TextureView,
) -> Vec<Input<'a>> {
    vec![
        (0, globals.as_entire_binding()),
        (2, wgpu::BindingResource::Sampler(clamped)),
        (9, wgpu::BindingResource::TextureView(old)),
    ]
}

impl Pipelines {
    /// Builds the pipelines. `window` is the format of the window.
    pub(super) fn new(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        window: wgpu::TextureFormat,
    ) -> Self {
        use wgpu::PrimitiveTopology::{LineList, TriangleStrip};
        let glow = |entries, topology| {
            let look = (window, topology, Some(ADDITIVE));
            pipeline(device, module, entries, look, &[])
        };

        Self {
            march: fullscreen(device, module, "fs_march", HDR),
            resolve: fullscreen(device, module, "fs_resolve", HDR),
            present: fullscreen(device, module, "fs_present", window),
            wire: glow(["vs_wire", "fs_wire"], LineList),
            dots: glow(["vs_dot", "fs_dot"], TriangleStrip),
            bolt: pipeline(
                device,
                module,
                ["vs_bolt", "fs_bolt"],
                (HDR, TriangleStrip, Some(BRIGHTEST)),
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Segment>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32
                    ],
                })],
            ),
            bloom: ["fs_shrink", "fs_bloom_x", "fs_bloom_y"]
                .map(|entry| fullscreen(device, module, entry, HDR)),
        }
    }
}

/// Adds the new colour to what is there.
const ADDITIVE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent::OVER,
};

/// Keeps the brighter colour. Pieces of a bolt overlap at their joints, which would show as
/// beads if they were added.
const BRIGHTEST: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        operation: wgpu::BlendOperation::Max,
        ..ADDITIVE.color
    },
    alpha: wgpu::BlendComponent::OVER,
};

/// Compiles all shader files as one module, with the constants of the renderer in front.
pub(super) fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("clouds"),
        source: wgpu::ShaderSource::Wgsl(source().into()),
    })
}

/// The source of the shader module.
fn source() -> String {
    let [hx, hy, hz] = HALF_EXTENT;
    let [vx, vy, vz] = VOLUME;
    let [lx, ly, lz] = LIGHT_VOLUME;

    format!(
        "const HALF: vec3f = vec3f({hx:?}, {hy:?}, {hz:?});
         const VOLUME: vec3f = vec3f({vx}, {vy}, {vz});
         const LIGHT_VOLUME: vec3f = vec3f({lx}, {ly}, {lz});
         const NOISE_SIZE: f32 = {NOISE_SIZE};
         const SPHERE_COUNT: u32 = {SPHERE_COUNT}u;
         const DOT_STRIDE: u32 = {DOT_STRIDE}u;
         const MAX_STRIKES: i32 = {MAX_STRIKES};
         const WIRE_SEGMENTS: u32 = {WIRE_SEGMENTS}u;
         const WIRE_RINGS: u32 = {WIRE_RINGS}u;\n{}{}{}{}{}{}",
        include_str!("../shaders/common.wgsl"),
        include_str!("../shaders/bake.wgsl"),
        include_str!("../shaders/march.wgsl"),
        include_str!("../shaders/present.wgsl"),
        include_str!("../shaders/overlay.wgsl"),
        include_str!("../shaders/bolt.wgsl"),
    )
}

/// A uniform buffer of `size` bytes.
pub(super) fn uniform_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A linear sampler.
pub(super) fn sampler(device: &wgpu::Device, edge: wgpu::AddressMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: edge,
        address_mode_v: edge,
        address_mode_w: edge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// A bind group for group 0 of `pipeline`. `inputs` must be exactly what its shaders use.
pub(super) fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    inputs: &[Input<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = inputs
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();

    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

/// A buffer for the pieces of the bolts, one for each instance.
pub(super) fn instance_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Draws a pipeline over the whole of `target`.
pub(super) fn fill(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    inputs: &wgpu::BindGroup,
) {
    let mut pass = begin(encoder, label, target);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, inputs, &[]);
    pass.draw(0..3, 0..1);
}

/// Begins a pass that replaces all of `target`.
pub(super) fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
    })
}

/// A pipeline that covers its target with the fragment shader `entry`.
fn fullscreen(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let topology = wgpu::PrimitiveTopology::TriangleList;
    let look = (format, topology, None);
    pipeline(device, module, ["vs_screen", entry], look, &[])
}

/// The format of the target, what the vertices form, and how colours mix.
type Look = (
    wgpu::TextureFormat,
    wgpu::PrimitiveTopology,
    Option<wgpu::BlendState>,
);

/// A pipeline. `entries` are the vertex and the fragment shader. The bindings that they use
/// become its layout.
fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entries: [&str; 2],
    (format, topology, blend): Look,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entries[1]),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entries[0]),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entries[1]),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// A texture size from its three numbers.
fn extent([width, height, depth_or_array_layers]: [u32; 3]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga;

    /// The compiler does not see the shaders: a mistake would only show at the start of the app.
    #[test]
    fn the_shaders_are_valid() {
        let module = naga::front::wgsl::parse_str(&source()).expect("the shaders must parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shaders must be valid");
    }
}
