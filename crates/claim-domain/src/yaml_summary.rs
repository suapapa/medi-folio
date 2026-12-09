//! `summary.yaml` 스키마, 직렬화/역직렬화 및 클립보드 텍스트 포매터.

use crate::error::DomainError;
use crate::models::ExtractedClaim;
use crate::normalize::norm_date;
use serde::{Deserialize, Serialize};

/// `_meta` 섹션.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SummaryMeta {
    #[serde(default)]
    pub job_id: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub warnings: Option<Vec<String>>,
}

/// `claims/<dir>/summary.yaml` 최상위 스키마.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SummaryYaml {
    #[serde(rename = "환자", default)]
    pub patient: Option<String>,
    #[serde(rename = "청구사유", default)]
    pub claim_type: Option<String>,
    #[serde(rename = "입원구분", default)]
    pub hospitalization: Option<String>,
    #[serde(rename = "치료기간", default)]
    pub treatment_period: Option<String>,
    #[serde(rename = "진단명(사고 상세내용)", default)]
    pub diagnosis: Option<String>,
    #[serde(rename = "사고경위", default)]
    pub incident_desc: Option<String>,
    #[serde(rename = "사고장소", default)]
    pub incident_place: Option<String>,
    #[serde(rename = "사고일시", default)]
    pub incident_datetime: Option<String>,
    #[serde(rename = "_meta", default)]
    pub meta: SummaryMeta,
}

impl SummaryYaml {
    /// `치료기간` 문자열(`YYYY-MM-DD~YYYY-MM-DD`)에서 `(start, end)`를 분리·정규화한다.
    pub fn treatment_dates(&self) -> (Option<String>, Option<String>) {
        let Some(period) = self.treatment_period.as_deref() else {
            return (None, None);
        };
        if let Some((start_raw, end_raw)) = period.split_once('~') {
            (
                norm_date(Some(start_raw), None),
                norm_date(Some(end_raw), None),
            )
        } else {
            let d = norm_date(Some(period), None);
            (d.clone(), d)
        }
    }
}

/// `ExtractedClaim`으로부터 `SummaryYaml` 구조체를 생성한다.
pub fn build_summary_yaml(
    ex: &ExtractedClaim,
    images: &[String],
    job_id: &str,
    generated_at: &str,
) -> SummaryYaml {
    let treatment_period = match (&ex.treatment_start, &ex.treatment_end) {
        (None, None) => None,
        (s, e) => Some(format!(
            "{}~{}",
            s.as_deref().unwrap_or("None"),
            e.as_deref().unwrap_or("None")
        )),
    };

    SummaryYaml {
        patient: Some(ex.patient.clone()),
        claim_type: Some(ex.claim_type.clone()),
        hospitalization: Some(ex.hospitalization.clone()),
        treatment_period,
        diagnosis: ex.diagnosis.clone(),
        incident_desc: ex.incident_desc.clone(),
        incident_place: ex.incident_place.clone(),
        incident_datetime: ex.incident_datetime.clone(),
        meta: SummaryMeta {
            job_id: job_id.to_string(),
            generated_at: generated_at.to_string(),
            images: images.to_vec(),
            warnings: ex.warnings.clone(),
        },
    }
}

pub fn serialize_summary_yaml(summary: &SummaryYaml) -> Result<String, DomainError> {
    serde_yaml_ng::to_string(summary).map_err(|e| DomainError::Yaml(e.to_string()))
}

pub fn render_summary_yaml(
    ex: &ExtractedClaim,
    images: &[String],
    job_id: &str,
    generated_at: &str,
) -> Result<String, DomainError> {
    let summary = build_summary_yaml(ex, images, job_id, generated_at);
    serialize_summary_yaml(&summary)
}

pub fn parse_summary_yaml(content: &str) -> Result<SummaryYaml, DomainError> {
    serde_yaml_ng::from_str::<SummaryYaml>(content).map_err(|e| DomainError::Yaml(e.to_string()))
}

fn opt_display(opt: &Option<String>) -> &str {
    opt.as_deref().filter(|s| !s.is_empty()).unwrap_or("-")
}

/// 보험사 앱에 바로 붙여넣기 좋은 한국어 요약 텍스트 포맷.
pub fn format_claim_clipboard_text(summary: &SummaryYaml) -> String {
    let mut lines = vec![
        format!("환자: {}", opt_display(&summary.patient)),
        format!("청구사유: {}", opt_display(&summary.claim_type)),
        format!("입원구분: {}", opt_display(&summary.hospitalization)),
        format!("치료기간: {}", opt_display(&summary.treatment_period)),
        format!("진단명: {}", opt_display(&summary.diagnosis)),
    ];
    if summary.claim_type.as_deref() == Some("상해") {
        lines.push(format!("사고경위: {}", opt_display(&summary.incident_desc)));
        lines.push(format!(
            "사고장소: {}",
            opt_display(&summary.incident_place)
        ));
        lines.push(format!(
            "사고일시: {}",
            opt_display(&summary.incident_datetime)
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_yaml_round_trip_places_patient_at_top_level() {
        let ex = ExtractedClaim {
            patient: "이용관".into(),
            claim_type: "질병".into(),
            hospitalization: "통원".into(),
            treatment_start: Some("2025-11-15".into()),
            treatment_end: Some("2026-02-02".into()),
            diagnosis: Some("H368(기타 망막장애), H400(녹내장의증)".into()),
            incident_desc: None,
            incident_place: None,
            incident_datetime: None,
            warnings: None,
        };
        let yaml_text = render_summary_yaml(
            &ex,
            &["IMG_6005.jpg".into()],
            "dd4404da",
            "2026-12-09T11:10:00",
        )
        .unwrap();
        assert!(yaml_text.contains("환자: 이용관"));
        let parsed = parse_summary_yaml(&yaml_text).unwrap();
        assert_eq!(parsed.patient.as_deref(), Some("이용관"));
        assert_eq!(parsed.meta.job_id, "dd4404da");
        assert_eq!(
            parsed.treatment_dates(),
            (Some("2025-11-15".into()), Some("2026-02-02".into()))
        );
    }
}
