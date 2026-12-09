//! LLM 응답 텍스트에서 첫 번째 JSON 객체/배열을 추출·파싱한다.

use crate::error::DomainError;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

static THINK_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?s)<think>.*?</think>").ok());

static JSON_FENCE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?s)```(?:json)?\s*(\{.*\}|\[.*\])\s*```").ok());

/// DeepSeek/Qwen 등의 `<think>...</think>`, 마크다운 코드펜스, 앞뒤 잡글을 제거하고 JSON 파싱.
pub fn extract_json(text: &str) -> Result<Value, DomainError> {
    let without_think = if let Some(re) = THINK_RE.as_ref() {
        re.replace_all(text, "").into_owned()
    } else {
        text.to_string()
    };
    let mut cleaned = without_think.trim().to_string();

    if let Some(re) = JSON_FENCE_RE.as_ref()
        && let Some(caps) = re.captures(&cleaned)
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

    serde_json::from_str::<Value>(&cleaned).map_err(|e| DomainError::JsonParse(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_handles_all_formats() {
        assert_eq!(extract_json(r#"{"key": "value"}"#).unwrap()["key"], "value");

        let fence = "```json\n{\"groups\": [{\"patient\": \"홍길동\"}]}\n```";
        assert_eq!(
            extract_json(fence).unwrap()["groups"][0]["patient"],
            "홍길동"
        );

        let think = "<think>\n사용자가 JSON을 요청했다.\n예시: {\"fake\": 123}\n</think>\n```json\n{\"patient\": \"김철수\", \"diagnosis\": \"요추 염좌\"}\n```";
        let parsed = extract_json(think).unwrap();
        assert_eq!(parsed["patient"], "김철수");
        assert_eq!(parsed["diagnosis"], "요추 염좌");

        let chatter = "결과는 다음과 같습니다: {\"result\": \"ok\"} 참고하세요.";
        assert_eq!(extract_json(chatter).unwrap()["result"], "ok");

        assert!(extract_json("not json").is_err());
    }
}
