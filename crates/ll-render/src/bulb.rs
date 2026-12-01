//! A lamp's light (PLAN §9.1: the wrapped lamp shade and the light it
//! throws on the room).
//!
//! - **Transmission map:** a cube map seen from the bulb's centre, 1 where
//!   light gets out and 0 where the shade (panels, rings, spider) is in the
//!   way, then averaged down level by level into a mip chain.
//! - **Through the shade:** a room surface reads it at a level set by the
//!   bulb's size seen past the shade (its penumbra). A frosted bulb's
//!   60 mm glow blurs a flexure's 0.4 mm slots into an even glow and a
//!   window into a soft patch, as a real lamp does; a small light throws
//!   them sharp. A prefiltered map gives that blur without noise.
//! - **The shade itself** sees the bulb directly: its inner face is lit by
//!   it, its outer face isn't (it faces away).
//! - **The room:** a wall behind and a ceiling and a floor, off-white, in
//!   place of the layered pieces' wall.

use crate::math;
use wgpu::util::DeviceExt as _;

/// The transmission map's format: 0–1 is all it holds.
pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// Bytes between the faces' uniforms (WebGPU's dynamic-offset alignment).
const FACE_STRIDE: u32 = 256;

/// A lamp's light and the room round it, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulb {
    /// The glow's centre.
    pub at: [f32; 3],
    /// Its radius (a frosted bulb's glass, a puck's face): the shadows'
    /// softness.
    pub radius: f32,
    /// About how far the shade is from the centre: the shadows blur with
    /// the bulb's size seen from there.
    pub shade: f32,
    /// The wall behind the lamp: its z.
    pub wall: f32,
    /// The ceiling: its y.
    pub ceiling: f32,
    /// The floor (or table): its y.
    pub floor: f32,
}

impl Bulb {
    /// Its brightness: the wall behind is lit about as brightly as the
    /// day's key light lights a face (where the shade lets light through).
    pub(crate) fn power(&self) -> f32 {
        let d = (self.at[2] - self.wall).abs().max(100.0);
        1.2 * d * d
    }
}

/// The pipelines and buffers for the transmission map, made once.
pub(crate) struct Kit {
    pipe: wgpu::RenderPipeline,
    face_buf: wgpu::Buffer,
    face_bind: wgpu::BindGroup,
    mip_pipe: wgpu::RenderPipeline,
    mip_layout: wgpu::BindGroupLayout,
    mip_sampler: wgpu::Sampler,
    /// Trilinear, for the scene's lookups.
    pub(crate) sampler: wgpu::Sampler,
    /// A 1-texel cube for when there's no bulb (never read).
    pub(crate) none: wgpu::TextureView,
}

/// One bulb's transmission map.
pub(crate) struct Gpu {
    pub(crate) bulb: Bulb,
    /// For the scene: every face, every level.
    pub(crate) view: wgpu::TextureView,
    /// Render targets: face × level, face-major.
    targets: Vec<wgpu::TextureView>,
    /// A level's averaging-down from the level above it: face × (levels −
    /// 1), face-major.
    mips: Vec<wgpu::BindGroup>,
    levels: u32,
    /// The face's texels across.
    pub(crate) size: u32,
}

