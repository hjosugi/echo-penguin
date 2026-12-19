use crate::models::{
    CapAction, CaptureSourceMode, ChunkMode, CostPreset, LlmKind, SttKind, TranslateKind,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_NVIDIA_ASR_URL: &str =
    "https://integrate.api.nvidia.com/v1/audio/transcriptions";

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
    pub nvidia_asr_url: String,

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
    pub nvidia_api_key: String,
    pub deepinfra_api_key: String,
    pub cloudflare_api_token: String,
    pub cloudflare_account_id: String,
    pub siliconflow_api_key: String,
    pub fireworks_api_key: String,
    pub mistral_api_key: String,
    pub sambanova_api_key: String,
    pub cerebras_api_key: String,
    pub openrouter_api_key: String,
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
            chunk_mode: ChunkMode::Realtime,
            vad_threshold: 0.012,

            stt_provider: SttKind::CloudflareWhisper,
            stt_model: SttKind::CloudflareWhisper.default_model().into(),
            stt_custom_url: "http://127.0.0.1:8080/v1/audio/transcriptions".into(),
            nvidia_asr_url: DEFAULT_NVIDIA_ASR_URL.into(),

            translate_provider: TranslateKind::AzureTranslator,
            target_langs: vec!["en".into()],
            translate_context_line: true,

            llm_provider: LlmKind::NvidiaNim,
            llm_model: LlmKind::NvidiaNim.default_model().into(),
            llm_custom_base_url: "http://127.0.0.1:11434/v1".into(),
            auto_summarize_on_stop: false,

            nvidia_api_key: String::new(),
            deepinfra_api_key: String::new(),
            cloudflare_api_token: String::new(),
            cloudflare_account_id: String::new(),
            siliconflow_api_key: String::new(),
            fireworks_api_key: String::new(),
            mistral_api_key: String::new(),
            sambanova_api_key: String::new(),
            cerebras_api_key: String::new(),
            openrouter_api_key: String::new(),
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
            monthly_max_cost_usd: 3.0,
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
            std::fs::create_dir_all(parent).with_context(|| {
                format!("設定ディレクトリを作成できません: {}", parent.display())
            })?;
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
            CostPreset::ZeroCostHundredHoursRelay => {
                self.stt_provider = SttKind::CloudflareWhisper;
                self.stt_model = SttKind::CloudflareWhisper.default_model().into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::AzureTranslator;
                self.llm_provider = LlmKind::NvidiaNim;
                self.llm_model = LlmKind::NvidiaNim.default_model().into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
                self.session_max_tokens = 100_000;
                self.monthly_max_tokens = 4_000_000;
                self.monthly_max_cost_usd = 3.0;
            }
            CostPreset::CommercialCheapestHundredHours => {
                self.stt_provider = SttKind::DeepInfraWhisper;
                self.stt_model = SttKind::DeepInfraWhisper.default_model().into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::AzureTranslator;
                self.llm_provider = LlmKind::Gemini;
                self.llm_model = "gemini-2.5-flash-lite".into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
                self.session_max_tokens = 100_000;
                self.monthly_max_tokens = 4_000_000;
                self.monthly_max_cost_usd = 3.0;
            }
            CostPreset::NvidiaFreeTier => {
                self.stt_provider = SttKind::NvidiaNimAsr;
                self.stt_model = SttKind::NvidiaNimAsr.default_model().into();
                self.chunk_mode = ChunkMode::Realtime;
                self.translate_provider = TranslateKind::LlmBatch;
                self.llm_provider = LlmKind::NvidiaNim;
                self.llm_model = LlmKind::NvidiaNim.default_model().into();
                self.azure_free_tier_guard = true;
                self.auto_fallback_on_free_limit = true;
                self.session_max_tokens = 150_000;
                self.monthly_max_tokens = 5_000_000;
                self.monthly_max_cost_usd = 2.0;
            }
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

    fn key_or_env(stored: &str, env_name: &str) -> String {
        if !stored.trim().is_empty() {
            stored.trim().to_string()
        } else {
            std::env::var(env_name).unwrap_or_default().trim().to_string()
        }
    }

    pub fn effective_nvidia_key(&self) -> String {
        Self::key_or_env(&self.nvidia_api_key, "NVIDIA_API_KEY")
    }
    pub fn effective_nvidia_asr_url(&self) -> String {
        let u = self.nvidia_asr_url.trim();
        if u.is_empty() {
            DEFAULT_NVIDIA_ASR_URL.to_string()
        } else {
            u.to_string()
        }
    }
    pub fn effective_deepinfra_key(&self) -> String {
        Self::key_or_env(&self.deepinfra_api_key, "DEEPINFRA_API_KEY")
    }
    pub fn effective_cloudflare_token(&self) -> String {
        Self::key_or_env(&self.cloudflare_api_token, "CLOUDFLARE_API_TOKEN")
    }
    pub fn effective_cloudflare_account_id(&self) -> String {
        Self::key_or_env(&self.cloudflare_account_id, "CLOUDFLARE_ACCOUNT_ID")
    }
    pub fn effective_siliconflow_key(&self) -> String {
        Self::key_or_env(&self.siliconflow_api_key, "SILICONFLOW_API_KEY")
    }
    pub fn effective_fireworks_key(&self) -> String {
        Self::key_or_env(&self.fireworks_api_key, "FIREWORKS_API_KEY")
    }
    pub fn effective_mistral_key(&self) -> String {
        Self::key_or_env(&self.mistral_api_key, "MISTRAL_API_KEY")
    }
    pub fn effective_sambanova_key(&self) -> String {
        Self::key_or_env(&self.sambanova_api_key, "SAMBANOVA_API_KEY")
    }
    pub fn effective_cerebras_key(&self) -> String {
        Self::key_or_env(&self.cerebras_api_key, "CEREBRAS_API_KEY")
    }
    pub fn effective_openrouter_key(&self) -> String {
        Self::key_or_env(&self.openrouter_api_key, "OPENROUTER_API_KEY")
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

    pub fn is_stt_configured(&self, kind: SttKind) -> bool {
        match kind {
            SttKind::CloudflareWhisper => {
                !self.effective_cloudflare_token().is_empty()
                    && !self.effective_cloudflare_account_id().is_empty()
            }
            SttKind::DeepInfraWhisper => !self.effective_deepinfra_key().is_empty(),
            SttKind::NvidiaNimAsr => !self.effective_nvidia_key().is_empty(),
            SttKind::SiliconFlowAsr => !self.effective_siliconflow_key().is_empty(),
            SttKind::GroqWhisper => !self.effective_groq_key().is_empty(),
            SttKind::FireworksWhisper => !self.effective_fireworks_key().is_empty(),
            SttKind::AzureSpeech => !self.effective_azure_speech_key().is_empty(),
            SttKind::GeminiAudio => !self.effective_gemini_key().is_empty(),
            SttKind::MistralVoxtral => !self.effective_mistral_key().is_empty(),
            SttKind::OpenAiTranscribe => !self.effective_openai_key().is_empty(),
            SttKind::Deepgram => !self.effective_deepgram_key().is_empty(),
            SttKind::WhisperCppLocal => !self.stt_custom_url.trim().is_empty(),
        }
    }

    pub fn is_llm_configured(&self, kind: LlmKind) -> bool {
        match kind {
            LlmKind::NvidiaNim => !self.effective_nvidia_key().is_empty(),
            LlmKind::SiliconFlow => !self.effective_siliconflow_key().is_empty(),
            LlmKind::SambaNova => !self.effective_sambanova_key().is_empty(),
            LlmKind::Cerebras => !self.effective_cerebras_key().is_empty(),
            LlmKind::OpenRouter => !self.effective_openrouter_key().is_empty(),
            LlmKind::Groq => !self.effective_groq_key().is_empty(),
            LlmKind::Gemini => !self.effective_gemini_key().is_empty(),
            LlmKind::CloudflareAi => {
                !self.effective_cloudflare_token().is_empty()
                    && !self.effective_cloudflare_account_id().is_empty()
            }
            LlmKind::Mistral => !self.effective_mistral_key().is_empty(),
            LlmKind::DeepInfra => !self.effective_deepinfra_key().is_empty(),
            LlmKind::OpenAi => !self.effective_openai_key().is_empty(),
            LlmKind::Anthropic => !self.effective_anthropic_key().is_empty(),
            LlmKind::OpenAiCompatible => !self.llm_custom_base_url.trim().is_empty(),
        }
    }

    /// Returns configured fallback STT providers ordered strictly from $0 free tiers -> ultra-cheap paid.
    pub fn stt_relay_candidates(&self) -> Vec<(SttKind, String)> {
        if !self.auto_fallback_on_free_limit {
            return Vec::new();
        }
        const ORDER: &[SttKind] = &[
            SttKind::CloudflareWhisper,
            SttKind::NvidiaNimAsr,
            SttKind::SiliconFlowAsr,
            SttKind::AzureSpeech,
            SttKind::DeepInfraWhisper,
            SttKind::GeminiAudio,
            SttKind::GroqWhisper,
            SttKind::FireworksWhisper,
            SttKind::MistralVoxtral,
            SttKind::OpenAiTranscribe,
            SttKind::Deepgram,
        ];
        ORDER
            .iter()
            .copied()
            .filter(|&k| k != self.stt_provider && self.is_stt_configured(k))
            .map(|k| (k, k.default_model().to_string()))
            .collect()
    }

    /// Returns configured LLM providers ordered strictly from $0 free tiers -> ultra-cheap paid.
    pub fn llm_relay_candidates(&self) -> Vec<(LlmKind, String)> {
        let mut out = Vec::new();
        if self.is_llm_configured(self.llm_provider) {
            out.push((self.llm_provider, self.llm_model.clone()));
        }
        if !self.auto_fallback_on_free_limit {
            return out;
        }
        const ORDER: &[LlmKind] = &[
            LlmKind::NvidiaNim,
            LlmKind::SiliconFlow,
            LlmKind::SambaNova,
            LlmKind::Cerebras,
            LlmKind::OpenRouter,
            LlmKind::Groq,
            LlmKind::Gemini,
            LlmKind::CloudflareAi,
            LlmKind::Mistral,
            LlmKind::DeepInfra,
            LlmKind::OpenAi,
            LlmKind::Anthropic,
            LlmKind::OpenAiCompatible,
        ];
        for &k in ORDER {
            if k != self.llm_provider && self.is_llm_configured(k) {
                out.push((k, k.default_model().to_string()));
            }
        }
        out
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
