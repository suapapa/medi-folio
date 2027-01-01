//! `ClaimEngine`: owns the 4-thread Tokio runtime, local vault, Keychain credentials,
//! and asynchronous classification + extraction pipeline.

use crate::acp_vision::{AcpVisionSession, test_acp_handshake};
use crate::config::{
    AcpConnectionSettings, AiTransportMode, AppConfig, AppPaths, OpenAiVisionSettings,
    load_config_or_default, save_config,
};
use crate::credentials::CredentialStore;
use crate::error::{CoreError, recover_mutex};
use crate::events::CoreEvent;
use crate::openai_vision::{ask_vision_openai, test_openai_connection};
use crate::storage::{VaultStats, VaultStorage};
use async_channel::{Receiver, Sender};
use claim_domain::models::{ClaimSummaryMeta, ClassifyGroup, Job, JobStatus};
use claim_domain::normalize::{
    fallback_extraction, finalize_classify_groups, normalize_classify_chunk, sanitize_extraction,
};
use claim_domain::prompts::{build_classify_prompt, build_extract_prompt};
use claim_domain::yaml_summary::SummaryYaml;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;

pub struct ClaimEngine {
    runtime: Runtime,
    paths: AppPaths,
    config: Arc<Mutex<AppConfig>>,
    credentials: Arc<CredentialStore>,
    deleted_jobs: Arc<Mutex<HashSet<String>>>,
    taken_names: Arc<Mutex<HashSet<String>>>,
    events_tx: Sender<CoreEvent>,
    pub events_rx: Receiver<CoreEvent>,
}

