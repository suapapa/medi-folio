//! Local application configuration, ACP presets, and private directory layout.

use crate::error::CoreError;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// AI vision backend transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiTransportMode {
    #[default]
    AcpStdio,
    OpenAiHttp,
}

impl AiTransportMode {
    pub fn korean_label(self) -> &'static str {
        match self {
            Self::AcpStdio => "ACP (Stdio 로컬 에이전트)",
            Self::OpenAiHttp => "OpenAI 호환 Vision API (HTTP)",
        }
    }
}

/// ACP agent presets (matching `../novelist-app`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpPreset {
    #[default]
    ClaudeCode,
    Codex,
    GeminiCli,
    Custom,
}

impl AcpPreset {
    pub const ALL: [Self; 4] = [Self::ClaudeCode, Self::Codex, Self::GeminiCli, Self::Custom];

    pub fn korean_label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code ACP",
            Self::Codex => "Codex ACP",
            Self::GeminiCli => "Gemini CLI ACP",
            Self::Custom => "사용자 정의(Custom)",
        }
    }

    pub fn default_command_and_args(self) -> (&'static str, Vec<String>) {
        match self {
            Self::ClaudeCode => (
                "npx",
                vec!["-y".into(), "@zed-industries/claude-code-acp@latest".into()],
            ),
            Self::Codex => (
                "npx",
                vec!["-y".into(), "@zed-industries/codex-acp@latest".into()],
            ),
            Self::GeminiCli => (
                "npx",
                vec![
                    "-y".into(),
                    "--".into(),
                    "@google/gemini-cli@latest".into(),
                    "--experimental-acp".into(),
                ],
            ),
            Self::Custom => ("", Vec::new()),
        }
    }
}

/// ACP Stdio connection configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpConnectionSettings {
    #[serde(default)]
    pub preset: AcpPreset,
    #[serde(default = "default_acp_command")]
    pub command: String,
    #[serde(default = "default_acp_args")]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub selected_model: Option<String>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_acp_command() -> String {
    AcpPreset::ClaudeCode
        .default_command_and_args()
        .0
        .to_string()
}

fn default_acp_args() -> Vec<String> {
    AcpPreset::ClaudeCode.default_command_and_args().1
}

fn default_timeout_secs() -> u64 {
    180
}

impl Default for AcpConnectionSettings {
    fn default() -> Self {
        let (cmd, args) = AcpPreset::ClaudeCode.default_command_and_args();
        Self {
            preset: AcpPreset::ClaudeCode,
            command: cmd.to_string(),
            args,
            env: BTreeMap::new(),
            selected_model: None,
            timeout_secs: default_timeout_secs(),
        }
    }
}

impl AcpConnectionSettings {
    pub fn apply_preset(&mut self, preset: AcpPreset) {
        if self.preset != preset {
            self.selected_model = None;
        }
        self.preset = preset;
        if preset != AcpPreset::Custom {
            let (cmd, args) = preset.default_command_and_args();
            self.command = cmd.to_string();
            self.args = args;
        }
    }

    pub fn args_display(&self) -> String {
        shell_words::join(&self.args)
    }

    pub fn set_args_from_line(&mut self, line: &str) -> Result<(), String> {
        let parsed = shell_words::split(line).map_err(|e| e.to_string())?;
        self.args = parsed;
        Ok(())
    }

    pub fn env_display(&self) -> String {
        self.env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn set_env_from_lines(&mut self, text: &str) {
        let mut map = BTreeMap::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                if !key.is_empty() {
                    map.insert(key.to_string(), v.trim().to_string());
                }
            }
        }
        self.env = map;
    }
}

/// OpenAI-compatible Vision API settings (Ollama, LM Studio, LiteLLM, vLLM, BYOK).
/// API keys are stored separately in macOS Keychain, never in `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiVisionSettings {
    #[serde(default = "default_openai_base_url")]
    pub base_url: String,
    #[serde(default = "default_vision_model")]
    pub vision_model: String,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default = "default_true")]
    pub enable_thinking: bool,
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_openai_base_url() -> String {
    "http://127.0.0.1:11434/v1".to_string()
}

fn default_vision_model() -> String {
    "qwen2.5vl".to_string()
}

fn default_max_tokens() -> u32 {
    16384
}

fn default_true() -> bool {
    true
}

fn default_reasoning_effort() -> String {
    "low".to_string()
}

impl Default for OpenAiVisionSettings {
    fn default() -> Self {
        Self {
            base_url: default_openai_base_url(),
            vision_model: default_vision_model(),
            max_tokens: default_max_tokens(),
            enable_thinking: true,
            reasoning_effort: default_reasoning_effort(),
            timeout_secs: default_timeout_secs(),
        }
    }
}

