//! The flat views (ADR-0002, UI_DESIGN §6): layers seen from straight in
//! front, with smooth cut edges, each throwing a soft shadow on the ones
//! behind it. The app's Stack, Exploded and Sheets views, and the small
//! pictures of a piece.
//!
//! - **Masks:** every level is drawn once, at half size, into a slice of an
//!   `R8` texture array and averaged down its mips: what the level covers,
//!   at any blur.
//! - **Picture:** one 4× MSAA pass with a depth test, so only what shows is
//!   shaded. A point asks every level above its own how much light it keeps
//!   off: that level's mask, shifted towards the light and blurred in step
//!   with the height between them.
//!
//! The meshes stay on the GPU between frames: panning and zooming only
//! change a uniform and a few numbers per item, whatever the lace's detail.

use ll_mesh::Mesh2D;
use std::collections::BTreeMap;
use wgpu::util::DeviceExt as _;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const MASK: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The masks' mips: the widest blur is about 32 of the picture's pixels.
const MIPS: u32 = 5;
/// The most levels a picture can have.
pub const LEVELS: u32 = 24;

/// What something is made of, seen from in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    /// Wood: grain, and edges browned by the laser.
    Wood,
    /// Wood where the laser has scored or engraved it ([`crate::burnt`]; the
    /// colour is the wood's own): it lies on what else is at its level, and
    /// throws no shadow.
    Burnt,
    /// One even colour (a sheet's outline, a printed part).
    Plain,
    /// It glows (the light behind a backlit piece).
    Light,
}

impl Skin {
    fn code(self) -> f32 {
        match self {
            Self::Wood | Self::Burnt => 0.0,
            Self::Plain => 1.0,
            Self::Light => 2.0,
        }
    }
}

/// One thing in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    /// Index into the meshes given to [`Flat::set_meshes`].
    pub mesh: usize,
    /// Where the mesh's origin goes, px from the picture's top left.
    pub at: [f32; 2],
    /// How high it lies, 1 (the lowest) to [`LEVELS`]. A level throws its
    /// shadow on the ones below it, not on itself.
    pub level: u32,
    /// Its colour, linear 0–1 (see [`crate::wood_tone`]).
    pub color: [f32; 3],
    /// What it's made of.
    pub skin: Skin,
    /// Where on its sheet it was cut, mm: no two layers' grain alike.
    pub grain: [f32; 2],
}

/// How the picture is taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Pixels per µm.
    pub scale: f32,
    /// Between one level and the next, px: how far shadows fall.
    pub pitch: f32,
    /// Behind everything: linear, not multiplied by its alpha. Clear lets
    /// what's under the picture through, shaded.
    pub ground: [f32; 4],
    /// How dark a full shadow is, 0–1.
    pub shade: f32,
    /// The grain runs left to right (else up and down).
    pub grain_along_x: bool,
}

/// Where a mesh lies in the buffers.
#[derive(Clone, Copy, Debug)]
struct Range {
    first: u32,
    count: u32,
    base: i32,
}

struct Meshes {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    ranges: Vec<Range>,
}

struct Targets {
    size: [u32; 2],
    levels: u32,
    /// How far the masks go past the picture's edges, px.
    around: u32,
    /// The masks, one view per slice and mip, and what a mip is made from.
    slices: Vec<Vec<wgpu::TextureView>>,
    shrink: Vec<Vec<wgpu::BindGroup>>,
    masks: wgpu::BindGroup,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    output: wgpu::Texture,
    /// The output as egui reads it, and as it's drawn into.
    shown: wgpu::TextureView,
    drawn: wgpu::TextureView,
}

/// Draws flat views on one device.
pub struct Flat {
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    masks_layout: wgpu::BindGroupLayout,
    shrink_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    mask_pipe: wgpu::RenderPipeline,
    shrink_pipe: wgpu::RenderPipeline,
    item_pipe: wgpu::RenderPipeline,
    ground_pipe: wgpu::RenderPipeline,
    meshes: Option<Meshes>,
    /// Each picture's own.
    targets: BTreeMap<u32, Targets>,
}

