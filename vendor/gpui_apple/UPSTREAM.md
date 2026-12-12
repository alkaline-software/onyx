# gpui_apple

gpui's renderer (Metal) and text (CoreText) for a Mac, an iPhone and an iPad, copied from zed's `crates/gpui_apple` at `f8cfc7ed9e57503def9479138894f3139f5400cc`, the revision `Cargo.lock` pins every gpui crate to (https://github.com/zed-industries/zed, Apache-2.0, `LICENSE-APACHE`). The root `Cargo.toml` `[patch]`es the zed source with this copy, so `gpui_macos` and `vendor/gpui_ios` build on it too.

`Cargo.toml` is written for this copy: upstream's takes every dependency from zed's workspace (`workspace = true`); here each is written out as zed's root manifest has it at that revision, less `cbindgen` (below).

## Changes

1. `src/metal_renderer.rs` (`draw_surfaces`, `frame_surfaces_pipeline_state`) and `src/shaders.metal` (`surface_frame_fragment`): `Window::paint_surface` takes a pixel buffer of one plane, blue first (`kCVPixelFormatType_32BGRA`), and draws it as it is. Upstream takes a video frame alone (two planes of YCbCr at half the color's detail) and fails at any other. Emaki's panel is drawn by it: its frames are surfaces of graphics memory another app drew, shown with nothing copied (`docs/emaki.md`). Marked `(Studio addition.)`.
2. `build.rs` and `src/scene.h`: the header of the types the shaders share with gpui is carried as upstream's build writes it, and the shaders are always the ones compiled at launch (`runtime_shaders`). Upstream makes the header at each build with `cbindgen` from gpui's source in the folder beside it, which is not there. Marked `(Studio change.)`.

## Taking a newer one

When gpui's pin moves, copy `crates/gpui_apple/src` of that revision over `src/`, apply the first change again unless upstream has it, and bring `Cargo.toml`'s dependencies in line with zed's root manifest at that revision. `src/scene.h` is made again with upstream's own `build.rs`: build once without this patch and take `target/debug/build/gpui_apple-*/out/scene.h`. A header left behind the types draws garbage, or nothing.
