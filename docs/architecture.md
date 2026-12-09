# Architecture, Vault Storage & Security

## Crate Boundaries (`edition = "2024"`)

- **`crates/claim-domain`**: Pure, deterministic domain logic (`kcd`, `json_extract`, `models`, `normalize`, `prompts`, `yaml_summary`). Zero GPUI, zero async runtime, zero network, zero filesystem I/O.
- **`crates/claim-core`**: Depends only on `claim-domain`. Owns `ClaimEngine`, `VaultStorage`, `CredentialStore`, `imaging`, `acp_vision`, and `openai_vision`. Zero GPUI dependencies.
- **`crates/claim-app`**: Binary `medi-folio`. Depends on `claim-domain`, `claim-core`, and `gpui-kit = "0.12.0"` (never `gpui` directly).
- **`rust/units/{kcd-rs,vision-rs}`**: Temporary `rust-anything` PyO3 verification crates, excluded from `[workspace].members` in `Cargo.toml`.

## Threading & Event Flow

1. `ClaimEngine::initialize()` (`crates/claim-core/src/engine.rs`) resolves `AppPaths`, loads `config.json`, ensures private vault directories, and starts a 4-worker `tokio::runtime::Runtime` (`claim-tokio`).
2. Long-running work (`submit_files` pipeline, `delete_job`, `export_claim_zip`, `test_acp_connection`, `test_openai_connection`) runs on `engine.runtime`.
3. `ClaimEngine` emits `CoreEvent` variants (`JobsUpdated`, `JobActivityLog`, `ConfigUpdated`, `AcpTestFinished`, `OpenAiTestFinished`, `ExportFinished`, `Toast`) over `async_channel::unbounded`.
4. The GPUI main thread (`crates/claim-app/src/main.rs`) drains `engine.events_rx` inside `cx.spawn` and updates `Entity<AppState>`, triggering `cx.notify()`.

## Local Vault Layout

Resolved via `directories::ProjectDirs::from("dev", "homin", "medi-folio")` (`AppPaths::resolve()`), with optional user override `AppConfig::data_dir_override`:

```text
~/Library/Application Support/dev.homin.medi-folio/
└── data/                              # Active vault root (0o700)
    ├── uploads/<job_id>/              # 8-hex-char job directory (0o700)
    │   ├── job.json                   # Job state + files + claims summary (0o600, atomic)
    │   ├── .thumbnails/<saved>.jpg    # 320px JPEG thumbnail cache
    │   ├── .previews/<saved>.jpg      # Cached JPEG previews for HEIC/TIFF
    │   └── <HHMMSS>_<idx>_<stem>.<ext>
    └── claims/<YYYY-MM-DD_환자_진단명>/ # Collision suffix `(2)`, `(3)`... (0o700)
        ├── <doc>.<ext>                # Relative symlink -> ../../uploads/<job_id>/<saved>
        └── summary.yaml               # Structured Korean claim summary (0o600, atomic)
```

Config lives at `~/Library/Application Support/dev.homin.medi-folio/config.json` (`0o600`, atomic).

## Privacy, Recovery & Deletion Invariants

- **Permissions & Atomicity**: `ensure_private_dir` sets `0o700` on Unix; `write_atomic_private` writes `.<name>.<uuid>.tmp` at `0o600` then renames.
- **Keychain Secrets**: `CredentialStore` (`crates/claim-core/src/credentials.rs`) stores optional OpenAI API keys in macOS Keychain under service `"dev.homin.medi-folio"` (`account = "openai:api_key"`).
- **Crash Recovery**: `VaultStorage::load_job` marks any `Queued`/`Classifying`/`Extracting` job found on disk at startup as `JobStatus::Failed` with a Korean retry message, and enriches legacy claims missing `treatment_start`/`treatment_end`/`images`/`warnings` from `summary.yaml` and `kcd::format_diagnosis`.
- **Cascade Delete**: `VaultStorage::delete_job` tracks `deleted_jobs` to abort in-flight pipeline steps (`CoreError::JobDeleted`), removes `uploads/<job_id>`, and deletes every `claims/<dir>` matching `known_claims`, `_meta.job_id`, or symlinks pointing into `uploads/<job_id>`.
