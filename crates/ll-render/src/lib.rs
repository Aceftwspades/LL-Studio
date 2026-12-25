//! LL Studio's 3D preview renderer (PLAN §9.1, M2c), on wgpu.
//!
//! - **Passes:** a shadow map from the key light (orthographic, fitted to
//!   the piece and the wall behind it); the scene into a 4× MSAA
//!   `Rgba16Float` target with a 32-bit depth buffer (MSAA is what keeps
//!   1 mm bridges solid), resolved; then an AgX tone map into an sRGB
//!   texture, which the app shows and stills read back.
//! - **Light:** a key light from the upper left with soft shadows whose
//!   blur grows with the gap (a cheap PCSS: the depth cue between spaced
//!   layers), a fill light and a little ambient.
//! - **Materials:** wood faces with procedural grain along the sheet's
//!   grain; cut walls charred, darkest where the beam entered; opal
//!   acrylic; plain parts; a backdrop wall the piece hangs on.
//! - **Tools:** an exploded view, one layer solo, a cut-away (the inside of
//!   a slab seen through the cut is flat core colour).
//!
//! No file system, environment or clock: the shells hand it a device (the
//! app's, or [`headless`]) and write the stills.

mod bulb;
mod field;
pub mod flat;
mod glow;
mod look;
mod math;
mod shaders;
pub mod srgb;

pub use bulb::Bulb;
pub use glow::{LED_POWER, LED_WARM, Led, Plane};

use std::collections::BTreeMap;
use wgpu::util::DeviceExt as _;

/// The output texture's format: what egui shows (it wants `Rgba8Unorm`
/// holding sRGB-encoded values) and stills read back.
pub const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The tone map writes through an sRGB view of it, which encodes.
const OUTPUT_SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
/// The key light: towards the upper left, in front.
const LIGHT: [f32; 3] = [-0.45, 0.55, 0.70];
/// The camera's vertical field of view, radians.
const FOV: f32 = 0.52;
/// The wall stands this far behind the stack's back, mm.
const WALL_GAP: f32 = 0.8;

/// How a part looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// Wood: grain on its faces, char on its cut walls.
    Wood,
    /// Wood where the laser has scored or engraved it ([`burnt`]; the colour
    /// is the wood's own). A layer's marks: a face lying on the layer's
    /// ([`ll_mesh::face::laid`]), given after the layers. They cast no
    /// shadow.
    Burnt,
    /// Opal acrylic (a backlit piece's diffuser).
    Acrylic,
    /// A plain colour (printed parts, hardware).
    Plain,
    /// A lamp's bulb: frosted glass by day, glowing at night.
    Emissive,
}

impl Finish {
    fn code(self) -> f32 {
        match self {
            Self::Wood | Self::Burnt => 0.0,
            Self::Acrylic => 1.0,
            Self::Plain => 2.0,
            Self::Emissive => 4.0,
        }
    }
}

/// One part to draw: which mesh, where its back face is (mm), its colour
/// (linear), and which art layer it is (for solo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    /// Index into the meshes given to [`Renderer::set_scene`].
    pub mesh: usize,
    /// The part's offset: x, y in the layer plane and z of its back face.
    pub at: [f32; 3],
    /// Base colour, linear 0–1.
    pub color: [f32; 3],
    /// Art layer index (`None`: another part).
    pub layer: Option<u32>,
    /// Its material.
    pub finish: Finish,
    /// Where the part's own origin lies in its wood's grain, mm (its place
    /// on the sheet it was cut from): parts cut side by side share their
    /// sheet's figure.
    pub grain: [f32; 2],
}

/// How to look at the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Orbit about the vertical, radians (0: straight on).
    pub yaw: f32,
    /// Orbit about the horizontal, radians (positive: from above).
    pub pitch: f32,
    /// 1: the piece fills the view; larger is closer.
    pub zoom: f32,
    /// Exploded view: 0 assembled; 1 every gap four times as deep.
    pub explode: f32,
    /// Show only this art layer.
    pub solo: Option<u32>,
    /// Cut away everything right of this fraction of the piece's width
    /// (0 left edge … 1 right edge).
    pub cut: Option<f32>,
    /// Draw the wall behind.
    pub wall: bool,
    /// The grain runs along x (else along y).
    pub grain_along_x: bool,
    /// Exposure (1: normal).
    pub exposure: f32,
    /// The smoke stain round the cuts on the beam's entry face (the front):
    /// 0 none (masked), 1 heavy.
    pub halo: f32,
    /// Contact shading: how much the layers in front shade the sky light
    /// a face sees (1 the physical amount, 0 off).
    pub contact: f32,
    /// A transparent background (with no wall) instead of grey, for
    /// putting the piece into another picture.
    pub transparent: bool,
    /// Night: the room's light down to a glimmer and a lamp's bulb on
    /// (with [`Renderer::set_bulb`]).
    pub night: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.35,
            pitch: 0.30,
            zoom: 1.0,
            explode: 0.0,
            solo: None,
            cut: None,
            wall: true,
            grain_along_x: true,
            exposure: 1.0,
            halo: 0.5,
            contact: 1.0,
            transparent: false,
            night: false,
        }
    }
}

struct MeshGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Cap indices first, then the walls'.
    cap: u32,
    walls: u32,
    cap_n: i32,
    /// This mesh's instances.
    instances: std::ops::Range<u32>,
}

struct SceneGpu {
    meshes: Vec<MeshGpu>,
    instances: wgpu::Buffer,
    /// The backdrop (the wall, or a lamp's room): its quads' vertices, its
    /// one instance, its indices and how many.
    wall: (wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, u32),
    /// x, y centre; radius in the plane; z from back to front.
    bounds: ([f32; 2], f32, [f32; 2]),
    /// The cut fields' half-size (mm) and layer count; the layers' pitch,
    /// the back layer's back face and the thickness (mm).
    fields: (f32, u32, [f32; 3]),
    /// The cut fields on the CPU (half floats, layer by layer) and their
    /// grid, for the LED light's occlusion.
    fields_cpu: (Vec<u16>, u32, [f32; 2]),
    /// Each art layer's slab.
    slabs: Vec<glow::Layer>,
}

/// Which part of the camera's picture a draw covers: the whole picture's
/// aspect, the crop to this part, and where it starts (pixels).
struct Frame {
    aspect: f32,
    crop: math::Mat4,
    at: [f32; 2],
}

struct Targets {
    size: [u32; 2],
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    hdr: wgpu::TextureView,
    tonemap_bind: wgpu::BindGroup,
    output: wgpu::Texture,
    /// For egui (plain) and for the tone map (sRGB).
    output_view: wgpu::TextureView,
    output_srgb: wgpu::TextureView,
}

/// The renderer: pipelines and targets, kept across frames.
pub struct Renderer {
    scene_layout: wgpu::BindGroupLayout,
    compare: wgpu::Sampler,
    linear: wgpu::Sampler,
    scene_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    tonemap_pipe: wgpu::RenderPipeline,
    tonemap_layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    scene_bind: wgpu::BindGroup,
    shadow_bind: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_size: u32,
    scene: Option<SceneGpu>,
    targets: Option<Targets>,
    /// The cut fields the scene pass reads.
    fields_view: wgpu::TextureView,
    /// The LEDs' light maps, and the surface behind the stack they light
    /// (`None`: no LEDs).
    glow_view: wgpu::TextureView,
    glow: Option<Plane>,
    /// A lamp's light: the transmission map's kit, and the bulb's map.
    kit: bulb::Kit,
    bulb: Option<bulb::Gpu>,
}