const GLOBALS: usize = 16;
/// Floats per item: place, level, skin; colour; grain.
const PER_ITEM: usize = 9;

const SHADER: &str = r"
struct Globals {
    size: vec2<f32>,
    scale: f32,
    pitch: f32,
    ground: vec4<f32>,
    levels: f32,
    shade: f32,
    grain_x: f32,
    lit: f32,
    around: f32,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var masks: texture_2d_array<f32>;
@group(1) @binding(1) var smp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) mm: vec2<f32>,
    @location(2) @interpolate(flat) color: vec3<f32>,
    @location(3) @interpolate(flat) level: f32,
    @location(4) @interpolate(flat) skin: f32,
};

@vertex fn vs(
    @location(0) p: vec2<i32>,
    @location(1) place: vec4<f32>,
    @location(2) color: vec3<f32>,
    @location(3) grain: vec2<f32>,
) -> VOut {
    let um = vec2<f32>(p);
    let px = place.xy + um * g.scale;
    var o: VOut;
    o.pos = vec4<f32>(px.x / g.size.x * 2.0 - 1.0, 1.0 - px.y / g.size.y * 2.0,
                      1.0 - place.z / (g.levels + 1.0), 1.0);
    o.px = px;
    o.mm = um * 0.001 + grain;
    o.color = color;
    o.level = place.z;
    o.skin = place.w;
    return o;
}

// The masks go on past the picture's edges: what's just outside it throws
// its shadow in, and what's just inside isn't smeared out over the edge.
@vertex fn vs_mask(
    @location(0) p: vec2<i32>,
    @location(1) place: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    let at = on_masks(place.xy + vec2<f32>(p) * g.scale);
    return vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
}

fn on_masks(px: vec2<f32>) -> vec2<f32> {
    return (px + g.around) / (g.size + 2.0 * g.around);
}

@fragment fn fs_mask() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0);
}

struct Full {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> Full {
    let c = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Full;
    o.pos = vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 1.0, 1.0);
    o.uv = c;
    return o;
}

// How much of `level` lies round `p`, blurred over about `r` pixels.
fn cover(p: vec2<f32>, level: i32, r: f32) -> f32 {
    let lod = clamp(log2(max(r, 2.0) / 3.0), 0.0, 4.0);
    let d = r * 0.6;
    let k = level - 1;
    let e = vec2<f32>(d, 0.35 * d);
    let f = vec2<f32>(-0.35 * d, d);
    var a = textureSampleLevel(masks, smp, on_masks(p), k, lod).r * 0.28;
    a += textureSampleLevel(masks, smp, on_masks(p + e), k, lod).r * 0.18;
    a += textureSampleLevel(masks, smp, on_masks(p - e), k, lod).r * 0.18;
    a += textureSampleLevel(masks, smp, on_masks(p + f), k, lod).r * 0.18;
    a += textureSampleLevel(masks, smp, on_masks(p - f), k, lod).r * 0.18;
    return a;
}

// How much light the levels above `level` keep off `p`, 0 to 1. The light
// comes from the upper left.
fn shadow(p: vec2<f32>, level: i32) -> f32 {
    let sun = vec2<f32>(-0.6, -0.8);
    var open = 1.0;
    for (var k = level + 1; k <= i32(g.levels); k = k + 1) {
        let h = g.pitch * f32(k - level);
        open *= 1.0 - cover(p + sun * h, k, max(h * 0.55, 1.5));
    }
    // Close under an edge it's darker still, from every side.
    var close = 0.0;
    if (level < i32(g.levels)) {
        close = cover(p, level + 1, max(g.pitch * 0.9, 2.0));
    }
    return 1.0 - open * (1.0 - 0.35 * close);
}

// How much of the light behind shows round `p`: open through every level.
fn through(p: vec2<f32>) -> f32 {
    var open = 1.0;
    for (var k = 2; k <= i32(g.levels); k = k + 1) {
        open *= 1.0 - cover(p, k, 14.0);
    }
    return open;
}

