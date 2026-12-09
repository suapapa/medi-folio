# Handoff Notes

## Current State
- Pure Rust + GPUI workspace implemented at `/Users/suapapa/ws/insurance-claim` (`claim-domain`, `claim-core`, `claim-app`).
- Reference repositories (`../insurance-claim_web`, `../novelist-app`, `../yap`) are unmodified.
- `rust-anything` PyO3 verification units live under `rust/units/kcd-rs` and `rust/units/vision-rs` (excluded from `[workspace].members`).

## Key Paths
- [MAP.md](MAP.md) & [DECISIONS.md](DECISIONS.md)
- [Cargo.toml](../Cargo.toml) & [Makefile](../Makefile)
- [packaging/macos/app-icon.svg](../packaging/macos/app-icon.svg) & [packaging/macos/AppIcon.icns](../packaging/macos/AppIcon.icns)
- [crates/claim-domain/src/lib.rs](../crates/claim-domain/src/lib.rs)
- [crates/claim-core/src/engine.rs](../crates/claim-core/src/engine.rs)
- [crates/claim-app/src/main.rs](../crates/claim-app/src/main.rs)
