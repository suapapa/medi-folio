# AGENTS.md

Guidance for coding agents working in **MediFolio** — a pure Rust (`edition = "2024"`), local-only macOS medical claim organizer desktop app built with GPUI (`gpui-kit = "0.12.0"`), ported from `../insurance-claim_web`.

> Keep this file concise. Detailed subsystem guides live in [`docs/`](docs/). Read only the doc(s) relevant to your task.

## Core Product Invariants

1. **Acyclic Crate DAG**: `claim-domain` <- `claim-core` <- `claim-app`. Never introduce reverse dependencies or GPUI/async/network dependencies into `claim-domain`.
2. **Zero Web Server / Zero Cloud**: Never add a listening HTTP server (`fastapi`, `axum`, `uvicorn`) or cloud telemetry. All processing stays inside the local desktop process.
3. **Local-Only Vault & Keychain Secrets**: Store all patient/claim files under the local vault directory (`0o700` dirs, `0o600` files) using atomic temp-write + rename. Never store API keys in `config.json` or `.env`; store optional OpenAI-compatible API keys only in macOS Keychain (`CredentialStore`, service `"dev.homin.medi-folio"`). Localhost endpoints must work keyless.
4. **Read-Only ACP Sandbox**: ACP (`agent-client-protocol = "5.6.1"`) runs strictly read-only (`write_text_file(false)`), scoped to the active job directory, and rejects write/exec permissions.
5. **Read-Only Sibling References**: Treat `../insurance-claim_web`, `../novelist-app`, and `../yap` as strictly read-only references; never modify them.

## Workspace Layout

```text
medi-folio/
├── .github/workflows/release.yml # Tag `v*` -> signed/notarized DMG release + homebrew-tools cask bump
├── Cargo.toml                   # Workspace root (edition 2024; excludes rust/units/*)
├── Makefile                     # Dev, check, test, macOS .app/.dmg/.zip build, sign & install
├── packaging/macos/             # app-icon.svg, AppIcon.icns, Info.plist.in, Entitlements.plist
├── scripts/
│   ├── generate-icon.sh         # Renders AppIcon.icns from app-icon.svg via magick + iconutil
│   └── update-homebrew-cask.sh  # Updates suapapa/homebrew-tools Casks/medi-folio.rb
├── crates/
│   ├── claim-domain/            # Pure logic: KCD, JSON extract, normalization, prompts, summary.yaml
│   ├── claim-core/              # Engine: Tokio runtime, local vault, imaging/HEIC, Keychain, ACP/OpenAI
│   └── claim-app/               # Binary `medi-folio`: GPUI + gpui-kit 0.12.0 desktop app
├── docs/                        # Subsystem guides for agents & developers (see index below)
└── rust/                        # rust-anything port records (DECISIONS, GLOSSARY, MAP, RULES) & PyO3 units
```

## Common Commands

```sh
make dev            # Run debug app: cargo run -p claim-app
make check          # Format check + clippy (-D warnings)
make test           # Run workspace tests: cargo test --workspace
make build          # Release binary: cargo build --release -p claim-app
make app            # Assemble and codesign dist/MediFolio.app
make package        # Build, sign dist/MediFolio.app, and create .dmg
make install        # Install dist/MediFolio.app to /Applications
cargo run -p claim-app -- --self-test   # Headless end-to-end vault/imaging/ZIP verification
```

Run `make check && make test && cargo run -p claim-app -- --self-test` before finishing any code change.

## Coding Standards & Guardrails

- **Clippy & Formatting**: Keep `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean. Prefer `#[expect(clippy::..., reason = "...")]` over `#[allow(...)]`.
- **Error Handling**: Return `DomainError` / `CoreError` (`thiserror`) or `anyhow::Result` (`claim-app`). Zero `.unwrap()`, `.expect()`, `todo!()`, or `dbg!()` in production paths.
- **Config Compatibility**: Always add `#[serde(default)]` to persisted config structs and fields (`AppConfig`, `ClaimSummaryMeta`, `Job`).
- **Unicode / UTF-8 Safety**: Korean text is first-class. Never slice arbitrary strings by byte index; use `.chars()` for truncation and masking.
- **Executor Boundaries**: `ClaimEngine` owns a 4-worker Tokio runtime and communicates with GPUI via `async_channel::Sender<CoreEvent>` / `Receiver<CoreEvent>`. Never run Tokio on the GPUI main thread or block UI click handlers with sync `rfd::FileDialog`.
- **Version Bump & Tagging**: When asked to bump the version, determine the next version from the latest Git tag (`v*`), update `version` in root `Cargo.toml` (`[workspace.package]`), commit the change, and create a new Git tag (`v<version>`) on that commit.

## Documentation Index (`docs/`)

| Document | Read when working on… |
| --- | --- |
| [`docs/architecture.md`](docs/architecture.md) | Crate boundaries, Tokio/`CoreEvent` flow, local vault layout (`0o700`/`0o600`), Keychain, job lifecycle |
| [`docs/domain-and-pipeline.md`](docs/domain-and-pipeline.md) | KCD lookup/chips, LLM JSON extraction, date/slug normalization, Korean prompts, `summary.yaml`, HEIC/imaging & ZIP export |
| [`docs/ai-providers.md`](docs/ai-providers.md) | `AiTransportMode`, ACP v1 (`5.6.1`) handshake/model discovery/image staging/sandbox, OpenAI-compatible Vision HTTP |
| [`docs/ui-gpui.md`](docs/ui-gpui.md) | `gpui-kit 0.12.0` views, `AppState`, `MainWindowView`, AccessKit `.id(...)` rules, `ExternalPaths` drag-drop, async dialogs |
| [`docs/build-and-packaging.md`](docs/build-and-packaging.md) | `Makefile` targets, codesigning, DMG/ZIP, notarization, icon generation, `rust-anything` PyO3 verification |

Historical port ADRs and domain mappings live under [`rust/`](rust/) ([`DECISIONS.md`](rust/DECISIONS.md), [`GLOSSARY.md`](rust/GLOSSARY.md), [`MAP.md`](rust/MAP.md), [`RULES.md`](rust/RULES.md)).
