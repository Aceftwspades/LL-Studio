# ADR-0002: Custom wgpu renderer; canvas through a paint callback
- **Status:** accepted.
- **Context:** egui `Shape::Mesh(Arc)` is copied every frame and cloned on transform (verified); lace layers are around 0.5M triangles; egui has no depth pass.
- **Decision:** canvas layers live in persistent wgpu buffers drawn through a `CallbackTrait`, with pan/zoom as a uniform; the 3D view renders offscreen (HDR, MSAA, PCSS shadows) and is shown as a native texture. If wgpu is unavailable, the app restarts with the OpenGL (glow) backend: coarse 2D only, no 3D. three-d, bevy and the GPL viewport-lib are rejected.
- **Consequences:** one renderer to maintain; wgpu becomes the normal path from M2a.
