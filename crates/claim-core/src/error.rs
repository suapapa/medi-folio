use std::sync::{Mutex, MutexGuard};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error(transparent)]
    Domain(#[from] claim_domain::error::DomainError),

    #[error("설정 오류: {0}")]
    Config(String),

    #[error("저장소 오류: {0}")]
    Storage(String),

    #[error("이미지 처리 오류: {0}")]
    Imaging(String),

    #[error("ACP 연결/실행 오류: {0}")]
    Acp(String),

    #[error("OpenAI 비전 API 오류: {0}")]
    OpenAi(String),

    #[error("작업이 삭제되었습니다: {0}")]
    JobDeleted(String),

    #[error("입출력 오류: {0}")]
    Io(#[from] std::io::Error),
}

/// Recover a mutex guard even if a previous holder panicked, logging the condition.
pub fn recover_mutex<'a, T>(mutex: &'a Mutex<T>, label: &str) -> MutexGuard<'a, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            tracing::warn!("recovering poisoned mutex: {label}");
            poisoned.into_inner()
        }
    }
}
