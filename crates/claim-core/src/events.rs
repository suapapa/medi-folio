//! Events sent from `ClaimEngine` background workers to the GPUI main thread.

use crate::acp_vision::AcpHandshakeInfo;
use crate::config::AppConfig;
use crate::openai_vision::OpenAiTestInfo;
use crate::storage::VaultStats;
use claim_domain::models::Job;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum CoreEvent {
    JobsUpdated {
        jobs: Vec<Job>,
        stats: VaultStats,
    },
    JobActivityLog {
        job_id: String,
        line: String,
    },
    ConfigUpdated {
        config: AppConfig,
        data_dir: PathBuf,
    },
    AcpTestFinished(Result<AcpHandshakeInfo, String>),
    OpenAiTestFinished(Result<OpenAiTestInfo, String>),
    ExportFinished(Result<PathBuf, String>),
    Toast {
        message: String,
        is_error: bool,
    },
}
