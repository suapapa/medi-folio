//! ACP v1 (`agent-client-protocol = "5.6.1"`) stdio vision bridge.
//!
//! Modeled on `../novelist-app/crates/novelist-protocol/src/acp_bridge.rs`,
//! strictly read-only (`write_text_file(false)`) and scoped to the active job folder.

use crate::acp_command::{inherited_path_for_child, resolve_acp_command};
use crate::config::AcpConnectionSettings;
use crate::error::CoreError;
use crate::imaging::{VISION_MAX_SIDE, VISION_QUALITY, image_to_jpeg_bytes};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ClientCapabilities, ContentBlock, FileSystemCapabilities, ImageContent, Implementation,
    InitializeRequest, PermissionOptionKind, PromptRequest, ReadTextFileRequest,
    ReadTextFileResponse, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, SessionConfigKind, SessionConfigOption,
    SessionConfigOptionCategory, SessionConfigSelectOptions, SessionId, SessionNotification,
    SessionUpdate, SetSessionConfigOptionRequest, TextContent, WriteTextFileRequest,
};
use agent_client_protocol::{
    AcpAgent, AcpAgentConfig, Agent, Client, LineDirection, UntypedMessage,
};
use base64::Engine as _;
use claim_domain::json_extract::extract_json;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpModelOption {
    pub model_id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpHandshakeInfo {
    pub protocol_version: String,
    pub agent_name: String,
    pub agent_version: String,
    pub load_session_supported: bool,
    pub supports_image: bool,
    #[serde(default)]
    pub current_model_id: Option<String>,
    #[serde(default)]
    pub available_models: Vec<AcpModelOption>,
    #[serde(default)]
    pub model_config_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelSwitchMechanism {
    #[default]
    Unknown,
    ConfigOption,
    LegacySetModel,
}

#[derive(Debug, Clone, Default)]
pub struct SessionModelDiscovery {
    pub session_id: Option<String>,
    pub mechanism: ModelSwitchMechanism,
    pub current_model_id: Option<String>,
    pub available_models: Vec<AcpModelOption>,
    pub model_config_id: Option<String>,
}

/// Extract model selection metadata from an ACP `session/new` response JSON object.
/// Supports both ACP v1 `configOptions` (category=`"model"` or id=`"model"`) and
/// legacy `models: { currentModelId, availableModels }`.
pub fn extract_session_models(session_result: &Value) -> SessionModelDiscovery {
    let session_id = session_result
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut discovery = SessionModelDiscovery {
        session_id,
        ..Default::default()
    };

    if let Some(cfg_val) = session_result.get("configOptions")
        && let Ok(options) = serde_json::from_value::<Vec<SessionConfigOption>>(cfg_val.clone())
    {
        for opt in options {
            let is_model = matches!(opt.category, Some(SessionConfigOptionCategory::Model))
                || opt.id.0.eq_ignore_ascii_case("model");
            if !is_model {
                continue;
            }
            if let SessionConfigKind::Select(select) = opt.kind {
                discovery.mechanism = ModelSwitchMechanism::ConfigOption;
                discovery.model_config_id = Some(opt.id.0.to_string());
                discovery.current_model_id = Some(select.current_value.0.to_string());
                match select.options {
                    SessionConfigSelectOptions::Ungrouped(items) => {
                        for item in items {
                            discovery.available_models.push(AcpModelOption {
                                model_id: item.value.0.to_string(),
                                name: item.name,
                                description: item.description,
                            });
                        }
                    }
                    SessionConfigSelectOptions::Grouped(groups) => {
                        for group in groups {
                            for item in group.options {
                                let label = if group.name.is_empty() {
                                    item.name
                                } else {
                                    format!("{} · {}", group.name, item.name)
                                };
                                discovery.available_models.push(AcpModelOption {
                                    model_id: item.value.0.to_string(),
                                    name: label,
                                    description: item.description,
                                });
                            }
                        }
                    }
                    _ => {}
                }
                return discovery;
            }
        }
    }

    if let Some(models_obj) = session_result.get("models").and_then(Value::as_object) {
        discovery.mechanism = ModelSwitchMechanism::LegacySetModel;
        discovery.current_model_id = models_obj
            .get("currentModelId")
            .and_then(Value::as_str)
            .map(str::to_string);
        if let Some(arr) = models_obj.get("availableModels").and_then(Value::as_array) {
            for item in arr {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                let Some(model_id) = obj
                    .get("modelId")
                    .or_else(|| obj.get("id"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(model_id)
                    .to_string();
                let description = obj
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                discovery.available_models.push(AcpModelOption {
                    model_id: model_id.to_string(),
                    name,
                    description,
                });
            }
        }
    }

    discovery
}

fn build_acp_agent<F>(
    settings: &AcpConnectionSettings,
    log_cb: Option<F>,
) -> Result<AcpAgent, CoreError>
where
    F: Fn(String) + Send + Sync + 'static,
{
    let cmd = settings.command.trim();
    if cmd.is_empty() {
        return Err(CoreError::Acp(
            "ACP 실행 명령어가 비어 있습니다. AI 설정에서 에이전트 명령어를 지정하세요.".into(),
        ));
    }
    let path_override = settings.env.get("PATH").map(String::as_str);
    let resolved = resolve_acp_command(cmd, path_override)?;
    let mut env_pairs: Vec<(String, String)> = settings
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Some(path) = inherited_path_for_child(path_override) {
        env_pairs.push(("PATH".to_string(), path));
    }
    let mut cfg = AcpAgentConfig::new(resolved).args(settings.args.iter().cloned());
    cfg = cfg.envs(env_pairs);
    let mut agent = AcpAgent::new(cfg);
    if let Some(cb) = log_cb {
        agent = agent.with_debug(move |line, dir| {
            let dir_label = match dir {
                LineDirection::Stdin => "stdin",
                LineDirection::Stdout => "stdout",
                LineDirection::Stderr => "stderr",
            };
            if matches!(dir, LineDirection::Stderr) {
                cb(format!("[acp:{dir_label}] {line}"));
            }
        });
    }
    Ok(agent)
}

/// Test spawning the configured ACP agent, running `initialize`, and probing `session/new` for models.
pub async fn test_acp_handshake(
    settings: &AcpConnectionSettings,
    cwd_hint: Option<&Path>,
) -> Result<AcpHandshakeInfo, CoreError> {
    let agent = build_acp_agent::<fn(String)>(settings, None)?;
    let cwd = cwd_hint.map_or_else(
        || std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        |p| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()),
    );

    let fut =
        Client
            .v1()
            .name("medi-folio")
            .connect_with(agent, async move |cx: ConnectionTo<Agent>| {
                let init_req = InitializeRequest::new(ProtocolVersion::V1)
                    .client_info(Implementation::new("medi-folio", env!("CARGO_PKG_VERSION")));
                let resp = cx.send_request(init_req).block_task().await?;
                let (agent_name, agent_version) = match resp.agent_info {
                    Some(info) => (info.name, info.version),
                    None => ("Unknown ACP Agent".to_string(), "?".to_string()),
                };
                let supports_image = resp.agent_capabilities.prompt_capabilities.image;

                let discovery = if let Ok(sess_req) =
                    UntypedMessage::new("session/new", json!({ "cwd": cwd, "mcpServers": [] }))
                    && let Ok(sess_val) = cx.send_request(sess_req).block_task().await
                {
                    extract_session_models(&sess_val)
                } else {
                    SessionModelDiscovery::default()
                };

                Ok(AcpHandshakeInfo {
                    protocol_version: format!("{:?}", resp.protocol_version),
                    agent_name,
                    agent_version,
                    load_session_supported: resp.agent_capabilities.load_session,
                    supports_image,
                    current_model_id: discovery.current_model_id,
                    available_models: discovery.available_models,
                    model_config_id: discovery.model_config_id,
                })
            });

    match tokio::time::timeout(Duration::from_secs(20), fut).await {
        Ok(Ok(info)) => Ok(info),
        Ok(Err(e)) => Err(CoreError::Acp(format!("ACP 핸드셰이크 실패: {e}"))),
        Err(_) => Err(CoreError::Acp(
            "ACP 핸드셰이크가 20초 내에 응답하지 않았습니다.".into(),
        )),
    }
}

struct StagingCleanup(PathBuf);

impl Drop for StagingCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct AcpPromptJob {
    prompt_text: String,
    image_paths: Vec<PathBuf>,
    start_index: usize,
    reply_tx: tokio::sync::oneshot::Sender<Result<Value, CoreError>>,
}

/// Persistent single-session ACP stdio connection reused across all prompts in one job.
///
/// Dropping this handle closes the request channel and shuts down the agent process.
pub struct AcpVisionSession {
    req_tx: tokio::sync::mpsc::Sender<AcpPromptJob>,
    timeout_secs: u64,
}

impl AcpVisionSession {
    /// Spawn the configured ACP agent, perform `initialize`, `session/new`, and model selection
    /// once, then serve sequential prompts on the same session.
    pub async fn connect(
        settings: &AcpConnectionSettings,
        job_dir: &Path,
        log_cb: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Result<Self, CoreError> {
        let canonical_root = fs::canonicalize(job_dir).unwrap_or_else(|_| job_dir.to_path_buf());
        let cwd = canonical_root.clone();

        let cb_dbg = Arc::clone(&log_cb);
        let agent = build_acp_agent(
            settings,
            Some(move |msg: String| {
                cb_dbg(msg);
            }),
        )?;

        let text_acc = Arc::new(Mutex::new(String::new()));
        let text_acc_notif = Arc::clone(&text_acc);
        let text_acc_loop = Arc::clone(&text_acc);
        let cb_notif = Arc::clone(&log_cb);
        let cb_perm = Arc::clone(&log_cb);
        let cb_read = Arc::clone(&log_cb);
        let cb_write = Arc::clone(&log_cb);
        let cb_model = Arc::clone(&log_cb);

        let root_read = canonical_root.clone();
        let root_stage = canonical_root;
        let selected_model = settings
            .selected_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let timeout_secs = settings.timeout_secs.max(30);

        let (req_tx, mut req_rx) = tokio::sync::mpsc::channel::<AcpPromptJob>(1);
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<Result<(), CoreError>>();

        tokio::spawn(async move {
            let ready_tx = Arc::new(Mutex::new(Some(ready_tx)));
            let ready_tx_inner = Arc::clone(&ready_tx);
            let cb_session = Arc::clone(&cb_model);
            let fut = Client
                .v1()
                .name("medi-folio")
                .on_receive_notification(
                    async move |notif: SessionNotification, _cx| {
                        handle_session_update(notif.update, &text_acc_notif, &cb_notif);
                        Ok(())
                    },
                    agent_client_protocol::on_receive_notification!(),
                )
                .on_receive_request(
                    async move |req: RequestPermissionRequest, responder, _cx| {
                        let title = req.tool_call.fields.title.clone().unwrap_or_default();
                        let is_read_only = is_read_only_permission_title(&title);
                        let preferred: &[PermissionOptionKind] = if is_read_only {
                            &[
                                PermissionOptionKind::AllowOnce,
                                PermissionOptionKind::AllowAlways,
                            ]
                        } else {
                            &[
                                PermissionOptionKind::RejectOnce,
                                PermissionOptionKind::RejectAlways,
                            ]
                        };
                        let chosen = preferred.iter().find_map(|kind| {
                            req.options
                                .iter()
                                .find(|opt| opt.kind == *kind)
                                .map(|opt| opt.option_id.clone())
                        });
                        cb_perm(format!(
                            "ACP 권한 요청: '{}' -> {}",
                            title,
                            if is_read_only {
                                "읽기 허용"
                            } else {
                                "쓰기/실행 거부"
                            }
                        ));
                        if let Some(opt_id) = chosen {
                            responder.respond(RequestPermissionResponse::new(
                                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                                    opt_id,
                                )),
                            ))
                        } else {
                            responder.respond(RequestPermissionResponse::new(
                                RequestPermissionOutcome::Cancelled,
                            ))
                        }
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .on_receive_request(
                    async move |req: ReadTextFileRequest, responder, _cx| {
                        match read_guarded_file(&root_read, &req.path, req.line, req.limit) {
                            Ok(content) => {
                                cb_read(format!("ACP 읽기 허용: {}", req.path.display()));
                                responder.respond(ReadTextFileResponse::new(content))
                            }
                            Err(err) => {
                                cb_read(format!("ACP 읽기 차단: {} ({err})", req.path.display()));
                                responder.respond_with_error(
                                    agent_client_protocol::Error::internal_error().data(err),
                                )
                            }
                        }
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .on_receive_request(
                    async move |req: WriteTextFileRequest, responder, _cx| {
                        let msg = format!(
                            "Write denied: medi-folio runs ACP in read-only privacy mode ({})",
                            req.path.display()
                        );
                        cb_write(msg.clone());
                        responder.respond_with_error(
                            agent_client_protocol::Error::internal_error().data(msg),
                        )
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .connect_with(agent, async move |cx: ConnectionTo<Agent>| {
                    let caps = ClientCapabilities::new().fs(FileSystemCapabilities::new()
                        .read_text_file(true)
                        .write_text_file(false));
                    let init_req = InitializeRequest::new(ProtocolVersion::V1)
                        .client_capabilities(caps)
                        .client_info(Implementation::new(
                            "medi-folio",
                            env!("CARGO_PKG_VERSION"),
                        ));
                    let init_resp = cx.send_request(init_req).block_task().await?;
                    let supports_image = init_resp.agent_capabilities.prompt_capabilities.image;

                    let new_sess_req =
                        UntypedMessage::new("session/new", json!({ "cwd": cwd, "mcpServers": [] }))?;
                    let session_val = cx.send_request(new_sess_req).block_task().await?;
                    let discovery = extract_session_models(&session_val);
                    let raw_session_id = discovery.session_id.clone().ok_or_else(|| {
                        agent_client_protocol::Error::internal_error()
                            .data("ACP session/new response missing sessionId")
                    })?;
                    let session_id = SessionId::new(raw_session_id.clone());

                    if let Some(ref model) = selected_model
                        && discovery.current_model_id.as_deref() != Some(model.as_str())
                    {
                        cb_model(format!("ACP 모델 선택 적용: {model}"));
                        match discovery.mechanism {
                            ModelSwitchMechanism::ConfigOption => {
                                if let Some(cfg_id) = discovery.model_config_id {
                                    let _ = cx
                                        .send_request(SetSessionConfigOptionRequest::new(
                                            session_id.clone(),
                                            cfg_id,
                                            model.as_str(),
                                        ))
                                        .block_task()
                                        .await;
                                }
                            }
                            ModelSwitchMechanism::LegacySetModel => {
                                if let Ok(req) = UntypedMessage::new(
                                    "session/set_model",
                                    json!({ "sessionId": session_id.0.as_ref(), "modelId": model }),
                                ) {
                                    let _ = cx.send_request(req).block_task().await;
                                }
                            }
                            ModelSwitchMechanism::Unknown => {
                                let cfg_ok = cx
                                    .send_request(SetSessionConfigOptionRequest::new(
                                        session_id.clone(),
                                        "model",
                                        model.as_str(),
                                    ))
                                    .block_task()
                                    .await
                                    .is_ok();
                                if !cfg_ok
                                    && let Ok(req) = UntypedMessage::new(
                                        "session/set_model",
                                        json!({ "sessionId": session_id.0.as_ref(), "modelId": model }),
                                    )
                                {
                                    let _ = cx.send_request(req).block_task().await;
                                }
                            }
                        }
                    }

                    cb_session(format!("ACP 세션 시작됨 ({raw_session_id})"));
                    if let Ok(mut guard) = ready_tx_inner.lock()
                        && let Some(tx) = guard.take()
                    {
                        let _ = tx.send(Ok(()));
                    }

                    while let Some(job) = req_rx.recv().await {
                        let staging_dir = root_stage
                            .join(format!(".acp_staging_{}", uuid::Uuid::new_v4().simple()));
                        let _staging_guard = StagingCleanup(staging_dir.clone());

                        let mut prepared_images: Vec<(usize, PathBuf, String, Vec<u8>)> =
                            Vec::with_capacity(job.image_paths.len());
                        let mut prep_err: Option<CoreError> = None;
                        for (idx, path) in job.image_paths.iter().enumerate() {
                            let num = job.start_index + idx;
                            match image_to_jpeg_bytes(path, VISION_MAX_SIDE, VISION_QUALITY) {
                                Ok(jpeg_bytes) => {
                                    let b64 =
                                        base64::engine::general_purpose::STANDARD.encode(&jpeg_bytes);
                                    prepared_images.push((num, path.clone(), b64, jpeg_bytes));
                                }
                                Err(err) => {
                                    prep_err = Some(err);
                                    break;
                                }
                            }
                        }
                        if let Some(err) = prep_err {
                            let _ = job.reply_tx.send(Err(err));
                            continue;
                        }

                        match text_acc_loop.lock() {
                            Ok(mut acc) => acc.clear(),
                            Err(poisoned) => poisoned.into_inner().clear(),
                        }

                        let mut blocks: Vec<ContentBlock> = Vec::new();
                        if supports_image {
                            cb_model(format!(
                                "ACP 이미지 블록 모드로 {}장 전송",
                                prepared_images.len()
                            ));
                            blocks.push(ContentBlock::Text(TextContent::new(job.prompt_text)));
                            for (num, _, b64, _) in &prepared_images {
                                blocks.push(ContentBlock::Text(TextContent::new(format!(
                                    "[사진 {num}]"
                                ))));
                                blocks.push(ContentBlock::Image(ImageContent::new(
                                    b64.clone(),
                                    "image/jpeg",
                                )));
                            }
                        } else {
                            cb_model(format!(
                                "ACP 이미지 블록 미지원 에이전트 -> 읽기 전용 스테이징 경로로 {}장 전달",
                                prepared_images.len()
                            ));
                            if let Err(e) = fs::create_dir_all(&staging_dir) {
                                let _ = job.reply_tx.send(Err(CoreError::Acp(format!(
                                    "staging dir error: {e}"
                                ))));
                                continue;
                            }
                            let mut text = job.prompt_text;
                            text.push_str("\n\n첨부 이미지 파일 (읽기 전용으로 확인하세요):");
                            let mut write_err = None;
                            for (num, orig_path, _, jpeg_bytes) in &prepared_images {
                                let staged = staging_dir.join(format!("photo_{num}.jpg"));
                                if let Err(e) = fs::write(&staged, jpeg_bytes) {
                                    write_err = Some(CoreError::Acp(format!(
                                        "staging write error: {e}"
                                    )));
                                    break;
                                }
                                let orig_name = orig_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("image");
                                text.push_str(&format!(
                                    "\n[사진 {num}] ({orig_name}): {}",
                                    staged.display()
                                ));
                            }
                            if let Some(err) = write_err {
                                let _ = job.reply_tx.send(Err(err));
                                continue;
                            }
                            blocks.push(ContentBlock::Text(TextContent::new(text)));
                        }

                        let prompt_res = tokio::time::timeout(
                            Duration::from_secs(timeout_secs),
                            cx.send_request(PromptRequest::new(session_id.clone(), blocks))
                                .block_task(),
                        )
                        .await;

                        match prompt_res {
                            Ok(Ok(_)) => {
                                let raw_text = match text_acc_loop.lock() {
                                    Ok(guard) => guard.clone(),
                                    Err(poisoned) => poisoned.into_inner().clone(),
                                };
                                let parsed = if raw_text.trim().is_empty() {
                                    Err(CoreError::Acp(
                                        "ACP 에이전트가 비어 있는 응답을 반환했습니다.".into(),
                                    ))
                                } else {
                                    extract_json(&raw_text).map_err(CoreError::from)
                                };
                                let _ = job.reply_tx.send(parsed);
                            }
                            Ok(Err(e)) => {
                                let _ = job
                                    .reply_tx
                                    .send(Err(CoreError::Acp(format!("ACP 프롬프트 실패: {e}"))));
                                return Ok(());
                            }
                            Err(_) => {
                                let _ = job.reply_tx.send(Err(CoreError::Acp(format!(
                                    "ACP 응답 시간이 {timeout_secs}초를 초과했습니다."
                                ))));
                                return Ok(());
                            }
                        }
                    }

                    Ok(())
                });

            if let Err(e) = fut.await
                && let Ok(mut guard) = ready_tx.lock()
                && let Some(tx) = guard.take()
            {
                let _ = tx.send(Err(CoreError::Acp(format!("ACP 연결 실패: {e}"))));
            }
        });

        match tokio::time::timeout(Duration::from_secs(timeout_secs), ready_rx).await {
            Ok(Ok(Ok(()))) => Ok(Self {
                req_tx,
                timeout_secs,
            }),
            Ok(Ok(Err(e))) => Err(e),
            Ok(Err(_)) => Err(CoreError::Acp(
                "ACP 세션 초기화 중 연결이 종료되었습니다.".into(),
            )),
            Err(_) => Err(CoreError::Acp(format!(
                "ACP 세션 초기화가 {timeout_secs}초 내에 완료되지 않았습니다."
            ))),
        }
    }

    /// Send a prompt + images on the already-open ACP session and parse the JSON response.
    pub async fn ask(
        &self,
        prompt_text: &str,
        image_paths: &[PathBuf],
        start_index: usize,
    ) -> Result<Value, CoreError> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.req_tx
            .send(AcpPromptJob {
                prompt_text: prompt_text.to_string(),
                image_paths: image_paths.to_vec(),
                start_index,
                reply_tx,
            })
            .await
            .map_err(|_| CoreError::Acp("ACP 세션이 이미 종료되었습니다.".into()))?;

        match tokio::time::timeout(
            Duration::from_secs(self.timeout_secs.saturating_add(15)),
            reply_rx,
        )
        .await
        {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(CoreError::Acp(
                "ACP 응답을 기다리는 중 세션이 종료되었습니다.".into(),
            )),
            Err(_) => Err(CoreError::Acp(format!(
                "ACP 응답 시간이 {}초를 초과했습니다.",
                self.timeout_secs
            ))),
        }
    }
}

/// Send prompt + document images over ACP v1 stdio and parse the JSON response.
pub async fn ask_vision_acp(
    settings: &AcpConnectionSettings,
    job_dir: &Path,
    prompt_text: &str,
    image_paths: &[PathBuf],
    start_index: usize,
    log_cb: Arc<dyn Fn(String) + Send + Sync>,
) -> Result<Value, CoreError> {
    let session = AcpVisionSession::connect(settings, job_dir, log_cb).await?;
    session.ask(prompt_text, image_paths, start_index).await
}

fn handle_session_update(
    update: SessionUpdate,
    text_acc: &Arc<Mutex<String>>,
    log_cb: &Arc<dyn Fn(String) + Send + Sync>,
) {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                match text_acc.lock() {
                    Ok(mut acc) => acc.push_str(&text.text),
                    Err(poisoned) => poisoned.into_inner().push_str(&text.text),
                }
            }
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content {
                let preview: String = text.text.chars().take(80).collect();
                let trimmed = preview.trim();
                if !trimmed.is_empty() {
                    log_cb(format!("Thinking: {trimmed}"));
                }
            }
        }
        SessionUpdate::ToolCall(tc) => {
            log_cb(format!("Tool: {}", tc.title));
        }
        SessionUpdate::ToolCallUpdate(tcu) => {
            if let Some(status) = tcu.fields.status {
                log_cb(format!("Tool status: {status:?}"));
            }
        }
        _ => {}
    }
}

fn is_read_only_permission_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    (lower.contains("read") || lower.contains("view") || lower.contains("inspect"))
        && !lower.contains("write")
        && !lower.contains("edit")
        && !lower.contains("delete")
        && !lower.contains("bash")
        && !lower.contains("shell")
        && !lower.contains("exec")
}

fn resolve_inside_job(job_root: &Path, requested: &Path) -> Result<PathBuf, String> {
    let candidate = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        job_root.join(requested)
    };
    let canonical_root =
        fs::canonicalize(job_root).map_err(|e| format!("cannot resolve job root: {e}"))?;
    let canonical =
        fs::canonicalize(&candidate).map_err(|e| format!("cannot resolve path: {e}"))?;
    if !canonical.starts_with(&canonical_root) {
        return Err("path escapes job directory".to_string());
    }
    Ok(canonical)
}

fn read_guarded_file(
    job_root: &Path,
    requested: &Path,
    line: Option<u32>,
    limit: Option<u32>,
) -> Result<String, String> {
    let target = resolve_inside_job(job_root, requested)?;
    let raw = fs::read_to_string(&target).map_err(|e| format!("read error: {e}"))?;
    if line.is_none() && limit.is_none() {
        return Ok(raw);
    }
    let start = line.unwrap_or(1).saturating_sub(1) as usize;
    let take = limit.unwrap_or(u32::MAX) as usize;
    Ok(raw
        .lines()
        .skip(start)
        .take(take)
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extract_session_models_supports_v1_config_options_and_legacy() {
        let v1 = json!({
            "sessionId": "sess-1",
            "configOptions": [{
                "id": "model",
                "name": "Model",
                "category": "model",
                "type": "select",
                "currentValue": "claude-sonnet-4",
                "options": [
                    { "value": "claude-sonnet-4", "name": "Claude Sonnet 4" },
                    { "value": "claude-opus-4", "name": "Claude Opus 4" }
                ]
            }]
        });
        let d1 = extract_session_models(&v1);
        assert_eq!(d1.session_id.as_deref(), Some("sess-1"));
        assert_eq!(d1.mechanism, ModelSwitchMechanism::ConfigOption);
        assert_eq!(d1.current_model_id.as_deref(), Some("claude-sonnet-4"));
        assert_eq!(d1.available_models.len(), 2);

        let legacy = json!({
            "sessionId": "sess-2",
            "models": {
                "currentModelId": "gpt-5",
                "availableModels": [{ "modelId": "gpt-5", "name": "GPT-5" }]
            }
        });
        let d2 = extract_session_models(&legacy);
        assert_eq!(d2.mechanism, ModelSwitchMechanism::LegacySetModel);
        assert_eq!(d2.current_model_id.as_deref(), Some("gpt-5"));
        assert_eq!(d2.available_models[0].model_id, "gpt-5");
    }

    #[test]
    fn read_guarded_file_blocks_escape_outside_job_dir() {
        let dir =
            std::env::temp_dir().join(format!("ic_acp_guard_{}", uuid::Uuid::new_v4().simple()));
        let job_dir = dir.join("job1");
        fs::create_dir_all(&job_dir).unwrap();
        let secret = dir.join("outside.txt");
        fs::write(&secret, "secret").unwrap();
        let inside = job_dir.join("inside.txt");
        fs::write(&inside, "ok").unwrap();

        assert_eq!(
            read_guarded_file(&job_dir, Path::new("inside.txt"), None, None).unwrap(),
            "ok"
        );
        assert!(read_guarded_file(&job_dir, &secret, None, None).is_err());
        assert!(read_guarded_file(&job_dir, Path::new("../outside.txt"), None, None).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_acp_agent_resolves_bare_command_from_path() {
        let dir = std::env::temp_dir().join(format!(
            "medi-folio-acp-agent-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("medi-folio-acp-fake");
        fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&bin, perms).unwrap();
        }

        let mut settings = AcpConnectionSettings {
            command: "medi-folio-acp-fake".into(),
            ..Default::default()
        };
        settings.env.insert(
            "PATH".into(),
            dir.to_str().expect("temp dir is utf-8").to_string(),
        );
        let agent = build_acp_agent::<fn(String)>(&settings, None).unwrap();
        assert_eq!(agent.config().command(), bin.as_path());
        let _ = fs::remove_dir_all(&dir);
    }
}
