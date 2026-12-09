//! Normalization helpers for dates, slugs, filenames, privacy masking, and LLM outputs.

use crate::error::DomainError;
use crate::kcd::format_diagnosis;
use crate::models::{ClassifyGroup, ExtractedClaim};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

static SLUG_INVALID_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"[\\/:*?"<>|\s]+"#).ok());
static SLUG_MULTI_UNDERSCORE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"_{2,}").ok());
static DATE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(\d{4})[-./년\s]+(\d{1,2})[-./월\s]+(\d{1,2})").ok());
static TIME_RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(\d{1,2}):(\d{2})").ok());
static FIRST_INT_RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\d+").ok());
static SAFE_NAME_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[^A-Za-z0-9._-]+").ok());

/// 디렉터리 이름에 안전한 형태로 정리한다 (`pipeline.py::_slug`).
pub fn slug(text: &str, max_len: usize) -> String {
    let initial = if text.trim().is_empty() {
        "알수없음".to_string()
    } else {
        text.trim().to_string()
    };

    let replaced = if let Some(re) = SLUG_INVALID_RE.as_ref() {
        re.replace_all(&initial, "_").into_owned()
    } else {
        initial
    };
    let collapsed = if let Some(re) = SLUG_MULTI_UNDERSCORE_RE.as_ref() {
        re.replace_all(&replaced, "_").into_owned()
    } else {
        replaced
    };
    let trimmed = collapsed.trim_matches('_');
    let base = if trimmed.is_empty() {
        "알수없음"
    } else {
        trimmed
    };

    let truncated: String = base.chars().take(max_len).collect();
    truncated.trim_end_matches(['_', ',', '(', '-']).to_string()
}

/// Upload 파일명 안전 스템 생성 (`main.py::SAFE_NAME`).
pub fn sanitize_filename_stem(stem: &str, max_len: usize) -> String {
    let replaced = if let Some(re) = SAFE_NAME_RE.as_ref() {
        re.replace_all(stem, "_").into_owned()
    } else {
        stem.to_string()
    };
    let truncated: String = replaced.chars().take(max_len).collect();
    if truncated.is_empty() {
        "image".to_string()
    } else {
        truncated
    }
}

/// 다양한 날짜 표기 형식(`YYYY-MM-DD`, `YYYY/M/D`, `YYYY년 M월 D일`)을 `YYYY-MM-DD`로 정규화.
pub fn norm_date(value: Option<&str>, fallback: Option<&str>) -> Option<String> {
    let re = DATE_RE.as_ref()?;
    for candidate in [value, fallback].into_iter().flatten() {
        let s = candidate.trim();
        if s.is_empty() {
            continue;
        }
        if let Some(caps) = re.captures(s)
            && let (Some(y), Some(m), Some(d)) = (caps.get(1), caps.get(2), caps.get(3))
            && let (Ok(yi), Ok(mi), Ok(di)) = (
                y.as_str().parse::<u32>(),
                m.as_str().parse::<u32>(),
                d.as_str().parse::<u32>(),
            )
        {
            return Some(format!("{yi:04}-{mi:02}-{di:02}"));
        }
    }
    None
}

fn value_to_opt_str(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(other) => Some(other.to_string()),
    }
}

