# ADR-0002: Custom wgpu renderer; every view an off-screen picture
- **Status:** accepted, 2026-11-21; the canvas's paint callback replaced by an off-screen picture, 2026-12-24 (below).
- **Context:** egui `Shape::Mesh(Arc)` is copied every frame and cloned on transform (verified); lace layers are around 0.5M triangles; egui has no depth pass.
- **Decision:**
  - Canvas layers live in persistent wgpu buffers, drawn off-screen by `ll_render::flat` (4× MSAA, soft shadows from blurred coverage masks) and shown as a native texture, with pan/zoom as a uniform. It's drawn again only when something in it changed.
  - The 3D view renders offscreen (HDR, MSAA, PCSS shadows) and is shown as a native texture.
  - If wgpu is unavailable, the app restarts with the OpenGL (glow) backend: coarse 2D only, no 3D, and no second 3D renderer.
  - three-d, bevy and the GPL viewport-lib are rejected.
- **Why not the paint callback (changed in M12 B):** egui's own pass has no depth buffer and one sample per pixel, so a `CallbackTrait` can't give lace smooth edges, and the shadows need passes of their own before it. An off-screen picture has both, costs nothing while nothing changes, and is the same way the 3D view already works. Marks, highlights and names stay egui shapes over it.
- **Consequences:** one renderer to maintain; wgpu becomes the normal path from M2a; `ll-render` is added in M2a.