const VERTEX_STRIDE: u64 = 9 * 4;
/// A still's tiles are at most this many pixels across: 4× MSAA HDR at
/// 2048² is about 200 MB, which an integrated GPU can spare.
pub const TILE: u32 = 2_048;
/// Two matrices and ten vectors (`shaders::COMMON`'s `U`).
const UNIFORM_BYTES: u64 = (2 * 16 + 10 * 4) * 4;
/// Floats of an instance: place, colour, layer and kind, grain, and colour
/// at night.
const INSTANCE: usize = 13;
const INSTANCE_STRIDE: u64 = INSTANCE as u64 * 4;

fn layouts() -> [wgpu::VertexBufferLayout<'static>; 2] {
    const V: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32,
        7 => Float32x2
    ];
    const I: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        3 => Float32x3,
        4 => Float32x3,
        5 => Float32x2,
        6 => Float32x2,
        8 => Float32x3
    ];
    [
        wgpu::VertexBufferLayout {
            array_stride: VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &V,
        },
        wgpu::VertexBufferLayout {
            array_stride: INSTANCE_STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &I,
        },
    ]
}

fn bytes(f: &[f32]) -> Vec<u8> {
    f.iter().flat_map(|x| x.to_le_bytes()).collect()
}

impl Renderer {
    /// The pipelines, with a shadow map `shadow_size` texels square (2048
    /// interactive, 4096 for stills).
    #[must_use]
    pub fn new(device: &wgpu::Device, shadow_size: u32) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ll-render uniforms"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_entry = |vis| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ll-render scene"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ll-render shadow"),
            entries: &[uniform_entry(
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            )],
        });
        let tonemap_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ll-render tone map"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ll-render shadow map"),
            size: wgpu::Extent3d {
                width: shadow_size,
                height: shadow_size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let cmp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ll-render shadow compare"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ll-render cut fields"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // No scene yet, so no fields: a placeholder the shader never reads
        // (it reads only the scene's layers).
        let none = device
            .create_texture(&fields_descriptor(1, 1))
            .create_view(&fields_view());
        let no_glow = device
            .create_texture(&glow_descriptor(1, 1))
            .create_view(&fields_view());
        let kit = bulb::Kit::new(device, &shadow_layout);
        let scene_bind = scene_bind_group(
            device,
            &scene_layout,
            &Binds {
                uniform: &uniform,
                shadow: &shadow_view,
                compare: &cmp,
                fields: &none,
                linear: &linear,
                trans: &kit.none,
                tsamp: &kit.sampler,
                glow: &no_glow,
            },
        );
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ll-render shadow"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let module = |label, src: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            })
        };
        let scene_mod = module("ll-render scene", &shaders::scene());
        let shadow_mod = module("ll-render shadow", &shaders::shadow());
        let tonemap_mod = module("ll-render tone map", shaders::TONEMAP);
        let pl = |layout: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ll-render"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            })
        };
        let buffers = layouts();
        let vb: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
            buffers.iter().cloned().map(Some).collect();
        let depth_state = |bias| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias,
        };
        let scene_pl = pl(&scene_layout);
        let scene_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ll-render scene"),
            layout: Some(&scene_pl),
            vertex: wgpu::VertexState {
                module: &scene_mod,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vb,
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_mod,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            // Caps share their index list (PLAN §9.1), so the bottom's
            // winding is the top's: no culling; the shader tells an inside
            // face by its normal.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(wgpu::DepthBiasState::default())),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let shadow_pl = pl(&shadow_layout);
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ll-render shadow"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &shadow_mod,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vb,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shadow_mod,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            })),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let tonemap_pl = pl(&tonemap_layout);
        let tonemap_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ll-render tone map"),
            layout: Some(&tonemap_pl),
            vertex: wgpu::VertexState {
                module: &tonemap_mod,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &tonemap_mod,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OUTPUT_SRGB,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            scene_layout,
            compare: cmp,
            linear,
            scene_pipe,
            shadow_pipe,
            tonemap_pipe,
            tonemap_layout,
            uniform,
            scene_bind,
            shadow_bind,
            shadow_view,
            shadow_size,
            scene: None,
            targets: None,
            fields_view: none,
            glow_view: no_glow,
            glow: None,
            kit,
            bulb: None,
        }
    }

    /// The scene pass's bindings, again (after the fields or the bulb
    /// changed).
    fn rebind(&mut self, device: &wgpu::Device) {
        let trans = self.bulb.as_ref().map_or(&self.kit.none, |b| &b.view);
        let bind = scene_bind_group(
            device,
            &self.scene_layout,
            &Binds {
                uniform: &self.uniform,
                shadow: &self.shadow_view,
                compare: &self.compare,
                fields: &self.fields_view,
                linear: &self.linear,
                trans,
                tsamp: &self.kit.sampler,
                glow: &self.glow_view,
            },
        );
        self.scene_bind = bind;
    }

    /// Lights the scene with a lamp's `bulb` (its room in place of the
    /// wall), or puts it out (`None`). [`View::night`] switches it on.
    /// Call it before or after [`Renderer::set_scene`].
    pub fn set_bulb(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bulb: Option<Bulb>) {
        self.bulb = bulb.map(|b| self.kit.make(device, queue, b, self.shadow_size / 2));
        if let Some((centre, radius, z)) = self.scene.as_ref().map(|s| s.bounds) {
            let wall = self.backdrop(device, centre, radius, z[0]);
            if let Some(s) = self.scene.as_mut() {
                s.wall = wall;
            }
        }
        self.rebind(device);
    }

    /// The backdrop: the wall a little behind the piece, or a lamp's room.
    fn backdrop(
        &self,
        device: &wgpu::Device,
        centre: [f32; 2],
        radius: f32,
        back: f32,
    ) -> (wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, u32) {
        let (v, idx, z) = if let Some(b) = &self.bulb {
            let (v, idx) = bulb::room(&b.bulb, centre, (radius * 10.0).max(1_500.0));
            (v, idx, 0.0)
        } else {
            // A quad well past the piece, behind the stack.
            let (w, (cx, cy)) = (radius * 3.0, (centre[0], centre[1]));
            let v: Vec<f32> = [
                [cx - w, cy - w],
                [cx + w, cy - w],
                [cx + w, cy + w],
                [cx - w, cy + w],
            ]
            .iter()
            .flat_map(|p| [p[0], p[1], 0.0, 0.0, 0.0, 1.0, 0.0, p[0], p[1]])
            .collect();
            (v, vec![0_u32, 1, 2, 0, 2, 3], back - WALL_GAP)
        };
        let inst: [f32; INSTANCE] = [
            0.0, 0.0, z, 0.78, 0.76, 0.72, -1.0, 3.0, 0.0, 0.0, 0.78, 0.76, 0.72,
        ];
        let idx_bytes: Vec<u8> = idx.iter().flat_map(|x| x.to_le_bytes()).collect();
        (
            bulb::buffer(
                device,
                "ll-render wall",
                &bytes(&v),
                wgpu::BufferUsages::VERTEX,
            ),
            bulb::buffer(
                device,
                "ll-render wall instance",
                &bytes(&inst),
                wgpu::BufferUsages::VERTEX,
            ),
            bulb::buffer(
                device,
                "ll-render wall indices",
                &idx_bytes,
                wgpu::BufferUsages::INDEX,
            ),
            u32::try_from(idx.len()).unwrap_or(0),
        )
    }

    /// Uploads `meshes` (each extruded with its back face at z = 0) and the
    /// `instances` placing them, and builds each art layer's cut field (for
    /// the smoke halo and the contact shading).
    pub fn set_scene(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        meshes: &[ll_mesh::Slab],
        instances: &[Instance],
    ) {
        let mut order: Vec<&Instance> =
            instances.iter().filter(|i| i.mesh < meshes.len()).collect();
        order.sort_by_key(|i| i.mesh);
        let mut inst = Vec::with_capacity(order.len() * INSTANCE);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut woods = BTreeMap::<[u32; 3], [f32; 3]>::new();
        for i in &order {
            let own = match i.finish {
                Finish::Burnt => burnt(i.color),
                _ => i.color,
            };
            let color = match i.finish {
                Finish::Wood | Finish::Burnt => *woods
                    .entry(own.map(f32::to_bits))
                    .or_insert_with(|| look::reflecting(own)),
                _ => own,
            };
            #[expect(clippy::cast_precision_loss, reason = "a layer index")]
            let layer = i.layer.map_or(-1.0, |l| l as f32);
            inst.extend_from_slice(&[
                i.at[0],
                i.at[1],
                i.at[2],
                color[0],
                color[1],
                color[2],
                layer,
                i.finish.code(),
                i.grain[0],
                i.grain[1],
                own[0],
                own[1],
                own[2],
            ]);
            for v in &meshes[i.mesh].vertices {
                for k in 0..3 {
                    let c = v.p[k] + i.at[k];
                    lo[k] = lo[k].min(c);
                    hi[k] = hi[k].max(c);
                }
            }
        }
        let mut gpu = Vec::with_capacity(meshes.len());
        let mut start = 0_u32;
        for (k, m) in meshes.iter().enumerate() {
            let count = u32::try_from(order.iter().filter(|i| i.mesh == k).count()).unwrap_or(0);
            let v: Vec<f32> = m
                .vertices
                .iter()
                .flat_map(|v| {
                    [
                        v.p[0], v.p[1], v.p[2], v.n[0], v.n[1], v.n[2], v.wall, v.uv[0], v.uv[1],
                    ]
                })
                .collect();
            let idx: Vec<u8> = m
                .cap
                .iter()
                .chain(&m.walls)
                .flat_map(|x| x.to_le_bytes())
                .collect();
            gpu.push(MeshGpu {
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ll-render vertices"),
                    contents: &bytes(&v),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ll-render indices"),
                    contents: if idx.is_empty() { &[0, 0, 0, 0] } else { &idx },
                    usage: wgpu::BufferUsages::INDEX,
                }),
                cap: u32::try_from(m.cap.len()).unwrap_or(0),
                walls: u32::try_from(m.walls.len()).unwrap_or(0),
                cap_n: i32::try_from(m.cap_n).unwrap_or(0),
                instances: start..start + count,
            });
            start += count;
        }
        if inst.is_empty() {
            (lo, hi) = ([-50.0, -50.0, 0.0], [50.0, 50.0, 3.0]);
            inst.extend_from_slice(&[0.0; INSTANCE]);
        }
        let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let radius = libm::hypotf(hi[0] - lo[0], hi[1] - lo[1]) / 2.0;
        let wall = self.backdrop(device, centre, radius.max(1.0), lo[2]);
        let (half, layers, stack, data) = cut_fields(meshes, instances, centre, (lo, hi));
        let size = field::grid(half, layers as usize);
        let tex = device.create_texture_with_data(
            queue,
            &fields_descriptor(size, layers),
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        self.fields_view = tex.create_view(&fields_view());
        // A new scene: its LEDs come with set_leds.
        self.glow = None;
        self.glow_view = device
            .create_texture(&glow_descriptor(1, 1))
            .create_view(&fields_view());
        self.rebind(device);
        let cpu: Vec<u16> = data
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let slabs = (0..layers)
            .map(|k| glow::Layer {
                back: instances
                    .iter()
                    .filter(|i| i.layer == Some(k))
                    .map(|i| i.at[2])
                    .reduce(f32::min)
                    .unwrap_or(stack[1]),
                thick: stack[2],
            })
            .collect();
        self.scene = Some(SceneGpu {
            meshes: gpu,
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ll-render instances"),
                contents: &bytes(&inst),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            wall,
            bounds: (centre, radius.max(1.0), [lo[2], hi[2]]),
            fields: (half, layers, stack),
            fields_cpu: (cpu, size, centre),
            slabs,
        });
    }

    /// Lights the scene with `leds` at night (PLAN §9's glow preview): bakes
    /// their light onto each art layer's front face and onto `plane` (the
    /// surface behind the stack: by default the wall). Call it after
    /// [`Renderer::set_scene`]; an empty list puts them out.
    pub fn set_leds(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        leds: &[Led],
        plane: Option<Plane>,
    ) {
        let Some(sc) = self.scene.as_ref() else {
            return;
        };
        if leds.is_empty() {
            self.glow = None;
            self.glow_view = device
                .create_texture(&glow_descriptor(1, 1))
                .create_view(&fields_view());
            self.rebind(device);
            return;
        }
        let plane = plane.unwrap_or(Plane {
            z: sc.bounds.2[0] - WALL_GAP,
            from_behind: false,
        });
        let (cpu, size, centre) = &sc.fields_cpu;
        let fields = glow::Fields {
            data: cpu,
            size: *size,
            centre: *centre,
            half: sc.fields.0,
        };
        let (n, data) = glow::bake(leds, &sc.slabs, &fields, plane);
        let layers = u32::try_from(sc.slabs.len()).unwrap_or(0) + 1;
        let tex = device.create_texture_with_data(
            queue,
            &glow_descriptor(n, layers),
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        self.glow_view = tex.create_view(&fields_view());
        self.glow = Some(plane);
        self.rebind(device);
    }

    fn targets(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let tex = |label, format: wgpu::TextureFormat, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: if format == OUTPUT {
                    &[OUTPUT_SRGB]
                } else {
                    &[]
                },
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let msaa = tex(
            "ll-render msaa",
            HDR,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let depth = tex(
            "ll-render depth",
            DEPTH,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let hdr = tex(
            "ll-render hdr",
            HDR,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let output = tex(
            "ll-render output",
            OUTPUT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let hdr_view = view(&hdr);
        let tonemap_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ll-render tone map"),
            layout: &self.tonemap_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&hdr_view),
            }],
        });
        self.targets = Some(Targets {
            size,
            msaa: view(&msaa),
            depth: view(&depth),
            hdr: hdr_view,
            tonemap_bind,
            output_view: view(&output),
            output_srgb: output.create_view(&wgpu::TextureViewDescriptor {
                format: Some(OUTPUT_SRGB),
                ..Default::default()
            }),
            output,
        });
    }

    /// The camera and light matrices and the uniforms for `view` at
    /// `aspect`, the camera's picture cropped by `crop` (a tile, `at`
    /// pixels into the whole picture).
    fn uniforms(&self, view: &View, aspect: f32, crop: &math::Mat4, at: [f32; 2]) -> Vec<f32> {
        let (centre, radius, z) = self
            .scene
            .as_ref()
            .map_or(([0.0, 0.0], 100.0, [0.0, 10.0]), |s| s.bounds);
        let (half, layers, stack) = self
            .scene
            .as_ref()
            .map_or((1.0, 0, [3.0, 0.0, 3.0]), |s| s.fields);
        let explode = view.explode.clamp(0.0, 1.0) * 3.0;
        let depth = (z[1] - z[0]) * (1.0 + explode);
        let target = [centre[0], centre[1], z[0] + depth / 2.0];
        // Far enough for the piece's circle to fill the frame.
        let fit = radius.max(depth) / libm::tanf(FOV / 2.0) * 1.15 / view.zoom.max(0.05);
        let (yaw, pitch) = (view.yaw.clamp(-1.4, 1.4), view.pitch.clamp(-1.4, 1.4));
        let eye = [
            target[0] + fit * libm::sinf(yaw) * libm::cosf(pitch),
            target[1] + fit * libm::sinf(pitch),
            target[2] + fit * libm::cosf(yaw) * libm::cosf(pitch),
        ];
        let v = math::look_at(eye, target, [0.0, 1.0, 0.0]);
        // A lamp's room reaches well past the shade.
        let reach = if self.bulb.is_some() {
            (radius * 3.0 + depth).max(4_000.0)
        } else {
            radius * 3.0 + depth
        };
        let p = math::perspective(FOV, aspect, (fit - reach).max(fit * 0.05), fit + reach);
        let view_proj = math::mul(crop, &math::mul(&p, &v));
        // The light: orthographic along its direction, fitted to the piece
        // and the part of the wall its shadow can reach.
        let l = math::normalize(LIGHT);
        // A lamp's room too: the shade's shadow reaches the wall behind.
        let r = match &self.bulb {
            Some(g) => (radius * 1.35 + depth).max((target[2] - g.bulb.wall).abs() * 1.6),
            None => radius * 1.35 + depth,
        };
        let from = [
            target[0] + l[0] * r * 2.0,
            target[1] + l[1] * r * 2.0,
            target[2] + l[2] * r * 2.0,
        ];
        let lv = math::look_at(from, target, [0.0, 1.0, 0.0]);
        let light_vp = math::mul(&math::ortho(-r, r, -r, r, 0.0, r * 4.0), &lv);
        #[expect(clippy::cast_precision_loss, reason = "a texture size")]
        let texel = 2.0 * r / self.shadow_size as f32;
        let cut = view.cut.map_or(1e9, |c| {
            centre[0] - radius + 2.0 * radius * c.clamp(0.0, 1.0)
        });
        #[expect(clippy::cast_precision_loss, reason = "a layer index")]
        let solo = view.solo.map_or(-1.0, |s| s as f32);
        let mut u = Vec::with_capacity(60);
        u.extend_from_slice(&view_proj);
        u.extend_from_slice(&light_vp);
        u.extend_from_slice(&[eye[0], eye[1], eye[2], 1.0]);
        u.extend_from_slice(&[l[0], l[1], l[2], texel]);
        u.extend_from_slice(&[explode, solo, cut, r * 4.0]);
        u.extend_from_slice(&[
            if view.grain_along_x { 1.0 } else { 0.0 },
            z[0],
            view.exposure,
            0.035,
        ]);
        #[expect(clippy::cast_precision_loss, reason = "a layer count")]
        let layers = layers as f32;
        u.extend_from_slice(&[
            view.halo.clamp(0.0, 1.0),
            view.contact.clamp(0.0, 1.0),
            half,
            layers,
        ]);
        u.extend_from_slice(&[centre[0], centre[1], stack[0], stack[1]]);
        u.extend_from_slice(&[stack[2], at[0], at[1], 0.0]);
        match &self.bulb {
            Some(g) => {
                let (b, on) = (g.bulb, view.night);
                u.extend_from_slice(&[b.at[0], b.at[1], b.at[2], if on { b.power() } else { 0.0 }]);
                #[expect(clippy::cast_precision_loss, reason = "a texture size")]
                let size = g.size as f32;
                u.extend_from_slice(&[b.radius, b.shade, size, if on { 1.0 } else { 0.0 }]);
            }
            None => {
                u.extend_from_slice(&[0.0; 4]);
                u.extend_from_slice(&[0.0, 0.0, 0.0, if view.night { 1.0 } else { 0.0 }]);
            }
        }
        // The LEDs' light maps: on at night; the surface behind's z and
        // slice, and whether it's lit from behind.
        match self.glow {
            Some(pl) => u.extend_from_slice(&[
                if view.night { 1.0 } else { 0.0 },
                pl.z,
                layers,
                if pl.from_behind { 1.0 } else { 0.0 },
            ]),
            None => u.extend_from_slice(&[0.0; 4]),
        }
        u
    }

    /// Renders the scene for `view` at `size` pixels into the output
    /// texture, and returns its view for egui (`Rgba8Unorm`, sRGB-encoded,
    /// as `egui_wgpu`'s native textures must be).
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        view: &View,
    ) -> Option<&wgpu::TextureView> {
        let size = [size[0].clamp(16, 8_192), size[1].clamp(16, 8_192)];
        #[expect(clippy::cast_precision_loss, reason = "pixel sizes")]
        let aspect = size[0] as f32 / size[1] as f32;
        let whole = Frame {
            aspect,
            crop: math::IDENTITY,
            at: [0.0, 0.0],
        };
        self.draw(device, queue, size, &whole, view, true)?;
        Some(&self.targets.as_ref()?.output_view)
    }

    /// A still of `size` pixels (RGBA, 8 bits, sRGB-encoded, straight
    /// alpha), rendered `supersample` times larger (1–4) and averaged down
    /// in linear light (PLAN §9.1). It's rendered in tiles of at most
    /// [`TILE`] pixels, each averaged down as it's read back, so neither
    /// the GPU's texture limit nor memory caps its size. The shadow map is
    /// drawn once, for every tile.
    #[must_use]
    pub fn still(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        supersample: u32,
        view: &View,
    ) -> Option<(Vec<u8>, [u32; 2])> {
        let tile = TILE.min(device.limits().max_texture_dimension_2d);
        self.still_tiled(device, queue, size, supersample, view, tile)
    }

    fn still_tiled(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        supersample: u32,
        view: &View,
        tile: u32,
    ) -> Option<(Vec<u8>, [u32; 2])> {
        let k = supersample.clamp(1, 4);
        let size = [size[0].max(1), size[1].max(1)];
        let full = [size[0] * k, size[1] * k];
        // A tile's edge: a whole number of output pixels.
        let step = (tile / k).max(16) * k;
        #[expect(clippy::cast_precision_loss, reason = "pixel sizes")]
        let (fw, fh) = (full[0] as f32, full[1] as f32);
        let mut out = vec![0_u8; size[0] as usize * size[1] as usize * 4];
        let mut first = true;
        for ty in (0..full[1]).step_by(step as usize) {
            for tx in (0..full[0]).step_by(step as usize) {
                let (w, h) = (step.min(full[0] - tx), step.min(full[1] - ty));
                // Pixel rows run down, device y up.
                #[expect(clippy::cast_precision_loss, reason = "pixel sizes")]
                let crop = math::crop(
                    -1.0 + 2.0 * tx as f32 / fw,
                    1.0 - 2.0 * (ty + h) as f32 / fh,
                    -1.0 + 2.0 * (tx + w) as f32 / fw,
                    1.0 - 2.0 * ty as f32 / fh,
                );
                #[expect(clippy::cast_precision_loss, reason = "pixel offsets")]
                let tile = Frame {
                    aspect: fw / fh,
                    crop,
                    at: [tx as f32, ty as f32],
                };
                self.draw(device, queue, [w, h], &tile, view, first)?;
                first = false;
                let (px, got) = self.read_rgba(device, queue)?;
                let (small, [sw, sh]) = downsample(&px, got, k);
                let (ox, oy) = ((tx / k) as usize, (ty / k) as usize);
                for row in 0..sh as usize {
                    let to = ((oy + row) * size[0] as usize + ox) * 4;
                    let from = row * sw as usize * 4;
                    out[to..to + sw as usize * 4]
                        .copy_from_slice(&small[from..from + sw as usize * 4]);
                }
            }
        }
        Some((out, size))
    }

    /// Draws the scene into targets of `size` pixels: `frame`'s part of the
    /// camera's picture, and the shadow map first when `shadow`.
    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        frame: &Frame,
        view: &View,
        shadow: bool,
    ) -> Option<()> {
        self.targets(device, size);
        let u = self.uniforms(view, frame.aspect, &frame.crop, frame.at);
        queue.write_buffer(&self.uniform, 0, &bytes(&u));
        let (scene, t) = (self.scene.as_ref()?, self.targets.as_ref()?);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ll-render"),
        });
        let draw = |pass: &mut wgpu::RenderPass<'_>, marks: bool| {
            pass.set_vertex_buffer(1, scene.instances.slice(..));
            for m in &scene.meshes {
                // A layer's marks have a face and nothing behind it.
                let mark = m.cap_n == 0;
                if m.instances.is_empty() || (mark && !marks) {
                    continue;
                }
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                // The top cap, the bottom cap (the same list, the bottom's
                // vertices), the walls.
                pass.draw_indexed(0..m.cap, 0, m.instances.clone());
                if !mark {
                    pass.draw_indexed(0..m.cap, m.cap_n, m.instances.clone());
                }
                pass.draw_indexed(m.cap..m.cap + m.walls, 0, m.instances.clone());
            }
        };
        let solid = |pass: &mut wgpu::RenderPass<'_>| draw(pass, false);
        if shadow {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ll-render shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_bind_group(0, &self.shadow_bind, &[]);
            solid(&mut pass);
        }
        if shadow && let Some(g) = &self.bulb {
            self.kit.encode(&mut enc, g, &self.shadow_bind, &solid);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ll-render scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.msaa,
                    depth_slice: None,
                    resolve_target: Some(&t.hdr),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if view.transparent {
                            wgpu::Color::TRANSPARENT
                        } else {
                            wgpu::Color {
                                r: 0.55,
                                g: 0.53,
                                b: 0.50,
                                a: 1.0,
                            }
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.scene_pipe);
            pass.set_bind_group(0, &self.scene_bind, &[]);
            if view.wall && !view.transparent {
                pass.set_vertex_buffer(0, scene.wall.0.slice(..));
                pass.set_vertex_buffer(1, scene.wall.1.slice(..));
                pass.set_index_buffer(scene.wall.2.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..scene.wall.3, 0, 0..1);
            }
            draw(&mut pass, true);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ll-render tone map"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.output_srgb,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.tonemap_pipe);
            pass.set_bind_group(0, &t.tonemap_bind, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
        Some(())
    }

    /// The output's pixels (RGBA, 8 bits, sRGB-encoded, rows top to bottom), read
    /// back after [`Renderer::render`] (blocks until the GPU is done).
    #[must_use]
    pub fn read_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<(Vec<u8>, [u32; 2])> {
        let t = self.targets.as_ref()?;
        read_texture(device, queue, &t.output, t.size).map(|px| (px, t.size))
    }
}