fn hash(p: vec2<f32>) -> f32 {
    let c = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    var h = (c.x * 1597334677u) ^ (c.y * 3812015801u);
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = h ^ (h >> 13u);
    return f32(h >> 8u) / 16777216.0;
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x),
               mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}

// Fine lines along the grain, wandering, as in the 3D view; fading out
// where they'd be finer than the pixels.
fn grain(mm: vec2<f32>) -> f32 {
    let q = select(mm.yx, mm, g.grain_x > 0.5);
    let wobble = noise(vec2<f32>(q.x * 0.02, q.y * 0.08)) * 6.0 + noise(q * 0.3) * 0.6;
    let phase = (q.y + wobble) * 3.7;
    let lines = 0.5 + 0.5 * sin(phase - floor(phase / 6.2831853) * 6.2831853);
    let fleck = noise(vec2<f32>(q.x * 0.6, q.y * 4.0));
    let per_mm = g.scale * 1000.0;
    let fine = smoothstep(0.9, 2.6, per_mm);
    return mix(1.0, mix(0.90, 1.06, lines * 0.7 + fleck * 0.3), fine);
}

@fragment fn fs(v: VOut) -> @location(0) vec4<f32> {
    let level = i32(round(v.level));
    if (v.skin > 1.5) {
        // Brightest in the middle of what's open; the layers' edges eat
        // into it a little.
        let s = shadow(v.px, level);
        return vec4<f32>(v.color * (1.0 - 0.35 * s), 1.0);
    }
    var c = v.color;
    if (v.skin < 0.5) {
        c *= grain(v.mm);
        // The laser browns the edge, a third of a millimetre in: it shows
        // once that's most of a pixel.
        let burnt = 350.0 * g.scale;
        let inside = smoothstep(0.45, 0.95, cover(v.px, level, max(burnt * 1.4, 1.5)));
        c *= mix(mix(1.0, 0.62, clamp(burnt, 0.0, 1.0)), 1.0, inside);
    }
    c *= 1.0 - g.shade * shadow(v.px, level);
    if (g.lit > 0.5) {
        // Lit from behind: the faces are dim and the light spills over the
        // edges of what's open.
        c = c * 0.5 + vec3<f32>(1.0, 0.72, 0.36) * through(v.px) * 0.4;
    }
    return vec4<f32>(c, 1.0);
}

@fragment fn fs_ground(v: Full) -> @location(0) vec4<f32> {
    let s = shadow(v.uv * g.size, 0) * g.shade;
    let a = g.ground.a;
    return vec4<f32>(g.ground.rgb * a * (1.0 - s), a + (1.0 - a) * s);
}
";

const SHRINK: &str = r"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct Full {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex fn vs(@builtin(vertex_index) i: u32) -> Full {
    let c = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Full;
    o.pos = vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
    o.uv = c;
    return o;
}
// A tent over 3 × 3 of the larger mip's pixels: wide blurs show no steps.
@fragment fn fs(v: Full) -> @location(0) vec4<f32> {
    let d = 1.0 / vec2<f32>(textureDimensions(src));
    var a = textureSampleLevel(src, smp, v.uv + d * vec2<f32>(-1.0, -1.0), 0.0).r;
    a += textureSampleLevel(src, smp, v.uv + d * vec2<f32>(1.0, -1.0), 0.0).r;
    a += textureSampleLevel(src, smp, v.uv + d * vec2<f32>(-1.0, 1.0), 0.0).r;
    a += textureSampleLevel(src, smp, v.uv + d * vec2<f32>(1.0, 1.0), 0.0).r;
    a += textureSampleLevel(src, smp, v.uv, 0.0).r * 2.0;
    return vec4<f32>(a / 6.0);
}
";

