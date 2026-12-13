# gpui_ce_apple 0.3.0, vendored for macOS

The macOS renderer of GPUI CE. `hydralauncher/gpui-ce` (the git dependency the
workspace patches the other GPUI crates from) has no apple crate at the pinned
rev, so the crates.io release is the only one available. It is vendored here
because it was published before Hydra's shader patches reached
`gpui_ce_render`, and it builds the shader uniforms by hand:

- `SceneUniforms::new` fills `GlobalUniforms`, which gained `pass_clip`
  (Hydra's dirty-rectangle culling, used by the DirectX renderer). Metal draws
  whole frames, so it passes the all-zero "no clip" rectangle, as the wgpu
  renderer does.
- `draw_surfaces` fills `SurfaceUniforms`, which lost `padding2`…`padding5` and
  gained `corner_radii`, and which the release hardcoded to `opacity: 1.0`.
  It now passes `surface.opacity` and `surface.corner_radii`, as the wgpu
  renderer does.

Everything else is the crates.io tarball, unmodified (its `Cargo.lock` is not
needed). Re-vendor from a newer `gpui_ce_apple` release when one exists, then
re-check whether these fields still differ.