/// The pixels of an [`OUTPUT`] texture of `[w, h]`, 4 bytes each, rows top
/// to bottom (blocks until the GPU is done).
fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    [w, h]: [u32; 2],
) -> Option<Vec<u8>> {
    let row =
        (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ll-render readback"),
        size: u64::from(row) * u64::from(h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ll-render readback"),
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    rx.recv().ok()?.ok()?;
    let data = buf.get_mapped_range(..).ok()?;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let start = y * row as usize;
        out.extend_from_slice(&data[start..start + w as usize * 4]);
    }
    drop(data);
    buf.unmap();
    Some(out)
}

/// Each art layer's cut field over the piece's square (PLAN §9.1), its
/// cuts being its walls' top edges where its instances sit, computed in
/// parallel: the square's half-size, the layer count, the stack's pitch,
/// back and thickness (mm), and the fields as half floats, layer by layer.
fn cut_fields(
    meshes: &[ll_mesh::Slab],
    instances: &[Instance],
    centre: [f32; 2],
    (lo, hi): ([f32; 3], [f32; 3]),
) -> (f32, u32, [f32; 3], Vec<u8>) {
    let half = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0) / 2.0 + field::RANGE;
    let layers = instances
        .iter()
        .filter(|i| i.mesh < meshes.len())
        .filter_map(|i| i.layer)
        .max()
        .map_or(0, |m| m + 1);
    let size = field::grid(half, layers as usize);
    let edges = |k: u32| {
        let mut e = Vec::new();
        for i in instances
            .iter()
            .filter(|i| i.layer == Some(k) && i.mesh < meshes.len())
        {
            let m = &meshes[i.mesh];
            for q in m.walls.chunks_exact(6) {
                // A wall quad's top edge runs from its first vertex to its
                // fourth (ll-mesh).
                let (a, b) = (m.vertices[q[0] as usize].p, m.vertices[q[5] as usize].p);
                e.push((
                    [a[0] + i.at[0], a[1] + i.at[1]],
                    [b[0] + i.at[0], b[1] + i.at[1]],
                ));
            }
        }
        e
    };
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut fields: Vec<Vec<u16>> = vec![Vec::new(); layers as usize];
    std::thread::scope(|s| {
        let chunk = fields.len().div_ceil(workers).max(1);
        for (c, part) in fields.chunks_mut(chunk).enumerate() {
            let edges = &edges;
            s.spawn(move || {
                for (j, f) in part.iter_mut().enumerate() {
                    let k = u32::try_from(c * chunk + j).unwrap_or(0);
                    *f = field::field(&edges(k), centre, half, size);
                }
            });
        }
    });
    let mut data: Vec<u8> = fields
        .iter()
        .flatten()
        .flat_map(|h| h.to_le_bytes())
        .collect();
    if data.is_empty() {
        // No art layers: one field, far from any cut.
        data = vec![0; (size * size * 2) as usize];
    }
    // The stack: layer k's back face is at back + k · pitch.
    let back_of = |k: u32| {
        instances
            .iter()
            .filter(|i| i.layer == Some(k))
            .map(|i| i.at[2])
            .reduce(f32::min)
    };
    let thick = instances
        .iter()
        .find(|i| i.layer.is_some() && i.mesh < meshes.len())
        .and_then(|i| {
            meshes[i.mesh]
                .vertices
                .iter()
                .map(|v| v.p[2])
                .reduce(f32::max)
        })
        .unwrap_or(3.0);
    let back = back_of(0).unwrap_or(lo[2]);
    #[expect(clippy::cast_precision_loss, reason = "a layer count")]
    let pitch = match back_of(layers.saturating_sub(1)) {
        Some(front) if layers > 1 => (front - back) / (layers - 1) as f32,
        _ => thick,
    };
    (half, layers, [pitch, back, thick], data)
}