/// How far past a picture's edges its masks go, px: about as far as a
/// shadow falls and blurs, in steps, so zooming seldom makes new ones.
fn around(pitch: f32, levels: u32) -> u32 {
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few levels; a length clamped to a few hundred pixels"
    )]
    let reach = (pitch * levels as f32 * 1.5).clamp(16.0, 256.0) as u32;
    reach.next_power_of_two()
}

fn floats(f: &[f32]) -> Vec<u8> {
    f.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn pipeline(
    device: &wgpu::Device,
    label: &str,
    layouts: &[&wgpu::BindGroupLayout],
    module: &wgpu::ShaderModule,
    entries: (&str, &str),
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    target: (wgpu::TextureFormat, bool),
) -> wgpu::RenderPipeline {
    let layouts: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(|l| Some(*l)).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let (format, scene) = target;
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entries.0),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entries.1),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        // A mesh's triangles can be wound either way.
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: scene.then(|| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: if scene { SAMPLES } else { 1 },
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

fn texture_entry(
    binding: u32,
    dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: dimension,
            multisampled: false,
        },
        count: None,
    }
}

const SAMPLER_ENTRY: wgpu::BindGroupLayoutEntry = wgpu::BindGroupLayoutEntry {
    binding: 1,
    visibility: wgpu::ShaderStages::FRAGMENT,
    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
    count: None,
};

fn whole(size: [u32; 2], layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: layers,
    }
}

