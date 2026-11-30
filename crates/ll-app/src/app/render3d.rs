//! Renderer spike (PLAN M2b, ahead of the M2c 3D preview): the stack drawn
//! in 3D into an offscreen wgpu target and shown in egui as a texture.
//!
//! - **Geometry:** each layer's triangulated material (the same mesh the 2D
//!   canvas paints) as its top face, plus side walls extruded from the
//!   mesh's boundary edges, at the layer's true depth (thickness and gaps).
//! - **Shading:** one directional light, baked into the vertex colours;
//!   a depth buffer sorts the layers.
//! - **Camera:** perspective, orbited by dragging (yaw and pitch).
//!
//! This proves the path (device, offscreen target, native texture in egui)
//! that M2c's renderer builds on; it is not the finished preview.

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

/// Colour and depth formats of the offscreen target.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

const SHADER: &str = r"
struct U { mvp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) col: vec3<f32> };
@vertex fn vs(@location(0) p: vec3<f32>, @location(1) c: vec3<f32>) -> VOut {
    var o: VOut;
    o.pos = u.mvp * vec4<f32>(p, 1.0);
    o.col = c;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return vec4<f32>(i.col, 1.0); }
";

/// One layer for the scene: its mesh (µm), the depth of its top face and
/// its thickness (mm), its colour (linear 0–1).
pub(crate) struct SceneLayer<'a> {
    pub(crate) mesh: &'a ll_mesh::Mesh2D,
    pub(crate) top_mm: f32,
    pub(crate) thick_mm: f32,
    pub(crate) color: [f32; 3],
}

struct Target {
    size: [u32; 2],
    /// Kept alive while egui samples it.
    _color: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    id: egui::TextureId,
}

struct Gpu {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

/// The spike's state, kept across frames.
pub(crate) struct Spike {
    gpu: Option<Gpu>,
    target: Option<Target>,
    /// Vertex and index buffers, index count, and what they were built for.
    mesh: Option<(wgpu::Buffer, wgpu::Buffer, u32, u64)>,
    /// Scene radius, mm (for the camera distance).
    radius: f32,
    /// Orbit, radians.
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
}

impl Default for Spike {
    fn default() -> Self {
        Self {
            gpu: None,
            target: None,
            mesh: None,
            radius: 150.0,
            yaw: 0.45,
            pitch: 0.55,
        }
    }
}

/// Vertices (position mm, colour) and indices for the layers.
fn build(layers: &[SceneLayer<'_>]) -> (Vec<f32>, Vec<u32>, f32) {
    let light = {
        let (x, y, z) = (-0.4_f32, -0.5_f32, 0.77_f32);
        let l = libm::sqrtf(x * x + y * y + z * z);
        [x / l, y / l, z / l]
    };
    let shade = |c: [f32; 3], n: [f32; 3]| {
        let d = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
        let k = 0.45 + 0.55 * d;
        [c[0] * k, c[1] * k, c[2] * k]
    };
    let (mut v, mut idx, mut radius) = (Vec::<f32>::new(), Vec::<u32>::new(), 1.0_f32);
    let push = |v: &mut Vec<f32>, p: [f32; 3], c: [f32; 3]| -> u32 {
        let k = u32::try_from(v.len() / 6).unwrap_or(0);
        v.extend_from_slice(&[p[0], p[1], p[2], c[0], c[1], c[2]]);
        k
    };
    for l in layers {
        let mm = |q: [i32; 2]| [q[0] as f32 / 1000.0, -(q[1] as f32) / 1000.0];
        // Top face.
        let top = shade(l.color, [0.0, 0.0, 1.0]);
        let base = u32::try_from(v.len() / 6).unwrap_or(0);
        for q in &l.mesh.vertices {
            let p = mm(*q);
            radius = radius.max(libm::sqrtf(p[0] * p[0] + p[1] * p[1]));
            push(&mut v, [p[0], p[1], l.top_mm], top);
        }
        idx.extend(l.mesh.indices.iter().map(|i| base + i));
        // Side walls: every edge used by one triangle only is a boundary.
        let mut count = std::collections::BTreeMap::<(u32, u32), (u32, u32, i32)>::new();
        for t in l.mesh.indices.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let key = (a.min(b), a.max(b));
                count.entry(key).or_insert((a, b, 0)).2 += 1;
            }
        }
        let wall = |c: [f32; 3]| [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8];
        let mut edges: Vec<(u32, u32)> = count
            .values()
            .filter(|e| e.2 == 1)
            .map(|e| (e.0, e.1))
            .collect();
        edges.sort_unstable();
        for (a, b) in edges {
            let (pa, pb) = (
                mm(l.mesh.vertices[a as usize]),
                mm(l.mesh.vertices[b as usize]),
            );
            let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
            let len = libm::sqrtf(dx * dx + dy * dy).max(1e-6);
            // Outward normal of a counter-clockwise boundary (y flipped).
            let n = [dy / len, -dx / len, 0.0];
            let c = shade(wall(l.color), n);
            let z0 = l.top_mm - l.thick_mm;
            let k0 = push(&mut v, [pa[0], pa[1], l.top_mm], c);
            let k1 = push(&mut v, [pb[0], pb[1], l.top_mm], c);
            let k2 = push(&mut v, [pb[0], pb[1], z0], c);
            let k3 = push(&mut v, [pa[0], pa[1], z0], c);
            idx.extend_from_slice(&[k0, k1, k2, k0, k2, k3]);
        }
    }
    (v, idx, radius)
}

