# Architecture Decision Records

## ADR-001: Workspace & Read-Only Reference Layout
Status: accepted (2026-12-09)
Context: Porting `../insurance-claim_web` (FastAPI + static web UI) to a pure Rust + GPUI native desktop app without modifying the original repository.
Decision: Create a standalone Cargo workspace (`edition = "2024"`) at `/Users/suapapa/ws/insurance-claim` with acyclic members `crates/claim-domain` <- `crates/claim-core` <- `crates/claim-app`. Temporary `rust-anything` PyO3 verification crates live under `rust/units/` excluded from `[workspace].members`.
Consequences: `../insurance-claim_web`, `../novelist-app`, and `../yap` remain strictly read-only references.

## ADR-002: Removal of Web Server for Local-Only Privacy
Status: accepted (2026-12-09)
Context: Uploaded medical documents contain sensitive PII/PHI (patient names, diagnoses, prescriptions, receipts). Running an unauthenticated HTTP server (`0.0.0.0:8321`) risks local network exposure.
Decision: Drop FastAPI, Uvicorn, Nginx, and static HTML/JS/CSS completely. Run all ingestion, classification, extraction, thumbnailing, and ZIP export locally inside the native desktop process with zero listening ports.
Consequences: Zero network exposure for local document files and extracted medical metadata.

## ADR-003: Dual AI Vision Transport (ACP v1 Stdio + OpenAI-Compatible HTTP)
Status: accepted (2026-12-09)
Context: Users want to connect local CLI coding/AI agents via Agent Client Protocol (as in `../novelist-app`) as well as OpenAI-compatible vision endpoints (Ollama, LM Studio, LiteLLM, vLLM, cloud BYOK).
Decision: Support both `AiTransportMode::AcpStdio` (using `agent-client-protocol = "5.6.1"` with `process` + `stdio`, NEVER `agent-client-protocol-tokio`) and `AiTransportMode::OpenAiHttp` (`reqwest = "0.12"`). ACP runs strictly read-only (`write_text_file(false)`) scoped to the active job folder and uses `ContentBlock::Image` when `prompt_capabilities.image` is true or read-only staged JPEG paths otherwise.
Consequences: Flexible AI vision backend with strict file-write isolation on ACP.

## ADR-004: macOS-Native HEIC Decoding + `image` Crate Pipeline
Status: accepted (2026-12-09)
Context: Korean medical claim photos from iPhone are commonly HEIC/HEIF. Pure Rust `image = "0.25"` lacks built-in HEIC decoding without native `libheif` C dependencies.
Decision: Decode `.heic`/`.heif` on macOS via `/usr/bin/sips -s format jpeg` into an automatically cleaned temporary file, then process EXIF orientation, white-background RGBA flattening, 320px thumbnails, 1568px AI input scaling, and JPEG ZIP conversion via `image = "0.25"`.
Consequences: Full HEIC/HEIF compatibility on macOS without `libheif` C build complexity.

## ADR-005: GPUI + `gpui-kit 0.12.0` UI Architecture
Status: accepted (2026-12-09)
Context: Desktop UI must follow GPUI best practices established in `../yap` and `../novelist-app`.
Decision: `crates/claim-app` depends only on `gpui-kit = "0.12.0"` (never `gpui` directly), keeps all `InputState`/`TextareaState`/`SelectState` entities in `MainWindowView`, assigns unique `.id(...)` on all looped elements/`GroupBox`/modals for macOS AccessKit safety, and dispatches async work on `ClaimEngine`'s 4-thread Tokio runtime via `async_channel::Sender<CoreEvent>`.
Consequences: Responsive GPU-accelerated native UI with zero main-thread blocking and zero AccessKit duplicate node ID panics.

## ADR-006: `rust-anything` PyO3 Verification Scope
Status: accepted (2026-12-09)
Context: Pure deterministic domain functions in `../insurance-claim_web/backend/` (`kcd.py`, `vision.py::extract_json`) must preserve exact Python behavior.
Decision: Use `rust-anything` (`bridge` -> `record` -> `diff` -> `gate`) on `rust/units/claim-logic-rs` using `../insurance-claim_web/.venv` Python 3.12 before lifting verified implementations into `crates/claim-domain`.
Consequences: Machine-verified behavioral parity on KCD code resolution, diagnosis formatting, and LLM JSON extraction.

## ADR-007: Local `0o700`/`0o600` Vault & macOS Keychain Secrets
Status: accepted (2026-12-09)
Context: All personal medical data and API credentials must stay strictly local and protected on disk.
Decision: Store `uploads/` and `claims/` under `directories::ProjectDirs::from("io", "suapapa", "insurance-claim")` (or a user-selected local directory) with `0o700` directory permissions and atomic `0o600` writes for `config.json`, `job.json`, and `summary.yaml`. Store optional OpenAI API keys solely in macOS Keychain (`keyring = "4"`, service `"io.suapapa.insurance-claim"`), while localhost endpoints work keyless.
Consequences: Zero secrets in plaintext config files; safe atomic persistence.

## ADR-008: macOS Bundle, Signing, and Installation via `Makefile`
Status: accepted (2026-12-09)
Context: User requested signing and installation workflow matching `../yap/Makefile`, plus a dedicated app icon.
Decision: Provide `packaging/macos/app-icon.svg`, `scripts/generate-icon.sh`, `packaging/macos/AppIcon.icns`, `Info.plist.in`, `Entitlements.plist`, and `Makefile` supporting `dev`, `check`, `test`, `build`, `icon`, `app`, `dmg`, `zip`, `package`, `notarize`, `release`, `import-cert`, `signing-info`, `install`, and `run`.
Consequences: One-command codesigned `.app` bundling and `/Applications/InsuranceClaim.app` installation.
