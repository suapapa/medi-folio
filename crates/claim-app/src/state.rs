use crate::themes::apply_app_theme;
use claim_core::acp_vision::AcpHandshakeInfo;
use claim_core::config::{AppConfig, AppTheme, ThemePreference};
use claim_core::engine::ClaimEngine;
use claim_core::openai_vision::OpenAiTestInfo;
use claim_core::storage::VaultStats;
use claim_domain::models::Job;
use claim_domain::yaml_summary::SummaryYaml;
use gpui_kit::{App, Window};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveTab {
    #[default]
    Claims,
    AiSettings,
    VaultSettings,
    Appearance,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JobFilter {
    #[default]
    All,
    Active,
    Done,
    Failed,
}

impl JobFilter {
    pub fn matches(self, job: &Job) -> bool {
        match self {
            Self::All => true,
            Self::Active => job.status.is_active(),
            Self::Done => job.status == claim_domain::models::JobStatus::Done,
            Self::Failed => job.status == claim_domain::models::JobStatus::Failed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LightboxItem {
    pub preview_path: PathBuf,
    pub original_path: PathBuf,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct LightboxState {
    pub items: Vec<LightboxItem>,
    pub index: usize,
}

impl LightboxState {
    pub fn current(&self) -> Option<&LightboxItem> {
        self.items.get(self.index)
    }

    pub fn step(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let len = self.items.len() as isize;
        self.index = ((self.index as isize + delta).rem_euclid(len)) as usize;
    }
}

#[derive(Debug, Clone)]
pub struct ClaimEditorState {
    pub job_id: String,
    pub claim_dir: String,
    pub summary: SummaryYaml,
}

#[derive(Debug, Clone)]
pub struct ConfirmDeleteState {
    pub job_id: String,
    pub file_count: usize,
    pub claim_count: usize,
}

#[derive(Debug, Clone, Default)]
pub enum AcpTestStatus {
    #[default]
    Idle,
    Testing,
    Connected(AcpHandshakeInfo),
    Failed(String),
}

#[derive(Debug, Clone, Default)]
pub enum OpenAiTestStatus {
    #[default]
    Idle,
    Testing,
    Connected(OpenAiTestInfo),
    Failed(String),
}

pub struct AppState {
    pub engine: Arc<ClaimEngine>,
    pub config: AppConfig,
    pub active_data_dir: PathBuf,
    pub jobs: Vec<Job>,
    pub vault_stats: VaultStats,

    pub active_tab: ActiveTab,
    pub job_filter: JobFilter,
    pub search_query: String,
    pub expanded_logs: HashSet<String>,
    pub job_logs: HashMap<String, Vec<String>>,

    pub lightbox: Option<LightboxState>,
    pub claim_editor: Option<ClaimEditorState>,
    pub confirm_delete: Option<ConfirmDeleteState>,

    pub acp_test_status: AcpTestStatus,
    pub openai_test_status: OpenAiTestStatus,
    pub toast: Option<(String, bool)>,
    pub config_sync_gen: u64,
    pub editor_sync_gen: u64,
}

impl AppState {
    pub fn new(engine: Arc<ClaimEngine>) -> Self {
        let config = engine.get_config();
        let active_data_dir = engine.active_data_dir();
        let jobs = engine.list_jobs();
        let vault_stats = engine.vault_stats();
        Self {
            engine,
            config,
            active_data_dir,
            jobs,
            vault_stats,
            active_tab: ActiveTab::Claims,
            job_filter: JobFilter::All,
            search_query: String::new(),
            expanded_logs: HashSet::new(),
            job_logs: HashMap::new(),
            lightbox: None,
            claim_editor: None,
            confirm_delete: None,
            acp_test_status: AcpTestStatus::Idle,
            openai_test_status: OpenAiTestStatus::Idle,
            toast: None,
            config_sync_gen: 0,
            editor_sync_gen: 0,
        }
    }

    pub fn refresh_jobs(&mut self) {
        self.jobs = self.engine.list_jobs();
        self.vault_stats = self.engine.vault_stats();
    }

    pub fn push_job_log(&mut self, job_id: &str, line: String) {
        let entry = self.job_logs.entry(job_id.to_string()).or_default();
        entry.push(line);
        if entry.len() > 80 {
            let excess = entry.len() - 80;
            entry.drain(..excess);
        }
    }

    pub fn show_toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toast = Some((message.into(), is_error));
    }

    pub fn select_theme(&mut self, theme: AppTheme, window: Option<&mut Window>, cx: &mut App) {
        self.config.color_theme = theme;
        self.save_config(cx, window);
    }

    pub fn set_theme_mode(
        &mut self,
        pref: ThemePreference,
        window: Option<&mut Window>,
        cx: &mut App,
    ) {
        self.config.theme = pref;
        self.save_config(cx, window);
    }

    pub fn save_config(&mut self, cx: &mut App, window: Option<&mut Window>) {
        apply_app_theme(&self.config, window, cx);
        match self.engine.update_config(self.config.clone()) {
            Ok(()) => {
                self.active_data_dir = self.engine.active_data_dir();
                self.config_sync_gen = self.config_sync_gen.wrapping_add(1);
            }
            Err(err) => {
                self.show_toast(err.to_string(), true);
            }
        }
    }
}