fn fields_descriptor(size: u32, layers: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("ll-render cut fields"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers.max(1),
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    }
}

fn glow_descriptor(size: u32, layers: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("ll-render LED light"),
        format: wgpu::TextureFormat::Rgba16Float,
        ..fields_descriptor(size, layers)
    }
}

fn fields_view() -> wgpu::TextureViewDescriptor<'static> {
    wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    }
}

/// What the scene pass reads: uniforms, the shadow map and its compare
/// sampler, the cut fields and their sampler, a lamp's transmission map
/// and its sampler.
struct Binds<'a> {
    uniform: &'a wgpu::Buffer,
    shadow: &'a wgpu::TextureView,
    compare: &'a wgpu::Sampler,
    fields: &'a wgpu::TextureView,
    linear: &'a wgpu::Sampler,
    trans: &'a wgpu::TextureView,
    tsamp: &'a wgpu::Sampler,
    glow: &'a wgpu::TextureView,
}

fn scene_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    b: &Binds<'_>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ll-render scene"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b.uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(b.shadow),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(b.compare),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(b.fields),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(b.linear),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(b.trans),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(b.tsamp),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(b.glow),
            },
        ],
    })
}

/// sRGB (0–255) to linear light.
fn linear(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| srgb::light(f32::from(v) / 255.0))
}