impl OpenAiVisionSettings {
    pub fn is_local_endpoint(&self) -> bool {
        let lower = self.base_url.trim().to_ascii_lowercase();
        lower.starts_with("http://localhost")
            || lower.starts_with("https://localhost")
            || lower.starts_with("http://127.0.0.1")
            || lower.starts_with("https://127.0.0.1")
            || lower.starts_with("http://[::1]")
            || lower.starts_with("https://[::1]")
    }
}

/// UI appearance mode preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub fn korean_label(self) -> &'static str {
        match self {
            Self::System => "시스템 자동",
            Self::Light => "밝은 모드",
            Self::Dark => "어두운 모드",
        }
    }

    pub fn is_dark(self, system_is_dark: bool) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => system_is_dark,
        }
    }
}

/// Curated dual-brightness themes registered in `gpui_kit::component::theme::ThemeRegistry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppTheme {
    #[default]
    #[serde(alias = "clinical_teal_light", alias = "clinical_teal_dark")]
    ClinicalTeal,
    #[serde(alias = "default_light", alias = "default_dark")]
    Monochrome,
    #[serde(alias = "warm_parchment", alias = "espresso_ink")]
    WarmPaper,
    #[serde(alias = "sage_botanical", alias = "forest_nocturne")]
    BotanicalGreen,
    #[serde(alias = "morning_mist", alias = "midnight_library")]
    NordicBlue,
}

impl AppTheme {
    pub const ALL: [Self; 5] = [
        Self::ClinicalTeal,
        Self::Monochrome,
        Self::WarmPaper,
        Self::BotanicalGreen,
        Self::NordicBlue,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::ClinicalTeal => "clinical-teal",
            Self::Monochrome => "monochrome",
            Self::WarmPaper => "warm-paper",
            Self::BotanicalGreen => "botanical-green",
            Self::NordicBlue => "nordic-blue",
        }
    }

    pub fn light_registry_name(self) -> &'static str {
        match self {
            Self::ClinicalTeal => "Clinical Teal Light",
            Self::Monochrome => "Default Light",
            Self::WarmPaper => "Warm Parchment",
            Self::BotanicalGreen => "Sage Botanical",
            Self::NordicBlue => "Morning Mist",
        }
    }

    pub fn dark_registry_name(self) -> &'static str {
        match self {
            Self::ClinicalTeal => "Clinical Teal Dark",
            Self::Monochrome => "Default Dark",
            Self::WarmPaper => "Espresso Ink",
            Self::BotanicalGreen => "Forest Nocturne",
            Self::NordicBlue => "Midnight Library",
        }
    }

    pub fn registry_name(self, is_dark: bool) -> &'static str {
        if is_dark {
            self.dark_registry_name()
        } else {
            self.light_registry_name()
        }
    }

    pub fn korean_label(self) -> &'static str {
        match self {
            Self::ClinicalTeal => "클리니컬 틸",
            Self::Monochrome => "모노크롬",
            Self::WarmPaper => "웜 페이퍼",
            Self::BotanicalGreen => "세이지 포레스트",
            Self::NordicBlue => "노르딕 블루",
        }
    }

    pub fn subtitle(self, is_dark: bool) -> &'static str {
        match (self, is_dark) {
            (Self::ClinicalTeal, false) => "청량한 데이 클리닉 · 틸",
            (Self::ClinicalTeal, true) => "깊은 딥네이비 · 서지컬 틸",
            (Self::Monochrome, false) => "깔끔한 기본 모노크롬 화이트",
            (Self::Monochrome, true) => "선명한 기본 카본 블랙",
            (Self::WarmPaper, false) => "눈이 편안한 크림 · 세피아",
            (Self::WarmPaper, true) => "따뜻한 다크 에스프레소 · 앰버",
            (Self::BotanicalGreen, false) => "차분한 안개빛 세이지 그린",
            (Self::BotanicalGreen, true) => "깊은 파인 · 에메랄드 그린",
            (Self::NordicBlue, false) => "선명한 노르딕 슬레이트 블루",
            (Self::NordicBlue, true) => "차분한 미드나잇 네이비 · 코발트",
        }
    }
}

fn default_max_images_per_call() -> usize {
    10
}