impl Flat {
    /// The pipelines and buffers, once per device.
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flat globals"),
            size: (GLOBALS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let globals_layout = group(
            "flat globals",
            &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        );
        let masks_layout = group(
            "flat masks",
            &[
                texture_entry(0, wgpu::TextureViewDimension::D2Array),
                SAMPLER_ENTRY,
            ],
        );
        let shrink_layout = group(
            "flat shrink",
            &[
                texture_entry(0, wgpu::TextureViewDimension::D2),
                SAMPLER_ENTRY,
            ],
        );
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flat globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flat"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let module = |label, code: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(code.into()),
            })
        };
        let (scene, shrink) = (module("flat", SHADER), module("flat shrink", SHRINK));
        let vertex = wgpu::vertex_attr_array![0 => Sint32x2];
        let item = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x3, 3 => Float32x2];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: (PER_ITEM * 4) as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &item,
            }),
        ];
        let both = [&globals_layout, &masks_layout];
        Self {
            mask_pipe: pipeline(
                device,
                "flat mask",
                &[&globals_layout],
                &scene,
                ("vs_mask", "fs_mask"),
                &buffers,
                (MASK, false),
            ),
            shrink_pipe: pipeline(
                device,
                "flat shrink",
                &[&shrink_layout],
                &shrink,
                ("vs", "fs"),
                &[],
                (MASK, false),
            ),
            item_pipe: pipeline(
                device,
                "flat item",
                &both,
                &scene,
                ("vs", "fs"),
                &buffers,
                (crate::OUTPUT_SRGB, true),
            ),
            ground_pipe: pipeline(
                device,
                "flat ground",
                &both,
                &scene,
                ("vs_full", "fs_ground"),
                &[],
                (crate::OUTPUT_SRGB, true),
            ),
            globals,
            globals_bind,
            masks_layout,
            shrink_layout,
            sampler,
            meshes: None,
            targets: BTreeMap::new(),
        }
    }

    /// Puts the meshes on the GPU, in place of any before. Call it when
    /// they change, not every frame.
    pub fn set_meshes(&mut self, device: &wgpu::Device, meshes: &[&Mesh2D]) {
        let (nv, ni) = meshes.iter().fold((0, 0), |(v, i), m| {
            (v + m.vertices.len(), i + m.indices.len())
        });
        let mut vertices: Vec<u8> = Vec::with_capacity(nv * 8);
        let mut indices: Vec<u8> = Vec::with_capacity(ni * 4);
        let mut ranges = Vec::with_capacity(meshes.len());
        let (mut base, mut first) = (0_usize, 0_usize);
        for m in meshes {
            for [x, y] in &m.vertices {
                vertices.extend_from_slice(&x.to_le_bytes());
                vertices.extend_from_slice(&y.to_le_bytes());
            }
            for i in &m.indices {
                indices.extend_from_slice(&i.to_le_bytes());
            }
            ranges.push(Range {
                first: u32::try_from(first).unwrap_or(0),
                count: u32::try_from(m.indices.len()).unwrap_or(0),
                base: i32::try_from(base).unwrap_or(0),
            });
            base += m.vertices.len();
            first += m.indices.len();
        }
        // A buffer can't be empty.
        if vertices.is_empty() {
            vertices.resize(8, 0);
        }
        if indices.is_empty() {
            indices.resize(4, 0);
        }
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        self.meshes = Some(Meshes {
            vertices: buffer("flat vertices", &vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer("flat indices", &indices, wgpu::BufferUsages::INDEX),
            ranges,
        });
    }

    fn make_targets(
        &mut self,
        device: &wgpu::Device,
        picture: u32,
        size: [u32; 2],
        (levels, around): (u32, u32),
    ) {
        if self
            .targets
            .get(&picture)
            .is_some_and(|t| t.size == size && (t.levels, t.around) == (levels, around))
        {
            return;
        }
        let half = size.map(|s| (s + 2 * around).div_ceil(2));
        let mips = MIPS.min(half[0].max(half[1]).ilog2() + 1);
        let masks = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flat masks"),
            size: whole(half, levels),
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MASK,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let slices: Vec<Vec<wgpu::TextureView>> = (0..levels)
            .map(|layer| {
                (0..mips)
                    .map(|mip| {
                        masks.create_view(&wgpu::TextureViewDescriptor {
                            label: Some("flat mask"),
                            dimension: Some(wgpu::TextureViewDimension::D2),
                            base_mip_level: mip,
                            mip_level_count: Some(1),
                            base_array_layer: layer,
                            array_layer_count: Some(1),
                            ..Default::default()
                        })
                    })
                    .collect()
            })
            .collect();
        let bind = |layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flat masks"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let shrink = slices
            .iter()
            .map(|mips| {
                mips.iter()
                    .take(mips.len() - 1)
                    .map(|v| bind(&self.shrink_layout, v))
                    .collect()
            })
            .collect();
        let all = masks.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let masks_bind = bind(&self.masks_layout, &all);
        let attachment = |label, format, samples| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: whole(size, 1),
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let output = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flat picture"),
            size: whole(size, 1),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::OUTPUT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[crate::OUTPUT_SRGB],
        });
        let made = Targets {
            size,
            levels,
            around,
            slices,
            shrink,
            masks: masks_bind,
            color: attachment("flat colour", crate::OUTPUT_SRGB, SAMPLES),
            depth: attachment("flat depth", DEPTH, SAMPLES),
            shown: output.create_view(&wgpu::TextureViewDescriptor::default()),
            drawn: output.create_view(&wgpu::TextureViewDescriptor {
                format: Some(crate::OUTPUT_SRGB),
                ..Default::default()
            }),
            output,
        };
        self.targets.insert(picture, made);
    }

    /// Draws `items` into picture number `picture`, of `size` pixels: a view
    /// of it for egui (sRGB-encoded, multiplied by its alpha). Each picture
    /// stays as it is while others are drawn. `None` before
    /// [`Self::set_meshes`], or for an empty size.
    pub fn render(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        picture: u32,
        size: [u32; 2],
        items: &[Item],
        look: &Look,
    ) -> Option<&wgpu::TextureView> {
        let most = device.limits().max_texture_dimension_2d;
        if size[0] == 0 || size[1] == 0 || size[0] > most || size[1] > most {
            return None;
        }
        let known = self.meshes.as_ref()?.ranges.len();
        // Nearest first: what's hidden is never shaded.
        let mut order: Vec<&Item> = items
            .iter()
            .filter(|i| i.mesh < known && (1..=LEVELS).contains(&i.level))
            .collect();
        order.sort_by_key(|i| (core::cmp::Reverse(i.level), i.skin != Skin::Burnt));
        let levels = order.first().map_or(1, |i| i.level);
        let around = around(look.pitch, levels);
        self.make_targets(device, picture, size, (levels, around));
        let (m, t) = (self.meshes.as_ref()?, self.targets.get(&picture)?);

        let lit = order.iter().any(|i| i.skin == Skin::Light);
        #[expect(clippy::cast_precision_loss, reason = "pixel sizes and a few levels")]
        let globals: [f32; GLOBALS] = [
            size[0] as f32,
            size[1] as f32,
            look.scale,
            look.pitch,
            look.ground[0],
            look.ground[1],
            look.ground[2],
            look.ground[3],
            levels as f32,
            look.shade,
            f32::from(u8::from(look.grain_along_x)),
            f32::from(u8::from(lit)),
            around as f32,
            0.0,
            0.0,
            0.0,
        ];
        queue.write_buffer(&self.globals, 0, &floats(&globals));
        let mut data: Vec<f32> = Vec::with_capacity(order.len() * PER_ITEM);
        for i in &order {
            // A quarter of a level nearer than its wood; for the shadows it's
            // rounded to its own.
            let (over, color) = match i.skin {
                Skin::Burnt => (0.25, crate::burnt(i.color)),
                _ => (0.0, i.color),
            };
            #[expect(clippy::cast_precision_loss, reason = "a few levels")]
            data.extend([i.at[0], i.at[1], i.level as f32 + over, i.skin.code()]);
            data.extend(color);
            data.extend(i.grain);
        }
        data.resize(data.len().max(PER_ITEM), 0.0);
        let each = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flat items"),
            contents: &floats(&data),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let draw = |pass: &mut wgpu::RenderPass<'_>, only: Option<u32>| {
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_vertex_buffer(0, m.vertices.slice(..));
            pass.set_vertex_buffer(1, each.slice(..));
            pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (k, i) in (0_u32..).zip(&order) {
                let r = m.ranges[i.mesh];
                let casts = |l: u32| l == i.level && i.skin != Skin::Burnt;
                if r.count > 0 && only.is_none_or(casts) {
                    pass.draw_indexed(r.first..r.first + r.count, r.base, k..k + 1);
                }
            }
        };
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("flat"),
        });
        for (level, (views, from)) in (1_u32..).zip(t.slices.iter().zip(&t.shrink)) {
            for (mip, view) in views.iter().enumerate() {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("flat mask"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                if mip == 0 {
                    pass.set_pipeline(&self.mask_pipe);
                    draw(&mut pass, Some(level));
                } else {
                    pass.set_pipeline(&self.shrink_pipe);
                    pass.set_bind_group(0, &from[mip - 1], &[]);
                    pass.draw(0..3, 0..1);
                }
            }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flat picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.color,
                    depth_slice: None,
                    resolve_target: Some(&t.drawn),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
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
                ..Default::default()
            });
            pass.set_pipeline(&self.item_pipe);
            pass.set_bind_group(1, &t.masks, &[]);
            draw(&mut pass, None);
            pass.set_pipeline(&self.ground_pipe);
            pass.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
        self.targets.get(&picture).map(|t| &t.shown)
    }

    /// A picture's pixels: RGBA, sRGB, multiplied by the alpha.
    #[must_use]
    pub fn read_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        picture: u32,
    ) -> Option<(Vec<u8>, [u32; 2])> {
        let t = self.targets.get(&picture)?;
        crate::read_texture(device, queue, &t.output, t.size).map(|px| (px, t.size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WOOD: [f32; 3] = [0.62, 0.43, 0.25];

    /// A square plate reaching `half` µm from its middle, with a square
    /// hole reaching `hole`.
    fn plate(half: i32, hole: i32) -> Mesh2D {
        let square = |r: i32| [[-r, -r], [r, -r], [r, r], [-r, r]];
        Mesh2D {
            vertices: [square(half), square(hole)].concat(),
            // Quads between the outer and inner squares, two triangles each.
            indices: vec![
                0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
            ],
        }
    }

    fn item(mesh: usize, level: u32) -> Item {
        Item {
            mesh,
            at: [100.0, 100.0],
            level,
            color: WOOD,
            skin: Skin::Plain,
            grain: [0.0, 0.0],
        }
    }

    /// 200 × 200 px, 1 px a mm.
    fn look() -> Look {
        Look {
            scale: 0.001,
            pitch: 8.0,
            ground: [0.0; 4],
            shade: 0.6,
            grain_along_x: true,
        }
    }

    fn take(items: &[Item], look: &Look) -> Option<Vec<u8>> {
        let gpu = crate::headless();
        assert!(
            gpu.is_some() || !cfg!(feature = "require-gpu"),
            "require-gpu is on but no adapter was found (install mesa-vulkan-drivers)"
        );
        let (device, queue) = gpu?;
        let mut f = Flat::new(&device);
        let gpu = (&device, &queue);
        assert!(f.render(gpu, 0, [8, 8], items, look).is_none());
        let mark = plate(10_000, 0);
        f.set_meshes(&device, &[&plate(80_000, 0), &plate(80_000, 40_000), &mark]);
        assert!(
            f.render(gpu, 0, [200, 200], items, look).is_some(),
            "nothing was drawn"
        );
        let first = f.read_rgba(&device, &queue, 0);
        // Another picture leaves the first as it was.
        assert!(f.render(gpu, 1, [40, 90], items, look).is_some());
        assert_eq!(first, f.read_rgba(&device, &queue, 0));
        Some(first.expect("the read-back failed").0)
    }

    fn at(px: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * 200 + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    fn lum(p: [u8; 4]) -> i32 {
        i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])
    }

    /// The front plate's hole is 40 mm either way from the middle: its
    /// edges are at 60 and 140 px.
    #[test]
    fn the_front_layer_shades_the_one_behind_it() {
        let Some(px) = take(&[item(0, 1), item(1, 2)], &look()) else {
            return; // no GPU here
        };
        let middle = lum(at(&px, 100, 100));
        let (left, right) = (lum(at(&px, 63, 100)), lum(at(&px, 137, 100)));
        // The light is from the upper left: the shadow is along the hole's
        // left edge, not its right.
        assert!(left + 60 < middle, "left {left}, middle {middle}");
        assert!(left + 40 < right, "left {left}, right {right}");
        // The front plate itself is in full light.
        assert!(lum(at(&px, 40, 100)) >= middle);
    }

    #[test]
    fn a_wider_gap_throws_a_longer_shadow() {
        let shaded = |pitch: f32| {
            let l = Look { pitch, ..look() };
            let px = take(&[item(0, 1), item(1, 2)], &l)?;
            let middle = lum(at(&px, 100, 100));
            Some(
                (61..100)
                    .filter(|&x| lum(at(&px, x, 100)) + 40 < middle)
                    .count(),
            )
        };
        let (Some(near), Some(far)) = (shaded(3.0), shaded(16.0)) else {
            return;
        };
        assert!(near >= 1 && far >= near + 6, "near {near}, far {far}");
    }

    /// Whatever order they're given in, the higher level is in front.
    #[test]
    fn the_higher_level_is_in_front() {
        let mut front = item(1, 2);
        front.color = [0.0, 0.0, 0.8];
        let (Some(a), Some(b)) = (
            take(&[item(0, 1), front], &look()),
            take(&[front, item(0, 1)], &look()),
        ) else {
            return;
        };
        assert_eq!(a, b);
        assert!(at(&a, 40, 100)[2] > 200, "{:?}", at(&a, 40, 100));
        assert!(at(&a, 100, 100)[0] > 150, "{:?}", at(&a, 100, 100));
    }

    /// What's burnt into a layer is browner than its wood and changes nothing
    /// round it, and the layer in front hides it.
    #[test]
    fn a_mark_lies_on_its_layer() {
        let wood = |mesh, level| Item {
            skin: Skin::Wood,
            ..item(mesh, level)
        };
        let mark = |x, level| Item {
            at: [x, 100.0],
            skin: Skin::Burnt,
            ..item(2, level)
        };
        let stack = [wood(0, 1), wood(1, 2)];
        // On the back layer in the middle of the hole and behind the front's
        // wood, and on the front one.
        let marked = [&[mark(100.0, 1), mark(40.0, 1), mark(160.0, 2)], &stack[..]].concat();
        let (Some(plain), Some(px)) = (take(&stack, &look()), take(&marked, &look())) else {
            return;
        };
        for x in [100, 160] {
            let (is, was) = (at(&px, x, 100), at(&plain, x, 100));
            assert!(lum(is) * 3 < lum(was) * 2, "at {x}: {was:?}, {is:?}");
            assert!(is[0] > is[2], "brown: {is:?}");
        }
        for (x, y) in [(40, 100), (115, 100), (100, 115), (145, 100), (160, 115)] {
            assert_eq!(at(&px, x, y), at(&plain, x, y), "at {x}, {y}");
        }
    }

    /// Clear outside, but for the shadow; and the edge's pixels are part
    /// covered.
    #[test]
    fn the_ground_is_clear_and_the_edges_are_smooth() {
        let mut tilted = item(0, 1);
        // The edge falls in the middle of a pixel.
        tilted.at = [100.5, 100.5];
        let Some(px) = take(&[tilted], &look()) else {
            return;
        };
        assert_eq!(at(&px, 2, 2)[3], 0);
        assert_eq!(at(&px, 100, 100)[3], 255);
        let edge = at(&px, 20, 100)[3];
        assert!((60..=200).contains(&edge), "the edge's alpha is {edge}");
        // Down and to the right of the plate lies its shadow: dark, and
        // see-through.
        let shadow = at(&px, 184, 184);
        assert!(shadow[3] > 10 && lum(shadow) < 10, "{shadow:?}");
    }

    /// A shadow falls away from the light only, also at the picture's
    /// edges: a plate near the top left corner darkens nothing beyond it,
    /// and one just outside throws its shadow in.
    #[test]
    fn shadows_are_right_at_the_edges() {
        let long = Look {
            pitch: 30.0,
            ..look()
        };
        let mut near = item(0, 2);
        near.at = [92.0, 92.0];
        let Some(px) = take(&[near], &long) else {
            return;
        };
        let ink = |px: &[u8], x, y| at(px, x, y)[3];
        for k in [1, 40, 80, 100, 120, 140] {
            // The blur's last trace is let through.
            assert!(ink(&px, k, 1) < 3, "above, at {k}: {}", ink(&px, k, 1));
            assert!(ink(&px, 1, k) < 3, "left, at {k}: {}", ink(&px, 1, k));
        }
        assert!(ink(&px, 184, 184) > 40, "its own shadow");
        // Its lower right corner is 5 px beyond the picture's upper left.
        near.at = [-85.0, -85.0];
        let Some(px) = take(&[near], &long) else {
            return;
        };
        assert!(ink(&px, 5, 5) > 40, "from outside: {}", ink(&px, 5, 5));
        assert!(ink(&px, 150, 150) < 3);
    }

    #[test]
    fn a_light_behind_shows_through_the_hole_and_spills() {
        let mut light = item(0, 1);
        light.skin = Skin::Light;
        light.color = [1.0, 0.8, 0.45];
        let mut front = item(1, 2);
        front.skin = Skin::Wood;
        let (Some(lit), Some(dull)) = (
            take(&[light, front], &look()),
            take(&[item(0, 1), front], &look()),
        ) else {
            return;
        };
        assert!(lum(at(&lit, 100, 100)) > 600, "{:?}", at(&lit, 100, 100));
        // Lit from behind the wood's face is darker, but less so by the
        // hole.
        assert!(lum(at(&lit, 24, 100)) < lum(at(&dull, 24, 100)));
        assert!(lum(at(&lit, 57, 100)) > lum(at(&lit, 24, 100)));
    }
}