/// A wood's face colour (linear), by name: walnut, cherry, oak, maple,
/// padauk, purpleheart, mahogany, beech, basswood; birch ply otherwise.
#[must_use]
pub fn wood_tone(name: &str) -> [f32; 3] {
    let n = name.to_ascii_lowercase();
    let srgb = [
        ("walnut", [82, 58, 44]),
        ("cherry", [172, 104, 70]),
        ("oak", [204, 166, 116]),
        ("maple", [236, 214, 176]),
        ("padauk", [190, 78, 42]),
        ("purpleheart", [118, 48, 78]),
        ("mahogany", [152, 82, 54]),
        ("beech", [216, 176, 132]),
        ("basswood", [232, 214, 180]),
    ]
    .iter()
    .find(|(k, _)| n.contains(k))
    .map_or([226, 200, 160], |(_, c)| *c);
    linear(srgb)
}

/// `tone` under a dark walnut stain of `strength` (0 clear … 1 full).
#[must_use]
pub fn stained(tone: [f32; 3], strength: f32) -> [f32; 3] {
    let stain = linear([58, 34, 20]);
    let k = strength.clamp(0.0, 1.0) * 0.85;
    [0, 1, 2].map(|i| tone[i] * (1.0 - k) + stain[i] * k)
}

/// Wood of this `color` where the laser has scored or engraved it.
#[must_use]
pub fn burnt(color: [f32; 3]) -> [f32; 3] {
    let left = [0.22, 0.15, 0.10];
    [0, 1, 2].map(|i| color[i] * left[i])
}

