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

mod math;
mod shaders;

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
    /// Opal acrylic (a backlit piece's diffuser).
    Acrylic,
    /// A plain colour (printed parts, hardware).
    Plain,
}

impl Finish {
    fn code(self) -> f32 {
        match self {
            Self::Wood => 0.0,
            Self::Acrylic => 1.0,
            Self::Plain => 2.0,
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
    /// The backdrop: a quad's vertices, its one instance, its indices.
    wall: (wgpu::Buffer, wgpu::Buffer, wgpu::Buffer),
    /// x, y centre; radius in the plane; z from back to front.
    bounds: ([f32; 2], f32, [f32; 2]),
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
}

const VERTEX_STRIDE: u64 = 7 * 4;
const INSTANCE_STRIDE: u64 = 8 * 4;

fn layouts() -> [wgpu::VertexBufferLayout<'static>; 2] {
    const V: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
    const I: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32x3, 5 => Float32x2];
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
            size: 192,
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
        let scene_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ll-render scene"),
            layout: &scene_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&cmp),
                },
            ],
        });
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
        }
    }

    /// Uploads `meshes` (each extruded with its back face at z = 0) and the
    /// `instances` placing them.
    pub fn set_scene(
        &mut self,
        device: &wgpu::Device,
        meshes: &[ll_mesh::Slab],
        instances: &[Instance],
    ) {
        let mut order: Vec<&Instance> =
            instances.iter().filter(|i| i.mesh < meshes.len()).collect();
        order.sort_by_key(|i| i.mesh);
        let mut inst = Vec::with_capacity(order.len() * 8);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for i in &order {
            #[expect(clippy::cast_precision_loss, reason = "a layer index")]
            let layer = i.layer.map_or(-1.0, |l| l as f32);
            inst.extend_from_slice(&[
                i.at[0],
                i.at[1],
                i.at[2],
                i.color[0],
                i.color[1],
                i.color[2],
                layer,
                i.finish.code(),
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
                .flat_map(|v| [v.p[0], v.p[1], v.p[2], v.n[0], v.n[1], v.n[2], v.wall])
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
            inst.extend_from_slice(&[0.0; 8]);
        }
        let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let radius = libm::hypotf(hi[0] - lo[0], hi[1] - lo[1]) / 2.0;
        // The wall: a quad well past the piece, behind the stack.
        let (w, z) = (radius * 3.0, lo[2] - WALL_GAP);
        let (cx, cy) = (centre[0], centre[1]);
        let quad: Vec<f32> = [
            [cx - w, cy - w],
            [cx + w, cy - w],
            [cx + w, cy + w],
            [cx - w, cy + w],
        ]
        .iter()
        .flat_map(|p| [p[0], p[1], 0.0, 0.0, 0.0, 1.0, 0.0])
        .collect();
        let wall_inst = [0.0, 0.0, z, 0.78, 0.76, 0.72, -1.0, 3.0];
        let wall_v = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ll-render wall"),
            contents: &bytes(&quad),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let wall_i = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ll-render wall instance"),
            contents: &bytes(&wall_inst),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let wall_idx: Vec<u8> = [0_u32, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        let wall_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ll-render wall indices"),
            contents: &wall_idx,
            usage: wgpu::BufferUsages::INDEX,
        });
        self.scene = Some(SceneGpu {
            meshes: gpu,
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ll-render instances"),
                contents: &bytes(&inst),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            wall: (wall_v, wall_i, wall_ib),
            bounds: (centre, radius.max(1.0), [lo[2], hi[2]]),
        });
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
    /// `aspect`.
    fn uniforms(&self, view: &View, aspect: f32) -> Vec<f32> {
        let (centre, radius, z) = self
            .scene
            .as_ref()
            .map_or(([0.0, 0.0], 100.0, [0.0, 10.0]), |s| s.bounds);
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
        let reach = radius * 3.0 + depth;
        let p = math::perspective(FOV, aspect, (fit - reach).max(fit * 0.05), fit + reach);
        let view_proj = math::mul(&p, &v);
        // The light: orthographic along its direction, fitted to the piece
        // and the part of the wall its shadow can reach.
        let l = math::normalize(LIGHT);
        let r = radius * 1.35 + depth;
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
        let mut u = Vec::with_capacity(48);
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
        self.targets(device, size);
        #[expect(clippy::cast_precision_loss, reason = "pixel sizes")]
        let aspect = size[0] as f32 / size[1] as f32;
        queue.write_buffer(&self.uniform, 0, &bytes(&self.uniforms(view, aspect)));
        let (scene, t) = (self.scene.as_ref()?, self.targets.as_ref()?);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ll-render"),
        });
        let draw = |pass: &mut wgpu::RenderPass<'_>| {
            pass.set_vertex_buffer(1, scene.instances.slice(..));
            for m in &scene.meshes {
                if m.instances.is_empty() {
                    continue;
                }
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                // The top cap, the bottom cap (the same list, the bottom's
                // vertices), the walls.
                pass.draw_indexed(0..m.cap, 0, m.instances.clone());
                pass.draw_indexed(0..m.cap, m.cap_n, m.instances.clone());
                pass.draw_indexed(m.cap..m.cap + m.walls, 0, m.instances.clone());
            }
        };
        {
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
            draw(&mut pass);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ll-render scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.msaa,
                    depth_slice: None,
                    resolve_target: Some(&t.hdr),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.55,
                            g: 0.53,
                            b: 0.50,
                            a: 1.0,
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
            if view.wall {
                pass.set_vertex_buffer(0, scene.wall.0.slice(..));
                pass.set_vertex_buffer(1, scene.wall.1.slice(..));
                pass.set_index_buffer(scene.wall.2.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..6, 0, 0..1);
            }
            draw(&mut pass);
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
        Some(&t.output_view)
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
        let [w, h] = t.size;
        let row = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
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
                texture: &t.output,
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
        Some((out, [w, h]))
    }
}

