//! OpenAI-compatible Vision HTTP client (Ollama, LM Studio, LiteLLM, vLLM, BYOK).

use crate::config::OpenAiVisionSettings;
use crate::error::CoreError;
use crate::imaging::{VISION_MAX_SIDE, VISION_QUALITY, image_to_jpeg_base64};
use claim_domain::json_extract::extract_json;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiTestInfo {
    pub base_url: String,
    pub available_models: Vec<String>,
}

fn normalized_base_url(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(CoreError::OpenAi("OpenAI Base URL이 비어 있습니다.".into()));
    }
    Ok(trimmed.to_string())
}

/// Probe `GET {base_url}/models` to verify connectivity and list available models.
pub async fn test_openai_connection(
    settings: &OpenAiVisionSettings,
    api_key: Option<&str>,
) -> Result<OpenAiTestInfo, CoreError> {
    let base_url = normalized_base_url(&settings.base_url)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| CoreError::OpenAi(format!("HTTP 클라이언트 초기화 실패: {e}")))?;

    let mut req = client.get(format!("{base_url}/models"));
    if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| CoreError::OpenAi(format!("연결 실패: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let preview: String = body.chars().take(200).collect();
        return Err(CoreError::OpenAi(format!("HTTP {status}: {preview}")));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| CoreError::OpenAi(format!("모델 목록 JSON 파싱 실패: {e}")))?;
    let available_models = val
        .get("data")
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        });

    Ok(OpenAiTestInfo {
        base_url,
        available_models,
    })
}

/// Send document images + prompt to `{base_url}/chat/completions` and parse JSON response.
pub async fn ask_vision_openai(
    settings: &OpenAiVisionSettings,
    api_key: Option<&str>,
    prompt: &str,
    image_paths: &[PathBuf],
    start_index: usize,
) -> Result<Value, CoreError> {
    let base_url = normalized_base_url(&settings.base_url)?;
    let model = settings.vision_model.trim();
    if model.is_empty() {
        return Err(CoreError::OpenAi(
            "Vision 모델 이름이 비어 있습니다.".into(),
        ));
    }

    let mut content = Vec::with_capacity(1 + image_paths.len() * 2);
    content.push(json!({ "type": "text", "text": prompt }));
    for (idx, path) in image_paths.iter().enumerate() {
        let photo_no = start_index + idx;
        let b64 = image_to_jpeg_base64(path, VISION_MAX_SIDE, VISION_QUALITY)?;
        content.push(json!({ "type": "text", "text": format!("[사진 {photo_no}]") }));
        content.push(json!({
            "type": "image_url",
            "image_url": { "url": format!("data:image/jpeg;base64,{b64}") }
        }));
    }

    let mut payload = json!({
        "model": model,
        "messages": [{ "role": "user", "content": content }],
        "temperature": 0,
        "max_tokens": settings.max_tokens,
        "chat_template_kwargs": { "enable_thinking": settings.enable_thinking }
    });
    if settings.enable_thinking
        && let Some(obj) = payload.as_object_mut()
    {
        let effort = settings.reasoning_effort.trim();
        obj.insert(
            "reasoning_effort".to_string(),
            Value::String(if effort.is_empty() {
                "low".to_string()
            } else {
                effort.to_string()
            }),
        );
    }

    let timeout_secs = settings.timeout_secs.max(15);
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| CoreError::OpenAi(format!("HTTP 클라이언트 초기화 실패: {e}")))?;

    let mut req = client
        .post(format!("{base_url}/chat/completions"))
        .json(&payload);
    if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| CoreError::OpenAi(format!("API 요청 실패: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let preview: String = body.chars().take(300).collect();
        return Err(CoreError::OpenAi(format!("HTTP {status}: {preview}")));
    }

    let json_resp: Value = resp
        .json()
        .await
        .map_err(|e| CoreError::OpenAi(format!("응답 JSON 파싱 실패: {e}")))?;
    let text = extract_message_text(&json_resp).ok_or_else(|| {
        CoreError::OpenAi("응답에서 choices[0].message.content를 찾을 수 없습니다.".into())
    })?;
    Ok(extract_json(&text)?)
}

fn extract_message_text(resp: &Value) -> Option<String> {
    let content = resp
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?;
    if let Some(s) = content.as_str() {
        return Some(s.to_string());
    }
    if let Some(arr) = content.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    None
}
