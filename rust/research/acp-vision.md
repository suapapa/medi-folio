# ACP v1 Multimodal Vision Research

- Primary source: `../novelist-app/crates/novelist-protocol/src/acp_bridge.rs` and `agent-client-protocol-schema = "1.22.0"` (`src/v1/content.rs`, `src/v1/agent.rs`).
- Crate: `agent-client-protocol = { version = "5.6.1", features = ["process", "stdio"] }`. Never use `agent-client-protocol-tokio`.
- Handshake & Model Discovery:
  - `InitializeRequest::new(ProtocolVersion::V1)` returns `InitializeResponse` with `agent_info` and `agent_capabilities.prompt_capabilities.image: bool`.
  - `UntypedMessage::new("session/new", json!({ "cwd": cwd, "mcpServers": [] }))` discovers models via either ACP v1 `configOptions` (`category == "model"` or `id == "model"`, `Ungrouped` or `Grouped`) or legacy `models: { currentModelId, availableModels }`.
  - Switch model via `SetSessionConfigOptionRequest` or legacy `session/set_model`.
- Image Transmission:
  - When `agent_capabilities.prompt_capabilities.image` is `true`, send `ContentBlock::Image(ImageContent::new(base64_jpeg, "image/jpeg"))` interleaved with `[사진 N]` `ContentBlock::Text`.
  - When `prompt_capabilities.image` is `false` (some CLI agents don't advertise image capability over prompt blocks even if they can read image files), write resized JPEG copies to a temporary `.acp_staging/` folder inside the job directory and include explicit read-only file paths in the prompt, cleaning up `.acp_staging/` afterward.
- Privacy Sandbox:
  - Advertise `FileSystemCapabilities::new().read_text_file(true).write_text_file(false)`.
  - Restrict `ReadTextFileRequest` strictly to canonical `job_dir`, reject `WriteTextFileRequest`, and cancel/reject non-read permission requests.