impl ClaimEngine {
    pub fn initialize() -> Result<Arc<Self>, CoreError> {
        let paths = AppPaths::resolve()?;
        let config = load_config_or_default(&paths.config_file);
        let data_dir = paths.active_data_dir(&config);
        let vault = VaultStorage::new(data_dir);
        vault.ensure_dirs()?;
        let recovered = vault.recover_interrupted_jobs();
        if recovered > 0 {
            tracing::info!("recovered {recovered} interrupted job(s) from previous run");
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("claim-tokio")
            .enable_all()
            .build()
            .map_err(|e| CoreError::Config(format!("Tokio 런타임 초기화 실패: {e}")))?;

        let (events_tx, events_rx) = async_channel::unbounded();

        Ok(Arc::new(Self {
            runtime,
            paths,
            config: Arc::new(Mutex::new(config)),
            credentials: Arc::new(CredentialStore::default()),
            deleted_jobs: Arc::new(Mutex::new(HashSet::new())),
            taken_names: Arc::new(Mutex::new(HashSet::new())),
            events_tx,
            events_rx,
        }))
    }

    pub fn credentials(&self) -> &CredentialStore {
        &self.credentials
    }

    pub fn get_config(&self) -> AppConfig {
        recover_mutex(&self.config, "config").clone()
    }

    pub fn active_data_dir(&self) -> PathBuf {
        let cfg = self.get_config();
        self.paths.active_data_dir(&cfg)
    }

    pub fn default_data_dir(&self) -> &Path {
        &self.paths.default_data_dir
    }

    pub fn vault(&self) -> VaultStorage {
        VaultStorage::new(self.active_data_dir())
    }

    pub fn update_config(&self, next: AppConfig) -> Result<(), CoreError> {
        let data_dir = self.paths.active_data_dir(&next);
        VaultStorage::new(data_dir.clone()).ensure_dirs()?;
        save_config(&self.paths.config_file, &next)?;
        *recover_mutex(&self.config, "config") = next.clone();

        let _ = self.events_tx.send_blocking(CoreEvent::ConfigUpdated {
            config: next,
            data_dir,
        });
        self.emit_jobs_snapshot();
        Ok(())
    }

    pub fn list_jobs(&self) -> Vec<Job> {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        self.vault().list_jobs(&deleted)
    }

    pub fn vault_stats(&self) -> VaultStats {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        self.vault().vault_stats(&deleted)
    }

    pub fn emit_jobs_snapshot(&self) {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        let vault = self.vault();
        let jobs = vault.list_jobs(&deleted);
        let stats = vault.vault_stats(&deleted);
        let _ = self
            .events_tx
            .send_blocking(CoreEvent::JobsUpdated { jobs, stats });
    }

    /// Ingest local image paths, emit updated jobs immediately, and spawn background AI pipeline.
    pub fn submit_files(self: &Arc<Self>, paths: Vec<PathBuf>) -> Result<Job, CoreError> {
        let job = self.vault().ingest_local_files(&paths)?;
        recover_mutex(&self.deleted_jobs, "deleted_jobs").remove(&job.id);
        self.emit_jobs_snapshot();
        self.spawn_job(job.id.clone());
        Ok(job)
    }

    /// Re-run a failed job using its existing local uploaded files.
    pub fn retry_job(self: &Arc<Self>, job_id: String) -> Result<(), CoreError> {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        let vault = self.vault();
        let Some(mut job) = vault.load_job(&job_id, &deleted) else {
            return Err(CoreError::Storage(format!(
                "작업을 찾을 수 없습니다: {job_id}"
            )));
        };
        job.status = JobStatus::Queued;
        job.progress = "재시도 대기중".to_string();
        job.error = None;
        job.claims.clear();
        vault.save_job(&job)?;
        self.emit_jobs_snapshot();
        self.spawn_job(job_id);
        Ok(())
    }

    pub fn delete_job(self: &Arc<Self>, job_id: String) {
        let engine = Arc::clone(self);
        self.runtime.spawn(async move {
            recover_mutex(&engine.deleted_jobs, "deleted_jobs").insert(job_id.clone());
            let res = {
                let mut taken = recover_mutex(&engine.taken_names, "taken_names");
                engine.vault().delete_job(&job_id, &mut taken)
            };
            engine.emit_jobs_snapshot();
            match res {
                Ok(claims) => {
                    let _ = engine
                        .events_tx
                        .send(CoreEvent::Toast {
                            message: format!("작업 #{job_id}와 청구 {claims}건을 삭제했습니다."),
                            is_error: false,
                        })
                        .await;
                }
                Err(err) => {
                    let _ = engine
                        .events_tx
                        .send(CoreEvent::Toast {
                            message: format!("작업 삭제 실패: {err}"),
                            is_error: true,
                        })
                        .await;
                }
            }
        });
    }

    pub fn read_claim_summary(&self, claim_dir_name: &str) -> Result<SummaryYaml, CoreError> {
        self.vault().read_claim_summary(claim_dir_name)
    }

    pub fn update_claim_summary(
        &self,
        job_id: String,
        claim_dir_name: String,
        updated: SummaryYaml,
    ) -> Result<(), CoreError> {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        self.vault()
            .update_claim_summary(&job_id, &claim_dir_name, updated, &deleted)?;
        self.emit_jobs_snapshot();
        Ok(())
    }

    pub fn export_claim_zip(self: &Arc<Self>, claim_dir_name: String, dest_zip: PathBuf) {
        let engine = Arc::clone(self);
        self.runtime.spawn(async move {
            let vault = engine.vault();
            let res = tokio::task::spawn_blocking(move || {
                vault.export_claim_zip(&claim_dir_name, &dest_zip)
            })
            .await
            .map_err(|e| CoreError::Storage(format!("ZIP 작업 실패: {e}")))
            .and_then(|inner| inner);

            match res {
                Ok(path) => {
                    let _ = engine
                        .events_tx
                        .send(CoreEvent::ExportFinished(Ok(path)))
                        .await;
                }
                Err(err) => {
                    let _ = engine
                        .events_tx
                        .send(CoreEvent::ExportFinished(Err(err.to_string())))
                        .await;
                }
            }
        });
    }

    pub fn test_acp_connection(self: &Arc<Self>, settings: AcpConnectionSettings) {
        let engine = Arc::clone(self);
        let cwd_hint = self.active_data_dir();
        self.runtime.spawn(async move {
            let res = test_acp_handshake(&settings, Some(&cwd_hint))
                .await
                .map_err(|e| e.to_string());
            let _ = engine.events_tx.send(CoreEvent::AcpTestFinished(res)).await;
        });
    }

    pub fn test_openai_connection(
        self: &Arc<Self>,
        settings: OpenAiVisionSettings,
        api_key_override: Option<String>,
    ) {
        let engine = Arc::clone(self);
        self.runtime.spawn(async move {
            let stored = engine.credentials.get_openai_api_key();
            let key = api_key_override.or(stored);
            let res = test_openai_connection(&settings, key.as_deref())
                .await
                .map_err(|e| e.to_string());
            let _ = engine
                .events_tx
                .send(CoreEvent::OpenAiTestFinished(res))
                .await;
        });
    }

    fn spawn_job(self: &Arc<Self>, job_id: String) {
        let engine = Arc::clone(self);
        self.runtime.spawn(async move {
            engine.run_job_pipeline(&job_id).await;
        });
    }

    fn is_deleted(&self, job_id: &str) -> bool {
        recover_mutex(&self.deleted_jobs, "deleted_jobs").contains(job_id)
    }

    fn update_job_fields(&self, job_id: &str, f: impl FnOnce(&mut Job)) -> Option<Job> {
        if self.is_deleted(job_id) {
            return None;
        }
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        let vault = self.vault();
        let mut job = vault.load_job(job_id, &deleted)?;
        f(&mut job);
        if vault.save_job(&job).is_err() {
            return None;
        }
        self.emit_jobs_snapshot();
        Some(job)
    }

    fn emit_log(&self, job_id: &str, line: String) {
        let _ = self.events_tx.send_blocking(CoreEvent::JobActivityLog {
            job_id: job_id.to_string(),
            line,
        });
    }

    async fn ask_vision(
        &self,
        job_id: &str,
        job_dir: &Path,
        prompt: &str,
        image_paths: &[PathBuf],
        start_index: usize,
        acp_session: &mut Option<AcpVisionSession>,
    ) -> Result<Value, CoreError> {
        let cfg = self.get_config();
        match cfg.ai_transport {
            AiTransportMode::AcpStdio => {
                if acp_session.is_none() {
                    let tx = self.events_tx.clone();
                    let jid = job_id.to_string();
                    let log_cb = Arc::new(move |line: String| {
                        let _ = tx.send_blocking(CoreEvent::JobActivityLog {
                            job_id: jid.clone(),
                            line,
                        });
                    });
                    let session = AcpVisionSession::connect(&cfg.acp, job_dir, log_cb).await?;
                    *acp_session = Some(session);
                }
                let res = if let Some(session) = acp_session.as_ref() {
                    session.ask(prompt, image_paths, start_index).await
                } else {
                    Err(CoreError::Acp("ACP 세션을 초기화하지 못했습니다.".into()))
                };
                if res.is_err() {
                    // Drop potentially dead/wedged session so a later call can reconnect.
                    *acp_session = None;
                }
                res
            }
            AiTransportMode::OpenAiHttp => {
                let key = self.credentials.get_openai_api_key();
                self.emit_log(
                    job_id,
                    format!(
                        "OpenAI Vision 요청 ({}, {}장)",
                        cfg.openai.vision_model,
                        image_paths.len()
                    ),
                );
                ask_vision_openai(
                    &cfg.openai,
                    key.as_deref(),
                    prompt,
                    image_paths,
                    start_index,
                )
                .await
            }
        }
    }

    async fn run_job_pipeline(&self, job_id: &str) {
        let deleted = recover_mutex(&self.deleted_jobs, "deleted_jobs").clone();
        let vault = self.vault();
        let Some(job) = vault.load_job(job_id, &deleted) else {
            return;
        };
        let job_dir = vault.job_dir(job_id);
        let paths = vault.job_image_paths(&job);
        if paths.is_empty() {
            self.update_job_fields(job_id, |j| {
                j.status = JobStatus::Failed;
                j.error = Some("유효한 이미지 파일이 없습니다.".into());
            });
            return;
        }

        let max_per_call = self.get_config().max_images_per_call.max(1);
        let total = paths.len();
        let mut chunk_groups: Vec<ClassifyGroup> = Vec::new();
        let mut acp_session: Option<AcpVisionSession> = None;

        for (chunk_idx, chunk) in paths.chunks(max_per_call).enumerate() {
            if self.is_deleted(job_id) {
                return;
            }
            let offset = chunk_idx * max_per_call;
            let done_count = (offset + chunk.len()).min(total);
            self.update_job_fields(job_id, |j| {
                j.status = JobStatus::Classifying;
                j.progress = format!("서류 구분중 {done_count}/{total}");
            });

            let filenames: Vec<String> = chunk
                .iter()
                .map(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image")
                        .to_string()
                })
                .collect();
            let prompt = build_classify_prompt(&filenames, offset);
            match self
                .ask_vision(
                    job_id,
                    &job_dir,
                    &prompt,
                    chunk,
                    offset + 1,
                    &mut acp_session,
                )
                .await
            {
                Ok(raw) => match normalize_classify_chunk(&raw, chunk.len(), offset) {
                    Ok(mut parsed) => chunk_groups.append(&mut parsed),
                    Err(err) => {
                        self.update_job_fields(job_id, |j| {
                            j.status = JobStatus::Failed;
                            j.error = Some(err.to_string());
                        });
                        return;
                    }
                },
                Err(err) => {
                    self.update_job_fields(job_id, |j| {
                        j.status = JobStatus::Failed;
                        j.error = Some(err.to_string());
                    });
                    return;
                }
            }
        }

        let groups = finalize_classify_groups(chunk_groups, total);
        let group_total = groups.len();
        self.update_job_fields(job_id, |j| {
            j.status = JobStatus::Extracting;
            j.progress = format!("정보 추출중 0/{group_total}");
        });

        let mut claims_meta: Vec<ClaimSummaryMeta> = Vec::new();
        for (seq_idx, group) in groups.iter().enumerate() {
            if self.is_deleted(job_id) {
                return;
            }
            let seq = seq_idx + 1;
            let mat_res = {
                let mut taken = recover_mutex(&self.taken_names, "taken_names");
                let del = recover_mutex(&self.deleted_jobs, "deleted_jobs");
                vault.materialize_claim(&job, group, &mut taken, &del)
            };
            let (claim_dir, claim_images) = match mat_res {
                Ok(pair) => pair,
                Err(CoreError::JobDeleted(_)) => return,
                Err(err) => {
                    self.update_job_fields(job_id, |j| {
                        j.status = JobStatus::Failed;
                        j.error = Some(err.to_string());
                    });
                    return;
                }
            };

            let dir_name = claim_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("claim")
                .to_string();
            self.update_job_fields(job_id, |j| {
                j.status = JobStatus::Extracting;
                j.progress = format!("정보 추출중 {seq}/{group_total} ({dir_name})");
            });

            let extracted = if claim_images.is_empty() {
                let mut ex = fallback_extraction(group);
                ex.warnings
                    .get_or_insert_with(Vec::new)
                    .push("이미지가 없어 분류 정보만 기록했습니다.".to_string());
                ex
            } else {
                let prompt = build_extract_prompt(group);
                let slice_len = claim_images.len().min(max_per_call);
                match self
                    .ask_vision(
                        job_id,
                        &job_dir,
                        &prompt,
                        &claim_images[..slice_len],
                        1,
                        &mut acp_session,
                    )
                    .await
                {
                    Ok(raw) if raw.is_object() => sanitize_extraction(&raw, group),
                    Ok(_) | Err(_) => fallback_extraction(group),
                }
            };

            if let Err(err) =
                vault.write_claim_summary(&claim_dir, &extracted, &claim_images, job_id)
            {
                self.update_job_fields(job_id, |j| {
                    j.status = JobStatus::Failed;
                    j.error = Some(err.to_string());
                });
                return;
            }

            let image_names: Vec<String> = claim_images
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
                .collect();
            claims_meta.push(ClaimSummaryMeta {
                dir: dir_name,
                patient: extracted.patient,
                claim_type: extracted.claim_type,
                date: extracted
                    .treatment_start
                    .clone()
                    .or_else(|| group.date.clone()),
                treatment_start: extracted.treatment_start,
                treatment_end: extracted.treatment_end,
                diagnosis: extracted.diagnosis,
                hospitalization: extracted.hospitalization,
                images: image_names,
                warnings: extracted.warnings,
            });
        }

        self.update_job_fields(job_id, |j| {
            j.status = JobStatus::Done;
            j.progress = "완료".to_string();
            j.claims = claims_meta;
            j.error = None;
        });
    }
}
