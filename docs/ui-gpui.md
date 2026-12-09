# GPUI & `gpui-kit 0.12.0` UI Guide

## Crate & Trait Rules

- `crates/claim-app/Cargo.toml` must depend **only on `gpui-kit = "0.12.0"`** — never add `gpui` directly.
- Import extension traits with `_` aliases where needed: `ActiveTheme as _`, `ButtonVariants as _`, `GroupBoxVariants as _`, `Disableable as _`, `Sizable as _`, `ScrollableElement as _`, `InteractiveElementExt as _`, `FluentBuilder as _`.
- Do not use `gen` as a variable name (`edition = "2024"` reserves `gen`).
- In helper functions returning `impl IntoElement` that borrow `&str`/`&Job` only to clone/format into owned children, add `+ use<>` if Rust 2024 captures the input lifetime.

## App Bootstrap & Window (`crates/claim-app/src/main.rs`)

1. Early-exit `--version` / `-V` and `--self-test` before initializing Tokio or GPUI.
2. Initialize `ClaimEngine::initialize()`, `gpui_kit::application().with_assets(ClaimAssets)` (`images/app-icon.svg`), and register `Application::on_reopen` (`ensure_main_window`).
3. Call `gpui_kit::init(cx)` and `register_claim_themes(cx)` before reading `cx.theme()` or building widgets; apply `apply_app_theme(&cfg, None, cx)` (custom themes from `claim-themes.json` + built-in defaults via `ThemeRegistry`).
4. Bind global actions (`cmd-q` `Quit`, `cmd-o` `AddDocuments`, `cmd-r` `RefreshJobs`, `left` `LightboxPrev`, `right` `LightboxNext`, `escape` `CloseOverlay`).
5. Spawn the `engine.events_rx` consumer task to push `CoreEvent` updates into `Entity<AppState>`.

## Entity Lifecycle & AccessKit Safety

- **No `cx.new(...)` inside `render(...)`**: All persistent `InputState`, `TextareaState`, and `SelectState` entities live on `MainWindowView` (`claims_search`, `AiSettingsInputs`, `ClaimEditorInputs`) and synchronize via `cx.observe_in(&state, window, ...)` using monotonic sync counters (`editor_sync_gen`).
- **Unique `.id(...)` everywhere**: `gpui-component` panics with `Duplicate a11y node id` in debug macOS AccessKit builds if two elements share an ID in one frame. Always pass `eid("prefix", unique_key)` to every `GroupBox`, looped `Button`, thumbnail `div`, KCD chip, and modal container.
- **Non-blocking dialogs**: All file pickers, folder pickers, and ZIP save dialogs use `rfd::AsyncFileDialog` inside `cx.spawn`, running `ClaimEngine` work on `cx.background_executor()` or `engine.runtime`.
- **Drag & Drop**: Root `main-window-root` uses `.drag_over::<ExternalPaths>(...)` for visual highlight and `.on_drop::<ExternalPaths>(...)` to filter supported images and call `engine.submit_files(...)`.

## View Map (`crates/claim-app/src/views/`)

- `main_window.rs`: `Sidebar` (`236px`) + transparent macOS titlebar drag strip (`42px`) + toast banner + scrollable active tab + modal overlay layer.
- `claims.rs`: Filter `TabBar`, search `Input`, dropzone banner/`Empty` state, job cards (`Spinner`, collapsible live AI logs, `Alert::error`, original thumbnail strip), and claim cards (상해/질병 accent, optional patient masking, KCD chips, claim thumbnails, `상세·편집`, `ZIP 내보내기`, Finder open).
- `ai_settings.rs`: `AcpStdio` vs `OpenAiHttp` transport switcher, ACP presets/env/timeout/handshake/model `Select`, OpenAI presets/Keychain `mask_toggle()`/thinking `Switch`/test, `max_images_per_call`.
- `vault_settings.rs`: Privacy summary alert, vault stats cards, Finder open / `pick_folder` vault relocation / reset, patient-masking `Switch`.
- `appearance.rs` & `themes.rs` (`claim-themes.json`): Light/Dark/System brightness switcher, live preview card, and 5 dual-mode (Light/Dark adaptive) miniature window preview themes.
- `about.rs`: App icon/version/license hero, `Kbd` shortcut rows, supported image formats & local security specs.
- `overlays.rs`: Image Lightbox modal (`img(preview_path)` with `ObjectFit::Contain`), Claim Detail & `summary.yaml` Editor modal (with `cx.write_to_clipboard`), and Delete Confirmation modal.
- `ui.rs`: `eid`, `page_header`, `section`, `surface`, `empty_state`, `ChoiceItem`, `status_tag`, `kcd_diagnosis_row`, `format_relative_time`.