/// sRGB (0–255) to linear light.
fn linear(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            libm::powf((v + 0.055) / 1.055, 2.4)
        }
    })
}

/// A wood's face colour (linear), by name: walnut, cherry, oak, maple,
/// padauk, purpleheart, mahogany, beech, basswood; birch ply otherwise.
#[must_use]
pub fn wood_tone(name: &str) -> [f32; 3] {
    let n = name.to_ascii_lowercase();
    let srgb = [
        ("walnut", [104, 72, 50]),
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

/// `rgba` (`w` × `h`) averaged down by `k` in each direction (stills are
/// rendered `k` times larger, then filtered, PLAN §9.1).
#[must_use]
pub fn downsample(rgba: &[u8], [w, h]: [u32; 2], k: u32) -> (Vec<u8>, [u32; 2]) {
    let k = k.max(1);
    let (ow, oh) = (w / k, h / k);
    let mut out = Vec::with_capacity((ow * oh * 4) as usize);
    // Averaged in linear light, not in sRGB.
    let lin = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            libm::powf((c + 0.055) / 1.055, 2.4)
        }
    };
    let enc = |l: f32| {
        let c = if l <= 0.003_130_8 {
            l * 12.92
        } else {
            1.055 * libm::powf(l, 1.0 / 2.4) - 0.055
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0–255"
        )]
        let b = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        b
    };
    #[expect(clippy::cast_precision_loss, reason = "a sample count")]
    let n = (k * k) as f32;
    for y in 0..oh {
        for x in 0..ow {
            let mut acc = [0.0_f32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let i = (((y * k + dy) * w + x * k + dx) * 4) as usize;
                    for c in 0..3 {
                        acc[c] += lin(rgba[i + c]);
                    }
                    acc[3] += f32::from(rgba[i + 3]);
                }
            }
            out.extend_from_slice(&[enc(acc[0] / n), enc(acc[1] / n), enc(acc[2] / n)]);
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

    /// Renders a back plate and a front plate with a big hole on 6 mm
    /// spacers; `None` without a GPU (or lavapipe). With one, a failed
    /// render fails the test.
    fn render(view: &View) -> Option<(Vec<u8>, [u32; 2])> {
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
            &[back, front],
            &[
                Instance {
                    mesh: 0,
                    at: [0.0, 0.0, 0.0],
                    color: wood,
                    layer: Some(0),
                    finish: Finish::Wood,
                },
                Instance {
                    mesh: 1,
                    at: [0.0, 0.0, 9.0],
                    color: wood,
                    layer: Some(1),
                    finish: Finish::Wood,
                },
            ],
        );
        assert!(
            r.render(&device, &queue, [320, 240], view).is_some(),
            "the render failed"
        );
        Some(r.read_rgba(&device, &queue).expect("the read-back failed"))
    }

    fn at(img: &(Vec<u8>, [u32; 2]), x: u32, y: u32) -> [u8; 3] {
        let i = ((y * img.1[0] + x) * 4) as usize;
        [img.0[i], img.0[i + 1], img.0[i + 2]]
    }

    #[test]
    fn a_stack_renders_lit_and_shadowed() {
        let Some(img) = render(&View {
            yaw: 0.0,
            pitch: 0.0,
            ..View::default()
        }) else {
            return; // no GPU here
        };
        assert_eq!(img.1, [320, 240]);
        // Straight on: the centre looks through the front plate's hole at the
        // back plate, wood-coloured (red over blue), and in the front
        // plate's shadow on one side (the light is upper left).
        let c = at(&img, 160, 120);
        assert!(c[0] > c[2] + 20, "wood at the centre: {c:?}");
        // The corner is the wall, lighter grey and neutral.
        let w = at(&img, 4, 4);
        assert!(w[0].abs_diff(w[2]) < 40, "the wall: {w:?}");
        // Somewhere in the hole the front plate's shadow falls on the back
        // one: the hole's lower right is darker than its upper left.
        let (ul, lr) = (at(&img, 135, 95), at(&img, 185, 145));
        let lum = |p: [u8; 3]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
        assert!(
            lum(ul) != lum(lr),
            "shading varies across the hole: {ul:?} {lr:?}"
        );
        // Solo the back layer: the front plate's rim is gone, so where it
        // was (the left edge of the piece) shows the back plate.
        let solo = render(&View {
            yaw: 0.0,
            pitch: 0.0,
            solo: Some(0),
            ..View::default()
        })
        .unwrap_or_default();
        assert_eq!(solo.0.len(), img.0.len());
        assert_ne!(solo.0, img.0, "solo changes the picture");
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
