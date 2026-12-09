# Insurance Claim Port Map

Goal: Port `../insurance-claim_web` to a pure Rust + GPUI (`gpui-kit 0.12.0`) local-only macOS desktop app at `/Users/suapapa/ws/insurance-claim`, with ACP v1 + OpenAI Vision support, macOS Makefile signing/install, local-only privacy storage, and a custom app icon.

## Waves & Units

| Wave | Unit / Crate | Status | Notes |
| --- | --- | --- | --- |
| Wave 0 | Workspace, ADRs, Research (`heif`, `acp-vision`, `gpui-kit`) | `done` | Root workspace, ADRs, Glossary, Rules, Research |
| Wave 1 | `rust/units/kcd-rs` (`backend/kcd.py`) | `done` | `rust-anything gate` PASSED (`452/452` cases match) |
| Wave 1 | `rust/units/vision-rs` (`backend/vision.py`) | `done` (partial gate) | `59/59` valid JSON cases match & 3/3 unit tests pass; 226 error cases differ on Python `JSONDecodeError` vs `ValueError` because `rust-anything` generated `lib.rs` calls 1-arg constructor on 3-arg `json.JSONDecodeError` |
| Wave 2 | `crates/claim-domain` | `done` | Pure logic: KCD, JSON extract, models, normalization, prompts, `summary.yaml` |
| Wave 3 | `crates/claim-core` | `done` | Local `0o700`/`0o600` vault, `sips`/image pipeline, Keychain, ACP v1, OpenAI Vision, `ClaimEngine` |
| Wave 4 | `packaging/macos/`, `scripts/generate-icon.sh`, `Makefile` | `done` | `app-icon.svg`, `AppIcon.icns`, `Info.plist.in`, `Entitlements.plist`, codesign/DMG/install Makefile |
| Wave 5 | `crates/claim-app` | `done` | GPUI + `gpui-kit 0.12.0` desktop UI (Claims, AI Settings, Vault & Privacy, Lightbox, Editor, `--self-test`) |
| Wave 6 | Final Verification & Handoff | `done` | `rust-anything gate` (`kcd-rs` 452/452), `fmt --check`, `clippy -D warnings`, `test --workspace` (19/19), `--self-test`, `make app` (`Developer ID Application` signed) all Exit 0 |