/// Persisted application configuration (`config.json`, `0o600` on Unix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub ai_transport: AiTransportMode,
    #[serde(default)]
    pub acp: AcpConnectionSettings,
    #[serde(default)]
    pub openai: OpenAiVisionSettings,
    #[serde(default = "default_max_images_per_call")]
    pub max_images_per_call: usize,
    #[serde(default)]
    pub data_dir_override: Option<PathBuf>,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub color_theme: AppTheme,
    #[serde(default)]
    pub privacy_mask_patient_names: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ai_transport: AiTransportMode::default(),
            acp: AcpConnectionSettings::default(),
            openai: OpenAiVisionSettings::default(),
            max_images_per_call: default_max_images_per_call(),
            data_dir_override: None,
            theme: ThemePreference::default(),
            color_theme: AppTheme::default(),
            privacy_mask_patient_names: false,
        }
    }
}

impl AppConfig {
    pub fn resolved_is_dark(&self, system_is_dark: bool) -> bool {
        self.theme.is_dark(system_is_dark)
    }

    pub fn resolved_registry_name(&self, system_is_dark: bool) -> &'static str {
        self.color_theme
            .registry_name(self.resolved_is_dark(system_is_dark))
    }
}

/// Resolved local filesystem paths for config and vault data.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub default_data_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self, CoreError> {
        let proj = ProjectDirs::from("dev", "homin", "medi-folio")
            .ok_or_else(|| CoreError::Config("사용자 앱 데이터 경로를 찾을 수 없습니다.".into()))?;
        let config_dir = proj.config_dir().to_path_buf();
        let config_file = config_dir.join("config.json");
        let default_data_dir = proj.data_local_dir().join("data");
        Ok(Self {
            config_dir,
            config_file,
            default_data_dir,
        })
    }

    pub fn active_data_dir(&self, config: &AppConfig) -> PathBuf {
        config
            .data_dir_override
            .as_ref()
            .filter(|p| !p.as_os_str().is_empty())
            .cloned()
            .unwrap_or_else(|| self.default_data_dir.clone())
    }
}

/// Set directory permissions to `0o700` on Unix.
pub fn ensure_private_dir(path: &Path) -> Result<(), CoreError> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Write `bytes` atomically in the target directory with `0o600` permissions on Unix.
pub fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp_path = path.with_file_name(format!(
        ".{file_name}.{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));
    fs::write(&tmp_path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

pub fn load_config_or_default(path: &Path) -> AppConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    serde_json::from_str::<AppConfig>(&raw).unwrap_or_default()
}

pub fn save_config(path: &Path, config: &AppConfig) -> Result<(), CoreError> {
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| CoreError::Config(format!("설정 직렬화 실패: {e}")))?;
    write_atomic_private(path, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_backward_compat_defaults_missing_fields() {
        let cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.ai_transport, AiTransportMode::AcpStdio);
        assert_eq!(cfg.max_images_per_call, 10);
        assert_eq!(cfg.openai.max_tokens, 16384);
        assert!(cfg.openai.is_local_endpoint());
        assert_eq!(cfg.theme, ThemePreference::System);
        assert_eq!(cfg.color_theme, AppTheme::ClinicalTeal);
        assert_eq!(cfg.resolved_registry_name(false), "Clinical Teal Light");
        assert_eq!(cfg.resolved_registry_name(true), "Clinical Teal Dark");
    }

    #[test]
    fn config_deserializes_legacy_light_dark_theme_fields() {
        let legacy_json = r#"{
            "theme": "dark",
            "light_theme": "warm_parchment",
            "dark_theme": "espresso_ink",
            "privacy_mask_patient_names": true
        }"#;
        let cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(cfg.theme, ThemePreference::Dark);
        assert_eq!(cfg.color_theme, AppTheme::ClinicalTeal);
        assert!(cfg.privacy_mask_patient_names);
        assert_eq!(cfg.resolved_registry_name(false), "Clinical Teal Dark");

        let warm: AppTheme = serde_json::from_str("\"warm_parchment\"").unwrap();
        let espresso: AppTheme = serde_json::from_str("\"espresso_ink\"").unwrap();
        assert_eq!(warm, AppTheme::WarmPaper);
        assert_eq!(espresso, AppTheme::WarmPaper);
    }

    #[test]
    fn config_round_trip_with_private_permissions() {
        let dir =
            std::env::temp_dir().join(format!("ic_cfg_test_{}", uuid::Uuid::new_v4().simple()));
        let cfg_path = dir.join("config.json");
        let cfg = AppConfig {
            privacy_mask_patient_names: true,
            ..Default::default()
        };
        save_config(&cfg_path, &cfg).unwrap();
        let loaded = load_config_or_default(&cfg_path);
        assert_eq!(loaded, cfg);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&cfg_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
