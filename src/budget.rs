use crate::config::AppConfig;
use crate::models::{
    estimate_gemini_audio_cost_usd, estimate_llm_cost_usd, estimate_stt_cost_usd, BudgetSnapshot,
    LlmKind, SttKind,
};
use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Stop Azure Speech F0 slightly below 5 hours (18,000s) to prevent overage/throttling.
pub const AZURE_SPEECH_F0_GUARD_SECS: f64 = 17_400.0;
/// Stop Azure Translator F0 slightly below 2,000,000 chars/month.
pub const AZURE_TRANSLATOR_F0_GUARD_CHARS: u64 = 1_950_000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MonthlyUsage {
    pub tokens: u64,
    pub cost_usd: f64,
    pub audio_secs: f64,
    pub azure_speech_secs: f64,
    pub azure_translator_chars: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsageLedger {
    pub months: BTreeMap<String, MonthlyUsage>,
    #[serde(skip)]
    pub session_tokens: u64,
    #[serde(skip)]
    pub session_cost_usd: f64,
    #[serde(skip)]
    pub session_audio_secs: f64,
    #[serde(skip)]
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetDecision {
    Allowed,
    Blocked(String),
}

impl UsageLedger {
    pub fn default_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("echo-penguin")
            .join("usage.json")
    }

    pub fn load() -> Self {
        let path = Self::default_path();
        let mut ledger: Self = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        ledger.path = Some(path);
        ledger
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn current_month_key() -> String {
        Local::now().format("%Y-%m").to_string()
    }

    pub fn current_month(&self) -> MonthlyUsage {
        self.months
            .get(&Self::current_month_key())
            .cloned()
            .unwrap_or_default()
    }

    fn current_month_mut(&mut self) -> &mut MonthlyUsage {
        self.months.entry(Self::current_month_key()).or_default()
    }

    pub fn reset_session(&mut self) {
        self.session_tokens = 0;
        self.session_cost_usd = 0.0;
        self.session_audio_secs = 0.0;
    }

    pub fn save(&self) -> Result<()> {
        let Some(ref path) = self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("データディレクトリを作成できません: {}", parent.display()))?;
        }
        let body = serde_json::to_string_pretty(self).context("使用量台帳のシリアライズに失敗")?;
        std::fs::write(path, body)
            .with_context(|| format!("使用量台帳を保存できません: {}", path.display()))?;
        Ok(())
    }

    pub fn can_use_llm(&self, config: &AppConfig, estimated_tokens: u64) -> BudgetDecision {
        let month = self.current_month();
        if config.session_max_tokens > 0
            && self.session_tokens.saturating_add(estimated_tokens) > config.session_max_tokens
        {
            return BudgetDecision::Blocked(format!(
                "セッションのトークン上限 ({} / {}) に到達しました",
                self.session_tokens, config.session_max_tokens
            ));
        }
        if config.monthly_max_tokens > 0
            && month.tokens.saturating_add(estimated_tokens) > config.monthly_max_tokens
        {
            return BudgetDecision::Blocked(format!(
                "月間トークン上限 ({} / {}) に到達しました",
                month.tokens, config.monthly_max_tokens
            ));
        }
        if config.monthly_max_cost_usd > 0.0 && month.cost_usd >= config.monthly_max_cost_usd {
            return BudgetDecision::Blocked(format!(
                "月間概算コスト上限 (${:.3} / ${:.2}) に到達しました",
                month.cost_usd, config.monthly_max_cost_usd
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_azure_speech(&self, config: &AppConfig, audio_secs: f64) -> BudgetDecision {
        if !config.azure_free_tier_guard {
            return BudgetDecision::Allowed;
        }
        let used = self.current_month().azure_speech_secs;
        if used + audio_secs > AZURE_SPEECH_F0_GUARD_SECS {
            return BudgetDecision::Blocked(format!(
                "Azure Speech F0 無料枠保護上限 (4時間50分/月) に到達しました ({:.1}分 使用済)",
                used / 60.0
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_azure_translator(&self, config: &AppConfig, char_count: u64) -> BudgetDecision {
        if !config.azure_free_tier_guard {
            return BudgetDecision::Allowed;
        }
        let used = self.current_month().azure_translator_chars;
        if used.saturating_add(char_count) > AZURE_TRANSLATOR_F0_GUARD_CHARS {
            return BudgetDecision::Blocked(format!(
                "Azure Translator F0 無料枠保護上限 (195万文字/月) に到達しました ({used}文字 使用済)"
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_paid_stt(&self, config: &AppConfig) -> BudgetDecision {
        let month = self.current_month();
        if config.monthly_max_cost_usd > 0.0 && month.cost_usd >= config.monthly_max_cost_usd {
            return BudgetDecision::Blocked(format!(
                "月間概算コスト上限 (${:.3} / ${:.2}) に到達しました",
                month.cost_usd, config.monthly_max_cost_usd
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn record_stt(
        &mut self,
        kind: SttKind,
        model: &str,
        audio_secs: f64,
        gemini_input_tokens: u64,
        gemini_output_tokens: u64,
    ) {
        let cost = if kind == SttKind::GeminiAudio {
            estimate_gemini_audio_cost_usd(model, gemini_input_tokens, gemini_output_tokens)
        } else {
            estimate_stt_cost_usd(kind, model, audio_secs)
        };
        let tokens = gemini_input_tokens.saturating_add(gemini_output_tokens);

        self.session_audio_secs += audio_secs;
        self.session_tokens = self.session_tokens.saturating_add(tokens);
        self.session_cost_usd += cost;

        let month = self.current_month_mut();
        month.audio_secs += audio_secs;
        month.tokens = month.tokens.saturating_add(tokens);
        month.cost_usd += cost;
        if kind == SttKind::AzureSpeech {
            month.azure_speech_secs += audio_secs;
        }
        let _ = self.save();
    }

    pub fn record_azure_translator(&mut self, billed_chars: u64) {
        let month = self.current_month_mut();
        month.azure_translator_chars = month.azure_translator_chars.saturating_add(billed_chars);
        let _ = self.save();
    }

    pub fn record_llm(
        &mut self,
        kind: LlmKind,
        model: &str,
        input_tokens: u64,
        output_tokens: u64,
    ) {
        let tokens = input_tokens.saturating_add(output_tokens);
        let cost = estimate_llm_cost_usd(kind, model, input_tokens, output_tokens);

        self.session_tokens = self.session_tokens.saturating_add(tokens);
        self.session_cost_usd += cost;

        let month = self.current_month_mut();
        month.tokens = month.tokens.saturating_add(tokens);
        month.cost_usd += cost;
        let _ = self.save();
    }

    pub fn snapshot(&self, config: &AppConfig) -> BudgetSnapshot {
        let month = self.current_month();
        let sess_ratio = if config.session_max_tokens > 0 {
            self.session_tokens as f64 / config.session_max_tokens as f64
        } else {
            0.0
        };
        let month_tok_ratio = if config.monthly_max_tokens > 0 {
            month.tokens as f64 / config.monthly_max_tokens as f64
        } else {
            0.0
        };
        let month_cost_ratio = if config.monthly_max_cost_usd > 0.0 {
            month.cost_usd / config.monthly_max_cost_usd
        } else {
            0.0
        };
        let azure_speech_ratio = if config.azure_free_tier_guard {
            month.azure_speech_secs / AZURE_SPEECH_F0_GUARD_SECS
        } else {
            0.0
        };
        let azure_trans_ratio = if config.azure_free_tier_guard {
            month.azure_translator_chars as f64 / AZURE_TRANSLATOR_F0_GUARD_CHARS as f64
        } else {
            0.0
        };

        let peak = sess_ratio
            .max(month_tok_ratio)
            .max(month_cost_ratio)
            .max(azure_speech_ratio)
            .max(azure_trans_ratio);

        let (state_label, warn, capped) = if peak >= 1.0 {
            ("上限到達".into(), true, true)
        } else if peak >= 0.8 {
            (format!("上限{}%", (peak * 100.0).round() as u32), true, false)
        } else {
            ("上限内".into(), false, false)
        };

        BudgetSnapshot {
            session_audio_secs: self.session_audio_secs,
            session_tokens: self.session_tokens,
            session_cost_usd: self.session_cost_usd,
            monthly_tokens: month.tokens,
            monthly_cost_usd: month.cost_usd,
            monthly_audio_secs: month.audio_secs,
            monthly_azure_speech_secs: month.azure_speech_secs,
            monthly_azure_translator_chars: month.azure_translator_chars,
            session_max_tokens: config.session_max_tokens,
            monthly_max_tokens: config.monthly_max_tokens,
            monthly_max_cost_usd: config.monthly_max_cost_usd,
            state_label,
            warn,
            capped,
        }
    }

    pub fn remaining_summary_tokens(&self, config: &AppConfig) -> usize {
        let mut remaining = config.summary_max_input_tokens;
        if config.session_max_tokens > 0 {
            let sess_rem = config.session_max_tokens.saturating_sub(self.session_tokens) as usize;
            remaining = remaining.min(sess_rem);
        }
        if config.monthly_max_tokens > 0 {
            let month_rem = config
                .monthly_max_tokens
                .saturating_sub(self.current_month().tokens) as usize;
            remaining = remaining.min(month_rem);
        }
        remaining
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::estimate_stt_cost_usd;

    #[test]
    fn groq_applies_ten_second_minimum_billing() {
        let c_short = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 2.0);
        let c_ten = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 10.0);
        let c_twenty = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 20.0);
        assert!((c_short - c_ten).abs() < 1e-12);
        assert!((c_twenty - 2.0 * c_ten).abs() < 1e-12);
    }

    #[test]
    fn session_and_monthly_token_caps_block_llm() {
        let cfg = AppConfig {
            session_max_tokens: 1_000,
            monthly_max_tokens: 2_000,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();

        assert_eq!(ledger.can_use_llm(&cfg, 400), BudgetDecision::Allowed);
        ledger.record_llm(LlmKind::Gemini, "gemini-2.5-flash-lite", 700, 150);
        assert!(matches!(
            ledger.can_use_llm(&cfg, 200),
            BudgetDecision::Blocked(_)
        ));
    }

    #[test]
    fn azure_f0_free_tier_guards_enforce_limits() {
        let mut cfg = AppConfig {
            azure_free_tier_guard: true,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();

        ledger.record_stt(SttKind::AzureSpeech, "azure-f0-realtime", 17_390.0, 0, 0);
        assert_eq!(
            ledger.can_use_azure_speech(&cfg, 5.0),
            BudgetDecision::Allowed
        );
        assert!(matches!(
            ledger.can_use_azure_speech(&cfg, 20.0),
            BudgetDecision::Blocked(_)
        ));

        ledger.record_azure_translator(1_949_900);
        assert_eq!(
            ledger.can_use_azure_translator(&cfg, 50),
            BudgetDecision::Allowed
        );
        assert!(matches!(
            ledger.can_use_azure_translator(&cfg, 200),
            BudgetDecision::Blocked(_)
        ));

        // Disabling guard allows continued paid usage.
        cfg.azure_free_tier_guard = false;
        assert_eq!(
            ledger.can_use_azure_speech(&cfg, 20.0),
            BudgetDecision::Allowed
        );
        assert_eq!(
            ledger.can_use_azure_translator(&cfg, 200),
            BudgetDecision::Allowed
        );
    }

    #[test]
    fn monthly_cost_cap_blocks_paid_calls() {
        let cfg = AppConfig {
            monthly_max_cost_usd: 0.05,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();
        ledger.record_llm(LlmKind::OpenAi, "gpt-4.1", 30_000, 0); // $0.06
        assert!(matches!(
            ledger.can_use_llm(&cfg, 10),
            BudgetDecision::Blocked(_)
        ));
        assert!(matches!(
            ledger.can_use_paid_stt(&cfg),
            BudgetDecision::Blocked(_)
        ));
        let snap = ledger.snapshot(&cfg);
        assert!(snap.capped);
        assert_eq!(snap.state_label, "上限到達");
    }

    #[test]
    fn hundred_hours_preset_and_free_tier_fallback_work() {
        use crate::models::{ChunkMode, CostPreset, TranslateKind};

        let mut cfg = AppConfig::default();
        cfg.apply_preset(CostPreset::HundredHoursMonthly);
        assert_eq!(cfg.stt_provider, SttKind::GroqWhisper);
        assert_eq!(cfg.stt_model, "whisper-large-v3-turbo");
        assert_eq!(cfg.chunk_mode, ChunkMode::GroqEconomical);
        assert_eq!(cfg.translate_provider, TranslateKind::AzureTranslator);
        assert_eq!(cfg.llm_provider, LlmKind::Gemini);
        assert_eq!(cfg.llm_model, "gemini-2.5-flash-lite");
        assert!(cfg.azure_free_tier_guard);
        assert!(cfg.auto_fallback_on_free_limit);
        assert_eq!(cfg.monthly_max_tokens, 4_000_000);
        assert!((cfg.monthly_max_cost_usd - 6.0).abs() < 1e-9);

        // Azure Speech fallback priority: Groq -> Gemini -> OpenAI
        cfg.stt_provider = SttKind::AzureSpeech;
        cfg.groq_api_key = String::new();
        cfg.gemini_api_key = "test-gemini".into();
        cfg.openai_api_key = "test-openai".into();
        assert_eq!(
            cfg.fallback_stt_provider(),
            Some((SttKind::GeminiAudio, "gemini-2.5-flash-lite".into()))
        );
        cfg.groq_api_key = "test-groq".into();
        assert_eq!(
            cfg.fallback_stt_provider(),
            Some((SttKind::GroqWhisper, "whisper-large-v3-turbo".into()))
        );
        assert!(cfg.can_fallback_to_llm_translation());

        cfg.auto_fallback_on_free_limit = false;
        assert_eq!(cfg.fallback_stt_provider(), None);
        assert!(!cfg.can_fallback_to_llm_translation());
    }
}
