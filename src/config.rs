use crate::models::{CaptureSourceMode, CapAction, ChunkMode, CostPreset, LlmKind, SttKind, TranslateKind};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // Audio capture
    pub capture_mode: CaptureSourceMode,
    pub mic_device: String,
    pub monitor_device: String,
    pub source_lang: String,
    pub chunk_mode: ChunkMode,
    pub vad_threshold: f32,

    // STT
    pub stt_provider: SttKind,
    pub stt_model: String,
    pub stt_custom_url: String,

    // Translation
    pub translate_provider: TranslateKind,
    pub target_langs: Vec<String>,
    pub translate_context_line: bool,

    // LLM (Summary + optional LLM translation)
    pub llm_provider: LlmKind,
    pub llm_model: String,
    pub llm_custom_base_url: String,
    pub auto_summarize_on_stop: bool,

    // API Keys & Regions (env var fallback if empty)
    pub groq_api_key: String,
    pub openai_api_key: String,
    pub gemini_api_key: String,
    pub anthropic_api_key: String,
    pub deepgram_api_key: String,
    pub azure_speech_key: String,
    pub azure_speech_region: String,
    pub azure_translator_key: String,
    pub azure_translator_region: String,
    pub custom_api_key: String,

    // Budget & Free-Tier Limits
    pub session_max_tokens: u64,
    pub monthly_max_tokens: u64,
    pub monthly_max_cost_usd: f64,
    pub summary_max_input_tokens: usize,
    pub azure_free_tier_guard: bool,
    pub auto_fallback_on_free_limit: bool,
    pub cap_action: CapAction,

    // Storage & Google Drive (rclone)
    pub local_save_dir: String,
    pub save_audio_wav: bool,
    pub gdrive_auto_sync: bool,
    pub rclone_remote: String,
    pub rclone_dir: String,
    pub upload_audio_to_drive: bool,

    // UI
    pub subtitle_font_scale: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let default_save = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("echo-penguin");

        Self {
            capture_mode: CaptureSourceMode::MicAndSystem,
            mic_device: "@DEFAULT_SOURCE@".into(),
            monitor_device: "@DEFAULT_MONITOR@".into(),
            source_lang: "ja".into(),
            chunk_mode: ChunkMode::GroqEconomical,
            vad_threshold: 0.012,

            stt_provider: SttKind::GroqWhisper,
            stt_model: SttKind::GroqWhisper.default_model().into(),
            stt_custom_url: "http://127.0.0.1:8080/v1/audio/transcriptions".into(),

            translate_provider: TranslateKind::AzureTranslator,
            target_langs: vec!["en".into()],
            translate_context_line: true,

            llm_provider: LlmKind::Gemini,
            llm_model: LlmKind::Gemini.default_model().into(),
            llm_custom_base_url: "http://127.0.0.1:11434/v1".into(),
            auto_summarize_on_stop: false,

            groq_api_key: String::new(),
            openai_api_key: String::new(),
            gemini_api_key: String::new(),
            anthropic_api_key: String::new(),
            deepgram_api_key: String::new(),
            azure_speech_key: String::new(),
            azure_speech_region: "japaneast".into(),
            azure_translator_key: String::new(),
            azure_translator_region: "japaneast".into(),
            custom_api_key: String::new(),

            session_max_tokens: 100_000,
            monthly_max_tokens: 4_000_000,
            monthly_max_cost_usd: 6.0,
            summary_max_input_tokens: 12_000,
            azure_free_tier_guard: true,
            auto_fallback_on_free_limit: true,
            cap_action: CapAction::StopLlmOnly,

            local_save_dir: default_save.to_string_lossy().into_owned(),
            save_audio_wav: false,
            gdrive_auto_sync: false,
            rclone_remote: "gdrive".into(),
            rclone_dir: "echo-penguin".into(),
            upload_audio_to_drive: false,

            subtitle_font_scale: "large".into(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("echo-penguin")
            .join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(content) => toml::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("設定ディレクトリを作成できません: {}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self).context("設定のシリアライズに失敗しました")?;
        std::fs::write(&path, body)
            .with_context(|| format!("設定ファイルに書き込めません: {}", path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o600);
            let _ = std::fs::set_permissions(&path, perms);
        }
        Ok(())
    }

    pub fn apply_preset(&mut self, preset: CostPreset) {
        match preset {
            CostPreset::HundredHoursMonthly => {
                self.stt_provider = SttKind::GroqWhisper;
                self.stt_model = "whisper-large-v3-turbo".into();
                self.chunk_mode = ChunkMode::GroqEconomical;
                self.translate_provider = TranslateKind::AzureTranslator;
                self.llm_provider = LlmKind::Gemini;
                self.llm_model = "gemini-2.5-flash-lite".into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
                self.session_max_tokens = 100_000;
                self.monthly_max_tokens = 4_000_000;
                self.monthly_max_cost_usd = 6.0;
            }
            CostPreset::FreeTierFirst => {
                self.stt_provider = SttKind::AzureSpeech;
                self.stt_model = SttKind::AzureSpeech.default_model().into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::AzureTranslator;
                self.llm_provider = LlmKind::Gemini;
                self.llm_model = "gemini-2.5-flash-lite".into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
            }
            CostPreset::CheapestPractical => {
                self.stt_provider = SttKind::GroqWhisper;
                self.stt_model = "whisper-large-v3-turbo".into();
                self.chunk_mode = ChunkMode::GroqEconomical;
                self.translate_provider = TranslateKind::AzureTranslator;
                self.llm_provider = LlmKind::Gemini;
                self.llm_model = "gemini-2.5-flash-lite".into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
            }
            CostPreset::OpenAiUnified => {
                self.stt_provider = SttKind::OpenAiTranscribe;
                self.stt_model = "gpt-4o-mini-transcribe".into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::LlmBatch;
                self.llm_provider = LlmKind::OpenAi;
                self.llm_model = "gpt-4.1-nano".into();
            }
            CostPreset::LocalZeroCost => {
                self.stt_provider = SttKind::WhisperCppLocal;
                self.stt_model = "whisper-1".into();
                self.stt_custom_url = "http://127.0.0.1:8080/v1/audio/transcriptions".into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::LlmBatch;
                self.llm_provider = LlmKind::OpenAiCompatible;
                self.llm_model = "llama3.2".into();
                self.llm_custom_base_url = "http://127.0.0.1:11434/v1".into();
            }
        }
    }

    /// Chooses the cheapest configured fallback STT when Azure Speech F0 free quota is exhausted.
    pub fn fallback_stt_provider(&self) -> Option<(SttKind, String)> {
        if !self.auto_fallback_on_free_limit || self.stt_provider != SttKind::AzureSpeech {
            return None;
        }
        if !self.effective_groq_key().is_empty() {
            return Some((SttKind::GroqWhisper, "whisper-large-v3-turbo".into()));
        }
        if !self.effective_gemini_key().is_empty() {
            return Some((SttKind::GeminiAudio, "gemini-2.5-flash-lite".into()));
        }
        if !self.effective_openai_key().is_empty() {
            return Some((SttKind::OpenAiTranscribe, "gpt-4o-mini-transcribe".into()));
        }
        None
    }

    /// Checks whether LLM batch translation can take over when Azure Translator F0 hits its guard.
    pub fn can_fallback_to_llm_translation(&self) -> bool {
        if !self.auto_fallback_on_free_limit {
            return false;
        }
        match self.llm_provider {
            LlmKind::Gemini => !self.effective_gemini_key().is_empty(),
            LlmKind::OpenAi => !self.effective_openai_key().is_empty(),
            LlmKind::Anthropic => !self.effective_anthropic_key().is_empty(),
            LlmKind::Groq => !self.effective_groq_key().is_empty(),
            LlmKind::OpenAiCompatible => !self.llm_custom_base_url.trim().is_empty(),
        }
    }

    fn key_or_env(stored: &str, env_name: &str) -> String {
        if !stored.trim().is_empty() {
            stored.trim().to_string()
        } else {
            std::env::var(env_name).unwrap_or_default().trim().to_string()
        }
    }

    pub fn effective_groq_key(&self) -> String {
        Self::key_or_env(&self.groq_api_key, "GROQ_API_KEY")
    }

    pub fn effective_openai_key(&self) -> String {
        Self::key_or_env(&self.openai_api_key, "OPENAI_API_KEY")
    }

    pub fn effective_gemini_key(&self) -> String {
        Self::key_or_env(&self.gemini_api_key, "GEMINI_API_KEY")
    }

    pub fn effective_anthropic_key(&self) -> String {
        Self::key_or_env(&self.anthropic_api_key, "ANTHROPIC_API_KEY")
    }

    pub fn effective_deepgram_key(&self) -> String {
        Self::key_or_env(&self.deepgram_api_key, "DEEPGRAM_API_KEY")
    }

    pub fn effective_azure_speech_key(&self) -> String {
        Self::key_or_env(&self.azure_speech_key, "AZURE_SPEECH_KEY")
    }

    pub fn effective_azure_speech_region(&self) -> String {
        let r = Self::key_or_env(&self.azure_speech_region, "AZURE_SPEECH_REGION");
        if r.is_empty() {
            "japaneast".into()
        } else {
            r
        }
    }

    pub fn effective_azure_translator_key(&self) -> String {
        Self::key_or_env(&self.azure_translator_key, "AZURE_TRANSLATOR_KEY")
    }

    pub fn effective_azure_translator_region(&self) -> String {
        Self::key_or_env(&self.azure_translator_region, "AZURE_TRANSLATOR_REGION")
    }

    pub fn effective_azure_locale(&self) -> String {
        match self.source_lang.as_str() {
            "ja" => "ja-JP",
            "en" => "en-US",
            "zh-Hans" | "zh" => "zh-CN",
            "zh-Hant" => "zh-TW",
            "ko" => "ko-KR",
            "es" => "es-ES",
            "fr" => "fr-FR",
            "de" => "de-DE",
            other if other.contains('-') => other,
            _ => "ja-JP",
        }
        .to_string()
    }

    pub fn normalized_target_langs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for lang in &self.target_langs {
            let trimmed = lang.trim();
            if !trimmed.is_empty() && !out.iter().any(|x: &String| x == trimmed) {
                out.push(trimmed.to_string());
            }
        }
        out
    }

    pub fn local_save_path(&self) -> PathBuf {
        PathBuf::from(&self.local_save_dir)
    }
}
