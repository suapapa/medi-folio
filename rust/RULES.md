# Port Rules

1. Never modify files in `../insurance-claim_web`, `../novelist-app`, or `../yap`; treat them strictly as read-only references.
2. Never add a listening HTTP server (`fastapi`, `uvicorn`, `axum` server) or cloud telemetry; all personal/medical data stays strictly local (`0o700` dirs, `0o600` files).
3. Never write API keys to `config.json` or `.env`; store optional OpenAI API keys only in macOS Keychain (`keyring` service `"io.suapapa.insurance-claim"`). Localhost endpoints must work keyless.
4. Never add `agent-client-protocol-tokio` or `gpui` directly; use `agent-client-protocol = "5.6.1"` (`process` + `stdio`) and `gpui-kit = "0.12.0"`.
5. Never call `cx.new(...)` inside GPUI `render()`, and assign unique `.id(...)` to every looped element, `GroupBox`, button, thumbnail, and modal container.
6. Never use `.unwrap()`, `.expect()`, `todo!()`, or `dbg!()` in production code; return typed `Result` errors and use `#[expect(clippy::..., reason = "...")]` if a lint must be suppressed.
7. Handle Korean/Unicode safely via `.chars()`, never arbitrary byte-index slicing.