/// 1개 분류 청크의 JSON 응답을 정규화하고 오프셋 보정을 적용한다 (`pipeline.py::_classify_chunk`).
pub fn normalize_classify_chunk(
    result: &Value,
    chunk_len: usize,
    offset: usize,
) -> Result<Vec<ClassifyGroup>, DomainError> {
    let groups_val = if let Some(obj) = result.as_object() {
        obj.get("groups").unwrap_or(result)
    } else {
        result
    };
    let Some(groups) = groups_val.as_array() else {
        let preview: String = result.to_string().chars().take(200).collect();
        return Err(DomainError::InvalidClassifyShape(preview));
    };

    let int_re = FIRST_INT_RE.as_ref();
    let mut out = Vec::new();
    for g in groups {
        let mut raw_nos = Vec::new();
        if let Some(arr) = g.get("image_nos").and_then(Value::as_array) {
            for item in arr {
                let s = match item {
                    Value::Number(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if let Some(re) = int_re
                    && let Some(m) = re.find(&s)
                    && let Ok(num) = m.as_str().parse::<usize>()
                {
                    raw_nos.push(num);
                }
            }
        }

        // LLM이 offset을 무시하고 청크 내 상대 번호(1..=chunk_len)로 반환한 경우 보정
        if offset > 0
            && !raw_nos.is_empty()
            && raw_nos.iter().all(|&x| (1..=chunk_len).contains(&x))
        {
            raw_nos = raw_nos.into_iter().map(|x| x + offset).collect();
        }

        let nos: Vec<usize> = raw_nos
            .into_iter()
            .filter(|&x| x > offset && x <= offset + chunk_len)
            .collect();
        if nos.is_empty() {
            continue;
        }

        let patient = value_to_opt_str(g.get("patient")).unwrap_or_else(|| "알수없음".to_string());
        let claim_type =
            if value_to_opt_str(g.get("claim_type")).is_some_and(|s| s.starts_with("상해")) {
                "상해".to_string()
            } else {
                "질병".to_string()
            };
        let date_raw = value_to_opt_str(g.get("date"));
        let date = norm_date(date_raw.as_deref(), None);
        let diag_raw = value_to_opt_str(g.get("diagnosis")).unwrap_or_default();
        let diagnosis = format_diagnosis(Some(diag_raw.as_str())).unwrap_or_default();

        out.push(ClassifyGroup {
            patient,
            claim_type,
            date,
            diagnosis,
            image_nos: nos,
            low_confidence: false,
        });
    }

    Ok(out)
}

/// 여러 청크의 그룹을 합치며 중복 번호를 제거하고 누락된 사진은 저신뢰도 그룹으로 보완한다.
pub fn finalize_classify_groups(
    chunk_groups: Vec<ClassifyGroup>,
    total_images: usize,
) -> Vec<ClassifyGroup> {
    let mut all_groups = Vec::new();
    let mut seen = HashSet::new();

    for mut g in chunk_groups {
        let fresh: Vec<usize> = g
            .image_nos
            .into_iter()
            .filter(|no| seen.insert(*no))
            .collect();
        if fresh.is_empty() {
            continue;
        }
        g.image_nos = fresh;
        all_groups.push(g);
    }

    let missing: Vec<usize> = (1..=total_images).filter(|i| !seen.contains(i)).collect();
    if !missing.is_empty() {
        all_groups.push(ClassifyGroup {
            patient: "알수없음".to_string(),
            claim_type: "질병".to_string(),
            date: None,
            diagnosis: String::new(),
            image_nos: missing,
            low_confidence: true,
        });
    }

    all_groups
}

/// LLM 추출 실패 시 분류 단계 힌트로 폴백 생성 (`pipeline.py::_fallback_extraction`).
pub fn fallback_extraction(hint: &ClassifyGroup) -> ExtractedClaim {
    let d = hint.date.clone();
    let diag = if hint.diagnosis.trim().is_empty() {
        None
    } else {
        Some(hint.diagnosis.clone())
    };
    ExtractedClaim {
        patient: hint.patient.clone(),
        claim_type: hint.claim_type.clone(),
        hospitalization: "통원".to_string(),
        treatment_start: d.clone(),
        treatment_end: d,
        diagnosis: diag,
        incident_desc: None,
        incident_place: None,
        incident_datetime: None,
        warnings: Some(vec![
            "LLM 응답을 읽지 못해 분류 단계 힌트로만 채웠습니다. 수동 확인이 필요합니다."
                .to_string(),
        ]),
    }
}

/// LLM 추출 결과를 스키마에 맞게 정규화 (`pipeline.py::_sanitize`).
pub fn sanitize_extraction(raw: &Value, hint: &ClassifyGroup) -> ExtractedClaim {
    let claim_type =
        if value_to_opt_str(raw.get("claim_type")).is_some_and(|s| s.starts_with("상해")) {
            "상해".to_string()
        } else {
            hint.claim_type.clone()
        };

    let hospitalization =
        if value_to_opt_str(raw.get("hospitalization")).is_some_and(|s| s.starts_with("입원")) {
            "입원".to_string()
        } else {
            "통원".to_string()
        };

    let mut start = norm_date(
        value_to_opt_str(raw.get("treatment_start")).as_deref(),
        hint.date.as_deref(),
    );
    let mut end = norm_date(
        value_to_opt_str(raw.get("treatment_end")).as_deref(),
        start.as_deref(),
    );
    if let (Some(s), Some(e)) = (&start, &end)
        && e < s
    {
        std::mem::swap(&mut start, &mut end);
    }

    let patient = value_to_opt_str(raw.get("patient"))
        .or_else(|| (!hint.patient.trim().is_empty()).then(|| hint.patient.clone()))
        .unwrap_or_else(|| "알수없음".to_string());

    let raw_diag = value_to_opt_str(raw.get("diagnosis"))
        .or_else(|| (!hint.diagnosis.trim().is_empty()).then(|| hint.diagnosis.clone()));
    let diagnosis = format_diagnosis(raw_diag.as_deref());

    let (incident_desc, incident_place, incident_datetime) = if claim_type == "상해" {
        let raw_dt = value_to_opt_str(raw.get("incident_datetime"));
        let dtv = norm_date(raw_dt.as_deref(), None).map(|date_part| {
            if let Some(raw_dt_str) = raw_dt.as_deref()
                && let Some(re) = TIME_RE.as_ref()
                && let Some(caps) = re.captures(raw_dt_str)
                && let (Some(h), Some(m)) = (caps.get(1), caps.get(2))
                && let Ok(hi) = h.as_str().parse::<u32>()
            {
                format!("{date_part} {hi:02}:{}", m.as_str())
            } else {
                date_part
            }
        });
        (
            value_to_opt_str(raw.get("incident_desc")),
            value_to_opt_str(raw.get("incident_place")),
            dtv,
        )
    } else {
        (None, None, None)
    };

    ExtractedClaim {
        patient,
        claim_type,
        hospitalization,
        treatment_start: start,
        treatment_end: end,
        diagnosis,
        incident_desc,
        incident_place,
        incident_datetime,
        warnings: None,
    }
}

/// 청구 디렉터리 기본 이름(`YYYY-MM-DD_환자_진단명`)을 생성한다.
pub fn base_claim_dir_name(group: &ClassifyGroup, today_iso: &str) -> String {
    let date = group.date.as_deref().unwrap_or(today_iso);
    let patient = slug(&group.patient, 60);
    let diag_slug = slug(&group.diagnosis, 40);
    let diag = if diag_slug.is_empty() {
        "미상".to_string()
    } else {
        diag_slug
    };
    format!("{date}_{patient}_{diag}")
}

/// 화면 표시용 환자명 프라이버시 마스킹 (UTF-8 char 안전).
pub fn mask_patient_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "알수없음" {
        return trimmed.to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    match chars.len() {
        0 => String::new(),
        1 => "*".to_string(),
        2 => format!("{}*", chars[0]),
        len => {
            let mut out = String::with_capacity(trimmed.len());
            out.push(chars[0]);
            for _ in 1..(len - 1) {
                out.push('*');
            }
            out.push(chars[len - 1]);
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn norm_date_supports_all_korean_variants() {
        assert_eq!(
            norm_date(Some("2026-08-10"), None).as_deref(),
            Some("2026-08-10")
        );
        assert_eq!(
            norm_date(Some("2026/08/10"), None).as_deref(),
            Some("2026-08-10")
        );
        assert_eq!(
            norm_date(Some("2026.8.5"), None).as_deref(),
            Some("2026-08-05")
        );
        assert_eq!(
            norm_date(Some("2026년 8월 10일"), None).as_deref(),
            Some("2026-08-10")
        );
        assert_eq!(
            norm_date(Some("2026년08월10일"), None).as_deref(),
            Some("2026-08-10")
        );
        assert_eq!(
            norm_date(None, Some("2026-07-01")).as_deref(),
            Some("2026-07-01")
        );
        assert_eq!(norm_date(Some("날짜 없음"), None), None);
    }

    #[test]
    fn classify_chunk_adjusts_relative_offset() {
        let raw = json!({"groups": [{"patient": "이영희", "image_nos": [1, 2]}]});
        let res = normalize_classify_chunk(&raw, 3, 10).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].image_nos, vec![11, 12]);
    }

    #[test]
    fn sanitize_extraction_swaps_reversed_dates_and_clears_disease_incident() {
        let hint = ClassifyGroup {
            patient: "홍길동".into(),
            claim_type: "질병".into(),
            date: Some("2026-05-01".into()),
            diagnosis: "J209".into(),
            image_nos: vec![1],
            low_confidence: false,
        };
        let raw = json!({
            "patient": "홍길동",
            "claim_type": "질병",
            "hospitalization": "통원",
            "treatment_start": "2026-05-10",
            "treatment_end": "2026-05-02",
            "diagnosis": "J209",
            "incident_desc": "ignored",
            "incident_place": "ignored",
            "incident_datetime": "2026-05-01 09:30"
        });
        let ex = sanitize_extraction(&raw, &hint);
        assert_eq!(ex.treatment_start.as_deref(), Some("2026-05-02"));
        assert_eq!(ex.treatment_end.as_deref(), Some("2026-05-10"));
        assert_eq!(ex.diagnosis.as_deref(), Some("J209(급성 기관지염)"));
        assert!(ex.incident_desc.is_none());
        assert!(ex.incident_place.is_none());
        assert!(ex.incident_datetime.is_none());
    }

    #[test]
    fn mask_patient_name_is_utf8_safe() {
        assert_eq!(mask_patient_name("홍길동"), "홍*동");
        assert_eq!(mask_patient_name("이산"), "이*");
        assert_eq!(mask_patient_name("남궁민수"), "남**수");
        assert_eq!(mask_patient_name("알수없음"), "알수없음");
    }
}
