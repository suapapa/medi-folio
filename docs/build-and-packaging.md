# Build, Signing, Packaging & `rust-anything` Verification

## `Makefile` Targets (macOS)

Modeled on `../yap/Makefile` (`APP_NAME=MediFolio`, `BIN_NAME=medi-folio`, `BUNDLE_ID=dev.homin.medi-folio`):

| Target | Action |
| --- | --- |
| `make dev` | Run debug binary (`cargo run -p claim-app`) |
| `make check` | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` |
| `make test` | `cargo test --workspace` |
| `make build` | Release binary (`target/release/medi-folio`, thin LTO, single CGU, stripped) |
| `make icon` | Regenerate `packaging/macos/AppIcon.icns` via `scripts/generate-icon.sh` |
| `make app` | Build release binary, assemble `dist/MediFolio.app`, validate `Info.plist` (`plutil -lint`), codesign & verify |
| `make dmg` / `make zip` | Package signed `dist/MediFolio-<version>-<arch>.dmg` or `.zip` |
| `make notarize` / `make release` | Submit DMG via `xcrun notarytool` (`NOTARY_PROFILE` or `~/Documents/apple-cert/AuthKey_54UQ65N542.p8`) and staple |
| `make install` / `make run` | Install `.app` to `/Applications` via `ditto` / launch `dist/MediFolio.app` |
| `make signing-info` / `make import-cert` | Inspect keychain identities and optionally import `~/Documents/apple-cert/DeveloperID.p12` |

`RESOLVE_SIGN_IDENTITY` checks `SIGN_IDENTITY` override first, then auto-detects `Developer ID Application: ...`, `Apple Development: ...`, or falls back to ad-hoc `-`.

## Packaging & Icon Assets

- `packaging/macos/app-icon.svg`: `1024x1024` fill-only clinical teal squircle + clipboard + cross (embedded at compile time by `ClaimAssets` and rendered to `.icns`).
- `scripts/generate-icon.sh`: Uses `/opt/homebrew/bin/magick` (or `rsvg-convert`) + `/usr/bin/iconutil` to build `packaging/macos/AppIcon.icns`.
- `crates/claim-app/build.rs`: Injects `MEDI_FOLIO_GIT_VERSION` at build time as `v{version}` (exact git tag or `CARGO_PKG_VERSION`); dirty trees append `+dirty{shortSHA}`.

## GitHub Release & Homebrew Tap

Tag push (`v*`) or manual `release` workflow (`.github/workflows/release.yml`):

1. Build, codesign, package, and notarize on `macos-15` (`arm64`) and `macos-15-intel` (`x86_64`) via `make release VERSION="${VERSION}"`
2. Create or update the GitHub Release (`gh release create` / `gh release upload --clobber`) with DMG assets
3. Update [`suapapa/homebrew-tools`](https://github.com/suapapa/homebrew-tools) `Casks/medi-folio.rb` via `scripts/update-homebrew-cask.sh`

Local tap update against a sibling checkout (`../homebrew-tools`):

```sh
LOCAL_TAP_DIR=../homebrew-tools ./scripts/update-homebrew-cask.sh 0.1.0 dist/MediFolio-0.1.0-arm64.dmg [dist/MediFolio-0.1.0-x86_64.dmg]
```

Required GitHub Actions repository secrets on `suapapa/medi-folio`:

- `MACOS_SIGN_P12` (base64-encoded Developer ID `.p12`)
- `MACOS_SIGN_P12_PASSWORD`
- `MACOS_NOTARY_KEY` (App Store Connect `.p8` key)
- `MACOS_NOTARY_KEY_ID`
- `MACOS_NOTARY_ISSUER_ID`
- `HOMEBREW_TAP_GITHUB_TOKEN` (PAT or fine-grained token with **contents: write** on `suapapa/homebrew-tools`)

Install via Homebrew:

```sh
brew install --cask suapapa/tools/medi-folio
# or:
brew tap suapapa/tools
brew trust --cask suapapa/tools/medi-folio
brew install --cask medi-folio
```

## Verification Gates

Run all gates before declaring a change complete:

```sh
cargo fmt --all --check && \
cargo clippy --workspace --all-targets -- -D warnings && \
cargo test --workspace && \
cargo run -p claim-app -- --version && \
cargo run -p claim-app -- --self-test && \
make app
```

## `rust-anything` PyO3 Units (`rust/units/`)

- `rust/units/kcd-rs` verifies `backend/kcd.py` (`resolve_disease_code`, `format_diagnosis`) -> **452/452** cases match, `rust-anything gate` **PASSED**.
- `rust/units/vision-rs` verifies `backend/vision.py::extract_json` -> **59/59** valid JSON cases match (`3/3` unit tests pass); 226 error cases differ only on Python exception class (`JSONDecodeError` vs `ValueError`) because `rust-anything`'s generated `lib.rs` calls 1-arg constructor on 3-arg `json.JSONDecodeError`.
- Always invoke Python-backed `rust-anything` commands with the original repo's Python 3.12 venv to avoid ABI mismatch against system Python 3.14:

```sh
PATH="/Users/suapapa/ws/insurance-claim_web/.venv/bin:$PATH" \
PYO3_PYTHON="/Users/suapapa/ws/insurance-claim_web/.venv/bin/python" \
rust-anything gate rust/units/kcd-rs
```