/// A device without a window (stills from the command line, tests): the
/// best adapter there is, `None` without one.
#[must_use]
pub fn headless() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("ll-render"),
        ..Default::default()
    }))
    .ok()
}

/// Another device on `adapter`, with the same `limits` as the one that draws
/// the window. Whatever draws from another thread needs it: before a
/// window's surface changes size, wgpu waits for its device to finish, and
/// if that's handed more to do meanwhile it gives up, which ends the app.
#[must_use]
pub fn apart(adapter: &wgpu::Adapter, limits: wgpu::Limits) -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("ll-render, apart"),
        required_limits: limits,
        ..Default::default()
    }))
    .ok()
}

/// `rgba` (`w` × `h`) averaged down by `k` in each direction (stills are
/// rendered `k` times larger, then filtered, PLAN §9.1).
#[must_use]
pub fn downsample(rgba: &[u8], [w, h]: [u32; 2], k: u32) -> (Vec<u8>, [u32; 2]) {
    let k = k.max(1);
    let (ow, oh) = (w / k, h / k);
    let mut out = Vec::with_capacity((ow * oh * 4) as usize);
    // Averaged in linear light, not in sRGB.
    let curve = srgb::Curve::get();
    let enc = |l: f32| srgb::byte(curve.srgb(l));
    #[expect(clippy::cast_precision_loss, reason = "a sample count")]
    let n = (k * k) as f32;
    for y in 0..oh {
        for x in 0..ow {
            // Colours weighted by their alpha (straight alpha: a clear
            // pixel's colour means nothing); opaque pixels weigh alike.
            let mut acc = [0.0_f32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let i = (((y * k + dy) * w + x * k + dx) * 4) as usize;
                    let a = f32::from(rgba[i + 3]);
                    for c in 0..3 {
                        acc[c] += curve.light(rgba[i + c]) * a;
                    }
                    acc[3] += a;
                }
            }
            let wt = acc[3].max(1e-6);
            out.extend_from_slice(&[enc(acc[0] / wt), enc(acc[1] / wt), enc(acc[2] / wt)]);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0–255"
            )]
            out.push((acc[3] / n).round() as u8);
        }
    }
    (out, [ow, oh])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square plate with a square hole, as a mesh (µm, centred).
    fn plate(half: i32, hole: i32) -> ll_mesh::Mesh2D {
        let v = |x, y| [x, y];
        ll_mesh::Mesh2D {
            vertices: vec![
                v(-half, -half),
                v(half, -half),
                v(half, half),
                v(-half, half),
                v(-hole, -hole),
                v(hole, -hole),
                v(hole, hole),
                v(-hole, hole),
            ],
            // Quads between the outer and inner squares, two triangles each.
            indices: vec![
                0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
            ],
        }
    }

    /// Renders a 100 mm back plate and a front plate with a 60 mm hole,
    /// whose back face is `front_z` mm up (3: glued; 9: on 6 mm spacers),
    /// at 320 × 240 straight on unless `view` says otherwise; `None`
    /// without a GPU (or lavapipe). With one, a failed render fails the
    /// test.
    fn render(front_z: f32, view: &View) -> Option<(Vec<u8>, [u32; 2])> {
        let (mut r, device, queue) = stack(front_z)?;
        assert!(
            r.render(&device, &queue, [320, 240], view).is_some(),
            "the render failed"
        );
        Some(r.read_rgba(&device, &queue).expect("the read-back failed"))
    }

    /// The two-plate scene, set up.
    fn stack(front_z: f32) -> Option<(Renderer, wgpu::Device, wgpu::Queue)> {
        let gpu = headless();
        assert!(
            gpu.is_some() || !cfg!(feature = "require-gpu"),
            "require-gpu is on but no adapter was found (install mesa-vulkan-drivers)"
        );
        let (device, queue) = gpu?;
        let back = ll_mesh::extrude(&plate(50_000, 1), 0.0, 3.0);
        let front = ll_mesh::extrude(&plate(50_000, 30_000), 0.0, 3.0);
        let wood = [0.62, 0.43, 0.25];
        let mut r = Renderer::new(&device, 1_024);
        r.set_scene(
            &device,
            &queue,
            &[back, front],
            &[
                Instance {
                    mesh: 0,
                    at: [0.0, 0.0, 0.0],
                    color: wood,
                    layer: Some(0),
                    finish: Finish::Wood,
                    grain: [40.0, 50.0],
                },
                Instance {
                    mesh: 1,
                    at: [0.0, 0.0, front_z],
                    color: wood,
                    layer: Some(1),
                    finish: Finish::Wood,
                    grain: [140.0, 50.0],
                },
            ],
        );
        Some((r, device, queue))
    }

    const STRAIGHT_ON: View = View {
        yaw: 0.0,
        pitch: 0.0,
        zoom: 1.0,
        explode: 0.0,
        solo: None,
        cut: None,
        wall: true,
        grain_along_x: true,
        exposure: 1.0,
        halo: 0.5,
        contact: 1.0,
        transparent: false,
        night: false,
    };

    fn at(img: &(Vec<u8>, [u32; 2]), x: u32, y: u32) -> [u8; 3] {
        let i = ((y * img.1[0] + x) * 4) as usize;
        [img.0[i], img.0[i + 1], img.0[i + 2]]
    }

    fn lum(p: [u8; 3]) -> u32 {
        u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
    }

    /// Summed brightness along the middle row from `x0` to `x1`.
    fn row(img: &(Vec<u8>, [u32; 2]), x0: u32, x1: u32) -> u32 {
        (x0..=x1).map(|x| lum(at(img, x, 120))).sum()
    }

    // Straight on, 1.48 px a mm: the hole's edges are at x ≈ 116 and 204
    // on the middle row.

    /// What's burnt into a layer is browner than its wood, changes nothing
    /// beside it, goes where its layer goes and is hidden with it.
    #[test]
    fn a_mark_lies_on_its_layer() {
        let Some((mut r, device, queue)) = stack(3.0) else {
            return; // no GPU here
        };
        let wood = [0.62, 0.43, 0.25];
        let part = |mesh, x, z, layer, finish| Instance {
            mesh,
            at: [x, 0.0, z],
            color: wood,
            layer: Some(layer),
            finish,
            grain: [40.0, 50.0],
        };
        let slabs = [
            ll_mesh::extrude(&plate(50_000, 1), 0.0, 3.0),
            ll_mesh::extrude(&plate(50_000, 30_000), 0.0, 3.0),
            ll_mesh::face::laid(&plate(6_000, 1), 3.0 + ll_mesh::face::LIFT),
        ];
        let plain = [
            part(0, 0.0, 0.0, 0, Finish::Wood),
            part(1, 0.0, 9.0, 1, Finish::Wood),
        ];
        // On the back layer in the middle of the hole, and on the front
        // one's right (4 and 36 mm in from its edges).
        let marks = [
            part(2, 0.0, 0.0, 0, Finish::Burnt),
            part(2, 40.0, 9.0, 1, Finish::Burnt),
        ];
        let mut shot = |parts: &[Instance], view: &View| {
            r.set_scene(&device, &queue, &slabs, parts);
            assert!(r.render(&device, &queue, [320, 240], view).is_some());
            r.read_rgba(&device, &queue).expect("the read-back failed")
        };
        let all = [&plain[..], &marks].concat();
        let (was, is) = (shot(&plain, &STRAIGHT_ON), shot(&all, &STRAIGHT_ON));
        for x in [160, 219] {
            let (a, b) = (at(&was, x, 120), at(&is, x, 120));
            assert!(lum(b) * 3 < lum(a) * 2, "at {x}: {a:?}, {b:?}");
            assert!(b[0] > b[2], "brown: {b:?}");
        }
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(p, q)| p.abs_diff(q) <= 3);
        for (x, y) in [(140, 120), (180, 120), (160, 140), (219, 90), (100, 120)] {
            let (a, b) = (at(&was, x, y), at(&is, x, y));
            assert!(near(a, b), "at {x}, {y}: {a:?}, {b:?}");
        }
        // Only the front layer: the back's marks go with the back.
        let solo = View {
            solo: Some(1),
            ..STRAIGHT_ON
        };
        let (was, is) = (shot(&plain, &solo), shot(&all, &solo));
        assert!(near(at(&was, 160, 120), at(&is, 160, 120)));
        assert!(!near(at(&was, 219, 120), at(&is, 219, 120)));
    }

    /// Where the light falls on it, a wood has the colour the flat view
    /// paints it in.
    #[test]
    fn a_wood_is_its_own_colour_in_the_light() {
        let Some((mut r, device, queue)) = stack(3.0) else {
            return; // no GPU here
        };
        let back = ll_mesh::extrude(&plate(50_000, 1), 0.0, 3.0);
        let woods = [
            ("birch ply", [226, 200, 160]),
            ("oak", [204, 166, 116]),
            ("cherry", [172, 104, 70]),
            ("padauk", [190, 78, 42]),
            ("purpleheart", [118, 48, 78]),
            ("walnut", [82, 58, 44]),
        ];
        for (name, looks) in woods {
            let one = Instance {
                mesh: 0,
                at: [0.0; 3],
                color: wood_tone(name),
                layer: Some(0),
                finish: Finish::Wood,
                grain: [40.0, 50.0],
            };
            r.set_scene(&device, &queue, std::slice::from_ref(&back), &[one]);
            let view = View {
                halo: 0.0,
                ..STRAIGHT_ON
            };
            r.render(&device, &queue, [320, 240], &view).unwrap();
            let img = r.read_rgba(&device, &queue).unwrap();
            // The average over some of the grain.
            let mut sum = [0_u32; 3];
            for x in 180..220 {
                for y in 100..140 {
                    let p = at(&img, x, y);
                    (0..3).for_each(|k| sum[k] += u32::from(p[k]));
                }
            }
            let is = sum.map(|s| s / 1_600);
            let off = (0..3).map(|k| is[k].abs_diff(looks[k])).max();
            assert!(off <= Some(6), "{name}: {is:?}, not {looks:?}");
        }
    }

    #[test]
    fn a_stack_renders_lit_and_shadowed() {
        let Some(img) = render(9.0, &STRAIGHT_ON) else {
            return; // no GPU here
        };
        assert_eq!(img.1, [320, 240]);
        // The centre looks through the front plate's hole at the back
        // plate, wood-coloured (red over blue).
        let c = at(&img, 160, 120);
        assert!(c[0] > c[2] + 20, "wood at the centre: {c:?}");
        // The corner is the wall, lighter grey and neutral.
        let w = at(&img, 4, 4);
        assert!(w[0].abs_diff(w[2]) < 40, "the wall: {w:?}");
        // The light is upper left, so the front plate's rim shades the
        // back plate inside the hole's left edge (4 to 6 mm of it), and the
        // right edge is lit.
        let (shade, lit) = (lum(at(&img, 119, 120)), lum(at(&img, 200, 120)));
        assert!(shade + 60 < lit, "shadow {shade}, light {lit}");
        // Solo the back layer: the front plate's rim is gone, so where it
        // was shows the back plate.
        let solo = render(
            9.0,
            &View {
                solo: Some(0),
                ..STRAIGHT_ON
            },
        )
        .unwrap_or_default();
        assert_eq!(solo.0.len(), img.0.len());
        assert_ne!(solo.0, img.0, "solo changes the picture");
    }

    #[test]
    fn the_smoke_halo_stains_the_wood_by_its_cuts() {
        let Some(with) = render(9.0, &STRAIGHT_ON) else {
            return;
        };
        let without = render(
            9.0,
            &View {
                halo: 0.0,
                ..STRAIGHT_ON
            },
        )
        .unwrap_or_default();
        // The front plate's face just outside its hole (1 to 3 mm from the
        // cut) is darker with the halo…
        let (a, b) = (row(&with, 206, 209), row(&without, 206, 209));
        assert!(a + 8 < b, "by the cut: {a} with, {b} without");
        // …and the same 10 mm from any cut.
        let (a, b) = (row(&with, 218, 220), row(&without, 218, 220));
        assert!(a.abs_diff(b) <= 6, "far from it: {a} with, {b} without");
    }

    #[test]
    fn glued_layers_shade_the_face_behind_at_their_edges() {
        let glued = View {
            halo: 0.0,
            ..STRAIGHT_ON
        };
        let Some(with) = render(3.0, &glued) else {
            return;
        };
        let without = render(
            3.0,
            &View {
                contact: 0.0,
                ..glued
            },
        )
        .unwrap_or_default();
        // Inside the hole, by its edges, the back plate sees less sky: a
        // 3 mm wall hides half of it at its foot. That shows most in the
        // 2 mm the rim shades from the key light (by the left edge), and
        // faintly where the key light falls (by the right).
        let (a, b) = (row(&with, 116, 117), row(&without, 116, 117));
        assert!(a * 10 < b * 9, "by the left edge: {a} with, {b} without");
        let (a, b) = (row(&with, 199, 203), row(&without, 199, 203));
        assert!(a < b, "by the right edge: {a} with, {b} without");
        // At the hole's centre, 30 mm from its edges, nothing changes.
        let (a, b) = (lum(at(&with, 160, 120)), lum(at(&without, 160, 120)));
        assert!(a.abs_diff(b) <= 3, "the centre: {a} with, {b} without");
    }

    #[test]
    fn a_still_in_tiles_is_the_picture_in_one() {
        let Some((mut r, device, queue)) = stack(9.0) else {
            return;
        };
        let one = r.still_tiled(&device, &queue, [320, 240], 2, &STRAIGHT_ON, 4_096);
        // Tiles of 96 px (48 of the output): 7 × 5, the last ones partial.
        let tiled = r.still_tiled(&device, &queue, [320, 240], 2, &STRAIGHT_ON, 96);
        let (one, tiled) = (one.unwrap(), tiled.unwrap());
        assert_eq!((one.1, tiled.1), ([320, 240], [320, 240]));
        let worst = one
            .0
            .iter()
            .zip(&tiled.0)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        // The same pixels, but for the odd last bit of rounding.
        let off = one
            .0
            .iter()
            .zip(&tiled.0)
            .filter(|(a, b)| a.abs_diff(**b) > 2)
            .count();
        assert!(
            off * 1_000 < one.0.len(),
            "{off} values differ (worst {worst})"
        );
        // Past the 8192 px a texture may hold: 2 × 4400 wide, in tiles.
        let wide = r
            .still(&device, &queue, [4_400, 64], 2, &STRAIGHT_ON)
            .unwrap();
        assert_eq!(wide.1, [4_400, 64]);
    }

    #[test]
    fn a_transparent_still_is_clear_round_the_piece() {
        let Some((mut r, device, queue)) = stack(9.0) else {
            return;
        };
        let view = View {
            transparent: true,
            ..STRAIGHT_ON
        };
        let (px, [w, _]) = r.still(&device, &queue, [320, 240], 2, &view).unwrap();
        let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
        assert_eq!(alpha(2, 2), 0, "the corner is clear");
        assert_eq!(alpha(160, 120), 255, "the piece is solid");
        // Its colour is the opaque picture's: not darkened by the clear
        // background.
        let opaque = r
            .still(&device, &queue, [320, 240], 2, &STRAIGHT_ON)
            .unwrap()
            .0;
        let i = ((120 * w + 160) * 4) as usize;
        assert!(
            px[i..i + 3]
                .iter()
                .zip(&opaque[i..i + 3])
                .all(|(a, b)| a.abs_diff(*b) <= 2)
        );
    }

    /// A 104 mm box of 3 mm plates round a small bulb at the origin, a
    /// 20 mm hole in its back face (toward the wall) at `hole` (x, y mm),
    /// at night: the brightness of the picture's bands.
    fn lantern(hole: (i32, i32)) -> Option<(Vec<u8>, [u32; 2])> {
        use ll_core::compose::cut_holes;
        use ll_core::geom::{Contour, Point};
        let (device, queue) = headless()?;
        let sq = |cx: i32, cy: i32, h: i32| {
            Contour::polygon(&[
                Point::new(cx - h, cy - h),
                Point::new(cx + h, cy - h),
                Point::new(cx + h, cy + h),
                Point::new(cx - h, cy + h),
            ])
            .unwrap()
        };
        let solid = cut_holes(&[sq(0, 0, 52_000)], &[], 10, 0).unwrap().material;
        let holed = cut_holes(
            &[sq(0, 0, 52_000)],
            &[sq(hole.0 * 1_000, -hole.1 * 1_000, 10_000)],
            10,
            0,
        )
        .unwrap()
        .material;
        // Each face a flat "bend": the plate's (u, v) (µm, v down) onto it.
        let face = |m: &[ll_core::ops::Shape], f: &dyn Fn(f64, f64) -> [f64; 3], out: [f64; 3]| {
            ll_mesh::bent(m, ll_mesh::Strips::Across(1e9), 3.0, f, &move |_| out)
        };
        let back = face(&holed, &|u, v| [u / 1e3, -v / 1e3, -50.0], [0.0, 0.0, -1.0]);
        let front = face(&solid, &|u, v| [u / 1e3, -v / 1e3, 50.0], [0.0, 0.0, 1.0]);
        let right = face(&solid, &|u, v| [50.0, -v / 1e3, u / 1e3], [1.0, 0.0, 0.0]);
        let left = face(&solid, &|u, v| [-50.0, -v / 1e3, u / 1e3], [-1.0, 0.0, 0.0]);
        let top = face(&solid, &|u, v| [u / 1e3, 50.0, v / 1e3], [0.0, 1.0, 0.0]);
        let under = face(&solid, &|u, v| [u / 1e3, -50.0, v / 1e3], [0.0, -1.0, 0.0]);
        let glass = ll_mesh::sphere(3.0, 16);
        let wood = [0.62, 0.43, 0.25];
        let part = |mesh, finish| Instance {
            mesh,
            at: [0.0; 3],
            color: wood,
            layer: None,
            finish,
            grain: [0.0; 2],
        };
        let mut r = Renderer::new(&device, 1_024);
        r.set_bulb(
            &device,
            &queue,
            Some(Bulb {
                at: [0.0; 3],
                radius: 1.0,
                shade: 50.0,
                wall: -500.0,
                ceiling: 600.0,
                floor: -600.0,
            }),
        );
        let parts: Vec<Instance> = (0..6)
            .map(|k| part(k, Finish::Wood))
            .chain([part(6, Finish::Emissive)])
            .collect();
        r.set_scene(
            &device,
            &queue,
            &[back, front, right, left, top, under, glass],
            &parts,
        );
        let view = View {
            zoom: 0.3,
            night: true,
            ..STRAIGHT_ON
        };
        r.render(&device, &queue, [320, 240], &view)?;
        r.read_rgba(&device, &queue)
    }

    /// The brightest pixel in the box `[x0, x1) × [y0, y1)` (fractions of
    /// the picture).
    fn band(img: &(Vec<u8>, [u32; 2]), x: (f32, f32), y: (f32, f32)) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a test"
        )]
        let px = |f: f32, n: u32| (f * n as f32) as u32;
        let [w, h] = img.1;
        let mut best = 0;
        for yy in px(y.0, h)..px(y.1, h) {
            for xx in px(x.0, w)..px(x.1, w) {
                best = best.max(lum(at(img, xx, yy)));
            }
        }
        best
    }

    #[test]
    fn a_bulb_throws_its_light_through_the_hole_onto_the_wall() {
        let gpu = headless();
        assert!(gpu.is_some() || !cfg!(feature = "require-gpu"));
        if gpu.is_none() {
            return;
        }
        // The hole 40 mm right of centre: the light lands on the wall right
        // of the box (400 mm out), not left; none goes elsewhere.
        let img = lantern((40, 0)).expect("the render failed");
        let (r, l) = (
            band(&img, (0.72, 0.97), (0.3, 0.7)),
            band(&img, (0.03, 0.28), (0.3, 0.7)),
        );
        assert!(r > l * 3, "right of the box {r}, left {l}");
        // At night the rest of the wall is dark.
        assert!(l < 150, "{l}");
        // 25 mm up: above the box, not below.
        let img = lantern((0, 25)).expect("the render failed");
        let (u, d) = (
            band(&img, (0.42, 0.58), (0.05, 0.3)),
            band(&img, (0.42, 0.58), (0.7, 0.95)),
        );
        assert!(u > d * 3, "above {u}, below {d}");
    }

    #[test]
    fn clear_pixels_add_no_colour_when_averaged() {
        // One opaque red pixel and three clear black ones: a quarter-opaque
        // red, not a dark one.
        let px = [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let (o, _) = downsample(&px, [2, 2], 2);
        assert_eq!(&o[..3], &[255, 0, 0]);
        assert!((i32::from(o[3]) - 64).abs() <= 1, "{o:?}");
    }

    #[test]
    fn stills_are_averaged_down_in_linear_light() {
        // A 2×2 of black and white averages to mid grey in linear light:
        // 188 in sRGB, not 128.
        let px = [
            0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ];
        let (o, size) = downsample(&px, [2, 2], 2);
        assert_eq!(size, [1, 1]);
        assert!((i32::from(o[0]) - 188).abs() <= 1, "{o:?}");
        assert_eq!(o[3], 255);
    }
}