impl Kit {
    pub(crate) fn new(device: &wgpu::Device, shadow_layout: &wgpu::BindGroupLayout) -> Self {
        let face_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ll-render cube face"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            }],
        });
        let face_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ll-render cube faces"),
            size: u64::from(FACE_STRIDE) * 6,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let face_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ll-render cube face"),
            layout: &face_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &face_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(64),
                }),
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ll-render cube"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders::cube().into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ll-render cube"),
            bind_group_layouts: &[Some(shadow_layout), Some(&face_layout)],
            immediate_size: 0,
        });
        let buffers = crate::layouts();
        let vb: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
            buffers.iter().cloned().map(Some).collect();
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ll-render cube"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vb,
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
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
        let mip_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ll-render cube mip"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let mip_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ll-render cube mip"),
            source: wgpu::ShaderSource::Wgsl(crate::shaders::MIP.into()),
        });
        let mip_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ll-render cube mip"),
            bind_group_layouts: &[Some(&mip_layout)],
            immediate_size: 0,
        });
        let mip_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ll-render cube mip"),
            layout: Some(&mip_pl),
            vertex: wgpu::VertexState {
                module: &mip_module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &mip_module,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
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
        let linear = |label, mip| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: mip,
                ..Default::default()
            })
        };
        let none = device
            .create_texture(&descriptor(1, 1))
            .create_view(&cube_view());
        Self {
            pipe,
            face_buf,
            face_bind,
            mip_pipe,
            mip_layout,
            mip_sampler: linear("ll-render cube mip", wgpu::MipmapFilterMode::Nearest),
            sampler: linear("ll-render cube", wgpu::MipmapFilterMode::Linear),
            none,
        }
    }

    /// The map for `bulb`, `size` texels a face; its faces' matrices
    /// written.
    pub(crate) fn make(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bulb: Bulb,
        size: u32,
    ) -> Gpu {
        let size = size.next_power_of_two().clamp(16, 2_048);
        let levels = size.ilog2() + 1;
        let tex = device.create_texture(&descriptor(size, levels));
        let mut targets = Vec::new();
        for face in 0..6 {
            for level in 0..levels {
                targets.push(tex.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("ll-render cube face"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    base_array_layer: face,
                    array_layer_count: Some(1),
                    ..Default::default()
                }));
            }
        }
        let mut mips = Vec::new();
        for face in 0..6 {
            for level in 1..levels {
                let above = &targets[(face * levels + level - 1) as usize];
                mips.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ll-render cube mip"),
                    layout: &self.mip_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(above),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.mip_sampler),
                        },
                    ],
                }));
            }
        }
        // The faces' view-projections, each in its own aligned slot. Near
        // enough for the bulb's glass, far enough for the room.
        let mut faces = vec![0_u8; FACE_STRIDE as usize * 6];
        for k in 0..6 {
            let m = math::cube_face(k, bulb.at, 1.0, 20_000.0);
            let at = k * FACE_STRIDE as usize;
            faces[at..at + 64].copy_from_slice(&crate::bytes(&m));
        }
        queue.write_buffer(&self.face_buf, 0, &faces);
        Gpu {
            bulb,
            view: tex.create_view(&cube_view()),
            targets,
            mips,
            levels,
            size,
        }
    }

    /// Draws `gpu`'s map with `draw` (the scene's parts, each face) and
    /// averages it down.
    pub(crate) fn encode(
        &self,
        enc: &mut wgpu::CommandEncoder,
        gpu: &Gpu,
        shadow_bind: &wgpu::BindGroup,
        draw: &dyn Fn(&mut wgpu::RenderPass<'_>),
    ) {
        for face in 0..6_u32 {
            let mut p = open(
                enc,
                &gpu.targets[(face * gpu.levels) as usize],
                "ll-render cube",
            );
            p.set_pipeline(&self.pipe);
            p.set_bind_group(0, shadow_bind, &[]);
            p.set_bind_group(1, &self.face_bind, &[face * FACE_STRIDE]);
            draw(&mut p);
        }
        for face in 0..6_u32 {
            for level in 1..gpu.levels {
                let target = &gpu.targets[(face * gpu.levels + level) as usize];
                let mut p = open(enc, target, "ll-render cube mip");
                p.set_pipeline(&self.mip_pipe);
                p.set_bind_group(
                    0,
                    &gpu.mips[(face * (gpu.levels - 1) + level - 1) as usize],
                    &[],
                );
                p.draw(0..3, 0..1);
            }
        }
    }
}

/// A pass drawing into one face's level, cleared open (the light gets out
/// unless something's drawn).
fn open<'e>(
    enc: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    label: &str,
) -> wgpu::RenderPass<'e> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn descriptor(size: u32, levels: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("ll-render transmission"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }
}

fn cube_view() -> wgpu::TextureViewDescriptor<'static> {
    wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    }
}

/// The room's planes as backdrop quads (position, normal, wall 0, flat
/// position), and their indices: the wall behind, the ceiling, the floor,
/// `half` either side of `centre` across, reaching `half` toward the
/// viewer.
pub(crate) fn room(bulb: &Bulb, centre: [f32; 2], half: f32) -> (Vec<f32>, Vec<u32>) {
    let (x0, x1) = (centre[0] - half, centre[0] + half);
    let (z0, z1) = (bulb.wall, bulb.at[2] + half);
    let (y0, y1) = (bulb.floor, bulb.ceiling);
    let quads: [([[f32; 3]; 4], [f32; 3]); 3] = [
        // Counter-clockwise from the room's side.
        (
            [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            [0.0, 0.0, 1.0],
        ),
        (
            [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
            [0.0, 1.0, 0.0],
        ),
    ];
    let (mut v, mut idx) = (Vec::new(), Vec::new());
    for (k, (corners, n)) in quads.iter().enumerate() {
        for c in corners {
            v.extend_from_slice(&[c[0], c[1], c[2], n[0], n[1], n[2], 0.0, c[0], c[2]]);
        }
        let b = u32::try_from(k * 4).unwrap_or(0);
        idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    (v, idx)
}

/// A vertex buffer of `data`.
pub(crate) fn buffer(
    device: &wgpu::Device,
    label: &str,
    data: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: data,
        usage,
    })
}
