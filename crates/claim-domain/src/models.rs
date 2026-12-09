//! Core domain models shared across `claim-domain`, `claim-core`, and `claim-app`.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Supported document image file extensions (lowercase, without leading dot).
pub const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "heic", "heif", "bmp", "tif", "tiff",
];

/// Returns `true` if `path` has a supported image extension (case-insensitive).
pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            let lower = ext.to_ascii_lowercase();
            IMAGE_EXTS.contains(&lower.as_str())
        })
}

/// Returns `true` if `path` is HEIC/HEIF.
pub fn is_heic_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "heic" | "heif"))
}

/// Returns `true` if `path` is already JPEG.
pub fn is_jpeg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg"))
}

/// Processing status for a document-ingestion job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    #[default]
    Queued,
    Classifying,
    Extracting,
    Done,
    Failed,
}

impl JobStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Classifying | Self::Extracting)
    }

    pub fn korean_label(self) -> &'static str {
        match self {
            Self::Queued => "접수 대기중",
            Self::Classifying => "비전 AI 서류 구분중",
            Self::Extracting => "청구 항목 추출중",
            Self::Done => "정리 완료",
            Self::Failed => "처리 실패",
        }
    }
}

/// An ingested image file belonging to a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadedFile {
    pub saved: String,
    #[serde(default)]
    pub original: String,
}

/// Claim card summary metadata persisted in `job.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClaimSummaryMeta {
    pub dir: String,
    #[serde(default)]
    pub patient: String,
    #[serde(default)]
    pub claim_type: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub treatment_start: Option<String>,
    #[serde(default)]
    pub treatment_end: Option<String>,
    #[serde(default)]
    pub diagnosis: Option<String>,
    #[serde(default)]
    pub hospitalization: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub warnings: Option<Vec<String>>,
}

impl ClaimSummaryMeta {
    pub fn display_period(&self) -> String {
        let start = self.treatment_start.as_deref().or(self.date.as_deref());
        let end = self.treatment_end.as_deref();
        match (start, end) {
            (Some(s), Some(e)) if !e.is_empty() && e != s => format!("{s}~{e}"),
            (Some(s), _) if !s.is_empty() => s.to_string(),
            _ => "-".to_string(),
        }
    }
}

/// Persisted job record (`uploads/<job_id>/job.json`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    #[serde(default)]
    pub status: JobStatus,
    #[serde(default)]
    pub progress: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub files: Vec<UploadedFile>,
    #[serde(default)]
    pub claims: Vec<ClaimSummaryMeta>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Intermediate group produced by Step 1 (`classify`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifyGroup {
    pub patient: String,
    pub claim_type: String,
    pub date: Option<String>,
    pub diagnosis: String,
    pub image_nos: Vec<usize>,
    #[serde(default)]
    pub low_confidence: bool,
}

/// Normalized claim extraction produced by Step 2 (`extract`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedClaim {
    pub patient: String,
    pub claim_type: String,
    pub hospitalization: String,
    pub treatment_start: Option<String>,
    pub treatment_end: Option<String>,
    pub diagnosis: Option<String>,
    pub incident_desc: Option<String>,
    pub incident_place: Option<String>,
    pub incident_datetime: Option<String>,
    pub warnings: Option<Vec<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_image_extensions_work_case_insensitively() {
        assert!(is_supported_image_path(Path::new("IMG_001.HEIC")));
        assert!(is_supported_image_path(Path::new("scan.jpeg")));
        assert!(is_supported_image_path(Path::new("doc.Png")));
        assert!(!is_supported_image_path(Path::new("notes.txt")));
        assert!(is_heic_path(Path::new("photo.HEIC")));
        assert!(is_jpeg_path(Path::new("photo.JPG")));
    }
}
