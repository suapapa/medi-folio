//! The Rust port of `backend/vision.py` (`extract_json`).
//!
//! Verified via `rust-anything` against `../insurance-claim_web/backend/vision.py`.

#![forbid(unsafe_code)]

use regex::Regex;
use std::sync::LazyLock;

static THINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<think>.*?</think>").expect("valid regex"));

static JSON_FENCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)```(?:json)?\s*(\{.*\}|\[.*\])\s*```").expect("valid regex"));

/// Port of `extract_json` (`backend/vision.py:35`).
pub fn extract_json(text: String) -> Result<serde_json::Value, String> {
    let without_think = THINK_RE.replace_all(&text, "");
    let mut cleaned = without_think.trim().to_string();

    if let Some(caps) = JSON_FENCE_RE.captures(&cleaned)
        && let Some(inner) = caps.get(1)
    {
        cleaned = inner.as_str().to_string();
    } else {
        let starts: Vec<usize> = [cleaned.find('{'), cleaned.find('[')]
            .into_iter()
            .flatten()
            .collect();
        let ends: Vec<usize> = [cleaned.rfind('}'), cleaned.rfind(']')]
            .into_iter()
            .flatten()
            .collect();
        if let (Some(&start), Some(&end)) = (starts.iter().min(), ends.iter().max())
            && start <= end
        {
            cleaned = cleaned[start..=end].to_string();
        }
    }

    serde_json::from_str::<serde_json::Value>(&cleaned)
        .map_err(|e| format!("ValueError: JSON decode failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_plain_fenced_think_and_chatter() {
        let v1 = extract_json(r#"{"key": "value"}"#.into()).unwrap();
        assert_eq!(v1["key"], "value");

        let v2 =
            extract_json("```json\n{\"groups\": [{\"patient\": \"홍길동\"}]}\n```".into()).unwrap();
        assert_eq!(v2["groups"][0]["patient"], "홍길동");

        let v3 = extract_json(
            "<think>\n예시: {\"fake\": 123}\n</think>\n```json\n{\"patient\": \"김철수\"}\n```"
                .into(),
        )
        .unwrap();
        assert_eq!(v3["patient"], "김철수");

        let v4 = extract_json("결과: {\"result\": \"ok\"} 끝.".into()).unwrap();
        assert_eq!(v4["result"], "ok");

        assert!(extract_json("not json".into()).is_err());
    }
}
