# AI Vision Providers (ACP v1 & OpenAI-Compatible HTTP)

`ClaimEngine::ask_vision` dispatches classification and extraction prompts according to `AppConfig::ai_transport` (`AiTransportMode::AcpStdio` default, or `AiTransportMode::OpenAiHttp`).

## 1. ACP v1 Stdio (`crates/claim-core/src/acp_vision.rs`)

- **Protocol Crate**: Uses `agent-client-protocol = "5.6.1"` (`features = ["process", "stdio"]`) modeled on `../novelist-app`. **Never add `agent-client-protocol-tokio`** (version conflict).
- **Presets** (`AcpPreset`):
  - `ClaudeCode`: `npx -y @zed-industries/claude-code-acp@latest`
  - `Codex`: `npx -y @zed-industries/codex-acp@latest`
  - `GeminiCli`: `npx -y -- @google/gemini-cli@latest --experimental-acp`
  - `Custom`: user-specified command, shell-parsed arguments (`shell-words`), and `KEY=VALUE` env map.
- **Command lookup** (`acp_command.rs`): A bare name (`npx`, `claude`) is resolved on `PATH` and spawned by absolute path. `std::process::Command` would otherwise search only the parent process `PATH` and ignore a `PATH` set on the child. When the ACP env map sets `PATH`, that value is the search list (leading `~` is expanded). Otherwise the process `PATH`, macOS `path_helper`, and the login shell `PATH` are merged, so a Dock-launched app can run the same commands as Terminal. Paths that already contain `/` are used as given. The merged list is also passed to the agent as `PATH` when the ACP environment does not set one.
- **Handshake & Model Discovery**:
  - `test_acp_handshake` runs `InitializeRequest::new(ProtocolVersion::V1)` (20s timeout), reads `agent_capabilities.prompt_capabilities.image`, and probes `session/new`.
  - `extract_session_models` supports both ACP v1 `configOptions` (`category == "model"` or `id == "model"`, `Ungrouped` and `Grouped`) and legacy `models: { currentModelId, availableModels }`.
  - `ask_vision_acp` applies `selected_model` via `SetSessionConfigOptionRequest` or legacy `session/set_model`.
- **Multimodal Image Transmission**:
  - Each image is resized once (`VISION_MAX_SIDE = 1568`, JPEG quality `85`).
  - If `prompt_capabilities.image` is `true`, prompts send interleaved `ContentBlock::Text` (`[사진 N]`) and `ContentBlock::Image(ImageContent::new(base64, "image/jpeg"))`.
  - If `prompt_capabilities.image` is `false`, `ask_vision_acp` writes `photo_N.jpg` into a temporary `<job_dir>/.acp_staging_<uuid>/` directory (cleaned via `StagingCleanup` on drop) and appends their read-only paths to the prompt.
- **Read-Only Privacy Sandbox**:
  - Advertises `FileSystemCapabilities::new().read_text_file(true).write_text_file(false)`.
  - `ReadTextFileRequest` validates `fs::canonicalize` paths stay inside `job_dir` (`resolve_inside_job`).
  - `WriteTextFileRequest` is unconditionally rejected.
  - `RequestPermissionRequest` only allows read/view/inspect titles and rejects write/edit/delete/bash/shell/exec requests.

## 2. OpenAI-Compatible Vision HTTP (`crates/claim-core/src/openai_vision.rs`)

- **Defaults & Presets**: `http://127.0.0.1:11434/v1` (`qwen2.5vl`), LM Studio (`:1234`), LiteLLM/vLLM (`:4000`), or any OpenAI-compatible URL.
- **Keyless Localhost**: When `CredentialStore::get_openai_api_key()` is empty/unset, requests omit the `Authorization` header so local Ollama/LM Studio/vLLM servers work without an API key.
- **Payload**: Sends `POST {base_url}/chat/completions` with `temperature: 0`, `max_tokens` (default `16384`), `chat_template_kwargs: { enable_thinking }`, optional `reasoning_effort` (`low`), and `data:image/jpeg;base64,...` image URLs.
- **Connection Test**: `test_openai_connection` probes `GET {base_url}/models` (15s timeout) and lists discovered model IDs.
