# GPUI & `gpui-kit 0.12.0` Research

- Primary source: `../yap/docs/ui-gpui.md`, `../yap/crates/yap-app/src/`, `../novelist-app/prd/ui-and-gpui-pitfalls.md`, and `gpui-kit-0.12.0` crate source.
- Dependency rule: `crates/claim-app/Cargo.toml` depends only on `gpui-kit = "0.12.0"` (never `gpui` directly).
- Drag & Drop: `gpui_kit::ExternalPaths` works with `.drag_over::<ExternalPaths>(...)` and `.on_drop::<ExternalPaths>(...)` on stateful `div().id(...)` containers.
- Local image rendering: `gpui_kit::img(path_buf)` loads local image files (`JPEG`, `PNG`, `WebP`, etc.) asynchronously; `.object_fit(ObjectFit::Contain)` or `ObjectFit::Cover` controls scaling.
- AccessKit safety: Always assign unique `.id(eid("prefix", key))` on `GroupBox`, looped buttons/cards, thumbnails, and modal overlays.
- Non-blocking dialogs: Use `rfd::AsyncFileDialog` inside `cx.spawn` so macOS file/folder pickers never block the GPUI render loop.