/// Column-major 4×4 product a·b.
fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

impl Spike {
    /// The camera: perspective, orbiting the scene centre.
    fn mvp(&self, aspect: f32, depth_mm: f32) -> [f32; 16] {
        let (sy, cy, sp, cp) = (
            libm::sinf(self.yaw),
            libm::cosf(self.yaw),
            libm::sinf(self.pitch),
            libm::cosf(self.pitch),
        );
        // Model: centre the stack's depth on the origin.
        let mut m = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        m[14] = -depth_mm / 2.0;
        // Yaw about the vertical (y), then pitch about x.
        let ry = [
            cy, 0.0, -sy, 0.0, 0.0, 1.0, 0.0, 0.0, sy, 0.0, cy, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let rx = [
            1.0, 0.0, 0.0, 0.0, 0.0, cp, sp, 0.0, 0.0, -sp, cp, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let dist = self.radius * 4.4;
        let mut t = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        t[14] = -dist;
        let (near, far) = (dist * 0.2, dist * 3.0);
        let f = 1.0 / libm::tanf(0.3);
        let p = [
            f / aspect,
            0.0,
            0.0,
            0.0,
            0.0,
            f,
            0.0,
            0.0,
            0.0,
            0.0,
            far / (near - far),
            -1.0,
            0.0,
            0.0,
            near * far / (near - far),
            0.0,
        ];
        mul(&p, &mul(&t, &mul(&rx, &mul(&ry, &m))))
    }

    fn gpu(&mut self, rs: &egui_wgpu::RenderState) -> &Gpu {
        self.gpu.get_or_insert_with(|| {
            let d = &rs.device;
            let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("spike"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            });
            let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("spike"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let uniform = d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("spike mvp"),
                size: 64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spike"),
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("spike"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("spike"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
            Gpu {
                pipeline,
                uniform,
                bind,
            }
        })
    }

    /// Renders `layers` (rebuilt when `key` changes) into a target of
    /// `size` pixels and returns its texture for egui.
    pub(crate) fn render(
        &mut self,
        rs: &egui_wgpu::RenderState,
        size: [u32; 2],
        key: u64,
        layers: &[SceneLayer<'_>],
    ) -> egui::TextureId {
        let size = [size[0].clamp(16, 2048), size[1].clamp(16, 2048)];
        self.gpu(rs);
        let depth_mm = layers.last().map_or(0.0, |l| l.top_mm);
        if self.mesh.as_ref().is_none_or(|m| m.3 != key) {
            let (v, i, r) = build(layers);
            let bytes = |f: &[f32]| f.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
            let ib: Vec<u8> = i.iter().flat_map(|x| x.to_le_bytes()).collect();
            let vb = egui_wgpu::wgpu::util::DeviceExt::create_buffer_init(
                &rs.device,
                &wgpu::util::BufferInitDescriptor {
                    label: Some("spike vertices"),
                    contents: &bytes(&v),
                    usage: wgpu::BufferUsages::VERTEX,
                },
            );
            let ibuf = egui_wgpu::wgpu::util::DeviceExt::create_buffer_init(
                &rs.device,
                &wgpu::util::BufferInitDescriptor {
                    label: Some("spike indices"),
                    contents: &ib,
                    usage: wgpu::BufferUsages::INDEX,
                },
            );
            self.radius = r;
            self.mesh = Some((vb, ibuf, u32::try_from(i.len()).unwrap_or(0), key));
        }
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let extent = wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            };
            let color = rs.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("spike colour"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let depth = rs.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("spike depth"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = color.create_view(&wgpu::TextureViewDescriptor::default());
            let mut renderer = rs.renderer.write();
            let id = match self.target.take() {
                Some(old) => {
                    renderer.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &view,
                        wgpu::FilterMode::Linear,
                        old.id,
                    );
                    old.id
                }
                None => {
                    renderer.register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear)
                }
            };
            self.target = Some(Target {
                size,
                depth: depth.create_view(&wgpu::TextureViewDescriptor::default()),
                _color: color,
                view,
                id,
            });
        }
        let aspect = size[0] as f32 / size[1] as f32;
        let mvp = self.mvp(aspect, depth_mm);
        let mvp_bytes: Vec<u8> = mvp.iter().flat_map(|x| x.to_le_bytes()).collect();
        let (Some(t), Some((vb, ib, n, _))) = (&self.target, &self.mesh) else {
            return egui::TextureId::default();
        };
        let (view, depth, id, n) = (&t.view, &t.depth, t.id, *n);
        let Some(g) = &self.gpu else {
            return id;
        };
        rs.queue.write_buffer(&g.uniform, 0, &mvp_bytes);
        let mut enc = rs
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("spike"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spike"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.90,
                            g: 0.86,
                            b: 0.80,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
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
            pass.set_pipeline(&g.pipeline);
            pass.set_bind_group(0, &g.bind, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..n, 0, 0..1);
        }
        rs.queue.submit([enc.finish()]);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 mm square as two triangles (µm).
    fn square() -> ll_mesh::Mesh2D {
        ll_mesh::Mesh2D {
            vertices: vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]],
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    }

    #[test]
    fn a_layer_is_its_top_face_and_a_wall_per_boundary_edge() {
        let m = square();
        let layers = [SceneLayer {
            mesh: &m,
            top_mm: 3.0,
            thick_mm: 3.0,
            color: [0.5, 0.4, 0.3],
        }];
        let (v, i, r) = build(&layers);
        // 4 top vertices + 4 walls × 4 vertices; 2 top + 4 × 2 wall triangles.
        assert_eq!(v.len() / 6, 4 + 16);
        assert_eq!(i.len() / 3, 2 + 8);
        assert!((r - 14.142).abs() < 0.01, "{r}");
        // The top face sits at its depth; the walls reach down by the thickness.
        let zs: Vec<f32> = v.chunks_exact(6).map(|c| c[2]).collect();
        assert!(zs.iter().all(|z| (z - 3.0).abs() < 1e-6 || z.abs() < 1e-6));
        // The diagonal is shared by two triangles: no wall on it.
        assert!(i.iter().all(|&k| (k as usize) < v.len() / 6));
    }

    #[test]
    fn the_camera_sees_the_centre_in_front() {
        let s = Spike::default();
        let m = s.mvp(1.5, 20.0);
        // The stack's middle point, (0, 0, depth/2).
        let p = [0.0_f32, 0.0, 10.0, 1.0];
        let clip: Vec<f32> = (0..4)
            .map(|r| (0..4).map(|c| m[c * 4 + r] * p[c]).sum())
            .collect();
        let w = clip[3];
        assert!(w > 0.0, "in front of the camera");
        let (x, y, z) = (clip[0] / w, clip[1] / w, clip[2] / w);
        assert!(x.abs() < 1e-3 && y.abs() < 1e-3, "({x}, {y}) at the centre");
        assert!((0.0..1.0).contains(&z), "{z} inside the depth range");
    }
}
